//! The driver: `pi --mode rpc` as the client's agent.
//!
//! A tab does not run an agent. pi's agent is a child process spoken to over `pi --mode rpc`, so what the
//! render side needs from it is one channel pair plus something that keeps the pipe moving:
//!
//! ```text
//!   host stdout ──▶ host::Host (reader thread) ──▶ pump task ──▶ translate::Translator ──▶ agent_tx
//!   UI ──▶ command::Outgoing ─────────────────▶ pump task ──▶ host stdin (writer thread)
//! ```
//!
//! Three rules, and each one is a defect the layer would have without it:
//!
//! 1. **Nothing on the render path waits.** The child's pipes are read and written on their own threads, and
//!    the pump `select!`s over them plus its command channel. A frame never blocks on the host, and a slow
//!    host costs latency in the transcript, not dropped frames.
//! 2. **One writer of the host's stdin.** Every command — including an `extension_ui_response` — goes
//!    through [`command::Outgoing`], so two writes can never interleave inside one line.
//! 3. **The vocabulary is maki's, and only what pi can feed.** [`translate`] produces the events ticket 03
//!    kept; the ones pi cannot feed are not defined at all, so nothing here can quietly become a facade.
//!
//! What is deliberately absent, and must not be added back: maki's agent loop, its seed and params, the
//! shared queue the loop drained, the model slots it was respawned onto, its session mailbox and its run
//! cancels. pi answers every one of them on the wire (`prompt`/`steer`/`follow_up`, `abort`, `set_model`) or
//! not at all.
//!
//! ## The failure model, in one place
//!
//! Ticket 03 fixed three endings, and [`Pump::on_exit`] is where all three live:
//!
//! - **A death mid-turn** is an `Error` row (with the child's exit code and its last stderr lines) plus one
//!   status line. The transcript is kept; nothing panics and nothing exits.
//! - **A malformed line** is one notice and a skip. `crates/pi-rpc/tests/corpus.rs` is the drift detector, so
//!   a malformed line means pi changed shape, not that the transport broke.
//! - **An exit with a turn unfinished** ends with `StreamClosed` plus a status line, so the screen never
//!   looks mid-stream forever.
//!
//! ## The run id
//!
//! An [`Envelope`] carries a `run_id` so a tab can drop events from a run it has replaced. With one
//! long-lived host per tab there is nothing to replace: the driver stamps every event with the run id it was
//! started with, and the event loop re-stamps each envelope with the tab's current id as it delivers it. The
//! tab's id is the tab's own generation (`App::run_id`, bumped by Esc); the driver has no business guessing
//! it.

pub mod command;
pub mod host;
pub mod state;
pub mod translate;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwapOption;
use pi_agent::command::CustomCommand;
use pi_agent::{AgentEvent, Envelope};
use pi_providers::{ImageSource, Model, ModelList};
use serde_json::Value;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;
use tokio_util::task::AbortOnDropHandle;
use tracing::{debug, info, warn};

use self::command::{Answer, Command, Delivery, Outgoing};
use self::host::{Frame, Host, HostConfig};
use self::state::HostSession;
use self::translate::Translator;

/// How long the handshake may take. A live host boots its extensions before it answers anything — measured
/// 2026-11-30: 13.3 s for `pi --mode rpc` on this box and 14.9 s for the shell's AOT host, and a resumed
/// session adds a `switch_session` that runs *before* the getters on top of that (21 s end to end).
///
/// It is a liveness bound, not a frame budget: the client paints before it connects, so a wait costs a row
/// that says `connecting to pi… 24.1 s` rather than a blank terminal. One request nothing ever answers
/// still costs the whole bound, which is why it is not longer.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);

/// What a background connection answers with: a driver split into what a tab owns, or why it never got
/// that far.
pub type ConnectResult = Result<(Connected, ConnectInfo), String>;

/// What connecting told the caller: the catalogue to draw, the palette's commands, and the host's session.
/// The conversation travels in [`Self::session`]: one snapshot, and the transcript on it is the one every
/// frame after the connect mirrors.
#[derive(Debug, Clone, Default)]
pub struct ConnectInfo {
    pub models: ModelList,
    pub commands: Vec<CustomCommand>,
    pub session: HostSession,
    /// What did not go to plan, as lines the tab can flash.
    pub warnings: Vec<String>,
    /// `rpc` or `replay`, for a startup line.
    pub host_kind: &'static str,
}

impl ConnectInfo {
    /// The model the tab opens on: the host's current one, else the first the catalogue lists, else a
    /// placeholder that says so. `get_state.model` is absent when pi has no model selected, which is a
    /// state, not an error.
    pub fn model(&self) -> Model {
        if let Some(model) = self.session.model.clone() {
            return model;
        }
        if let Some(model) = self.models.models.first() {
            return model.clone();
        }
        placeholder_model()
    }
}

/// The model a tab draws while nothing has named one — no host yet, or a host with no model selected.
/// One spelling of "there is no model", so the footer cannot say two different things about one state.
pub fn placeholder_model() -> Model {
    Model {
        provider: "none".to_string(),
        id: "no-model".to_string(),
        name: "no model".to_string(),
        api: None,
        context_window: 0,
        max_tokens: 0,
        pricing: pi_providers::ModelPricing::default(),
        input: Vec::new(),
        reasoning: false,
        thinking_level_map: Default::default(),
    }
}

/// The model a tab draws *before* its host answers, from the spec its session file already carries: a
/// resumed tab keeps its own model in the footer while the host boots, and a fresh one shows
/// [`placeholder_model`] because its spec is that placeholder's.
///
/// Nothing here is a guess about the catalogue — no window, no price, no reasoning — because the host has
/// not said yet and every one of those is the host's to answer.
pub fn model_before_connect(spec: &str) -> Model {
    match Model::split_spec(spec) {
        Some((provider, id)) => Model {
            provider: provider.to_string(),
            id: id.to_string(),
            name: id.to_string(),
            ..placeholder_model()
        },
        None => placeholder_model(),
    }
}

/// Connect off the render path: spawn the task, hand back the channel its answer will arrive on.
///
/// The client paints before this is called, so the twenty seconds a booting host costs are spent with a
/// composer on screen. The task owns the whole handshake (spawn, `switch_session`, the four getters) and
/// sends exactly one value; the pump it starts is already running when that value is adopted, which is why
/// adopting cannot race the host's own events.
pub fn connect_in_background(
    config: HostConfig,
    models: Arc<ArcSwapOption<ModelList>>,
    timeout: Duration,
    resume: Option<PathBuf>,
) -> UnboundedReceiver<ConnectResult> {
    let (tx, rx) = unbounded_channel();
    tokio::spawn(async move {
        let answer = match Driver::connect_within(config, models, timeout, resume).await {
            Ok((driver, info)) => Ok((driver.into_connected(), info)),
            Err(error) => Err(error),
        };
        // Nobody left to tell is the tab already closed: the driver's task is dropped with the value, and
        // the guard inside it kills the child.
        let _ = tx.send(answer);
    });
    rx
}

