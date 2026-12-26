//! Multi-session supervisor: every session owns an `App` + `AgentHandles` and
//! keeps draining agent events while backgrounded; only the focused session
//! renders and receives input. `SpawnCtx` carries the shared resources needed
//! to spawn session runtimes at any point.
//!
//! The loop is async and selects over every event source at once (terminal
//! input through [`InputReader`], plugin actions, agent events, timers), so
//! it wakes the moment any of them has something and never blocks a worker:
//! it runs under `block_on` on the main thread.

use std::future::{pending, ready};
use std::sync::Arc;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use arc_swap::ArcSwapOption;
use color_eyre::Result;
use color_eyre::eyre::{eyre, Context};

use crossterm::event::{
    Event, KeyEventKind, MouseButton, MouseEvent as CtMouseEvent, MouseEventKind,
};
use futures::future::{LocalBoxFuture, select_all};
use pi_agent::command::CustomCommand;
use pi_agent::{AgentEvent, CancelToken, Envelope};
use pi_config::project::TrustState;
use pi_config::{ModelPolicy, ProjectConfig, ThemePair, UiConfig};
use pi_providers::{Message, Model, ModelList, ModelTier};
use pi_storage::StateDir;
use pi_storage::id::MakiId;
use pi_storage::model::{persist_model, push_recent, read_expanded_providers, read_recents};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::coop::unconstrained;
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use tracing::{info, warn};
use tokio_util::task::TaskTracker;

use crate::connect::{self, PendingConnection};
use crate::driver::command::{Command, Delivery, Outgoing, UiAnswer};
use crate::driver::{AgentHandles, ConnectResult, Connected};
use crate::app::shell::{ShellEvent, spawn_shell};
use crate::app::{App, Msg, Notification, turn_response};
use crate::appearance::{self, Background};
use crate::color_compat;
use crate::config_watch::{self, ConfigWatch};
use crate::components::Status;
use crate::components::choice_prompt::ChoiceAnswer;
use crate::components::session_rows::SessionSource;
use crate::components::input::Submission;
use crate::components::keybindings::key;
use crate::components::model_picker::PickerMemory;
use crate::components::{Action, ExitRequest};
use crate::decor_worker;
use crate::input::InputReader;
use crate::present::{Caret, present};
use crate::repaint::{Dirty, IDLE_POLL};
use crate::OpenSession;

use crate::storage_writer::StorageWriter;
use crate::terminal::{self, BlockedKind, ProgramState, ProgramStatusReporter};

/// Max events handled per frame so a flood cannot starve rendering.
const DRAIN_BUDGET: usize = 256;
const AGENT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);
const FORKED_MSG: &str = "Forked, {key} to switch back";
/// What the status row says when `[ui]` was re-read from the file on screen.
const CONFIG_RELOADED: &str = "config.toml reloaded";
/// The status-bar key the fork's wait sits under: the footer's third row, the one extension statuses use,
/// so the wait costs no new chrome and the same name that set it takes it down again.
const FORKING_STATUS_KEY: &str = "pi-client:forking";
/// The status-bar key the tree navigation's wait sits under.
const REWINDING_STATUS_KEY: &str = "pi-client:tree";
const REWINDING_MSG: &str = "rewinding…";
/// pi's own words when the leaf lands, which is what its `/tree` says.
const NAVIGATED_MSG: &str = "Navigated to selected point";
const FORKING_MSG: &str = "forking…";
const CWD_GONE_FLASH: &str = "current directory no longer exists. /cd to move elsewhere";
/// A `/reload` cannot ask the terminal: its input reader owns the tty.
const RESTART_FOR_BACKGROUND: &str =
    "ui.theme: restart pi to detect the terminal background, using dark until then";
/// A tab with no `pi --mode rpc` child behind it: it draws its stored transcript and streams nothing.
const NO_HOST_MSG: &str = "no pi host for this tab: it shows its stored transcript and cannot send";
/// A resumed session whose record names no pi session file, or names one that is gone: the transcript is
/// the client's and the host has nothing to continue.
const SESSION_WITHOUT_HOST: &str =
    "no pi session for this tab: the host starts a new conversation, the transcript here is the client's";
const ALREADY_OPEN_MSG: &str = "that session is already open in this tab";

/// Tabs carry their in-memory sessions so `/reload` reopens them without a
/// disk round-trip; `session_has_content` tells which ones were saved.
pub(crate) struct ShutdownReport {
    pub exit: ExitRequest,
    pub tabs: Vec<OpenSession>,
    pub focused: usize,
    /// Sessions whose transcript never reached disk. The caller prints them
    /// after dropping the terminal guard, so the line is not lost with the
    /// alternate screen.
    pub unsaved: Vec<MakiId>,
}

/// What a UI generation needs from whoever started it. The provider, the model catalogue and the host
/// process are not on this list: pi owns all three, so the loop is given what it renders with and asks for
/// nothing else.
pub struct EventLoopParams {
    /// The model the first tab opens on, as `get_available_models`/`get_state` reported it.
    pub model: Model,
    pub commands: Vec<CustomCommand>,
    pub sessions: Vec<OpenSession>,
    pub focused: usize,
    pub startup_warnings: Vec<String>,
    pub startup_notice: Option<String>,
    /// Shown in a popup that stays up until dismissed, not a flash.
    pub startup_alert: Option<String>,
    pub storage: StateDir,
    pub ui_config: UiConfig,
    pub input_history_size: usize,
    /// Caps stderr.log, where the TUI sends fd 2.
    pub max_log_bytes: u64,
    pub exit_on_done: bool,
    pub project_config: ProjectConfig,
    /// What the `[restricted]` indicator reports and what the permission dialog says about saving an answer.
    pub trust: TrustState,
    /// The catalogue `get_available_models` answered. Shared with every tab's picker, and read-only here:
    /// the driver writes it when the host answers, and `ChangeModel` looks the picked spec up in it.
    pub available_models: Arc<ArcSwapOption<ModelList>>,
    /// The focused tab's connected `pi --mode rpc` host, and the channel its commands go out on. `None` is a
    /// tab with no driver: it shows its stored transcript and streams nothing — or, when `connecting` is set,
    /// a host that is on its way and will be adopted onto the focused tab.
    pub driver: Option<Connected>,
    /// A connection being made *off the render path*: the driver task is already spawned and the UI is
    /// painting without it. The answer lands on the focused tab through the same slots a resumed session
    /// fills, and until it does the footer's third row says it is connecting.
    pub connecting: Option<PendingConnection>,
    /// `--resume` with no path: the session list opens over the first frame instead of a guessed session.
    pub open_picker: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SessionStatus {
    Working,
    NeedsInput,
    Idle,
}

enum PendingCompletion {
    WaitingForQueueDrain(Notification),
    Due(Notification),
}

#[derive(Default)]
struct RunNotificationState {
    response_candidate: Option<String>,
    pending_completion: Option<PendingCompletion>,
    last_attention: Option<Notification>,
    outcome: Option<ProgramState>,
}

impl RunNotificationState {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn on_queue_item_consumed(&mut self) {
        self.response_candidate = None;
        self.pending_completion = None;
        self.outcome = None;
    }

    fn on_turn_complete(&mut self, message: &Message) {
        self.response_candidate = turn_response(message);
    }

    fn on_done(&mut self, event: &AgentEvent) {
        let notification = match event {
            AgentEvent::Done { .. } => {
                self.outcome = Some(ProgramState::Done);
                Notification::TurnComplete {
                    response: self.response_candidate.take(),
                }
            }
            AgentEvent::Error { .. } => {
                self.outcome = Some(ProgramState::Error);
                self.response_candidate = None;
                Notification::error_completion()
            }
            _ => return,
        };
        self.pending_completion = Some(PendingCompletion::WaitingForQueueDrain(notification));
    }

    fn on_drain(&mut self) {
        self.pending_completion = match self.pending_completion.take() {
            Some(PendingCompletion::WaitingForQueueDrain(notification)) => {
                Some(PendingCompletion::Due(notification))
            }
            pending => pending,
        };
    }

    fn on_manual_exit(&mut self) {
        self.pending_completion = None;
    }

    /// True between `Done`/`Error` and the run's `QueueDrained`. An exit must
    /// not fire in that window: a queued follow-up may still start a new run.
    fn waiting_for_drain(&self) -> bool {
        matches!(
            self.pending_completion,
            Some(PendingCompletion::WaitingForQueueDrain(_))
        )
    }

    fn reconcile(
        &mut self,
        attention: Option<Notification>,
        status: SessionStatus,
    ) -> Option<Notification> {
        let settled = attention.is_none() && status == SessionStatus::Idle;
        let prompt = (attention != self.last_attention)
            .then(|| attention.clone())
            .flatten();
        self.last_attention = attention;

        // A turn can end while work goes on, and queued input or a background
        // task may wake the agent again. So the completion waits until the
        // session waits on the user (see `App::is_working`), and new work
        // drops it.
        let completion = match self.pending_completion.take() {
            Some(PendingCompletion::Due(notification)) if settled => Some(notification),
            pending => {
                self.pending_completion = pending;
                None
            }
        };
        prompt.or(completion)
    }
}

impl SessionStatus {
    /// Background work keeps the session working, like the status bar, so a
    /// picker never flashes finished while a result is still to come.
    fn of(app: &App) -> Self {
        if app.awaiting_input() {
            Self::NeedsInput
        } else if app.is_working() {
            Self::Working
        } else {
            Self::Idle
        }
    }

}

fn is_current_top_level(current_run_id: u64, envelope: &Envelope) -> bool {
    envelope.run_id == current_run_id
}

fn select_notification(
    selected: Option<Notification>,
    candidate: Option<Notification>,
) -> Option<Notification> {
    match (selected, candidate) {
        (Some(current), Some(candidate)) if candidate.is_urgent() && !current.is_urgent() => {
            Some(candidate)
        }
        (selected @ Some(_), _) => selected,
        (None, candidate) => candidate,
    }
}

fn blocked_kind(attention: Option<&Notification>) -> BlockedKind {
    match attention {
        Some(Notification::AuthenticationRequired) => BlockedKind::Auth,
        Some(Notification::QuestionRequested) => BlockedKind::Question,
        _ => BlockedKind::Question,
    }
}

fn program_state_rank(state: ProgramState) -> u8 {
    match state {
        ProgramState::Idle => 0,
        ProgramState::Done => 1,
        ProgramState::Error => 2,
        ProgramState::Working => 3,
        ProgramState::Blocked(_) => 4,
    }
}

fn select_program_status<T>(
    candidates: impl Iterator<Item = (ProgramState, bool, T)>,
) -> Option<(ProgramState, T)> {
    candidates
        .max_by_key(|&(state, focused, _)| (program_state_rank(state), focused))
        .map(|(state, _, payload)| (state, payload))
}

/// Maki never turns focus reporting on under Windows, so anything that looks
/// like a focus record there is a guess rather than a report.
const TRUSTS_FOCUS_EVENTS: bool = !cfg!(windows);

/// How long input keeps an unproven terminal counting as watched. Short on
/// purpose: suppressing wrongly hides a finished turn, notifying wrongly only
/// costs a bell.
const INPUT_IMPLIES_WATCHING: Duration = Duration::from_secs(30);

/// Whether the user is watching this terminal.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    /// No focus report has arrived yet. Terminals that never send one (GNU
    /// screen, tmux without `focus-events on`) stay here for good, and one
    /// never arrives while the user simply keeps the window focused, so
    /// recent input is the only evidence available.
    Unproven {
        last_input: Option<Instant>,
    },
    Focused,
    Unfocused,
}

