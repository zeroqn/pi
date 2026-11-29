use std::collections::HashSet;
use std::future::Future;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

use pi_agent::{CancelToken, CancelTrigger, ToolDoneEvent, ToolInput, ToolOutput, ToolStartEvent};
use pi_config::ShellPreference;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::timeout_at;

use super::App;

const STREAM_FLUSH_INTERVAL: Duration = Duration::from_millis(100);
const SHELL_TIMEOUT: Duration = Duration::from_secs(300);
/// What `!` keeps of a command's output, and how long a line the transcript stores. maki took these from
/// its agent config; the client has no such table, and pi's own bash tool limits are the host's business, so
/// the client's own shell keeps one fixed pair.
const MAX_OUTPUT_LINES: usize = 2_000;
const MAX_OUTPUT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShellPrefix {
    pub prefix_len: usize,
    pub command: String,
    pub visible: bool,
}

pub(crate) fn parse_shell_prefix(text: &str) -> Option<ShellPrefix> {
    let (sigil_len, visible) = if text.starts_with("!!") {
        (2, false)
    } else if text.starts_with('!') {
        (1, true)
    } else {
        return None;
    };
    let rest = &text[sigil_len..];
    let prefix_len = if rest.starts_with(' ') {
        sigil_len + 1
    } else {
        sigil_len
    };
    let command = rest.trim();
    if command.is_empty() {
        return None;
    }
    Some(ShellPrefix {
        prefix_len,
        command: command.to_owned(),
        visible,
    })
}

pub(crate) enum ShellEvent {
    Start {
        id: String,
        command: String,
    },
    Output {
        id: String,
        content: String,
    },
    Done {
        id: String,
        command: String,
        output: String,
        is_error: bool,
        visible: bool,
    },
}

#[derive(Default)]
pub(crate) struct ShellState {
    cancel_triggers: Vec<CancelTrigger>,
    id_counter: u64,
    active_ids: HashSet<String>,
}

impl ShellState {
    pub fn reserve_id(&mut self) -> String {
        self.id_counter += 1;
        let id = format!("shell-{}", self.id_counter);
        self.active_ids.insert(id.clone());
        id
    }

    pub fn active_ids(&self) -> &HashSet<String> {
        &self.active_ids
    }

    pub fn release_id(&mut self, id: &str) {
        self.active_ids.remove(id);
    }

    pub fn add_trigger(&mut self, trigger: CancelTrigger) {
        self.cancel_triggers.push(trigger);
    }

    pub fn cancel_all(&mut self) {
        for trigger in self.cancel_triggers.drain(..) {
            trigger.cancel();
        }
    }

}

impl App {
    pub(crate) fn handle_shell_event(&mut self, event: ShellEvent) {
        match event {
            ShellEvent::Start { id, command } => {
                self.main_chat().shell_tool_start(ToolStartEvent {
                    id,
                    tool: "bash".into(),
                    summary: command.clone(),
                    annotation: None,
                    input: Some(ToolInput::Code {
                        language: "bash".into(),
                        code: command,
                    }),
                    raw_input: None,
                    output: None,
                });
            }
            ShellEvent::Output { id, content } => {
                self.main_chat().shell_tool_output(&id, &content);
            }
            ShellEvent::Done {
                id,
                command,
                output,
                is_error,
                visible,
            } => {
                // A visible `!` result is the model's to answer for, so it goes into the queue as a prompt
                // of its own: pi has no separate preamble channel, and the queue is where a message waits
                // for the driver.
                let result_msg = visible.then(|| {
                    let label = if is_error { "Error" } else { "Output" };
                    format!("I ran: $ {command}\n\n{label}:\n{output}")
                });
                self.main_chat().shell_tool_done(ToolDoneEvent {
                    id: id.clone(),
                    tool: "bash".into(),
                    output: Arc::new(ToolOutput::Plain(output.into())),
                    is_error,
                    annotation: None,
                    written_path: None,
                    duration_ms: 0,
                });
                if let Some(text) = result_msg {
                    self.queue_host_message(text);
                }
                self.shell.release_id(&id);
            }
        }
    }
}

pub(crate) fn spawn_shell(
    command: String,
    id: String,
    visible: bool,
    tx: UnboundedSender<ShellEvent>,
    cancel: CancelToken,
    pref: ShellPreference,
) {
    tokio::spawn(async move {
        let _ = tx.send(ShellEvent::Start {
            id: id.clone(),
            command: command.clone(),
        });

        let result = run_command(&command, &id, &tx, &cancel, &pref).await;

        let (output, is_error) = match result {
            Ok(out) => (out, false),
            Err(err) => (err, true),
        };

        let _ = tx.send(ShellEvent::Done {
            id,
            command,
            output,
            is_error,
            visible,
        });
    });
}

/// Every credential name a provider is known to hand its client in.
///
/// The list is a starting point, not the rule: [`is_provider_key`] also catches the names this list has
/// never heard of, because a provider names its key `*_API_KEY` by convention.
const PROVIDER_KEY_VARS: [&str; 8] = [
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "MISTRAL_API_KEY",
    "GROQ_API_KEY",
    "XAI_API_KEY",
    "OPENROUTER_API_KEY",
];