/// A connected driver, split into what a tab needs: its event channel, its request channel and the host's
/// session. This is what an event loop is handed.
pub struct Connected {
    pub(crate) handles: AgentHandles,
    pub(crate) commands: UnboundedSender<Outgoing>,
    /// The host's session as the pump keeps it, live.
    ///
    /// The event loop reads one field from it — `session_file` — because a session the client file
    /// mirrors is only recoverable if the tab records which file the host is on. `switch_session` and
    /// `new_session` change it under the tab's feet, so a snapshot taken at connect would go stale.
    pub(crate) session: state::SharedSession,
}

/// One tab's host, its channels, and the pump behind them.
pub struct Driver {
    pub(crate) agent_rx: UnboundedReceiver<Envelope>,
    /// The request channel. Fire-and-forget is [`Outgoing::tell`]; a getter uses [`Outgoing::ask`].
    pub(crate) commands: UnboundedSender<Outgoing>,
    /// [`Connected::session`], kept here so [`Self::into_connected`] can hand it over.
    session: state::SharedSession,
    task: AbortOnDropHandle<()>,
}

impl Driver {
    /// Spawn the host and complete the handshake, each request bounded by [`HANDSHAKE_TIMEOUT`].
    pub async fn connect(
        config: HostConfig,
        models: Arc<ArcSwapOption<ModelList>>,
    ) -> Result<(Self, ConnectInfo), String> {
        Self::connect_within(config, models, HANDSHAKE_TIMEOUT, None).await
    }

    /// [`Self::connect`] with the handshake's bound named, so a test with a scripted host that never answers
    /// still finishes in a second, and with an optional session to open first.
    ///
    /// `resume` is pi's own session file: it goes out as `switch_session` **before** the handshake, because
    /// that command replaces the whole session object and every other answer would otherwise describe the
    /// session it replaced. A failed or vetoed switch is a warning, not a failure to start: the tab still
    /// has its transcript, and the host is simply on a session of its own.
    pub async fn connect_within(
        config: HostConfig,
        models: Arc<ArcSwapOption<ModelList>>,
        timeout: Duration,
        resume: Option<PathBuf>,
    ) -> Result<(Self, ConnectInfo), String> {
        let host = Host::start(&config).map_err(|error| {
            format!(
                "{} ({}): {error}",
                crate::connect::SPAWN_FAILED,
                config.argv.first().cloned().unwrap_or_default()
            )
        })?;
        let host_kind = host.kind();

        let (agent_tx, agent_rx) = unbounded_channel();
        let (command_tx, command_rx) = unbounded_channel();
        let session: state::SharedSession =
            Arc::new(arc_swap::ArcSwap::from_pointee(HostSession::default()));
        let pump = Pump::new(
            host,
            command_rx,
            agent_tx.clone(),
            Arc::clone(&session),
            Arc::clone(&models),
        );
        let task = AbortOnDropHandle::new(tokio::spawn(pump.run()));

        let deadline = tokio::time::Instant::now() + timeout;
        let mut warnings = Vec::new();
        if let Some(path) = resume {
            let (request, reply) = Outgoing::ask(Command::SwitchSession { path: path.clone() });
            let outcome = match command_tx.send(request) {
                Ok(()) => answer(reply, deadline).await,
                Err(_) => Err("the driver stopped before the handshake".to_string()),
            };
            match outcome {
                // The host answers `{cancelled}`: an extension's `session_before_switch` vetoed it, and
                // nothing changed, so the tab is told rather than shown a half-open session.
                Ok(data) if data.get("cancelled").and_then(Value::as_bool) == Some(true) => warnings
                    .push(format!(
                        "the host refused to switch to {}: an extension vetoed it",
                        path.display()
                    )),
                Ok(_) => {}
                Err(error) => warnings
                    .push(format!("the host could not open {}: {error}", path.display())),
            }
        }

        // The four handshake requests go out together and are awaited against one deadline: the host answers
        // them concurrently, and a fixture's recorded answers may all be queued before the first is read.
        let (state_request, state_answer) = Outgoing::ask(Command::GetState);
        let (catalogue_request, catalogue_answer) = Outgoing::ask(Command::GetAvailableModels);
        let (messages_request, messages_answer) = Outgoing::ask(Command::GetMessages);
        let (commands_request, commands_answer) = Outgoing::ask(Command::Commands);
        for outgoing in [state_request, catalogue_request, messages_request, commands_request] {
            if command_tx.send(outgoing).is_err() {
                return Err("the driver stopped before the handshake".to_string());
            }
        }
        match answer(state_answer, deadline).await {
            Ok(data) => update(&session, |host| host.apply_state(&data)),
            Err(error) => warnings.push(format!("the host did not answer get_state: {error}")),
        }
        match answer(catalogue_answer, deadline).await {
            Ok(data) => {
                update(&session, |host| {
                    host.apply_models(&data);
                });
                let list = HostSession::clone(&session.load_full()).models;
                models.store(Some(Arc::new(list)));
            }
            Err(error) => warnings.push(format!("no model catalogue yet: {error}")),
        }
        match answer(messages_answer, deadline).await {
            Ok(data) => update(&session, |host| host.apply_messages(&data)),
            Err(error) => warnings.push(format!("the transcript was not read: {error}")),
        }
        let mut commands = Vec::new();
        match answer(commands_answer, deadline).await {
            Ok(data) => commands = state::commands_from_wire(&data),
            Err(error) => warnings.push(format!("no command list: {error}")),
        }

        let snapshot = HostSession::clone(&session.load_full());
        let info = ConnectInfo {
            models: snapshot.models.clone(),
            commands,
            session: snapshot,
            warnings,
            host_kind,
        };
        Ok((
            Self {
                agent_rx,
                commands: command_tx,
                session,
                task,
            },
            info,
        ))
    }

    /// Split into the parts a tab owns.
    ///
    /// The pump's `agent_tx` stays with the pump: the driver writes that channel, so nothing outside it may.
    /// The host's session is read through the pump; a caller that wants it keeps the `Arc` it passed in.
    pub fn into_connected(self) -> Connected {
        let Driver { agent_rx, commands, session, task } = self;
        Connected {
            handles: AgentHandles::connected(agent_rx, task),
            commands,
            session,
        }
    }
}

/// Open a pi session file on a host that is already connected, and answer the conversation it now holds.
///
/// `switch_session` replaces the whole session object and answers `{cancelled}` alone, so the conversation
/// is two further requests. The order is the one [`Driver::connect_within`] uses for a resume — switch, then
/// the getters — because a tab opened from the picker must land in the shape a `--resume <pi file>` start
/// does. Resuming a session from the picker costs a switch, not a second twenty-second handshake.
pub(crate) async fn open_host_session(
    commands: &UnboundedSender<Outgoing>,
    path: PathBuf,
    timeout: Duration,
) -> Result<HostSession, String> {
    let deadline = tokio::time::Instant::now() + timeout;
    let (request, reply) = Outgoing::ask(Command::SwitchSession { path });
    commands
        .send(request)
        .map_err(|_| "the driver stopped before the switch".to_string())?;
    let signal = answer(reply, deadline).await?;
    if signal.get("cancelled").and_then(Value::as_bool) == Some(true) {
        return Err("the host refused the switch: an extension vetoed it".to_string());
    }
    let mut host = HostSession::default();
    let (request, reply) = Outgoing::ask(Command::GetState);
    commands
        .send(request)
        .map_err(|_| "the driver stopped before get_state".to_string())?;
    host.apply_state(&answer(reply, deadline).await?);
    let (request, reply) = Outgoing::ask(Command::GetMessages);
    commands
        .send(request)
        .map_err(|_| "the driver stopped before get_messages".to_string())?;
    host.apply_messages(&answer(reply, deadline).await?);
    Ok(host)
}