impl Default for Focus {
    fn default() -> Self {
        Self::Unproven { last_input: None }
    }
}

impl Focus {
    /// A prompt parks the agent on the user, so it rings even while they
    /// watch. A finished turn they can already see is just noise.
    fn allows(self, notification: &Notification) -> bool {
        notification.is_urgent() || !self.is_watched()
    }

    fn is_watched(self) -> bool {
        match self {
            Self::Focused => true,
            Self::Unfocused => false,
            Self::Unproven { last_input } => {
                last_input.is_some_and(|at| at.elapsed() < INPUT_IMPLIES_WATCHING)
            }
        }
    }

    fn report(&mut self, reported: Self) {
        if TRUSTS_FOCUS_EVENTS {
            *self = reported;
        }
    }

    /// Typing proves the user was here just now. It never latches: without a
    /// report to clear it, a terminal that cannot send `FocusLost` would go
    /// quiet for good, so the evidence expires on its own.
    fn note_input(&mut self) {
        match self {
            Self::Unfocused => *self = Self::Focused,
            Self::Unproven { last_input } => *last_input = Some(Instant::now()),
            Self::Focused => {}
        }
    }

    /// An editor, a shell or a suspend eats the focus reports we would have
    /// seen, so assume the user may have walked away.
    fn on_resume(&mut self) {
        match self {
            Self::Focused => *self = Self::Unfocused,
            Self::Unproven { last_input } => *last_input = None,
            Self::Unfocused => {}
        }
    }
}

/// What a background task answers the event loop with: a client session it read from disk, or a pi
/// session a live host opened.
enum Adopted {
    Client(MakiId, Result<OpenSession, String>),
    /// The session picker's Ctrl+D landed: the file it was, and what came of removing it.
    Deleted(PathBuf, Result<(), String>),
    /// The session picker's Ctrl+R landed: the row's source, the name it was given, and what came of it.
    Renamed {
        source: SessionSource,
        name: String,
        outcome: Result<(), String>,
    },
    Host(std::path::PathBuf, Result<crate::driver::state::HostSession, String>),
    /// A fork the picker asked pi for: the tab that asked, the title it had, the prompt the branch was
    /// cut at, and the conversation the new session holds.
    Forked {
        tab: usize,
        parent: String,
        prompt: String,
        outcome: Result<crate::driver::state::HostSession, String>,
    },
    /// `get_tree` for a tab's picker.
    Tree {
        tab: usize,
        outcome: Result<serde_json::Value, String>,
    },
    /// A tree navigation the picker asked pi for: the tab and the entry it moved to. The session file is
    /// the same one, and the branch is read by the pump's refetch, so nothing here is a replacement.
    Navigated {
        tab: usize,
        outcome: Result<(), String>,
    },
}

struct SessionRuntime {
    app: App,
    handles: AgentHandles,
    /// The host's request channel. `None` when this tab has no driver.
    commands: Option<UnboundedSender<Outgoing>>,
    /// The host's session, live: the one field the tab needs from it is `session_file`, which pi
    /// reassigns on `new_session` and `switch_session`.
    host_session: Option<crate::driver::state::SharedSession>,
    /// The host's session file as of the last frame, so the tab records a pointer when it *moves* rather
    /// than every frame. Writing it every frame would overwrite a switch's target with the file the host
    /// was still on while the command was in flight.
    host_file_seen: Option<std::path::PathBuf>,
    /// pi's `editorText` for a tree navigation that is in flight: a user row's own text, held until the
    /// move lands, because pi fills its editor only after it.
    tree_editor_text: Option<String>,
    /// A navigation is waiting on the host's answer.
    tree_move_in_flight: bool,
    /// A notice the host spoke while that navigation was in flight. It is the tree-nav extension's only
    /// way to say the move did not happen: a command's prompt response answers `handled` whether its
    /// handler moved the leaf or refused to, so the flash cannot be read off that response.
    tree_move_notice: Option<String>,
    /// The host answered the navigation. What the answer is worth is not known yet: the notice that
    /// speaks a refusal is a frame of its own, so the flash is decided at the next checkpoint, once the
    /// host's frames for that move have all been applied.
    tree_move_landed: bool,
    /// The host's transcript revision this tab has already mirrored. The host's projection is the
    /// conversation and the tab's session is its mirror, so this is the one thing that says whether the
    /// mirror is behind.
    transcript_seen: u64,
    /// The host's thinking-level revision this tab has already taken. pi owns the level, and this is what
    /// says whether the tab's copy is behind it — the fact `transcript_seen` keeps for the conversation.
    thinking_seen: u64,
    /// The tab's title has been offered to the host once. The two stores should agree on what a session is
    /// called, and the client's title is the one the picker draws.
    title_pushed: bool,
    shell_tx: UnboundedSender<ShellEvent>,
    shell_rx: UnboundedReceiver<ShellEvent>,
    last_status: SessionStatus,
    notifications: RunNotificationState,
}

impl SessionRuntime {
    fn id(&self) -> MakiId {
        self.app.state.session.id
    }

    fn program_state(&self) -> (ProgramState, Option<String>) {
        let state = match self.last_status {
            SessionStatus::NeedsInput => {
                let attention = self.app.attention();
                let msg = attention.as_ref().map(Notification::message);
                return (ProgramState::Blocked(blocked_kind(attention.as_ref())), msg);
            }
            SessionStatus::Working => ProgramState::Working,
            SessionStatus::Idle => self.notifications.outcome.unwrap_or(ProgramState::Idle),
        };
        (state, None)
    }

}

/// Everything needed to bring up a new session runtime after startup.
struct SpawnCtx {
    storage: StateDir,
    ui_config: UiConfig,
    input_history_size: usize,
    custom_commands: Arc<[CustomCommand]>,
    available_models: Arc<ArcSwapOption<ModelList>>,
    picker_memory: Arc<PickerMemory>,
    storage_writer: Arc<StorageWriter>,
    /// The client's own filter over the catalogue. pi's scoping is not on the wire, so a picker needs a
    /// local rule; the client has no config table for it yet, so this is the default the type documents
    /// (no allow-list, nothing excluded).
    model_policy: Arc<ModelPolicy>,
    trust: TrustState,
}

impl SpawnCtx {
    fn spawn_runtime(&self, open: OpenSession, model: &Model) -> SessionRuntime {
        self.spawn_runtime_with(open, model, None)
    }

    /// A runtime whose host is already connected. Only the tab the caller connected gets one: a fork or a
    /// new session needs its own `pi --mode rpc` child, which is ticket 07's session model, so those tabs
    /// start hostless and say so.
    fn spawn_runtime_with(
        &self,
        open: OpenSession,
        model: &Model,
        driver: Option<Connected>,
    ) -> SessionRuntime {
        let resumed = !open.session.messages().is_empty();
        let mut app = App::new(
            model,
            open,
            self.storage.clone(),
            Arc::clone(&self.available_models),
            Arc::clone(&self.picker_memory),
            Arc::clone(&self.storage_writer),
            self.ui_config.clone(),
            self.input_history_size,
            Arc::clone(&self.custom_commands),
        );
        app.trust = self.trust.clone();
        if resumed {
            app.restore_resumed_session();
        }
        let (shell_tx, shell_rx) = unbounded_channel::<ShellEvent>();
        let (handles, commands, host_session) = match driver {
            Some(connected) => (
                connected.handles,
                Some(connected.commands),
                Some(connected.session),
            ),
            None => (AgentHandles::detached(), None, None),
        };
        // The pointer the session file already carries is the baseline: only a real move is written back.
        let host_file_seen = app.state.host_session.as_ref().map(std::path::PathBuf::from);
        SessionRuntime {
            app,
            handles,
            commands,
            host_session,
            host_file_seen,
            // Nothing has been mirrored into this tab yet, and the host's own counter starts at zero, so a
            // new runtime takes the host's transcript on its first frame.
            transcript_seen: 0,
        thinking_seen: 0,
            tree_editor_text: None,
            tree_move_in_flight: false,
            tree_move_notice: None,
            tree_move_landed: false,
            title_pushed: false,
            shell_tx,
            shell_rx,
            last_status: SessionStatus::Idle,
            notifications: RunNotificationState::default(),
        }
    }
}

pub(crate) struct EventLoop<'t> {
    terminal: &'t mut ratatui::DefaultTerminal,
    sessions: Vec<SessionRuntime>,
    focused: usize,
    focus: Focus,
    notifier: Option<terminal::TerminalNotifier>,
    program_status: Option<ProgramStatusReporter>,
    ctx: SpawnCtx,
    input: InputReader,
    warn_rx: UnboundedReceiver<String>,
    /// Opening a session reads and parses its file, which is CPU work on the size of the transcript, or asks
    /// a live host to open it: the picker's `Enter` starts it, the answer comes back here.
    adopt_tx: UnboundedSender<Adopted>,
    adopt_rx: UnboundedReceiver<Adopted>,
    /// Writes to sessions no tab has open, which shutdown waits for like it
    /// waits for the storage writer.
    stored_writes: TaskTracker,
    /// Whether the cwd was gone last frame, so the flash shows once per loss.
    cwd_lost: bool,
    /// The extension title OSC 2 carries, so the sequence goes out once per change rather than once per
    /// frame. `None` means the window is showing the session's own name.
    window_title: Option<String>,
    /// The host this generation is still waiting for, and the status row it owns. `None` once it answered
    /// (or when the generation started with a driver already connected).
    connecting: Option<PendingConnection>,
    /// `[ui]` edited while this generation runs. `None` when the agent directory is nowhere to be found,
    /// which is the same case that started this generation without a file.
    config: Option<ConfigWatch>,
}