/// Whether an environment variable name is a provider credential.
///
/// Case-sensitive and suffix-based on purpose: `*_API_KEY` is the convention every provider follows, and a
/// name that is merely `api_key` in some other casing is not ours to guess at.
fn is_provider_key(name: &str) -> bool {
    PROVIDER_KEY_VARS.contains(&name) || name.ends_with("_API_KEY")
}

/// The command a `!` line runs under, honouring the shell setting.
///
/// [`ShellPreference`] carries no shell name of its own, so the match is on the enum: [`ShellPreference::Auto`]
/// is the platform default — `bash -c` on unix, because that is what pi's own bash tool runs and a `!` line
/// should read the same way; `cmd /C` on Windows — and [`ShellPreference::Program`] is the path a user gave
/// because their shell is none of those, still handed the line as one argument so it is parsed by the shell
/// the user chose rather than by the client.
fn shell_command(line: &str, pref: &ShellPreference) -> std::process::Command {
    match pref {
        ShellPreference::Auto => {
            #[cfg(unix)]
            {
                let mut cmd = std::process::Command::new("bash");
                cmd.arg("-c").arg(line);
                cmd
            }
            #[cfg(windows)]
            {
                let mut cmd = std::process::Command::new("cmd");
                cmd.arg("/C").arg(line);
                cmd
            }
        }
        ShellPreference::Program(program) => {
            let mut cmd = std::process::Command::new(program);
            cmd.arg(if cfg!(windows) { "/C" } else { "-c" }).arg(line);
            cmd
        }
    }
}

/// Take every provider credential out of the environment a `!` command inherits.
///
/// Why this exists at all: the child inherits the client's environment, and the client inherited pi's — so
/// without this, `! env` in the transcript is the user's API keys, a `curl` a line later bills their account
/// from a command nobody reviewed, and a command that reads a key exports it onward to its own children. A
/// `!` line is the user's command and maki stripped these for exactly that reason. The named list is
/// checked directly and every other `*_API_KEY` name is swept, so a provider added to pi next month is
/// covered without a line here.
///
/// Returns the command so the caller can keep chaining, as maki's `.env("GIT_TERMINAL_PROMPT", "0")` did:
/// a command that cannot prompt for a credential fails instead of hanging on a terminal nobody is watching.
fn strip_provider_keys(cmd: &mut std::process::Command) -> &mut std::process::Command {
    for name in PROVIDER_KEY_VARS {
        cmd.env_remove(name);
    }
    for (name, _) in std::env::vars_os() {
        if let Some(name) = name.to_str() {
            if is_provider_key(name) {
                cmd.env_remove(name);
            }
        }
    }
    cmd
}