/// Fork pi's session before a user message, and answer the conversation the new session holds.
///
/// The picker's rows are this client's own messages and carry no entry ids, so `get_fork_messages` is
/// what names the entry: `from_end` counts prompts back from the newest, the index a compaction cannot
/// shift, and the prompt's text is the check that the row really is that entry.
///
/// `fork` replaces the whole session object with a new session file, so the conversation is two further
/// requests in the order a resume uses — the same shape as [`open_host_session`]. The original pi file
/// is left as it was, which is what makes the gesture "a fork that left the original alone".
pub(crate) async fn fork_at(
    commands: &UnboundedSender<Outgoing>,
    from_end: usize,
    prompt: &str,
    timeout: Duration,
) -> Result<HostSession, String> {
    let deadline = tokio::time::Instant::now() + timeout;

    let (request, reply) = Outgoing::ask(Command::GetForkMessages);
    commands
        .send(request)
        .map_err(|_| "the driver stopped before get_fork_messages".to_string())?;
    let list = answer(reply, deadline).await?;
    let entries = list
        .get("messages")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let entry_id = fork_entry(entries, from_end, prompt)?;

    let (request, reply) = Outgoing::ask(Command::Fork { entry_id });
    commands
        .send(request)
        .map_err(|_| "the driver stopped before the fork".to_string())?;
    let signal = answer(reply, deadline).await?;
    if signal.get("cancelled").and_then(Value::as_bool) == Some(true) {
        return Err("the host refused the fork: an extension vetoed it".to_string());
    }

    let mut host = HostSession::default();
    let (request, reply) = Outgoing::ask(Command::GetState);
    commands
        .send(request)
        .map_err(|_| "the driver stopped before get_state".to_string())?;
    host.apply_state(&answer(reply, deadline).await?);
    let (request, reply) = Outgoing::ask(Command::GetMessages);
    commands
        .send(request)
        .map_err(|_| "the driver stopped before get_messages".to_string())?;
    host.apply_messages(&answer(reply, deadline).await?);
    Ok(host)
}

/// The session's entry tree: ids, nesting, labels and the leaf the picker marks.
///
/// `get_tree` is the only payload that carries all four, so it is what a tree row is drawn from. It is
/// read when the picker opens and not before: ticket 06 measured 6.8 MB on the largest real session.
pub(crate) async fn read_tree(
    commands: &UnboundedSender<Outgoing>,
    timeout: Duration,
) -> Result<Value, String> {
    let deadline = tokio::time::Instant::now() + timeout;
    let (request, reply) = Outgoing::ask(Command::GetTree);
    commands
        .send(request)
        .map_err(|_| "the driver stopped before get_tree".to_string())?;
    answer(reply, deadline).await
}

/// Move pi's leaf to an entry.
///
/// This is pi's own in-session navigation — what its `/tree` does when it moves the leaf — reached
/// through the `tree-nav` extension command rather than an RPC operation that does not exist. The
/// command handler runs to completion before the prompt's response is written (`agent-session.ts:2196`),
/// so `disposition: "handled"` is the signal that the move finished; a host that does not load the
/// extension turns the text into a model message instead, and that turn is stopped here rather than
/// left to spend.
///
/// `abort_first` is pi's own order for the gesture: a run in flight is stopped before the leaf moves, and
/// the answer to `abort` arrives when the session is idle again, so the navigation cannot race it.
///
/// The refetch after the move is *told*, not asked: the pump applies `get_state` and `get_messages` to the
/// session every tab reads, so the tab's next checkpoint mirrors the branch the new leaf holds. Nothing
/// here builds a second copy of the session — that is how the fork path works, because a fork replaces the
/// session object; a navigation keeps the file and only moves inside it.
pub(crate) async fn navigate_tree(
    commands: &UnboundedSender<Outgoing>,
    entry_id: &str,
    summarize: bool,
    instructions: Option<String>,
    abort_first: bool,
    timeout: Duration,
) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + timeout;

    if abort_first {
        let (request, reply) = Outgoing::ask(Command::Abort);
        commands
            .send(request)
            .map_err(|_| "the driver stopped before the abort".to_string())?;
        answer(reply, deadline).await?;
    }

    let (request, reply) = Outgoing::ask(Command::NavigateTree {
        entry_id: entry_id.to_owned(),
        summarize,
        instructions,
    });
    commands
        .send(request)
        .map_err(|_| "the driver stopped before the tree navigation".to_string())?;
    let signal = answer(reply, deadline).await?;
    if signal.get("disposition").and_then(Value::as_str) != Some("handled") {
        // The text became a prompt: this host has no `tree-nav` extension. Stop it, and say so, rather
        // than let a stray `/rpi-tree {...}` message spend a turn and move nothing.
        let (request, _reply) = Outgoing::ask(Command::Abort);
        let _ = commands.send(request);
        return Err(NO_TREE_COMMAND.to_string());
    }

    // The leaf moved. The session object did not change, so only its contents are stale: the pump reads
    // them into the shared session, and every frame that mirrors it follows.
    for command in [Command::GetState, Command::GetMessages] {
        commands
            .send(Outgoing::tell(command))
            .map_err(|_| "the driver stopped before the refetch".to_string())?;
    }
    Ok(())
}

/// The message that names the one thing a tree navigation needs from the host.
const NO_TREE_COMMAND: &str = "this host does not load the tree-nav extension, so /tree cannot move the session";

/// The message a picker row that pi cannot place is refused with.
const NO_SUCH_TURN: &str = "pi has no such turn to fork from any more";
/// Matched by text alone would fork at the wrong turn, so an entry pi cannot line up is refused.
const NO_SUCH_PROMPT: &str = "pi's fork list does not hold that prompt, so nothing was forked";

/// The entry id `fork` takes for a picker row: the prompt counted `from_end` back.
///
/// The count runs from the end because a compaction drops the head of pi's entries and of the picker's
/// rows alike, so the tail is the part both lists agree on. The text is a check, not a key: a row that
/// does not read as that entry is refused rather than forked at a turn the user did not pick, and the
/// one fallback is a prompt pi lists exactly once (an extension rewrote the text the picker holds).
fn fork_entry(entries: &[Value], from_end: usize, prompt: &str) -> Result<String, String> {
    let listed: Vec<(&str, &str)> = entries
        .iter()
        .filter_map(|entry| {
            let id = entry.get("entryId").and_then(Value::as_str)?;
            let text = entry
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some((id, text))
        })
        .collect();
    let at = listed.len().checked_sub(1 + from_end).ok_or(NO_SUCH_TURN)?;
    let chosen = if listed[at].1 == prompt {
        Some(at)
    } else {
        let mut named = listed
            .iter()
            .enumerate()
            .filter(|(_, (_, text))| *text == prompt);
        match (named.next(), named.next()) {
            (Some((i, _)), None) => Some(i),
            _ => None,
        }
    };
    chosen
        .map(|i| listed[i].0.to_owned())
        .ok_or_else(|| NO_SUCH_PROMPT.to_string())
}