/// One item from any of the event loop's sources; `None` from `next_wake`
/// means the wait timed out (animation/idle tick).
enum Wake {
    Input(Event),
    InputGone,
    /// Nothing to handle. The tick takes in what the worker finished for the
    /// chat input.
    Decor,
    /// The session picker's background read has something the picker has not drawn yet: the picker
    /// drains it on this frame.
    Scan,
    Agent(usize, Box<pi_agent::Envelope>),
    Shell(usize, ShellEvent),
    Warn(String),
    /// A session the user picked, loaded off the render thread.
    Adopt(Adopted),
    /// The background connection finished, or failed. Adopted onto the focused tab.
    Connect(ConnectResult),
}

/// A value from the channel, or never, once it is closed: a closed channel
/// is not an event.
/// Outside tokio's coop budget: it would report an empty queue after 128
/// envelopes in one poll and end the drain at half of [`DRAIN_BUDGET`].
async fn next_or_pending<T>(rx: &mut UnboundedReceiver<T>) -> T {
    match unconstrained(rx.recv()).await {
        Some(value) => value,
        None => pending().await,
    }
}

/// The first agent envelope or shell event from any session.
async fn session_wake(sessions: &mut [SessionRuntime]) -> Wake {
    let waits: Vec<LocalBoxFuture<'_, Wake>> = sessions
        .iter_mut()
        .enumerate()
        .flat_map(|(i, rt)| {
            let (agent_rx, shell_rx) = (&mut rt.handles.agent_rx, &mut rt.shell_rx);
            [
                Box::pin(async move { Wake::Agent(i, Box::new(next_or_pending(agent_rx).await)) })
                    as LocalBoxFuture<'_, Wake>,
                Box::pin(async move {
                    match shell_rx.recv().await {
                        Some(event) => Wake::Shell(i, event),
                        None => pending().await,
                    }
                }),
            ]
        })
        .collect();
    if waits.is_empty() {
        return pending().await;
    }
    select_all(waits).await.0
}

/// Applies `ui.theme`: the pair names the theme to load for the background this start probed, and no
/// pair means the saved pick, which is what a start with no `ui.theme` would have loaded.
fn apply_theme(theme: Option<&ThemePair>, notes: &mut Vec<String>) {
    let Some(pair) = theme else {
        crate::theme::set(crate::theme::persisted());
        return;
    };
    let background = appearance::background();
    if pair.follows_background() && background.is_none() {
        notes.push(RESTART_FOR_BACKGROUND.to_owned());
    }
    let name = pair.name(background == Some(Background::Light));
    match crate::theme::load_by_name(name) {
        Ok(theme) => crate::theme::set(theme),
        Err(error) => notes.push(format!("config ui.theme: {error}")),
    }
}

impl<'t> EventLoop<'t> {
    pub(crate) async fn new(
        terminal: &'t mut ratatui::DefaultTerminal,
        params: EventLoopParams,
    ) -> Result<Self> {
        let EventLoopParams {
            model,
            commands,
            sessions,
            focused,
            mut startup_warnings,
            startup_notice,
            startup_alert,
            storage,
            ui_config,
            input_history_size,
            max_log_bytes: _,
            exit_on_done,
            // Read by the client's trust question, which pi-config answers for the folder; the loop itself
            // has no MCP servers to start and no provider to configure from it.
            project_config: _,
            trust,
            available_models,
            driver,
            connecting,
            open_picker,
        } = params;
        // Apply the config theme before the warmup thread spawns, or warmup
        // could bake the syntax palette from the old theme. It is not
        // persisted, so the user's saved pick survives.
        apply_theme(ui_config.theme.as_ref(), &mut startup_warnings);
        // The same file the settings above came from, watched so a later edit lands in this UI instead of
        // waiting for `/reload` to build another one.
        let config = ConfigWatch::start(config_watch::path().ok(), ui_config.clone());

        static PROCESS_WARMUP: std::sync::Once = std::sync::Once::new();
        PROCESS_WARMUP.call_once(|| {
            pi_highlight::pool::spawn(crate::highlight::warmup);
            crate::update::spawn_check();
        });

        // MCP servers are pi's: it starts them for the tools that need them, and the client never holds a
        // handle to one, so there is no `mcp::start` here and no process group to kill at exit.

        let (warn_tx, warn_rx) = unbounded_channel::<String>();
        let (adopt_tx, adopt_rx) = unbounded_channel::<Adopted>();
        let storage_writer = Arc::new(StorageWriter::new(storage.clone(), warn_tx.clone()));

        let notifier = terminal::TerminalNotifier::new(ui_config.notifications).await;
        let program_status = ui_config.program_status.then(ProgramStatusReporter::new);
        let model_policy = Arc::new(ModelPolicy::default());
        let recent_models = read_recents(&storage)
            .into_iter()
            .filter(|spec| model_policy.allows(spec))
            .collect();
        let picker_memory = PickerMemory::new(recent_models, read_expanded_providers(&storage));
        let ctx = SpawnCtx {
            storage,
            ui_config,
            input_history_size,
            custom_commands: Arc::from(commands),
            available_models,
            picker_memory: Arc::new(picker_memory),
            storage_writer,
            model_policy,
            trust,
        };

        let mut runtimes: Vec<SessionRuntime> = sessions
            .into_iter()
            .map(|open| {
                // A restored session's stored spec is what the host will be asked for; until the catalogue
                // names it (or the driver applies it with `set_model`), the tab draws the startup model.
                ctx.spawn_runtime(open, &model)
            })
            .collect();
        if runtimes.is_empty() {
            return Err(eyre!("event loop needs at least one session"));
        }
        let focused = focused.min(runtimes.len() - 1);
        // The host serves one tab. The tab the caller connected gets it; a restored sibling or a fork starts
        // hostless rather than silently sharing one child's session, and says so.
        match driver {
            Some(connected) => {
                runtimes[focused].handles = connected.handles;
                runtimes[focused].commands = Some(connected.commands);
                runtimes[focused].host_session = Some(connected.session);
            }
            // A host on its way is not a tab without one: the connecting row says what is happening, and
            // the answer replaces these handles before anything can be sent to them.
            None if connecting.is_some() => {}
            None => startup_warnings.push(NO_HOST_MSG.to_string()),
        }
        let app = &mut runtimes[focused].app;
        if exit_on_done {
            app.exit_when_done();
        }
        if let Some(notice) = startup_notice {
            app.queue_flash(notice);
        }
        for warning in startup_warnings {
            app.queue_flash(warning);
        }
        if let Some(alert) = startup_alert {
            app.open_alert(alert);
        }
        if open_picker {
            runtimes[focused].app.open_session_picker(false);
        }

        Ok(Self {
            terminal,
            sessions: runtimes,
            focused,
            focus: Focus::default(),
            notifier,
            program_status,
            ctx,
            input: InputReader::new().context("watch terminal input")?,
            warn_rx,
            adopt_tx,
            adopt_rx,
            stored_writes: TaskTracker::new(),
            cwd_lost: false,
            window_title: None,
            connecting,
            config,
        })
    }

    fn focused_app(&mut self) -> &mut App {
        &mut self.sessions[self.focused].app
    }

    fn paint(&mut self) -> Result<()> {
        let app = &mut self.sessions[self.focused].app;
        present(self.terminal, |frame| {
            let position = app.view(frame);
            color_compat::downgrade_if_needed(frame.buffer_mut());
            position.map(|position| Caret {
                position,
                shown: app.shows_terminal_cursor(),
            })
        })?;
        Ok(())
    }

    pub(crate) async fn run(mut self, initial_prompt: Option<String>) -> Result<ShutdownReport> {
        if let Some(prompt) = initial_prompt {
            let sub = Submission {
                text: prompt,
                images: Vec::new(),
            };
            let actions = self.focused_app().handle_submit(sub);
            self.dispatch(self.focused, actions);
        }
        // The first frame always paints. After that only a poller, an event or
        // an animation tick owes another.
        let mut dirty = Dirty::YES;
        let result = loop {
            dirty |= self.tick();
            match self.drain_channels().await {
                Ok(d) => dirty |= d,
                Err(e) => break Err(e),
            }
            self.deliver_prompts();
            dirty |= self.checkpoint_all();
            if dirty.take()
                && let Err(e) = self.paint()
            {
                break Err(e);
            }

            if let Some(i) = self.sessions.iter().position(|rt| {
                rt.app.exit_request != ExitRequest::None && !rt.notifications.waiting_for_drain()
            }) {
                if self.sessions[i].app.exit_request != ExitRequest::None {
                    // A backgrounded session can finish an `exit_on_done` turn.
                    // Focus it so shutdown reports its exit code and id.
                    self.set_focused(i);
                    self.emit_notifications();
                    break Ok(());
                }
            }

            // Sleeping a whole frame instead of a fraction of one is what
            // makes a spinner cost 12 paints a second instead of 62.
            let cadence = self.sessions[self.focused].app.cadence();
            match self.next_wake(cadence.frame().unwrap_or(IDLE_POLL)).await {
                // Any event can change the screen, so paint after handling it
                // rather than asking every handler to prove it did.
                Some(wake) => {
                    dirty = Dirty::YES;
                    if let Err(e) = self.handle_wake(wake) {
                        break Err(e);
                    }
                }
                // Only the clock moved, so motion alone owes the frame. The
                // cadence is the one from before the sleep, so motion that
                // just stopped still gets a last paint to clear itself off
                // the screen.
                None => dirty |= Dirty::from(cadence.moves()),
            }
        };
        // Fatal errors still save every session, kill MCP process groups,
        // and drain the storage writer before the process exits.
        let report = self.shutdown().await;
        result.map(|()| report)
    }

    /// Wait for the next event from any source, or time out so animations
    /// and periodic polls keep running.
    async fn next_wake(&mut self, wait: Duration) -> Option<Wake> {
        timeout(wait, self.wake()).await.ok()
    }

