//! Where the driver's lines come from: a `pi --mode rpc` child, or a recorded fixture replayed at a pace.
//!
//! The contract is v1's (`crates/pi-tui/src/host.rs`, ticket 03's Q4), kept because it was measured:
//!
//! - **Nothing blocks the painter.** The child's stdout is read on its own thread, its stdin written on
//!   another, and the pump `select!`s over both channels, so no render path ever waits on the host.
//! - **The child is killed by the guard that already exists.** `pi_agent::ChildGuard` signals the whole
//!   process group with `SIGKILL` and reaps; a second reaper here would be a second way to leak a child.
//! - **`PI_TUI_HOST` selects the program**, so a scripted harness stands in for pi without a rebuild. The
//!   value is one command line (`shell-words` split), and `PI_TUI_REPLAY` replays a recorded JSONL file
//!   instead of spawning anything.
//!
//! Framing is `pi-rpc`'s: one JSON object per line, `\n`-terminated, written with [`pi_rpc::write_command`].
//! A line that is not JSON is handed to the caller as [`Frame::Malformed`] rather than dropped: the
//! driver's failure model is one notice and skip, and only the caller can decide what owes that notice.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use pi_agent::ChildGuard;
use serde_json::Value;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

/// How many stderr lines a dead child's report quotes.
const STDERR_TAIL_LINES: usize = 24;

/// What to run, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConfig {
    /// The command line, `argv[0]` being the program: `pi --mode rpc` unless overridden.
    pub argv: Vec<String>,
    /// A recorded JSONL file to replay instead of spawning a child.
    pub replay: Option<PathBuf>,
    /// The gap between replayed lines, so a replay streams at reading speed rather than instantly.
    pub replay_pace: Duration,
    /// Working directory for the child. `None` inherits the client's.
    pub cwd: Option<PathBuf>,
    /// Extra environment for the child, applied on top of the inherited one. The host must keep the
    /// user's provider keys: unlike a `!` shell line, this child *is* the account holder.
    pub env: Vec<(String, String)>,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            argv: vec!["pi".to_string(), "--mode".to_string(), "rpc".to_string()],
            replay: None,
            replay_pace: Duration::from_millis(4),
            cwd: None,
            env: Vec::new(),
        }
    }
}

impl HostConfig {
    /// What the environment says: `PI_TUI_REPLAY` wins over `PI_TUI_HOST`, and neither means `pi` on
    /// `PATH` in RPC mode. `PI_TUI_HOST` is split with `shell-words`, so `PI_TUI_HOST="nix develop -c pi
    /// --mode rpc"` is one honest way to run the host and an argv array is another.
    pub fn from_env() -> Self {
        let mut config = Self::default();
        if let Some(path) = std::env::var_os("PI_TUI_REPLAY") {
            config.replay = Some(PathBuf::from(path));
            if let Some(ms) = std::env::var("PI_TUI_REPLAY_PACE_MS").ok().and_then(|v| v.parse().ok()) {
                config.replay_pace = Duration::from_millis(ms);
            }
            return config;
        }
        if let Ok(line) = std::env::var("PI_TUI_HOST") {
            match shell_words::split(&line) {
                Ok(argv) if !argv.is_empty() => config.argv = argv,
                _ => tracing::warn!(%line, "PI_TUI_HOST is not a command line, using pi --mode rpc"),
            }
        }
        config
    }

    /// The same config pointed at a recording. Used by the slice's replay proof and by tests.
    pub fn replaying(path: impl Into<PathBuf>) -> Self {
        Self {
            replay: Some(path.into()),
            ..Self::default()
        }
    }
}

/// One line off the host's stdout.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Value(Value),
    /// A line that is not a JSON object. The driver owns what to say about it.
    Malformed(String),
}

/// Why the host stopped, and what its last words were.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExitReport {
    /// The child's exit code, when it exited on its own.
    pub code: Option<i32>,
    /// Whether this client killed it.
    pub killed: bool,
    /// Whether the stream simply ended with no child behind it (a replay, or a reader that hit EOF).
    pub stream_end: bool,
    /// The last few stderr lines, for the error row a mid-turn death produces.
    pub stderr_tail: String,
}