/// Read-modify-write the shared session.
fn update(session: &state::SharedSession, apply: impl Fn(&mut HostSession)) {
    session.rcu(|current| {
        let mut next = HostSession::clone(current);
        apply(&mut next);
        next
    });
}

/// [`update`] for an event whose answer the caller needs. `rcu` can retry its closure, and each retry
/// starts from the current snapshot, so the first `true` is the answer whatever else it runs.
fn observe_event(session: &state::SharedSession, value: &Value) -> bool {
    let resync = std::sync::atomic::AtomicBool::new(false);
    session.rcu(|current| {
        let mut next = HostSession::clone(current);
        if next.observe(value) {
            resync.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        next
    });
    resync.into_inner()
}

/// Wait for one command's answer, bounded by `deadline`: a caller must never wait on a host that stopped
/// talking.
async fn answer(
    reply: oneshot::Receiver<Answer>,
    deadline: tokio::time::Instant,
) -> Result<Value, String> {
    let left = deadline.saturating_duration_since(tokio::time::Instant::now());
    match tokio::time::timeout(left, reply).await {
        Ok(Ok(Ok(data))) => Ok(data),
        Ok(Ok(Err(error))) => Err(error),
        Ok(Err(_)) => Err("the driver stopped before answering".to_string()),
        Err(_) => Err("no answer within the handshake's bound".to_string()),
    }
}

/// One request waiting for its `response` line. A `None` reply is a getter whose answer is applied and not
/// told to anyone (`SessionStats` after each run), so its failure is swallowed instead of becoming an error
/// row nobody asked for.
struct Pending {
    id: String,
    command: &'static str,
    reply: Option<oneshot::Sender<Answer>>,
    /// A prompt the client queued and delivered as a `steer`: pi queues it while a turn runs and says so
    /// with `queue_update`, but when the turn ends first it starts a run from it instead, and only the
    /// response's `disposition` says which. Without this the row would sit in the panel waiting for an
    /// acknowledgement that never comes, and every message behind it would wait with it.
    steer: Option<(String, Vec<ImageSource>)>,
}

/// What woke the pump.
enum Wake {
    Frame(Option<Frame>),
    Command(Option<Outgoing>),
    Exit(Option<host::ExitReport>),
}

/// The task behind one tab's driver.
struct Pump {
    host: Host,
    commands: UnboundedReceiver<Outgoing>,
    agent_tx: UnboundedSender<Envelope>,
    session: state::SharedSession,
    models: Arc<ArcSwapOption<ModelList>>,
    translator: Translator,
    pending: Vec<Pending>,
    /// Malformed lines already reported, so a broken host costs one notice rather than one per line.
    reported: HashSet<String>,
    run_id: u64,
    /// A counter for request ids: unique among the requests in flight, which is all correlation needs.
    seq: u64,
    /// Set once the failure model has emitted its `StreamClosed`, so nothing follows it.
    closed: bool,
}

impl Pump {
    fn new(
        host: Host,
        commands: UnboundedReceiver<Outgoing>,
        agent_tx: UnboundedSender<Envelope>,
        session: state::SharedSession,
        models: Arc<ArcSwapOption<ModelList>>,
    ) -> Self {
        Self {
            host,
            commands,
            agent_tx,
            session,
            models,
            translator: Translator::new(),
            pending: Vec::new(),
            reported: HashSet::new(),
            run_id: 0,
            seq: 0,
            closed: false,
        }
    }

    async fn run(mut self) {
        loop {
            match self.wake().await {
                Wake::Frame(Some(frame)) => self.on_frame(frame),
                Wake::Frame(None) => {
                    // The stream ended. The exit report says how; if the reporter is gone too, this is a
                    // stream that simply stopped (a replay, or a host dropped under us).
                    let report = self
                        .host
                        .exits
                        .recv()
                        .await
                        .unwrap_or(host::ExitReport {
                            stream_end: true,
                            ..Default::default()
                        });
                    self.on_exit(report);
                    return;
                }
                Wake::Command(Some(outgoing)) => self.on_command(outgoing),
                Wake::Command(None) => {
                    // Nobody can send another command, so the tab is shutting down. Dropping the host
                    // signals the guard, which kills the child's process group.
                    self.host.shutdown().await;
                    return;
                }
                Wake::Exit(Some(report)) => {
                    // Whatever the reader already buffered is still the last of the transcript.
                    while let Ok(frame) = self.host.frames.try_recv() {
                        self.on_frame(frame);
                    }
                    self.on_exit(report);
                    return;
                }
                Wake::Exit(None) => {
                    self.on_exit(host::ExitReport {
                        stream_end: true,
                        ..Default::default()
                    });
                    return;
                }
            }
            self.sync_window();
        }
    }

    /// Wait for whichever source has something. The select borrows only what it polls, and returns an owned
    /// value, so the handler bodies below can borrow the whole pump.
    async fn wake(&mut self) -> Wake {
        tokio::select! {
            frame = self.host.frames.recv() => Wake::Frame(frame),
            command = self.commands.recv() => Wake::Command(command),
            exit = self.host.exits.recv() => Wake::Exit(exit),
        }
    }

    /// The model's window is what turns token counts into a percentage, so the translator is told it after
    /// every wake rather than only at connect: `set_model` can change it mid-session.
    fn sync_window(&mut self) {
        if let Some(model) = &self.session.load().model {
            self.translator.set_context_window(model.context_window);
        }
    }

    fn on_frame(&mut self, frame: Frame) {
        match frame {
            Frame::Malformed(line) => self.report_malformed(&line),
            Frame::Value(value) => self.on_value(value),
        }
    }

    fn on_value(&mut self, value: Value) {
        let kind = value.get("type").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "response" => {
                self.route_response(&value);
            }
            // Every one of the nine methods has a surface in this client now, so a request becomes
            // events and nothing is answered from here: a dialog's answer is the UI's, which sends
            // `ExtensionUi` on the command channel once the user picks, types or dismisses it.
            "extension_ui_request" => {
                let events = self.translator.ui_request(&value);
                self.emit(events);
            }
            _ => {
                // The transcript the host says it has, kept current for the model picker, the title and the
                // context gauge.
                if observe_event(&self.session, &value) {
                    // A projection edit this mirror cannot follow: `get_messages` is the only authority
                    // on it, and the tab takes the answer at idle, where `take_owed_repaint` waits.
                    self.on_command(Outgoing::tell(Command::GetMessages));
                }
                let events = self.translator.translate(&value);
                let settled = events.iter().any(|event| {
                    matches!(event, AgentEvent::Done { .. } | AgentEvent::QueueDrained | AgentEvent::Error { .. })
                });
                self.emit(events);
                if settled {
                    // After a run, the host's own totals are what the usage screen and the gauge read.
                    self.on_command(Outgoing::tell(Command::SessionStats));
                }
            }
        }
    }

    fn on_command(&mut self, outgoing: Outgoing) {
        let command = outgoing.command;
        let steer = match &command {
            Command::Prompt {
                text,
                images,
                delivery: Delivery::Steer,
            } => Some((text.clone(), images.clone())),
            _ => None,
        };
        // A `clear_queue` the client sends is a withdrawal, so the `queue_update` it makes the host emit
        // empties the translator's copy without reporting a consumption for the withdrawn texts.
        if matches!(command, Command::ClearQueue) {
            self.translator.forget_queue();
        }
        let name = command.name();
        if !command.expects_answer() {
            self.host.send(command.encode(""));
            return;
        }
        self.seq += 1;
        let id = format!("c{}", self.seq);
        self.pending.push(Pending {
            id: id.clone(),
            command: name,
            reply: outgoing.reply,
            steer,
        });
        self.host.send(command.encode(&id));
        self.sweep_pending();
    }

    /// A response line: apply what it says to the session, and tell whoever is waiting.
    fn route_response(&mut self, value: &Value) {
        let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
        let command = value.get("command").and_then(Value::as_str).unwrap_or_default();
        self.apply_response(command, value);
        // `switch_session`, `new_session` and `fork` replace the host's whole session object, so
        // everything cached from the old one is stale. They answer with a signal rather than data (a switch answers
        // `cancelled` alone), so the refetch is the command's real payload and it is the pump's to send:
        // the tab's next frame reads the new file, name and message count from the shared session.
        if matches!(command, "switch_session" | "new_session" | "fork")
            && value.get("success").and_then(Value::as_bool) != Some(false)
        {
            self.on_command(Outgoing::tell(Command::GetState));
            self.on_command(Outgoing::tell(Command::GetMessages));
        }
        let index = self
            .pending
            .iter()
            .position(|pending| !id.is_empty() && pending.id == id)
            // A host that answers without echoing the id (a replayed fixture does) is matched by command,
            // oldest request first.
            .or_else(|| self.pending.iter().position(|pending| pending.command == command));
        let Some(index) = index else {
            // Nobody is waiting for it: a stray reply, or a failure nobody could report another way, which
            // the translator turns into one `Error` row.
            let events = self.translator.translate(value);
            self.emit(events);
            return;
        };
        let pending = self.pending.remove(index);
        // A steer pi started a run with is already in the conversation: the host never announced it in
        // `queue_update`, so the response is the only place the client can learn the row was taken.
        let started = value
            .get("data")
            .and_then(|data| data.get("disposition"))
            .and_then(Value::as_str)
            == Some("started");
        if let Some((text, images)) = pending.steer
            && started
        {
            self.emit([AgentEvent::QueueItemConsumed { text, images }]);
        }
        if let Some(reply) = pending.reply {
            let answer = match value.get("success").and_then(Value::as_bool) {
                Some(false) => Err(value
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("the host rejected the command")
                    .to_string()),
                _ => Ok(value.get("data").cloned().unwrap_or(Value::Null)),
            };
            let _ = reply.send(answer);
        }
    }

    /// What a `response` changes in the session, whoever asked for it.
    fn apply_response(&mut self, command: &str, value: &Value) {
        if value.get("success").and_then(Value::as_bool) == Some(false) {
            return;
        }
        let Some(data) = value.get("data") else { return };
        match command {
            "get_state" => update(&self.session, |host| host.apply_state(data)),
            "get_messages" => update(&self.session, |host| host.apply_messages(data)),
            "get_session_stats" => update(&self.session, |host| host.apply_stats(data)),
            "get_available_models" => {
                update(&self.session, |host| {
                    host.apply_models(data);
                });
                let catalogue = HostSession::clone(&self.session.load_full()).models;
                self.models.store(Some(Arc::new(catalogue)));
            }
            // `prompt`/`steer`/`clear_queue` answer with what the host did with the message, and `set_model`
            // answers the model it applied. The stream is the report the screen uses; the tab moves its own
            // copy, so nothing is applied here.
            _ => {}
        }
    }

    /// Drop a waiter whose caller gave up (its timeout fired and it dropped the receiver): the answer would
    /// have nowhere to go, and the table must not grow with a host that stopped answering.
    fn sweep_pending(&mut self) {
        self.pending.retain(|pending| match &pending.reply {
            Some(reply) => !reply.is_closed(),
            None => true,
        });
    }

    fn report_malformed(&mut self, line: &str) {
        let key: String = line.chars().take(120).collect();
        if !self.reported.insert(key) {
            return;
        }
        let shown: String = line.chars().take(200).collect();
        warn!(line = %shown, "the host sent a line this client cannot read");
        self.emit([AgentEvent::Notice {
            text: format!("the host sent a line this client cannot read: {shown}"),
        }]);
    }

    /// The failure model (ticket 03): a death mid-turn is an `Error` row plus one status line, the transcript
    /// is kept, and every ending is followed by `StreamClosed` so nothing waits mid-stream.
    fn on_exit(&mut self, report: host::ExitReport) {
        if self.closed {
            return;
        }
        self.closed = true;
        let mid_turn = self.translator.running();
        let crashed = !report.killed && !report.stream_end && report.code != Some(0);
        let mut events = Vec::new();
        if mid_turn && crashed {
            let mut message = String::from("the pi host died in the middle of a turn");
            if let Some(code) = report.code {
                message.push_str(&format!(" (exit code {code})"));
            }
            if !report.stderr_tail.is_empty() {
                message.push_str("\n\n");
                message.push_str(&report.stderr_tail);
            }
            events.push(AgentEvent::Error {
                message,
                auth: false,
                totals: self.translator.totals(),
            });
        }
        if mid_turn || crashed || report.code == Some(0) || report.stream_end || report.killed {
            let mut text = report.summary();
            // Naming the exit code is not a diagnosis. A host that died before it drew anything died before
            // the handshake answered, so the child's own stderr is the only thing that says why — and a
            // notice without it leaves a reader with a screen that says "exited with code 1" and no more.
            if crashed && !mid_turn && !report.stderr_tail.is_empty() {
                text.push('\n');
                text.push_str(&report.stderr_tail);
            }
            events.push(AgentEvent::Notice { text });
        }
        // Requests in flight can never be answered: tell their callers rather than leaking a waiter.
        for pending in self.pending.drain(..) {
            if let Some(reply) = pending.reply {
                let _ = reply.send(Err(format!("the host stopped before answering {}", pending.command)));
            }
        }
        events.push(AgentEvent::StreamClosed);
        self.emit(events);
        info!(code = ?report.code, killed = report.killed, mid_turn, "the host stopped");
    }

    fn emit(&self, events: impl IntoIterator<Item = AgentEvent>) {
        for event in events {
            debug!(event = event_name(&event), "host event");
            if self.agent_tx.send(Envelope { event, run_id: self.run_id }).is_err() {
                // The tab stopped listening. Keep reading the host until its command channel closes, so a
                // live child is not abandoned mid-write.
                debug!("the tab stopped listening");
            }
        }
    }
}