    /// An event that is already pending, checked once. A zero timeout would
    /// still arm a timer and wait for its next tick. A `select!` rather than
    /// `now_or_never`, so the poll carries the loop's own waker: crossterm's
    /// reader thread keeps whatever waker it is first polled with.
    async fn pending_wake(&mut self) -> Option<Wake> {
        tokio::select! {
            biased;
            wake = self.wake() => Some(wake),
            () = ready(()) => None,
        }
    }

    /// Terminal input first, then plugin UI actions, then the rest, so a
    /// keypress is never queued behind a burst of agent events.
    async fn wake(&mut self) -> Wake {
        tokio::select! {
            biased;
            event = self.input.next() => event.map_or(Wake::InputGone, Wake::Input),
            () = decor_worker::wakes().woken() => Wake::Decor,
            () = crate::session_scan::wakes().woken() => Wake::Scan,
            Some(warning) = self.warn_rx.recv() => Wake::Warn(warning),
            Some(adopted) = self.adopt_rx.recv() => Wake::Adopt(adopted),
            answer = connect::next_answer(&mut self.connecting) => Wake::Connect(answer),
            wake = session_wake(&mut self.sessions) => wake,
        }
    }

    fn handle_wake(&mut self, wake: Wake) -> Result<()> {
        match wake {
            Wake::Input(ev) => self.handle_input(ev),
            Wake::InputGone => return Err(eyre!("terminal input reader stopped")),
            Wake::Decor => {}
            // The session picker drains the scan itself, on the frame this wake owes.
            Wake::Scan => {}
            Wake::Agent(i, envelope) => self.handle_agent(i, envelope),
            Wake::Shell(i, event) => self.sessions[i].app.handle_shell_event(event),
            Wake::Warn(warning) => self.focused_app().flash(warning),
            Wake::Adopt(Adopted::Client(id, outcome)) => self.adopt_session(id, outcome),
            Wake::Adopt(Adopted::Deleted(file, outcome)) => self.adopt_deleted(file, outcome),
            Wake::Adopt(Adopted::Renamed {
                source,
                name,
                outcome,
            }) => self.adopt_renamed(source, name, outcome),
            Wake::Adopt(Adopted::Host(path, outcome)) => self.adopt_host_session(path, outcome),
            Wake::Adopt(Adopted::Forked {
                tab,
                parent,
                prompt,
                outcome,
            }) => self.adopt_forked_session(tab, &parent, &prompt, outcome),
            Wake::Adopt(Adopted::Tree { tab, outcome }) => self.adopt_tree(tab, outcome),
            Wake::Adopt(Adopted::Navigated { tab, outcome }) => self.adopt_tree_navigation(tab, outcome),
            Wake::Connect(answer) => self.adopt_connection(answer),
        }
        Ok(())
    }

    /// The driver's delivery pass: the front of each tab's queue goes to its host, as a `prompt` that starts
    /// a run when the tab is idle, or as a `steer` queued on the host while one is in flight.
    ///
    /// Idle is read from the tab's status rather than `App::is_working` on purpose: the latter counts a
    /// non-empty queue as work, so a freshly typed message would always look busy and never be sent.
    fn deliver_prompts(&mut self) {
        for idx in 0..self.sessions.len() {
            let Some(commands) = self.sessions[idx].commands.clone() else {
                continue;
            };
            loop {
                let rt = &mut self.sessions[idx];
                let Some(front) = rt.app.queued_prompt() else { break };
                if front.delivered {
                    break;
                }
                let text = front.text.clone();
                let images = front.images.clone();
                let delivery = if rt.app.status == Status::Streaming {
                    Delivery::Steer
                } else {
                    Delivery::Start
                };
                let sent = commands
                    .send(Outgoing::tell(Command::Prompt { text, images, delivery }))
                    .is_ok();
                if !sent {
                    rt.app
                        .queue_flash("the pi host is not reachable; the prompt is still queued".into());
                    break;
                }
                match delivery {
                    Delivery::Start => {
                        rt.app.on_queued_prompt_started();
                    }
                    // The host holds it now: it leaves the panel when `queue_update` reports it consumed.
                    Delivery::Steer => rt.app.mark_queued_prompt_delivered(),
                }
                break;
            }
        }
    }

    /// One command to one tab's host, or a flash when that tab has none.
    fn send_command(&mut self, idx: usize, command: Command) {
        let Some(commands) = self.sessions[idx].commands.clone() else {
            self.sessions[idx].app.queue_flash(NO_HOST_MSG.into());
            return;
        };
        if commands.send(Outgoing::tell(command)).is_err() {
            self.sessions[idx]
                .app
                .queue_flash("the pi host is not reachable".into());
        }
    }

    /// Decide what a landed tree navigation is worth, now that every frame the host wrote for it has been
    /// applied. A refusal is spoken, not answered: pi's command surface returns `handled` either way, so a
    /// notice that arrived during the move is the outcome, and its text takes the flash's place.
    fn settle_tree_move(&mut self) -> Dirty {
        let mut dirty = Dirty::NO;
        for rt in &mut self.sessions {
            if !rt.tree_move_landed {
                continue;
            }
            rt.tree_move_landed = false;
            rt.tree_move_in_flight = false;
            match rt.tree_move_notice.take() {
                Some(refusal) => {
                    rt.tree_editor_text = None;
                    rt.app.flash(refusal);
                }
                None => {
                    if let Some(text) = rt.tree_editor_text.take() {
                        rt.app.fill_composer(&text);
                    }
                    rt.app.flash(NAVIGATED_MSG.into());
                }
            }
            dirty = Dirty::YES;
        }
        dirty
    }

    /// The one save trigger. A checkpoint writes only on a real change, so
    /// every tool result reaches disk within a frame while an idle session
    /// writes nothing. It is also where a tab takes the host's conversation:
    /// one sync for a connect, a switch, and every row a run produces, rather
    /// than an adoption per path.
    fn checkpoint_all(&mut self) -> Dirty {
        let mut dirty = self.settle_tree_move();
        self.sync_session_titles();
        for rt in &mut self.sessions {
            // The host names its session file, and pi reassigns it on `new_session` and
            // `switch_session`, so the tab records the pointer when it *moves*. Writing it every frame
            // would point a session at the file it is leaving while a switch is in flight.
            if let Some(shared) = rt.host_session.clone() {
                let host = shared.load_full();
                if host.session_file != rt.host_file_seen {
                    rt.host_file_seen = host.session_file.clone();
                    rt.app.state.host_session = host
                        .session_file
                        .as_ref()
                        .map(|path| path.to_string_lossy().into_owned());
                }
                // The host is the authority on the conversation: the tab's session is its mirror, so a
                // new projection is taken whether it arrives at connect, after a switch, or as the row a
                // run just ended. A streaming tab's rows are already on screen as the events drew them,
                // and rebuilding there would take the bubble in progress with it.
                if host.transcript != rt.transcript_seen {
                    rt.transcript_seen = host.transcript;
                    rt.app.mirror_host_transcript(&host.messages);
                }
                // The level is pi's for the same reason, and corrected here for the same reason: a
                // connect, a switch and every change pi reports land on the host's copy. The frame wears
                // it, so a change is a repaint.
                if host.thinking_rev != rt.thinking_seen {
                    rt.thinking_seen = host.thinking_rev;
                    if rt.app.state.adopt_host_thinking(host.thinking) {
                        dirty = Dirty::YES;
                    }
                }
                if !host.streaming && rt.app.take_owed_repaint() {
                    dirty = Dirty::YES;
                }
            }
            rt.app.checkpoint();
        }
        dirty
    }

    /// One `getcwd` a frame, so a deleted directory is reported before it
    /// surfaces as an unrelated "no such file". The frame that flashes owes a
    /// paint, or an idle loop lets it expire unseen.
    fn watch_cwd(&mut self) -> Dirty {
        let lost = std::env::current_dir().is_err();
        if lost == self.cwd_lost {
            return Dirty::NO;
        }
        self.cwd_lost = lost;
        if !lost {
            return Dirty::NO;
        }
        self.focused_app().flash(CWD_GONE_FLASH.into());
        Dirty::YES
    }

    /// Offers each tab's title to its host, once, when the two disagree. pi stores a name as a
    /// `session_info` entry rather than a field, so this is one append per session, not a write per frame.
    ///
    /// It runs before the checkpoint loop because it may send: a command needs `self`, and the loop over
    /// runtimes holds it.
    fn sync_session_titles(&mut self) {
        for idx in 0..self.sessions.len() {
            if self.sessions[idx].title_pushed || self.sessions[idx].host_session.is_none() {
                continue;
            }
            let title = self.sessions[idx].app.state.session.title.clone();
            // A session nobody has named yet is not worth a rename: pi names it from its first message,
            // and this client's default is the same string. It is *not* settled here, though — the first
            // prompt is what names it, and this pass is the only thing that offers a name — so the tab
            // stays open to being offered until it has one.
            if title == pi_storage::sessions::title_from(None) {
                continue;
            }
            let agrees = self.sessions[idx]
                .host_session
                .as_ref()
                .expect("checked above")
                .load()
                .name
                .as_deref()
                == Some(title.as_str());
            // Settled either way from here: the two stores now agree, or the host has been told.
            self.sessions[idx].title_pushed = true;
            if agrees {
                continue;
            }
            self.send_command(idx, Command::SetSessionName { name: title });
        }
    }

    /// Only the focused session is drawn, so only it can owe a frame; focusing
    /// another is an event, and events always repaint. The rest get
    /// [`App::tick_background`].
    fn tick(&mut self) -> Dirty {
        let mut dirty = self.watch_cwd() | self.tick_connecting() | self.reload_config();
        for (i, rt) in self.sessions.iter_mut().enumerate() {
            if i == self.focused {
                dirty |= rt.app.tick();
            } else {
                rt.app.tick_background();
            }
        }
        // A built-in's own follow-up lands here: a key or a palette row queues
        // the action, and the next frame dispatches it.
        for i in 0..self.sessions.len() {
            let actions = std::mem::take(&mut self.sessions[i].app.pending_actions);
            self.dispatch(i, actions);
        }
        dirty
    }