async fn run_command(
    command: &str,
    id: &str,
    tx: &UnboundedSender<ShellEvent>,
    cancel: &CancelToken,
    pref: &ShellPreference,
) -> Result<String, String> {
    let mut std_cmd = shell_command(command, pref);
    // A `!` command must never inherit a provider key: pi's own keys stay pi's, and a command that reads
    // one would be echoing it into the transcript.
    strip_provider_keys(&mut std_cmd).env("GIT_TERMINAL_PROMPT", "0");

    #[cfg(unix)]
    unsafe {
        std_cmd.pre_exec(|| {
            let _ = rustix::process::setsid();
            Ok(())
        });
    }

    let mut cmd = Command::from(std_cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| format!("failed to spawn: {e}"))?;

    let (line_tx, mut line_rx) = unbounded_channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        spawn_line_reader(BufReader::new(stdout), line_tx.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_line_reader(BufReader::new(stderr), line_tx.clone());
    }
    let mut guard = pi_agent::ChildGuard::new(child);
    drop(line_tx);

    let mut output = String::new();
    let mut line_count: usize = 0;
    let mut truncated = false;
    let mut last_flush = Instant::now();
    let deadline = Instant::now() + SHELL_TIMEOUT;

    loop {
        let line = bounded_by(deadline, cancel, async { Ok(line_rx.recv().await) }).await;
        match line {
            Ok(Some(line)) => {
                if !truncated {
                    if !output.is_empty() {
                        output.push('\n');
                    }
                    output.push_str(&line);
                    line_count += 1;
                    if output.len() > MAX_OUTPUT_BYTES || line_count >= MAX_OUTPUT_LINES {
                        truncated = true;
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                guard.kill_and_reap().await;
                return Err(e);
            }
        }

        if last_flush.elapsed() >= STREAM_FLUSH_INTERVAL && !output.is_empty() {
            flush_output(tx, id, &output);
            last_flush = Instant::now();
        }
    }

    let status = bounded_by(deadline, cancel, async {
        guard.status().await.map_err(|e| format!("wait error: {e}"))
    })
    .await;
    match status {
        Ok(status) => {
            flush_output(tx, id, &output);
            if truncated {
                output.push_str("\n[truncated]");
            }
            if !status.success() {
                if output.is_empty() {
                    return Err(format!("exited with code {}", status.code().unwrap_or(-1)));
                }
                return Err(output);
            }
            Ok(output)
        }
        Err(e) => {
            guard.kill_and_reap().await;
            Err(e)
        }
    }
}

async fn bounded_by<T>(
    deadline: Instant,
    cancel: &CancelToken,
    work: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    tokio::select! {
        result = timeout_at(deadline.into(), work) => result.unwrap_or_else(|_| {
            Err(format!("timed out after {}s", SHELL_TIMEOUT.as_secs()))
        }),
        () = cancel.cancelled() => Err("cancelled".to_string()),
    }
}

fn flush_output(tx: &UnboundedSender<ShellEvent>, id: &str, output: &str) {
    let _ = tx.send(ShellEvent::Output {
        id: id.to_string(),
        content: output.to_string(),
    });
}

fn spawn_line_reader<R: AsyncRead + Unpin + Send + 'static>(
    reader: BufReader<R>,
    tx: UnboundedSender<String>,
) {
    tokio::spawn(async move {
        let mut lines = reader.lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    #[test_case("! ls",                     Some(ShellPrefix { prefix_len: 2, command: "ls".into(), visible: true })           ; "simple_visible")]
    #[test_case("!! ls",                    Some(ShellPrefix { prefix_len: 3, command: "ls".into(), visible: false })          ; "simple_anonymous")]
    #[test_case("! cargo test --release",   Some(ShellPrefix { prefix_len: 2, command: "cargo test --release".into(), visible: true })  ; "multi_word_command")]
    #[test_case("!! cargo build",           Some(ShellPrefix { prefix_len: 3, command: "cargo build".into(), visible: false }) ; "multi_word_anonymous")]
    #[test_case("! ",                       None                        ; "bang_space_only")]
    #[test_case("!",                        None                        ; "bang_alone")]
    #[test_case("!!",                       None                        ; "double_bang_alone")]
    #[test_case("!! ",                      None                        ; "double_bang_space_only")]
    #[test_case("hello ! world",            None                        ; "bang_mid_string")]
    #[test_case(" ! ls",                    None                        ; "leading_space")]
    #[test_case("!echo hi",                 Some(ShellPrefix { prefix_len: 1, command: "echo hi".into(), visible: true })      ; "no_space_after_bang")]
    #[test_case("!!echo hi",                Some(ShellPrefix { prefix_len: 2, command: "echo hi".into(), visible: false })     ; "no_space_after_double_bang")]
    #[test_case("!  ls",                    Some(ShellPrefix { prefix_len: 2, command: "ls".into(), visible: true })           ; "extra_spaces_trimmed")]
    fn parse_shell_prefix_cases(input: &str, expected: Option<ShellPrefix>) {
        assert_eq!(parse_shell_prefix(input), expected);
    }

    fn args_of(cmd: &std::process::Command) -> Vec<String> {
        cmd.get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn shell_command_auto_is_bash() {
        let cmd = shell_command("ls -l", &ShellPreference::Auto);
        assert_eq!(cmd.get_program(), "bash");
        assert_eq!(args_of(&cmd), ["-c", "ls -l"]);
    }

    #[test]
    fn shell_command_honours_a_program_override() {
        let pref = ShellPreference::Program("/usr/bin/fish".into());
        let cmd = shell_command("echo hi", &pref);
        assert_eq!(cmd.get_program(), "/usr/bin/fish");
        let flag = if cfg!(windows) { "/C" } else { "-c" };
        assert_eq!(args_of(&cmd), [flag, "echo hi"]);
    }

    #[test_case("ANTHROPIC_API_KEY",      true  ; "named_in_the_list")]
    #[test_case("OPENROUTER_API_KEY",     true  ; "named_last_in_the_list")]
    #[test_case("DEEPSEEK_API_KEY",       true  ; "suffix_of_a_provider_the_list_never_heard_of")]
    #[test_case("_API_KEY",               true  ; "suffix_alone")]
    #[test_case("PATH",                   false ; "ordinary_variable")]
    #[test_case("api_key",                false ; "suffix_is_case_sensitive")]
    #[test_case("API_KEYS",               false ; "suffix_must_end_the_name")]
    #[test_case("GIT_TERMINAL_PROMPT",    false ; "the_prompt_flag_is_not_a_key")]
    fn is_provider_key_cases(name: &str, expected: bool) {
        assert_eq!(is_provider_key(name), expected);
    }

    #[test]
    fn strip_provider_keys_removes_each_named_key() {
        let mut cmd = std::process::Command::new("true");
        strip_provider_keys(&mut cmd).env("GIT_TERMINAL_PROMPT", "0");
        let removed: Vec<String> = cmd
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        for name in PROVIDER_KEY_VARS {
            assert!(
                removed.iter().any(|r| r == name),
                "{name} survived: {removed:?}"
            );
        }
        assert!(removed.iter().all(|r| is_provider_key(r)), "{removed:?}");
        assert!(
            cmd.get_envs()
                .any(|(name, value)| name == "GIT_TERMINAL_PROMPT" && value.is_some()),
            "GIT_TERMINAL_PROMPT must be set, not removed"
        );
    }
}