/// The event's name, for a debug line (the enum has no `kind()` of its own).
fn event_name(event: &AgentEvent) -> &'static str {
    match event {
        AgentEvent::TextDelta { .. } => "text_delta",
        AgentEvent::ThinkingDelta { .. } => "thinking_delta",
        AgentEvent::ToolPending { .. } => "tool_pending",
        AgentEvent::ToolStart(_) => "tool_start",
        AgentEvent::ToolOutput { .. } => "tool_output",
        AgentEvent::ToolDone(_) => "tool_done",
        AgentEvent::TurnComplete(_) => "turn_complete",
        AgentEvent::ToolResultsSubmitted { .. } => "tool_results_submitted",
        AgentEvent::QueueItemConsumed { .. } => "queue_item_consumed",
        AgentEvent::QueueDrained => "queue_drained",
        AgentEvent::Done { .. } => "done",
        AgentEvent::AutoCompacting { .. } => "auto_compacting",
        AgentEvent::CompactionStarted => "compaction_started",
        AgentEvent::CompactionDone { .. } => "compaction_done",
        AgentEvent::Retry { .. } => "retry",
        AgentEvent::Error { .. } => "error",
        AgentEvent::SelectOptions { .. } => "select_options",
        AgentEvent::Confirmation { .. } => "confirmation",
        AgentEvent::TextPrompt { .. } => "text_prompt",
        AgentEvent::ExtensionStatus { .. } => "extension_status",
        AgentEvent::ExtensionWidget { .. } => "extension_widget",
        AgentEvent::ExtensionTitle { .. } => "extension_title",
        AgentEvent::EditorText { .. } => "editor_text",
        AgentEvent::Notice { .. } => "notice",
        AgentEvent::StreamClosed => "stream_closed",
        AgentEvent::CustomRequest { .. } => "custom_request",
    }
}