    /// Reads `[ui]` again when the file changed under this generation.
    ///
    /// What a running UI can take, it takes: the theme pair and the window's background are globals
    /// already, `ui.shell` and `ui.mouse_scroll_lines` are read where they are used, and everything a
    /// chat copied when it was built is re-applied to every tab. Two settings are armed in
    /// `EventLoop::new` — `ui.notifications` builds a notifier and `ui.program_status` a background
    /// reporter — so a change to either says `/reload` rather than pretending it landed.
    fn reload_config(&mut self) -> Dirty {
        let Some(reloaded) = self.config.as_mut().and_then(ConfigWatch::changed) else {
            return Dirty::NO;
        };
        let before = self.ctx.ui_config.clone();
        let config = reloaded.config;
        let mut notes = reloaded.warnings;
        if config.notifications != before.notifications {
            notes.push("ui.notifications: takes a /reload".to_owned());
        }
        if config.program_status != before.program_status {
            notes.push("ui.program_status: takes a /reload".to_owned());
        }
        if let Some(warning) = crate::theme::set_window_background(&config.background) {
            notes.push(warning);
        }
        if config.background != before.background {
            crate::theme::rebuild();
        }
        if config.theme != before.theme {
            apply_theme(config.theme.as_ref(), &mut notes);
        }
        crate::components::scrollbar::set_enabled(config.scrollbar);
        for rt in &mut self.sessions {
            rt.app.set_ui_config(config.clone());
        }
        self.ctx.ui_config = config;
        info!(from_event = reloaded.from_event, "ui config reloaded");
        let app = self.focused_app();
        app.flash(CONFIG_RELOADED.to_owned());
        for note in notes {
            app.queue_flash(note);
        }
        Dirty::YES
    }

    fn handle_agent(&mut self, idx: usize, envelope: Box<pi_agent::Envelope>) {
        let rt = &mut self.sessions[idx];
        // The tab's own generation, not the driver's: one host serves this tab for its whole life, and the tab
        // is the thing that gets replaced (Esc bumps `run_id`). Stamping here is what keeps the filtering
        // honest without the driver having to guess a UI concept.
        let envelope = Box::new(pi_agent::Envelope {
            run_id: rt.app.run_id,
            ..*envelope
        });
        if let AgentEvent::Notice { text } = &envelope.event
            && rt.tree_move_in_flight
        {
            rt.tree_move_notice = Some(text.clone());
        }
        let current = is_current_top_level(rt.app.run_id, &envelope);
        match &envelope.event {
            AgentEvent::QueueDrained => {
                if current {
                    rt.notifications.on_drain();
                }
                return;
            }
            AgentEvent::QueueItemConsumed { .. } if current => {
                rt.notifications.on_queue_item_consumed();
                if rt.app.exits_on_done() {
                    rt.app.clear_exit_request();
                }
            }
            AgentEvent::TurnComplete(turn) if current => {
                rt.notifications.on_turn_complete(&turn.message);
            }
            event if current => rt.notifications.on_done(event),
            _ => {}
        }
        self.sessions[idx].app.update(Msg::Agent(envelope));
    }

    async fn drain_channels(&mut self) -> Result<Dirty> {
        let mut dirty = Dirty::NO;
        // Leftovers beyond the budget are picked up right after the next draw.
        for _ in 0..DRAIN_BUDGET {
            match self.pending_wake().await {
                Some(wake) => {
                    self.handle_wake(wake)?;
                    dirty = Dirty::YES;
                }
                None => break,
            }
        }

        self.emit_notifications();
        self.emit_program_status();
        // An `exit_on_done` exit waits on `QueueDrained`; a dead agent loop
        // can never send it, so fail instead of hanging forever.
        if let Some(runtime) = self.sessions.iter().find(|rt| {
            rt.app.exit_request != ExitRequest::None
                && rt.notifications.waiting_for_drain()
                && rt.handles.is_finished()
                && rt.handles.agent_rx.is_empty()
        }) {
            return Err(eyre!(
                "agent for session {} stopped before queue drain",
                runtime.id()
            ));
        }
        Ok(dirty)
    }

    fn emit_notifications(&mut self) {
        let Some(notifier) = &self.notifier else {
            return;
        };
        let mut selected = None;
        for rt in &mut self.sessions {
            let candidate = rt
                .notifications
                .reconcile(rt.app.attention(), SessionStatus::of(&rt.app));
            selected = select_notification(selected, candidate);
        }
        if let Some(notification) = selected.filter(|n| self.focus.allows(n))
            && let Err(error) = notifier.notify(&notification.message(), notification.reason())
        {
            warn!(notifier = ?notifier.notifier(), %error, "terminal notifications disabled after write failure");
            self.notifier = None;
        }
    }

    fn clear_program_status(&mut self) {
        if let Some(reporter) = &mut self.program_status
            && let Err(error) = reporter.clear()
        {
            warn!(%error, "failed to clear program status");
        }
    }

    fn emit_program_status(&mut self) {
        // An extension's `setTitle` names the window, and the program status carries the same string: the
        // two are one fact, so they are written from one read of the tab. OSC 2 is written even with the
        // program-status reporter off, because it is the title itself rather than a hint about it.
        let focused = self.focused;
        let extension_title = self
            .sessions
            .get(focused)
            .and_then(|rt| rt.app.extension_title.clone());
        self.emit_window_title(extension_title.as_deref());

        let Some(reporter) = &mut self.program_status else {
            return;
        };
        let candidates = self.sessions.iter().enumerate().map(|(i, rt)| {
            let (state, msg) = rt.program_state();
            let title = rt
                .app
                .extension_title
                .as_deref()
                .unwrap_or(rt.app.state.session.title.as_str());
            (state, i == focused, (title, msg))
        });
        let Some((state, (title, msg))) = select_program_status(candidates) else {
            return;
        };
        if let Err(error) = reporter.report(state, title, msg.as_deref()) {
            warn!(%error, "program status reporting disabled after write failure");
            self.program_status = None;
        }
    }

    /// OSC 2, once per change: an extension sets the window title, and a tab switch with no extension
    /// title hands the window back whatever the session is called.
    fn emit_window_title(&mut self, extension_title: Option<&str>) {
        let wanted = extension_title.map(str::to_owned);
        if wanted == self.window_title {
            return;
        }
        let title = wanted.clone().unwrap_or_else(|| {
            self.sessions
                .get(self.focused)
                .map_or_else(String::new, |rt| rt.app.state.session.title.clone())
        });
        if let Err(error) = terminal::set_window_title(&title) {
            warn!(%error, "failed to set the window title");
        }
        self.window_title = wanted;
    }

    /// `List` replies from a background task (the scan can be slow); every
    /// other request is answered synchronously by the event loop, which owns
    /// the live runtimes.
    /// The single place the focused tab changes. Keys held behind a key
    /// handler were typed at the keyboard, so they follow it to the new tab
    /// rather than replay into the one left behind. They keep waiting there:
    /// the handler that switched is usually not done, and its `KeybindDone`
    /// goes to the focused tab.
    fn set_focused(&mut self, idx: usize) {
        if idx == self.focused {
            return;
        }
        self.focused = idx;
    }

    /// Handles one input event plus any leftover produced while coalescing
    /// bursts of scroll/drag events.
    fn handle_input(&mut self, raw: Event) {
        let mut pending = Some(raw);
        while let Some(ev) = pending.take() {
            let (msg, leftover) = self.translate(ev);
            if let Some(msg) = msg {
                let actions = self.sessions[self.focused].app.update(msg);
                self.dispatch(self.focused, actions);
            }
            pending = leftover;
        }
    }