impl ExitReport {
    /// One line for a status bar: what happened, in the terms a user can act on.
    pub fn summary(&self) -> String {
        if self.killed {
            "the pi host was stopped".to_string()
        } else if self.stream_end {
            "the pi host's event stream ended".to_string()
        } else {
            match self.code {
                Some(0) => "the pi host exited".to_string(),
                Some(code) => format!("the pi host exited with code {code}"),
                None => "the pi host was killed by a signal".to_string(),
            }
        }
    }
}

/// A running (or replayed) host.
///
/// [`Self::frames`] and [`Self::exits`] are separate because they answer different questions: a frame is
/// something to translate, an exit is the end of the run. Both are async channels, so the pump can wait on
/// either plus its command channel at once.
pub(crate) struct Host {
    pub(crate) frames: UnboundedReceiver<Frame>,
    pub(crate) exits: UnboundedReceiver<ExitReport>,
    commands: UnboundedSender<Value>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    /// Held so a replay's `exits` channel does not close before the reader has queued its report.
    _report_sink: Option<UnboundedSender<ExitReport>>,
    kind: &'static str,
}

impl Host {
    /// Spawn the child or open the recording. Returns as soon as the pipes exist.
    pub(crate) fn start(config: &HostConfig) -> std::io::Result<Self> {
        match &config.replay {
            Some(path) => Self::replay(path, config.replay_pace),
            None => Self::spawn_child(config),
        }
    }

    /// Which host this is (`rpc` or `replay`), for a startup line.
    pub(crate) fn kind(&self) -> &'static str {
        self.kind
    }

    /// Write one command. A closed channel means the host is gone, which the pump learns from
    /// [`Self::exits`] rather than from this call.
    pub(crate) fn send(&self, command: Value) {
        let _ = self.commands.send(command);
    }

    /// Ask the child to die and wait for the guard to reap it. Idempotent; a replay has nothing to kill.
    pub(crate) async fn shutdown(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
            // The supervisor reports the kill on `exits`; give it a moment so a caller that is about to
            // return does not race the reaper.
            let _ = tokio::time::timeout(Duration::from_secs(2), self.exits.recv()).await;
        }
    }

    fn spawn_child(config: &HostConfig) -> std::io::Result<Self> {
        let (program, args) = config
            .argv
            .split_first()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "an empty host argv"))?;
        let mut command = std::process::Command::new(program);
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(cwd) = &config.cwd {
            command.current_dir(cwd);
        }
        for (key, value) in &config.env {
            command.env(key, value);
        }
        // Its own process group, so `ChildGuard`'s group SIGKILL reaps anything the host spawned. Without
        // this the signal would reach the client's own group.
        #[cfg(unix)]
        command.process_group(0);

        let mut child = tokio::process::Command::from(command).spawn()?;
        let stdout = child.stdout.take().expect("a piped stdout");
        let stdin = child.stdin.take().expect("a piped stdin");
        let stderr = child.stderr.take().expect("a piped stderr");

        let (frame_tx, frames) = unbounded_channel();
        // Each pipe gets its own task: the pump awaits channels, and the painter's thread never touches a
        // pipe. A task that reaches EOF ends, which is what closes the frame channel.
        tokio::spawn(read_frames(stdout, frame_tx));

        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let stderr_tail = Arc::clone(&tail);
        tokio::spawn(read_stderr(stderr, stderr_tail));

        let (command_tx, command_rx) = unbounded_channel::<Value>();
        tokio::spawn(write_commands(stdin, command_rx));

        let (exit_tx, exits) = unbounded_channel();
        let (stop, stop_rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let mut guard = ChildGuard::new(child);
            let report = tokio::select! {
                status = guard.status() => {
                    let code = status.as_ref().ok().and_then(|status| status.code());
                    // A signal death has no code: `None` is the honest report.
                    ExitReport { code, killed: false, stream_end: false, stderr_tail: String::new() }
                }
                _ = stop_rx => {
                    guard.kill_and_reap().await;
                    ExitReport { code: None, killed: true, stream_end: false, stderr_tail: String::new() }
                }
            };
            let report = ExitReport { stderr_tail: tail_lines(&tail), ..report };
            let _ = exit_tx.send(report);
        });

        Ok(Self {
            frames,
            exits,
            commands: command_tx,
            stop: Some(stop),
            _report_sink: None,
            kind: "rpc",
        })
    }

    fn replay(path: &PathBuf, pace: Duration) -> std::io::Result<Self> {
        let file = std::fs::File::open(path)?;
        let (frame_tx, frames) = unbounded_channel();
        let (exit_tx, exits) = unbounded_channel();
        let mut reader = BufReader::new(file);
        let reporter = exit_tx.clone();
        spawn_named("pi-host-replay", move || {
            let mut line = String::new();
            while let Ok(read) = reader.read_line(&mut line) {
                if read == 0 {
                    return;
                }
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    let frame = match serde_json::from_str::<Value>(trimmed) {
                        Ok(value) => Frame::Value(value),
                        Err(_) => Frame::Malformed(trimmed.to_string()),
                    };
                    if frame_tx.send(frame).is_err() {
                        return;
                    }
                    if !pace.is_zero() {
                        thread::sleep(pace);
                    }
                }
                line.clear();
            }
            // The recording ended, which is a stream that simply stops: report it after every frame is
            // queued, so the pump drains the transcript before it reports the end.
            let _ = reporter.send(ExitReport {
                stream_end: true,
                ..Default::default()
            });
        })?;
        // A replay has nowhere to write, and the sink has to outlive the host so a command does not warn.
        let (command_tx, command_rx) = unbounded_channel::<Value>();
        tokio::spawn(async move {
            let mut command_rx = command_rx;
            while command_rx.recv().await.is_some() {}
        });
        Ok(Self {
            frames,
            exits,
            commands: command_tx,
            stop: None,
            _report_sink: Some(exit_tx),
            kind: "replay",
        })
    }
}