/// The sending half of a tab's event stream, and the task behind it.
pub(crate) struct AgentHandles {
    pub(crate) agent_rx: UnboundedReceiver<Envelope>,
    task: AbortOnDropHandle<()>,
}

impl AgentHandles {
    /// A tab with no driver behind it.
    ///
    /// The channels are real, so `agent_rx` can be polled and `agent_tx` handed to a driver when it exists;
    /// the task is already finished, so shutdown has nothing to wait for and nothing to kill.
    pub(crate) fn detached() -> Self {
        let (_agent_tx, agent_rx) = unbounded_channel();
        Self {
            agent_rx,
            task: AbortOnDropHandle::new(tokio::spawn(async {})),
        }
    }

    /// A tab whose driver is connected: the pump's event channel and its task.
    pub(crate) fn connected(agent_rx: UnboundedReceiver<Envelope>, task: AbortOnDropHandle<()>) -> Self {
        Self { agent_rx, task }
    }

    /// A tab whose driver is connected: the pump's channels and its task.
    pub(crate) fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    /// Hand back the task, dropping every channel so the loop can wind down. The caller awaits all tabs at
    /// once via [`join_all`] instead of paying a serial timeout per tab.
    pub(crate) fn into_task(self) -> AbortOnDropHandle<()> {
        self.task
    }
}