    fn translate(&mut self, raw: Event) -> (Option<Msg>, Option<Event>) {
        match raw {
            Event::FocusGained => {
                self.focus.report(Focus::Focused);
                (None, None)
            }
            Event::FocusLost => {
                self.focus.report(Focus::Unfocused);
                (None, None)
            }
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                self.focus.note_input();
                (Some(Msg::Key(key)), None)
            }
            Event::Key(_) => (None, None),
            Event::Paste(text) => {
                self.focus.note_input();
                (Some(Msg::Paste(text)), None)
            }
            Event::Mouse(mouse) => {
                self.focus.note_input();
                self.translate_mouse(mouse)
            }
            _ => (None, None),
        }
    }

    fn translate_mouse(&mut self, mouse: CtMouseEvent) -> (Option<Msg>, Option<Event>) {
        match mouse.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let scroll_lines = self.focused_app().ui_config.mouse_scroll_lines;
                let (msg, leftover) = self.aggregate_scroll(mouse, scroll_lines);
                (Some(msg), leftover)
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                let (drag, leftover) = self.coalesce_drag(mouse);
                (Some(Msg::Mouse(drag)), leftover)
            }
            _ => (Some(Msg::Mouse(mouse)), None),
        }
    }

    /// Sums queued scroll events into one delta; the first non-scroll event
    /// drained along the way is returned so it isn't lost.
    fn aggregate_scroll(&self, first: CtMouseEvent, scroll_lines: u32) -> (Msg, Option<Event>) {
        let mut delta = scroll_delta(first.kind, scroll_lines);
        let mut leftover = None;
        while let Some(next) = self.input.try_next() {
            match next {
                Event::Mouse(m)
                    if matches!(
                        m.kind,
                        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                    ) =>
                {
                    delta += scroll_delta(m.kind, scroll_lines);
                }
                other => {
                    leftover = Some(other);
                    break;
                }
            }
        }
        (
            Msg::Scroll {
                column: first.column,
                row: first.row,
                delta,
            },
            leftover,
        )
    }

    /// Keeps only the newest queued drag position; the first non-drag event
    /// drained along the way is returned so it isn't lost.
    fn coalesce_drag(&self, mut latest: CtMouseEvent) -> (CtMouseEvent, Option<Event>) {
        let mut leftover = None;
        while let Some(next) = self.input.try_next() {
            match next {
                Event::Mouse(m) if matches!(m.kind, MouseEventKind::Drag(MouseButton::Left)) => {
                    latest = m;
                }
                other => {
                    leftover = Some(other);
                    break;
                }
            }
        }
        (latest, leftover)
    }

    fn dispatch(&mut self, idx: usize, actions: Vec<Action>) {
        for action in actions {
            self.handle_action(idx, action);
        }
    }

    /// The one writer of a runtime's model. pi's host owns the request, so this moves the tab's own copy
    /// (which is what the bar and the session file read) and leaves applying it to the driver.
    fn apply_model(&mut self, idx: usize, model: &Model) {
        self.sessions[idx].app.state.update_model(model);
    }

    /// A pick from the session picker. A session another tab already holds is not opened twice: the
    /// claim is single-writer, so the second open would fail after doing the work.
    fn open_session(&mut self, id: MakiId) {
        if let Some(i) = self.sessions.iter().position(|rt| rt.id() == id) {
            self.set_focused(i);
            self.sessions[i].app.flash(ALREADY_OPEN_MSG.into());
            return;
        }
        // The pick is the switch: the chrome comes down here, before the load, and the host's
        // `session_start` for the new session sets it again.
        self.focused_app().clear_extension_chrome();
        let storage = self.ctx.storage.clone();
        let adopt = self.adopt_tx.clone();
        tokio::spawn(async move {
            let outcome = OpenSession::load_async(id, storage)
                .await
                .map_err(|error| error.to_string());
            let _ = adopt.send(Adopted::Client(id, outcome));
        });
    }

    /// The tab mirroring that pi session file, if one is. `Enter` and `Ctrl+D` in the picker ask the
    /// same question of the same file — is a tab on it? — so they answer it through one rule: the file
    /// the host named, and the name the tab recorded at its last checkpoint.
    fn tab_on_pi_file(&self, path: &std::path::Path) -> Option<usize> {
        self.sessions.iter().position(|rt| {
            rt.host_file_seen.as_deref() == Some(path)
                || rt.app.state.host_session.as_deref() == path.to_str()
        })
    }

    /// The picker's pick from pi's own store. The tab has no transcript of this conversation, so it starts
    /// empty and the host is the one that opens the file: `switch_session` first, then the conversation it
    /// answers with (`driver::open_host_session`). A tab already on that file is focused instead, which is
    /// what makes `Enter` on its own row a no-op rather than a reload.
    fn open_host_session(&mut self, path: std::path::PathBuf) {
        if let Some(i) = self.tab_on_pi_file(&path) {
            self.set_focused(i);
            self.sessions[i].app.flash(ALREADY_OPEN_MSG.into());
            return;
        }
        let Some(commands) = self.sessions[self.focused].commands.clone() else {
            self.focused_app().flash(NO_HOST_MSG.into());
            return;
        };
        // The handshake switches the host before it answers, so the old session's chrome goes first —
        // clearing after it lands would wipe the statuses the new session just published.
        self.focused_app().clear_extension_chrome();
        let adopt = self.adopt_tx.clone();
        tokio::spawn(async move {
            let outcome =
                crate::driver::open_host_session(&commands, path.clone(), crate::driver::HANDSHAKE_TIMEOUT)
                    .await;
            let _ = adopt.send(Adopted::Host(path, outcome));
        });
    }

    /// The pi session a host opened for the picker. The tab becomes a client session with no transcript of
    /// its own — the conversation is pi's — so it is built the way a `--resume <pi file>` start builds one:
    /// a fresh tab, the host's name, and the host's messages rendered by the one function that draws them.
    fn adopt_host_session(
        &mut self,
        path: std::path::PathBuf,
        outcome: Result<crate::driver::state::HostSession, String>,
    ) {
        let host = match outcome {
            Ok(host) => host,
            Err(error) => {
                self.focused_app()
                    .flash(format!("cannot open {}: {error}", path.display()));
                return;
            }
        };
        let idx = self.focused;
        let name = host.name.clone();
        self.take_host_tab(idx, host, path);
        // The host's name when it has one; otherwise the prompt that would have named the session, which is
        // in the conversation the tab just took. A tab left on "New session" writes that default to the
        // picker's next row, and the pi row whose title it stood for is the one this tab hides.
        match name {
            Some(name) => self.sessions[idx].app.state.session_mut().set_title(name),
            None => self.sessions[idx]
                .app
                .state
                .session_mut()
                .update_title_if_default(None),
        }
    }

    /// The tab becomes {host}'s session: a client session with nothing of its own — the conversation is
    /// pi's — the host's messages drawn by the one function that draws them, and the host's file as the
    /// pointer the next checkpoint records. The picker's pi row and the picker's fork differ only in what
    /// they put on top of this, a name or a fork's title and draft.
    fn take_host_tab(
        &mut self,
        idx: usize,
        host: crate::driver::state::HostSession,
        path: std::path::PathBuf,
    ) {
        // The catalogue's copy of the model when it lists one: the host's own answer carries the wire's
        // pricing, and the picker's footer reads the same rows every other tab does.
        let model = host
            .model
            .as_ref()
            .and_then(|model| {
                self.ctx
                    .available_models
                    .load()
                    .as_ref()
                    .and_then(|list| list.find(&model.spec()).cloned())
            })
            .or_else(|| host.model.clone())
            .unwrap_or_else(|| self.sessions[idx].app.state.model.clone());
        let cwd = std::env::current_dir()
            .map(|cwd| cwd.to_string_lossy().into_owned())
            .unwrap_or_default();
        let open = OpenSession::fresh(&model.spec(), &cwd, &self.ctx.storage);
        let rt = &mut self.sessions[idx];
        rt.notifications.reset();
        rt.title_pushed = false;
        rt.app.apply_loaded_session(open, &model);
        // The pointer is written now rather than left to the next checkpoint: the file moved under the tab
        // when the switch or the fork landed, and a checkpoint before that would record the one it left.
        rt.app.state.host_session = Some(path.to_string_lossy().into_owned());
        rt.host_file_seen = Some(path);
        rt.transcript_seen = host.transcript;
        rt.thinking_seen = host.thinking_rev;
        rt.app.state.adopt_host_thinking(host.thinking);
        rt.app.adopt_host_history(&host.messages);
    }

    /// The picker's fork arrived: pi branched the session before the prompt the user chose into a file of
    /// its own, and the tab becomes that branch. The original is untouched on disk — it is what `/resume`
    /// offers — so this is a switch into the copy rather than a cut of this tab's conversation.
    fn adopt_forked_session(
        &mut self,
        idx: usize,
        parent: &str,
        prompt: &str,
        outcome: Result<crate::driver::state::HostSession, String>,
    ) {
        // The row the fork put up comes down on the branch's arrival and, just as much, on its failure:
        // `take_host_tab` resets the tab's chrome anyway, so the two failure returns are what need this.
        self.sessions[idx]
            .app
            .status_bar
            .set_status(FORKING_STATUS_KEY, None);
        let host = match outcome {
            Ok(host) => host,
            Err(error) => {
                self.sessions[idx].app.flash(error);
                return;
            }
        };
        let Some(path) = host.session_file.clone() else {
            self.sessions[idx]
                .app
                .flash("the host named no session file for the fork".into());
            return;
        };
        self.take_host_tab(idx, host, path);
        self.sessions[idx].app.adopt_fork(parent, prompt);
        self.sessions[idx]
            .app
            .flash(FORKED_MSG.replace("{key}", key::SESSIONS.label));
    }

    /// The picker's fork, asked of pi. The tab is not touched here: `fork` replaces the host's whole
    /// session object, so the tab is rebuilt from the new session once its conversation is read.
    fn fork_on_host(&mut self, idx: usize, from_end: usize, prompt: String) {
        let Some(commands) = self.sessions[idx].commands.clone() else {
            self.sessions[idx].app.flash(NO_HOST_MSG.into());
            return;
        };
        // The wait is its own fact. The picker closes on the pick and pi's fork takes as long as a session
        // replacement — get_fork_messages, fork, then the two refetches — so the row says what is happening
        // until the branch arrives, and `adopt_forked_session` clears it whether the branch did or not.
        // The branch is its own session, and its `session_start` republishes the extension chrome, so the
        // old session's comes down with the row rather than after the branch lands.
        self.sessions[idx].app.clear_extension_chrome();
        self.sessions[idx]
            .app
            .status_bar
            .set_status(FORKING_STATUS_KEY, Some(FORKING_MSG));
        let adopt = self.adopt_tx.clone();
        let parent = self.sessions[idx].app.state.session.title.clone();
        tokio::spawn(async move {
            let outcome = crate::driver::fork_at(
                &commands,
                from_end,
                &prompt,
                crate::driver::HANDSHAKE_TIMEOUT,
            )
            .await;
            let _ = adopt.send(Adopted::Forked {
                tab: idx,
                parent,
                prompt,
                outcome,
            });
        });
    }

    /// `/tree`'s read: `get_tree` for the tab that asked. One request on demand, off this thread: the
    /// payload is the largest getter on the wire (ticket 06 measured 6.8 MB on a real session).
    fn read_tree(&mut self, idx: usize) {
        let Some(commands) = self.sessions[idx].commands.clone() else {
            self.sessions[idx].app.flash(NO_HOST_MSG.into());
            return;
        };
        let adopt = self.adopt_tx.clone();
        tokio::spawn(async move {
            let outcome = crate::driver::read_tree(&commands, crate::driver::HANDSHAKE_TIMEOUT).await;
            let _ = adopt.send(Adopted::Tree { tab: idx, outcome });
        });
    }

    /// The tree arrived: the picker opens on it in pi's configured filter mode.
    fn adopt_tree(&mut self, idx: usize, outcome: Result<serde_json::Value, String>) {
        match outcome {
            Ok(tree) => {
                let actions = self.sessions[idx].app.adopt_tree(&tree);
                self.dispatch(idx, actions);
            }
            Err(error) => self.sessions[idx].app.flash(error),
        }
    }

    /// The picker's pick, asked of pi.
    ///
    /// pi's own order for the gesture: the tab's queued messages go back to the composer, the run in
    /// flight is stopped, and only then does the leaf move — `driver::navigate_tree` sends the abort as a
    /// request, so the navigation cannot race a turn that is still finishing.
    fn navigate_tree(
        &mut self,
        idx: usize,
        entry_id: String,
        summarize: bool,
        instructions: Option<String>,
        editor_text: Option<String>,
    ) {
        let Some(commands) = self.sessions[idx].commands.clone() else {
            self.sessions[idx].app.flash(NO_HOST_MSG.into());
            return;
        };
        let working = self.sessions[idx].app.is_working();
        if working {
            let actions = self.sessions[idx].app.restore_queue_to_editor();
            self.dispatch(idx, actions);
        }
        self.sessions[idx]
            .app
            .status_bar
            .set_status(REWINDING_STATUS_KEY, Some(REWINDING_MSG));
        // pi fills its editor with a user row's text after the move, and only when the editor is empty.
        self.sessions[idx].tree_editor_text = editor_text;
        self.sessions[idx].tree_move_in_flight = true;
        self.sessions[idx].tree_move_notice = None;
        self.sessions[idx].tree_move_landed = false;

        let adopt = self.adopt_tx.clone();
        tokio::spawn(async move {
            let outcome = crate::driver::navigate_tree(
                &commands,
                &entry_id,
                summarize,
                instructions,
                working,
                crate::driver::HANDSHAKE_TIMEOUT,
            )
            .await;
            let _ = adopt.send(Adopted::Navigated { tab: idx, outcome });
        });
    }

    /// The leaf moved. The tab is not replaced: the pump's refetch has already put the new branch in the
    /// session every frame reads, so the mirror takes it on the next checkpoint.
    fn adopt_tree_navigation(&mut self, idx: usize, outcome: Result<(), String>) {
        self.sessions[idx]
            .app
            .status_bar
            .set_status(REWINDING_STATUS_KEY, None);
        match outcome {
            // The move's own notice is a frame the host writes before the answer, so it may still be in
            // flight; the checkpoint decides the flash (see [`Self::settle_tree_move`]).
            Ok(()) => self.sessions[idx].tree_move_landed = true,
            Err(error) => {
                self.sessions[idx].tree_move_in_flight = false;
                self.sessions[idx].app.flash(error);
            }
        }
    }

    /// The session picker's Ctrl+D. A tab that holds the session keeps its file: the delete is refused
    /// there rather than unlinking a transcript another tab is still writing.
    fn delete_session(&mut self, source: SessionSource) {
        match source {
            SessionSource::Client(id) => {
                if self.sessions.iter().any(|rt| rt.id() == id) {
                    self.focused_app()
                        .flash("Cannot delete a session a tab has open".to_string());
                    return;
                }
                let sessions = self.ctx.storage.path().join(pi_storage::sessions::SESSIONS_DIR);
                let file = pi_storage::sessions::jsonl_path(&sessions, id);
                let adopt = self.adopt_tx.clone();
                self.ctx.storage_writer.delete(id, None, move |outcome| {
                    let _ = adopt.send(Adopted::Deleted(file, outcome.map_err(|error| error.to_string())));
                });
            }
            SessionSource::Pi(path) => {
                // A tab whose host is writing that file keeps it, exactly as a client session a tab
                // holds keeps its own: unlinking a transcript under a live host loses the turns it
                // writes next.
                if self.tab_on_pi_file(&path).is_some() {
                    self.focused_app()
                        .flash("Cannot delete a session a tab has open".to_string());
                    return;
                }
                let adopt = self.adopt_tx.clone();
                let file = path.clone();
                tokio::task::spawn_blocking(move || {
                    let outcome = pi_storage::pi_sessions::delete(&file).map_err(|error| error.to_string());
                    let _ = adopt.send(Adopted::Deleted(file, outcome));
                });
            }
        }
    }

    /// Gives this client's own stored session a title: it is claimed and loaded — the claim is what makes
    /// the write safe — renamed, and written back, which is the path a row no tab holds takes.
    fn rename_stored_session(
        storage: &pi_storage::StateDir,
        id: MakiId,
        name: &str,
    ) -> Result<(), String> {
        let open = OpenSession::load(id, storage).map_err(|error| error.to_string())?;
        let mut session = open.session.clone();
        session.set_title(name.to_string());
        open.claim
            .persist(&session)
            .map_err(|error| error.to_string())
    }

    /// `/resume`'s rename, in the store that owns the session: this client's own file takes the title, pi's
    /// file takes the `session_info` entry pi's own picker appends.
    fn rename_session(&mut self, source: SessionSource, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        match source {
            SessionSource::Client(id) => {
                // A tab that holds the session takes the name itself: the title is the session's field and
                // the frame sync persists it, so no second claim is taken on a file already locked.
                if let Some(idx) = self.sessions.iter().position(|rt| rt.id() == id) {
                    self.sessions[idx].app.rename(&name);
                    self.focused_app()
                        .session_picker
                        .renamed(&SessionSource::Client(id), &name);
                    return;
                }
                let storage = self.ctx.storage.clone();
                let adopt = self.adopt_tx.clone();
                let source = SessionSource::Client(id);
                tokio::task::spawn_blocking(move || {
                    let outcome = Self::rename_stored_session(&storage, id, &name);
                    let _ = adopt.send(Adopted::Renamed {
                        source,
                        name,
                        outcome,
                    });
                });
            }
            SessionSource::Pi(path) => {
                // A tab whose host is writing that file keeps it: an append under a live `pi` would
                // interleave with the entries it writes next.
                if self.tab_on_pi_file(&path).is_some() {
                    self.focused_app()
                        .flash("Cannot rename a session a tab has open".to_string());
                    return;
                }
                let adopt = self.adopt_tx.clone();
                let source = SessionSource::Pi(path.clone());
                // pi spells the entry's instant with `toISOString()`; any ISO 8601 reading of the same
                // instant parses there.
                let timestamp = jiff::Timestamp::now().to_string();
                tokio::task::spawn_blocking(move || {
                    let outcome = pi_storage::pi_sessions::rename(&path, &name, &timestamp)
                        .map_err(|error| error.to_string());
                    let _ = adopt.send(Adopted::Renamed {
                        source,
                        name,
                        outcome,
                    });
                });
            }
        }
    }

    /// What a rename left: the row says the name it was given, or the tab is told why it kept the old one.
    fn adopt_renamed(&mut self, source: SessionSource, name: String, outcome: Result<(), String>) {
        match outcome {
            Ok(()) => self.focused_app().session_picker.renamed(&source, &name),
            Err(error) => self.focused_app().flash(format!("cannot rename: {error}")),
        }
    }

    /// What a delete left: the row goes, or the tab is told why the file is still there.
    fn adopt_deleted(&mut self, file: PathBuf, outcome: Result<(), String>) {
        match outcome {
            Ok(()) => self.focused_app().session_picker.remove(&file),
            Err(error) => self
                .focused_app()
                .flash(format!("cannot delete {}: {error}", file.display())),
        }
    }

    /// The picked session arrived. The tab takes it through [`App::apply_loaded_session`] — the same path
    /// a fork or a stored session takes — so the transcript is drawn by the code that already knows how,
    /// and then the host is told which pi session the tab mirrors.
    fn adopt_session(&mut self, id: MakiId, outcome: Result<OpenSession, String>) {
        let open = match outcome {
            Ok(open) => open,
            Err(error) => {
                self.focused_app()
                    .flash(format!("cannot open session {id}: {error}"));
                return;
            }
        };
        let host = open.session.meta.host_session.clone();
        let model = self.model_for(&open);
        let idx = self.focused;
        self.sessions[idx].notifications.reset();
        // A different session has a different name to offer the host.
        self.sessions[idx].title_pushed = false;
        self.sessions[idx].app.apply_loaded_session(open, &model);
        match host.map(std::path::PathBuf::from).filter(|path| path.exists()) {
            // `switch_session` replaces the host's whole session object, so the switch is followed by a
            // refetch from the pump, and the next frame's `get_state` carries the new file.
            Some(path) => self.send_command(idx, Command::SwitchSession { path }),
            None => {
                self.send_command(idx, Command::NewSession);
                self.sessions[idx].app.flash(SESSION_WITHOUT_HOST.into());
            }
        }
    }

    /// The connecting row, as the clock moves it: the footer's third row, the one extension statuses use,
    /// so the wait costs no new chrome and `setStatus`'s own clear removes it again. A frame is owed only
    /// when the text actually changed — the loop wakes ten times a second whatever it draws.
    fn tick_connecting(&mut self) -> Dirty {
        let Some(connecting) = self.connecting.as_mut() else {
            return Dirty::NO;
        };
        let Some(text) = connecting.changed(Instant::now()) else {
            return Dirty::NO;
        };
        self.sessions[self.focused]
            .app
            .status_bar
            .set_status(connect::STATUS_KEY, Some(&text));
        Dirty::YES
    }

    /// The host answered, long after the UI was already on screen.
    ///
    /// Everything the startup path used to do with a `ConnectInfo` happens here instead, onto the tab that
    /// was painting while the host booted: its channels, its conversation, its model, the palette's
    /// commands and the session file the next checkpoint records. Two endings, and neither exits:
    ///
    /// - **adopted** — the row stops saying it is connecting, which is the one thing that tells the user the
    ///   wait is over, and what the handshake complained about is queued as flashes;
    /// - **failed** — the row is cleared and the reason becomes a notice in the transcript, so the screen
    ///   says why nothing can be sent instead of the process dying with the alternate screen up.
    ///
    /// It cannot race the pump: both ends of the connection were built by the task before it sent them, so
    /// adopting only files channels that are already running, and `self.connecting.take()` means an answer
    /// is adopted once.
    fn adopt_connection(&mut self, answer: ConnectResult) {
        let Some(pending) = self.connecting.take() else {
            return;
        };
        let idx = self.focused;
        match answer {
            Ok((connected, info)) => {
                let model = info.model();
                let commands: Arc<[CustomCommand]> = Arc::from(info.commands);
                {
                    let rt = &mut self.sessions[idx];
                    rt.handles = connected.handles;
                    rt.commands = Some(connected.commands);
                    rt.host_session = Some(connected.session);
                    // A host that opened a session of its own names a file this tab has not offered a
                    // title to yet, so the offer is open again.
                    rt.title_pushed = false;
                    // Only into a tab that still has nothing: a session picked from the `--resume` picker
                    // while the host was booting is already the tab's, and its name is the one the picker
                    // drew. The conversation itself is not decided here — the frame's mirror takes
                    // whichever transcript the host holds.
                    if rt.app.state.session.messages().is_empty() {
                        match info.session.name.clone() {
                            Some(name) => rt.app.state.session_mut().set_title(name),
                            None => rt.app.state.session_mut().update_title_if_default(None),
                        }
                    }
                    rt.app.set_commands(Arc::clone(&commands));
                    rt.app.status_bar.set_status(connect::STATUS_KEY, None);
                }
                self.apply_model(idx, &model);
                self.ctx.custom_commands = commands;
                for warning in info.warnings {
                    self.sessions[idx].app.queue_flash(warning);
                }
                self.sessions[idx]
                    .app
                    .queue_flash(format!("host: {}", info.host_kind));
                if let Some(label) = info.session.label() {
                    self.sessions[idx].app.queue_flash(label);
                }
            }
            Err(reason) => {
                let text = connect::failure_notice(&reason, pending.host_env());
                self.sessions[idx].app.status_bar.set_status(connect::STATUS_KEY, None);
                self.notice(idx, text);
            }
        }
    }

    /// A line the client says itself, in the transcript: the same `Notice` event a host's `notify` takes,
    /// so it is drawn, wrapped, logged and scrolled by the code that already does that for one.
    fn notice(&mut self, idx: usize, text: String) {
        let run_id = self.sessions[idx].app.run_id;
        let envelope = Envelope {
            run_id,
            event: AgentEvent::Notice { text },
        };
        self.sessions[idx].app.update(Msg::Agent(Box::new(envelope)));
    }

    /// The model a reopened session runs on: its stored spec when the catalogue names it, else the one
    /// the tab it replaces was on. `SessionState::from_session` applies it, so the bar, the file and the
    /// next request agree.
    fn model_for(&self, open: &OpenSession) -> Model {
        self.ctx
            .available_models
            .load()
            .as_ref()
            .and_then(|list| list.find(&open.session.model).cloned())
            .unwrap_or_else(|| self.sessions[self.focused].app.state.model.clone())
    }

    fn handle_action(&mut self, idx: usize, action: Action) {
        match action {
            // Esc stopped the tab's own drawing in `App`; the host has to be told too, or its run keeps
            // spending. `clear_queue` first, because pi's `abort` continues whatever is still queued.
            Action::CancelAgent { run_id: _ } => {
                self.sessions[idx].notifications.reset();
                self.send_command(idx, Command::ClearQueue);
                self.send_command(idx, Command::Abort);
            }
            // `<alt+up>` already took the tab's queue back to the composer, so the host drops what it
            // still holds as a queued steer rather than delivering it out from under the composer.
            Action::ClearQueue => self.send_command(idx, Command::ClearQueue),
            // A `select`/`confirm` answer states the wire's own field: the picked option's string for a
            // list, `confirmed` for a yes/no, `cancelled` when the user dismissed it.
            Action::AnswerChoice { id, answer } => {
                let answer = match answer {
                    ChoiceAnswer::Option(value) => UiAnswer::Value(value),
                    ChoiceAnswer::Confirmed(confirmed) => UiAnswer::Confirmed(confirmed),
                    ChoiceAnswer::Cancelled => UiAnswer::Cancelled,
                };
                self.send_command(idx, Command::ExtensionUi { id, answer });
            }
            // A text dialog's answer takes the `UiAnswer` path itself: `value` for the text Enter
            // submitted, `cancelled` for the Esc that dismissed it.
            Action::AnswerText { id, value } => {
                self.send_command(
                    idx,
                    Command::ExtensionUi {
                        id,
                        answer: UiAnswer::text(value),
                    },
                );
            }
            // A `custom_request`'s answer takes the same `UiAnswer` path as a text dialog's: the JSON is the
            // `value` pi hands the extension, and a cancel is the cancel every other dialog sends.
            Action::AnswerQuestionnaire { id, value } => {
                self.send_command(
                    idx,
                    Command::ExtensionUi {
                        id,
                        answer: UiAnswer::text(value),
                    },
                );
            }
            Action::ForkOnHost { from_end, prompt } => self.fork_on_host(idx, from_end, prompt),
            Action::ReadTree => self.read_tree(idx),
            Action::NavigateTree {
                entry_id,
                summarize,
                instructions,
                editor_text,
            } => self.navigate_tree(idx, entry_id, summarize, instructions, editor_text),
            // `/resume`'s pick: the tab takes that session, and the host follows it to the pi file the
            // session records. Loading reads the whole file, so it happens off this thread.
            Action::SwitchSession(id) => self.open_session(id),
            Action::DeleteSession(source) => self.delete_session(source),
            Action::RenameSession(source, name) => self.rename_session(source, name),
            // `/resume`'s other pick: pi's own file, which only the host can read.
            Action::OpenHostSession(path) => self.open_host_session(path),
            // `/new`: the client has already blanked the tab; pi replaces its session object in step.
            Action::NewSession => self.send_command(idx, Command::NewSession),
            Action::ChangeModel(spec) => self.change_model(spec),
            // The level is the tab's own intent, which the bar and the session file read, and pi's next
            // model call runs with it. The host clamps to what the model honours; the window and the chord
            // only offer levels it honours, so what is sent is what comes back.
            Action::SetThinkingLevel(level) => {
                let wire = level.wire_name().unwrap_or_default().to_string();
                let app = &mut self.sessions[idx].app;
                app.state.set_thinking(level);
                let shown = app.state.thinking;
                app.flash(format!("Thinking level: {shown}"));
                self.send_command(idx, Command::SetThinkingLevel { level: wire });
            }
            Action::AssignTier(spec, tier) => self.set_tier(&spec, Some(tier)),
            Action::UnassignTier(spec, _tier) => self.set_tier(&spec, None),
            // `/compact` is one RPC command on the host's own history.
            Action::Compact(instructions) => {
                self.send_command(idx, Command::Compact { instructions });
            }
            // The read-only switch is the host's `/readonly` extension command. It goes straight to the
            // driver, not through the queue: pi runs an extension command before a turn starts and answers
            // `handled`, so no queue event would ever take the entry back out.
            Action::ToggleReadOnly => self.send_command(
                idx,
                Command::Prompt {
                    text: crate::app::readonly::READ_ONLY_COMMAND.to_string(),
                    images: Vec::new(),
                    delivery: Delivery::Start,
                },
            ),
            Action::ShellCommand {
                id,
                command,
                visible,
            } => {
                let rt = &mut self.sessions[idx];
                let (trigger, cancel) = CancelToken::new();
                rt.app.shell.add_trigger(trigger);
                // `[ui].shell` from the config `lib::run` loaded at startup: the one setting a `!` line
                // needed and the loader did not keep.
                spawn_shell(
                    command,
                    id,
                    visible,
                    rt.shell_tx.clone(),
                    cancel,
                    rt.app.ui_config.shell.clone(),
                );
            }
            Action::OpenUrl(url) => {
                spawn_blocking(move || {
                    if let Err(e) = open::that_detached(&url) {
                        warn!(error = %e, url, "failed to open browser");
                    }
                });
            }
            Action::EditInputInEditor => {
                let current_text = self.sessions[idx].app.input_box.buffer.value();
                let result = {
                    let _pause = self.input.pause();
                    terminal::edit_temp_content(current_text, self.terminal)
                };
                self.focus.on_resume();
                match result {
                    Ok(edited) if edited == current_text => {}
                    Ok(edited) => self.sessions[idx].app.input_box.rewrite_input(&edited),
                    Err(e) => self.sessions[idx].app.flash(e),
                }
            }
            Action::Suspend => {
                self.clear_program_status();
                let _pause = self.input.pause();
                terminal::suspend(self.terminal);
                self.focus.on_resume();
            }
            Action::ManualExit => self.sessions[idx].notifications.on_manual_exit(),
        }
    }

    /// A pick from the model picker. pi applies it with `set_model` — the driver's command — and the
    /// client moves the tab in step so the bar, the session file and the next picker all agree.
    fn change_model(&mut self, spec: String) {
        let Some(model) = self
            .ctx
            .available_models
            .load()
            .as_ref()
            .and_then(|list| list.find(&spec).cloned())
        else {
            // Nothing has told the client what this spec is: the catalogue arrives with the host's
            // `get_available_models`, and a pick made before it lands has nothing to draw.
            self.focused_app()
                .flash(format!("unknown model: {spec} (no model list yet)"));
            return;
        };
        self.apply_model(self.focused, &model);
        if let Some((provider, model_id)) = Model::split_spec(&spec) {
            self.send_command(
                self.focused,
                Command::SetModel {
                    provider: provider.to_string(),
                    model_id: model_id.to_string(),
                },
            );
        }
        self.ctx.picker_memory.record_recent(&spec, &self.ctx.model_policy);
        self.ctx.storage_writer.persist(move |dir| {
            persist_model(dir, &spec);
            push_recent(dir, &spec);
        });
    }

    /// A model's role in the client's own picker. pi has no tiers on the wire, so this is memory only until
    /// the client's config has a table to keep it in: the assignment lives on the tab, keyed by spec, and
    /// the picker reads it back from there.
    fn set_tier(&mut self, spec: &str, tier: Option<ModelTier>) {
        let assignments = &mut self.focused_app().state.tier_assignments;
        match tier {
            Some(tier) => assignments.insert(spec.to_owned(), tier),
            None => assignments.remove(spec),
        };
    }

    async fn shutdown(mut self) -> ShutdownReport {
        let started = Instant::now();
        let mut phase_start = started;
        let mut lap = || {
            let elapsed = phase_start.elapsed().as_millis() as u64;
            phase_start = Instant::now();
            elapsed
        };
        let exit = self.sessions[self.focused].app.exit_request.clone();
        if !self.sessions[self.focused].app.exits_on_done() {
            self.clear_program_status();
        }
        let session_end_ms = lap();
        let mut tabs = Vec::with_capacity(self.sessions.len());
        let mut agent_tasks = Vec::with_capacity(self.sessions.len());
        for rt in self.sessions.drain(..) {
            let SessionRuntime {
                mut app, handles, ..
            } = rt;
            app.checkpoint_now();
            // `app` drops at the end of this iteration, closing the channels the driver's task will wait on,
            // so `join_all` can finish.
            tabs.push(OpenSession {
                session: Arc::unwrap_or_clone(app.state.session),
                claim: app.state.claim,
            });
            agent_tasks.push(handles.into_task());
        }
        let save_sessions_ms = lap();
        crate::driver::join_all(agent_tasks, AGENT_SHUTDOWN_TIMEOUT).await;
        let join_agents_ms = lap();
        let unsaved = match Arc::try_unwrap(self.ctx.storage_writer) {
            Ok(writer) => writer.shutdown(AGENT_SHUTDOWN_TIMEOUT).await,
            Err(_) => {
                warn!("storage writer has outstanding references, skipping graceful shutdown");
                Vec::new()
            }
        };
        self.stored_writes.close();
        if timeout(AGENT_SHUTDOWN_TIMEOUT, self.stored_writes.wait())
            .await
            .is_err()
        {
            warn!("stored session writes did not finish within {AGENT_SHUTDOWN_TIMEOUT:?}");
        }
        let storage_drain_ms = lap();
        info!(
            session_end_ms,
            save_sessions_ms,
            join_agents_ms,
            storage_drain_ms,
            total_ms = started.elapsed().as_millis() as u64,
            "ui shutdown phases"
        );
        ShutdownReport {
            exit,
            tabs,
            focused: self.focused,
            unsaved,
        }
    }
}

fn scroll_delta(kind: MouseEventKind, lines: u32) -> i32 {
    if kind == MouseEventKind::ScrollUp {
        lines as i32
    } else {
        -(lines as i32)
    }
}