fn spawn_named(name: &str, body: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    thread::Builder::new().name(name.to_string()).spawn(body)?;
    Ok(())
}

async fn read_frames(stdout: tokio::process::ChildStdout, tx: UnboundedSender<Frame>) {
    use tokio::io::AsyncBufReadExt;
    let mut lines = tokio::io::BufReader::new(stdout).lines();
    loop {
        match lines.next_line().await {
            Ok(Some(line)) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let frame = match serde_json::from_str::<Value>(trimmed) {
                    Ok(value) => Frame::Value(value),
                    Err(_) => Frame::Malformed(trimmed.to_string()),
                };
                if tx.send(frame).is_err() {
                    return;
                }
            }
            _ => return,
        }
    }
}

async fn read_stderr(stderr: tokio::process::ChildStderr, tail: Arc<Mutex<VecDeque<String>>>) {
    use tokio::io::AsyncBufReadExt;
    let mut lines = tokio::io::BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            continue;
        }
        // Diagnostics are never rendered, so an unbounded tail would be a leak; the last few lines are what
        // a failure report quotes.
        if let Ok(mut tail) = tail.lock() {
            if tail.len() == STDERR_TAIL_LINES {
                tail.pop_front();
            }
            tail.push_back(trimmed.to_string());
        }
    }
}

fn tail_lines(tail: &Arc<Mutex<VecDeque<String>>>) -> String {
    tail.lock()
        .map(|tail| tail.iter().cloned().collect::<Vec<_>>().join("\n"))
        .unwrap_or_default()
}

async fn write_commands(mut stdin: tokio::process::ChildStdin, mut commands: UnboundedReceiver<Value>) {
    use tokio::io::AsyncWriteExt;
    while let Some(command) = commands.recv().await {
        let mut line = Vec::new();
        // `pi-rpc` owns the framing: one JSON object, one LF. Encoding into a buffer first means a write
        // cannot interleave with a second one, and the flush point is the line's end.
        if pi_rpc::write_command(&mut line, &command).is_err() {
            return;
        }
        if stdin.write_all(&line).await.is_err() || stdin.flush().await.is_err() {
            return;
        }
    }
    // The channel closing is the client shutting down: close stdin so a host waiting on input exits.
    let _ = stdin.shutdown().await;
}