/// Wait for every agent task under one shared timeout, not one per task. A task that panicked was logged
/// when it did, and the shutdown after this still has to run, so it only ends its own wait.
pub(crate) async fn join_all(tasks: Vec<AbortOnDropHandle<()>>, timeout: Duration) {
    info!(
        count = tasks.len(),
        "waiting for agents to finish (timeout {timeout:?})"
    );
    let joined = tokio::time::timeout(timeout, async {
        for task in tasks {
            if let Err(error) = task.await {
                warn!(%error, "agent task failed");
            }
        }
    })
    .await;
    if joined.is_err() {
        warn!("agents did not finish within {timeout:?}, forcing shutdown");
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Instant;

    /// A short bound so a scripted host that never answers costs a second, not twenty.
    const TEST_HANDSHAKE: Duration = Duration::from_millis(150);

    fn models() -> Arc<ArcSwapOption<ModelList>> {
        Arc::new(ArcSwapOption::empty())
    }

    /// Every event the tab saw within `within`, then `StreamClosed` is expected among them.
    async fn collect(agent_rx: &mut UnboundedReceiver<Envelope>, within: Duration) -> Vec<AgentEvent> {
        let deadline = Instant::now() + within;
        let mut events = Vec::new();
        while Instant::now() < deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            match tokio::time::timeout(left, agent_rx.recv()).await {
                Ok(Some(envelope)) => {
                    let closed = matches!(envelope.event, AgentEvent::StreamClosed);
                    events.push(envelope.event);
                    if closed {
                        return events;
                    }
                }
                _ => return events,
            }
        }
        events
    }

    #[tokio::test]
    async fn a_child_that_dies_mid_turn_yields_an_error_not_a_panic() {
        // A scripted host: one event that opens a turn, then exit 7 with a line on stderr.
        let dir = tempfile::tempdir().expect("a temp dir");
        let script = dir.path().join("host.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\nprintf '%s\\n' '{\"type\":\"agent_start\"}' '{\"type\":\"turn_start\"}'\necho 'boom: provider exploded' >&2\nexit 7\n",
        )
        .expect("a script");
        let config = HostConfig {
            argv: vec!["sh".to_string(), script.to_string_lossy().to_string()],
            ..HostConfig::default()
        };
        let (mut driver, info) =
            Driver::connect_within(config, models(), TEST_HANDSHAKE, None).await.expect("a driver");
        assert_eq!(info.host_kind, "rpc");
        assert!(!info.warnings.is_empty(), "a silent script cannot complete the handshake");
        let events = collect(&mut driver.agent_rx, Duration::from_secs(5)).await;
        let error = events
            .iter()
            .find_map(|event| match event {
                AgentEvent::Error { message, .. } => Some(message.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no error row in {events:?}"));
        assert!(error.contains("exit code 7"), "{error}");
        assert!(error.contains("provider exploded"), "the stderr tail is quoted: {error}");
        assert!(matches!(events.last(), Some(AgentEvent::StreamClosed)), "{events:?}");
        // One status line, and it names the exit.
        assert!(
            events.iter().any(|event| matches!(event, AgentEvent::Notice { text } if text.contains("exit"))),
            "{events:?}"
        );
    }

    /// A host that dies *before* the handshake drew nothing, so its stderr is the whole story: the notice must
    /// carry it. Measured 2026-12-08 in CI, where a release host exited 1 on the runner and the client's screen
    /// said only "the pi host exited with code 1" — with the reason sitting unread in the exit report.
    #[tokio::test]
    async fn a_host_that_dies_before_the_handshake_is_quoted() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let script = dir.path().join("host.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\necho 'cannot start: no such model' >&2\nexit 1\n",
        )
        .expect("a script");
        let config = HostConfig {
            argv: vec!["sh".to_string(), script.to_string_lossy().to_string()],
            ..HostConfig::default()
        };
        let (mut driver, _info) =
            Driver::connect_within(config, models(), TEST_HANDSHAKE, None).await.expect("a driver");
        let events = collect(&mut driver.agent_rx, Duration::from_secs(5)).await;
        let notice = events
            .iter()
            .find_map(|event| match event {
                AgentEvent::Notice { text } if text.contains("with code 1") => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no notice naming the exit in {events:?}"));
        assert!(
            notice.contains("cannot start: no such model"),
            "the child's stderr is quoted: {notice:?}"
        );
    }

    #[tokio::test]
    async fn a_clean_exit_with_a_turn_unfinished_ends_with_stream_closed() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let script = dir.path().join("host.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\nprintf '%s\\n' '{\"type\":\"agent_start\"}'\nexit 0\n",
        )
        .expect("a script");
        let config = HostConfig {
            argv: vec!["sh".to_string(), script.to_string_lossy().to_string()],
            ..HostConfig::default()
        };
        let (mut driver, _info) =
            Driver::connect_within(config, models(), TEST_HANDSHAKE, None).await.expect("a driver");
        let events = collect(&mut driver.agent_rx, Duration::from_secs(5)).await;
        assert!(
            !events.iter().any(|event| matches!(event, AgentEvent::Error { .. })),
            "a clean exit is not an error: {events:?}"
        );
        assert!(matches!(events.last(), Some(AgentEvent::StreamClosed)), "{events:?}");
    }

    #[tokio::test]
    async fn a_malformed_line_is_one_notice_and_the_stream_continues() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let fixture = dir.path().join("broken.jsonl");
        std::fs::write(
            &fixture,
            concat!(
                "{ not json at all\n",
                "{\"type\":\"message_update\",\"usage\":{},\"assistantMessageEvent\":{\"type\":\"text_delta\",\"contentIndex\":0,\"delta\":\"hello\"}}\n",
                "{ also not json\n",
                "{\"type\":\"message_update\",\"usage\":{},\"assistantMessageEvent\":{\"type\":\"text_delta\",\"contentIndex\":0,\"delta\":\" world\"}}\n"
            ),
        )
        .expect("a fixture");
        let config = HostConfig {
            replay: Some(fixture),
            replay_pace: Duration::ZERO,
            ..HostConfig::default()
        };
        let (mut driver, _info) =
            Driver::connect_within(config, models(), TEST_HANDSHAKE, None).await.expect("a driver");
        let events = collect(&mut driver.agent_rx, Duration::from_secs(5)).await;
        let notices = events
            .iter()
            .filter(|event| matches!(event, AgentEvent::Notice { .. }))
            .count();
        assert_eq!(notices, 2, "one notice per distinct malformed line: {events:?}");
        let text: String = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::TextDelta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, "hello world", "the stream continued past both bad lines");
    }

    /// An edit the mirror cannot follow costs one `get_messages`: the projection is the host's, and the
    /// event stream cannot reconstruct a replacement. The scripted host records what the pump sends, so
    /// the check reads the command channel itself.
    #[tokio::test]
    async fn a_projection_edit_the_mirror_cannot_follow_asks_the_host_for_it() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let script = dir.path().join("host.sh");
        let sent = dir.path().join("sent.txt");
        std::fs::write(
            &script,
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' ",
                "'{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"an answer\"}],\"model\":\"m\",\"usage\":{},\"stopReason\":\"stop\"}}' ",
                "'{\"type\":\"entry_appended\",\"entry\":{\"type\":\"context_edit\",\"id\":\"ce1\",\"parentId\":\"a2\",\"targetId\":\"a1\",\"replacement\":null}}'\n",
                "printf '%s\\n' MARKER >> \"$1\"\n",
                "while IFS= read -r line; do printf '%s\\n' \"$line\" >> \"$1\"; done\n"
            ),
        )
        .expect("a script");
        let config = HostConfig {
            argv: vec![
                "sh".to_string(),
                script.to_string_lossy().to_string(),
                sent.to_string_lossy().to_string(),
            ],
            ..HostConfig::default()
        };
        let (mut driver, _info) = Driver::connect_within(config, models(), TEST_HANDSHAKE, None)
            .await
            .expect("a driver");
        let events = collect(&mut driver.agent_rx, Duration::from_secs(5)).await;
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, AgentEvent::Error { .. })),
            "{events:?}"
        );
        drop(driver);
        let written = std::fs::read_to_string(&sent).unwrap_or_default();
        let asked = written
            .lines()
            .filter(|line| line.contains("\"get_messages\""))
            .count();
        // The handshake asks once, and the edit costs one more: it is the last thing the pump sends.
        assert_eq!(
            asked, 2,
            "the edit costs one ask for the projection: {written}"
        );
        assert!(
            written
                .lines()
                .last()
                .is_some_and(|line| line.contains("\"get_messages\"")),
            "and that ask is the newest command: {written}"
        );
    }

    /// A prompt the client delivered as a `steer` can become a *turn* instead: pi queues a steer while a
    /// turn runs and says so with `queue_update`, but when the turn ends first it starts a run from it and
    /// announces nothing at all. Only the response's `disposition` says which happened, and a client that
    /// ignores it leaves the row pending forever — with every message typed behind it waiting too (measured:
    /// the questionnaire suite failed 6 of 20 runs this way, always with a queued prompt behind a taken one).
    #[tokio::test]
    async fn a_steer_that_became_a_turn_is_reported_as_taken() {
        let started = steer_events("started").await;
        assert!(
            started.iter().any(
                |event| matches!(event, AgentEvent::QueueItemConsumed { text, .. } if text == "CANCEL")
            ),
            "a started steer is a message the host took: {started:?}"
        );
        let queued = steer_events("queued").await;
        assert!(
            !queued
                .iter()
                .any(|event| matches!(event, AgentEvent::QueueItemConsumed { .. })),
            "a queued steer waits for its own `queue_update`: {queued:?}"
        );
    }

    /// One scripted host, one steered prompt: every event the tab saw.
    async fn steer_events(disposition: &str) -> Vec<AgentEvent> {
        let dir = tempfile::tempdir().expect("a temp dir");
        let script = dir.path().join("host.sh");
        std::fs::write(
            &script,
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' '{\"type\":\"agent_start\"}'\n",
                "while IFS= read -r line; do\n",
                "  case \"$line\" in\n",
                "    *'\"type\":\"prompt\"'*)\n",
                "      id=$(printf '%s' \"$line\" | sed 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/')\n",
                "      printf '{\"id\":\"%s\",\"type\":\"response\",\"command\":\"prompt\",\"success\":true,\"data\":{\"disposition\":\"%s\"}}\\n' \"$id\" \"$1\"\n",
                "      exit 0\n",
                "      ;;\n",
                "  esac\n",
                "done\n",
            ),
        )
        .expect("a script");
        let config = HostConfig {
            argv: vec![
                "sh".to_string(),
                script.to_string_lossy().to_string(),
                disposition.to_string(),
            ],
            ..HostConfig::default()
        };
        let (mut driver, _info) = Driver::connect_within(config, models(), TEST_HANDSHAKE, None)
            .await
            .expect("a driver");
        driver
            .commands
            .send(Outgoing::tell(Command::Prompt {
                text: "CANCEL".to_string(),
                images: Vec::new(),
                delivery: Delivery::Steer,
            }))
            .expect("a prompt");
        collect(&mut driver.agent_rx, Duration::from_secs(5)).await
    }

    #[tokio::test]
    async fn a_replay_streams_into_the_tabs_channel() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let fixture = dir.path().join("text.jsonl");
        std::fs::write(
            &fixture,
            concat!(
                "{\"id\":\"1\",\"type\":\"response\",\"command\":\"get_available_models\",\"success\":true,\"data\":{\"models\":[{\"id\":\"m\",\"name\":\"M\",\"api\":\"x\",\"provider\":\"p\",\"reasoning\":false,\"input\":[\"text\"],\"contextWindow\":1000,\"maxTokens\":10,\"cost\":{\"input\":1,\"output\":2,\"cacheRead\":0,\"cacheWrite\":0}}]}}\n",
                "{\"type\":\"agent_start\"}\n",
                "{\"type\":\"message_update\",\"usage\":{},\"assistantMessageEvent\":{\"type\":\"text_delta\",\"contentIndex\":0,\"delta\":\"hi\"}}\n",
                "{\"type\":\"agent_settled\",\"aborted\":false}\n"
            ),
        )
        .expect("a fixture");
        let config = HostConfig {
            replay: Some(fixture),
            replay_pace: Duration::ZERO,
            ..HostConfig::default()
        };
        let catalogue = models();
        let (mut driver, info) = Driver::connect_within(config, Arc::clone(&catalogue), TEST_HANDSHAKE, None)
            .await
            .expect("a driver");
        assert_eq!(info.host_kind, "replay");
        // The fixture's catalogue answered the handshake even though it echoed another request's id.
        assert_eq!(info.models.len(), 1);
        assert_eq!(catalogue.load().as_ref().map(|list| list.len()), Some(1));
        let events = collect(&mut driver.agent_rx, Duration::from_secs(5)).await;
        assert!(
            events.iter().any(|event| matches!(event, AgentEvent::TextDelta { text } if text == "hi")),
            "{events:?}"
        );
        assert!(events.iter().any(|event| matches!(event, AgentEvent::Done { .. })), "{events:?}");
    }

    /// A command channel whose host is a canned list of `data` objects, one per request in order, and
    /// which records the encoded requests that went out. `fork_at` is a sequence of asks with no host
    /// behind it, so this is the whole host it needs.
    fn scripted_host(answers: Vec<Value>) -> (UnboundedSender<Outgoing>, Arc<Mutex<Vec<Value>>>) {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Outgoing>();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&sent);
        tokio::spawn(async move {
            let mut answers = answers.into_iter();
            while let Some(outgoing) = rx.recv().await {
                recorded.lock().unwrap().push(outgoing.command.encode("r"));
                if let Some(reply) = outgoing.reply {
                    let data = answers.next().expect("one answer for each request sent");
                    let _ = reply.send(Ok(data));
                }
            }
        });
        (tx, sent)
    }

    fn fork_list() -> Value {
        serde_json::json!({"messages": [
            {"entryId": "e1", "text": "first"},
            {"entryId": "e2", "text": "second"},
        ]})
    }

    /// The row that is one prompt back is `e1`, and the answer is the fork's own conversation: the tab
    /// adopts that, not the session it left.
    #[tokio::test]
    async fn a_fork_takes_the_entry_the_row_names_and_answers_the_new_session() {
        let (commands, sent) = scripted_host(vec![
            fork_list(),
            serde_json::json!({"text": "first", "cancelled": false}),
            serde_json::json!({"sessionId": "s", "sessionFile": "/tmp/fork.jsonl", "messageCount": 1}),
            serde_json::json!({"messages": [{"role": "user", "content": [{"type": "text", "text": "first"}]}]}),
        ]);
        let host = fork_at(&commands, 1, "first", Duration::from_secs(5)).await.expect("a fork");

        assert_eq!(host.session_file.as_deref(), Some(std::path::Path::new("/tmp/fork.jsonl")));
        assert_eq!(host.messages.len(), 1, "the fork's conversation, as the host projects it");
        let sent = sent.lock().unwrap();
        let types: Vec<&str> = sent.iter().filter_map(|line| line["type"].as_str()).collect();
        assert_eq!(
            types,
            ["get_fork_messages", "fork", "get_state", "get_messages"],
            "the conversation is two requests after the fork, the way a resume reads one"
        );
        assert_eq!(sent[1]["entryId"], "e1", "one prompt back is the older entry");
    }

    /// A fork an extension vetoed changed nothing, so it is an error and not a new session.
    #[tokio::test]
    async fn a_vetoed_fork_is_an_error_and_asks_for_nothing_more() {
        let (commands, sent) = scripted_host(vec![
            fork_list(),
            serde_json::json!({"text": "first", "cancelled": true}),
        ]);
        let error = fork_at(&commands, 1, "first", Duration::from_secs(5)).await.unwrap_err();
        assert!(error.contains("vetoed"), "{error}");
        assert_eq!(sent.lock().unwrap().len(), 2, "no refetch after a refusal");
    }

    /// A row pi cannot place is refused before the fork goes out: forking at the wrong turn would say the
    /// user chose a point they did not.
    #[test_case::test_case(5, "first" ; "past_the_oldest")]
    #[test_case::test_case(0, "third" ; "a_prompt_pi_does_not_list")]
    fn a_row_pi_cannot_place_is_refused(from_end: usize, prompt: &str) {
        let list = fork_list();
        let entries = list["messages"].as_array().unwrap();
        assert!(fork_entry(entries, from_end, prompt).is_err());
    }

    /// The count runs from the end, and the text is the check that the row is that entry.
    #[test_case::test_case(0, "second", "e2" ; "the_newest")]
    #[test_case::test_case(1, "first", "e1" ; "one_back")]
    fn a_row_names_its_entry(from_end: usize, prompt: &str, expected: &str) {
        let list = fork_list();
        let entries = list["messages"].as_array().unwrap();
        assert_eq!(fork_entry(entries, from_end, prompt).unwrap(), expected);
    }

    /// A prompt an extension rewrote is not at the index the picker counted, so one prompt that pi lists
    /// exactly once is still found; two candidates are ambiguous and refused.
    #[test]
    fn a_rewritten_prompt_is_found_by_its_only_text() {
        let rewritten = serde_json::json!({"messages": [
            {"entryId": "e1", "text": "expand: the real prompt"},
            {"entryId": "e2", "text": "second"},
        ]});
        let rewritten = rewritten["messages"].as_array().unwrap();
        assert_eq!(fork_entry(rewritten, 1, "expand: the real prompt").unwrap(), "e1");

        let twice = serde_json::json!({"messages": [
            {"entryId": "e1", "text": "same"},
            {"entryId": "e2", "text": "same"},
            {"entryId": "e3", "text": "second"},
        ]});
        let twice = twice["messages"].as_array().unwrap();
        assert!(
            fork_entry(twice, 0, "same").is_err(),
            "the newest row reads \"same\" where pi lists \"second\", and two entries would answer: no turn is named"
        );
    }
}
