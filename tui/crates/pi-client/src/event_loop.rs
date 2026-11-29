//! Multi-session supervisor: every session owns an `App` + `AgentHandles` and
//! keeps draining agent events while backgrounded; only the focused session
//! renders and receives input. `SpawnCtx` carries the shared resources needed
//! to spawn session runtimes at any point.
//!
//! The loop is async and selects over every event source at once (terminal
//! input through [`InputReader`], plugin actions, agent events, timers), so
//! it wakes the moment any of them has something and never blocks a worker:
//! it runs under `block_on` on the main thread.

use std::collections::{BTreeMap, VecDeque};
use std::future::{pending, ready};
use std::mem;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use arc_swap::{ArcSwap, ArcSwapOption};
use color_eyre::Result;
use color_eyre::eyre::{Context, eyre};

use crossterm::event::{
    Event, KeyEventKind, MouseButton, MouseEvent as CtMouseEvent, MouseEventKind,
};
use futures::future::{LocalBoxFuture, select_all};
use pi_agent::agent::SessionExport;
use pi_agent::command::CustomCommand;
use pi_agent::permissions::PermissionManager;
use pi_agent::session::Resumed;
use pi_agent::{
    AgentConfig, AgentEvent, CancelToken, CompactReason, Envelope, HostPrompt, McpCommand,
    McpConfigErrors, McpHandle, SessionMailbox, Transcript, UiWaker, mcp,
};
use pi_config::project::TrustState;
use pi_config::{ModelPolicy, ProjectConfig, UiConfig};
use pi_providers::Timeouts;
use pi_providers::model_registry;
use pi_providers::models_cache::{ModelList, fetch_all_models_cached};
use pi_providers::provider::{Provider, from_model};
use pi_providers::{Message, Model, ModelTier};
use pi_storage::StateDir;
use pi_storage::blocking;
use pi_storage::id::{MakiId, MakiIdParseError, SessionRef};
use pi_storage::model::{persist_model, push_recent, read_expanded_providers, read_recents};
use pi_storage::sessions::normalize_title;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::Notify;
use tokio::task::coop::unconstrained;
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::timeout;
use tokio_util::task::{AbortOnDropHandle, TaskTracker};
use tracing::{info, warn};

use crate::agent::model_slots::Landed;
use crate::agent::{
    AgentDeps, AgentHandles, ModelSlot, ModelSlots, Respawn,
    shared_queue::{Compaction, QueueItem, QueuedInput},
};
use crate::app::shell::{ShellEvent, spawn_shell};
use crate::app::tasks::TaskWatch;
use crate::app::{App, Msg, Notification, turn_response};
use crate::appearance::{self, Background};
use crate::color_compat;
use crate::components::input::Submission;
use crate::components::keybindings::key;
use crate::components::model_picker::PickerMemory;
use crate::components::usage_modal::UsageFetchState;
use crate::components::{Action, ExitRequest};
use crate::decor_worker;
use crate::input::InputReader;
use crate::present::{Caret, present};
use crate::repaint::{Dirty, IDLE_POLL};
use crate::{AppSession, OpenSession};

use crate::storage_writer::StorageWriter;
use crate::terminal::{self, BlockedKind, ProgramState, ProgramStatusReporter, cursor_style};

/// Max events handled per frame so a flood cannot starve rendering.
const DRAIN_BUDGET: usize = 256;
const AGENT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);
const DELETE_FOCUSED_ERR: &str = "cannot delete the focused session";
const NOT_LIVE_ERR: &str = "session not live";
const UNKNOWN_MODE_ERR: &str = "unknown mode; expected \"build\" or \"plan\"";
const FORKED_MSG: &str = "Forked, {key} to switch back";
const CWD_GONE_FLASH: &str = "current directory no longer exists. /cd to move elsewhere";
/// A `/reload` cannot ask the terminal: its input reader owns the tty.
const RESTART_FOR_BACKGROUND: &str =
    "ui.theme: restart Maki to detect the terminal background, using dark until then";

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
    /// A result that settled but no run drained yet lives only in its
    /// session's mailbox. `/reload` carries these over so the next generation
    /// finds it there instead of reporting the work lost.
    pub mailboxes: Vec<SessionMailbox>,
}

pub struct EventLoopParams {
    pub model: Model,
    pub needs_login: bool,
    pub commands: Vec<CustomCommand>,
    pub sessions: Vec<OpenSession>,
    pub focused: usize,
    pub startup_warnings: Vec<String>,
    pub startup_notice: Option<String>,
    /// Shown in a popup that stays up until dismissed, not a flash.
    pub startup_alert: Option<String>,
    pub storage: StateDir,
    pub config: AgentConfig,
    pub ui_config: UiConfig,
    pub input_history_size: usize,
    /// Caps stderr.log, where the TUI sends fd 2.
    pub max_log_bytes: u64,
    pub permissions: Arc<PermissionManager>,
    pub timeouts: Timeouts,
    pub exit_on_done: bool,
    /// How long `exit_on_done` waits for background work, `None` for not at all.
    pub background_wait: Option<Duration>,
    pub model_policy: Arc<ModelPolicy>,
    pub project_config: ProjectConfig,
    /// What `/trust` would grant and what the `[restricted]` indicator reports.
    pub trust: TrustState,
    /// The mailboxes the generation before handed over, held until this one
    /// registered its own.
    pub handed_over: Vec<SessionMailbox>,
    pub host_prompt: HostPrompt,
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

fn prepend_preamble(preamble: &mut Vec<Message>, mut leading: Vec<Message>) {
    leading.append(preamble);
    *preamble = leading;
}

fn is_current_top_level(current_run_id: u64, envelope: &Envelope) -> bool {
    envelope.run_id == current_run_id && envelope.subagent.is_none()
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
        _ => BlockedKind::Permission,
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

struct SessionRuntime {
    app: App,
    handles: AgentHandles,
    shell_tx: UnboundedSender<ShellEvent>,
    shell_rx: UnboundedReceiver<ShellEvent>,
    last_status: SessionStatus,
    last_title: String,
    last_tasks: TaskWatch,
    notifications: RunNotificationState,
    /// This session's model and provider, one cell per runtime and never
    /// shared. The agent loop reads it at the start of every turn, and a
    /// background tab must not get dragged onto the model another tab just
    /// picked. Only `apply_model` writes it, on the UI thread.
    slot: Arc<ArcSwap<ModelSlot>>,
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

    /// New work cancels an `exit_on_done` exit still waiting on its drain.
    fn reset_run_notifications(&mut self) {
        if self.notifications.waiting_for_drain() {
            self.app.clear_exit_request();
        }
        self.notifications.reset();
    }
}

/// Everything needed to bring up a new session runtime after startup.
struct SpawnCtx {
    storage: StateDir,
    config: AgentConfig,
    ui_config: UiConfig,
    input_history_size: usize,
    /// Prototype only: every runtime forks its own manager so session rules
    /// stay per-session. `App::new` then restates the fork from the session's
    /// meta, so a toggle the prototype never heard about still holds.
    permissions: Arc<PermissionManager>,
    timeouts: Timeouts,
    custom_commands: Arc<[CustomCommand]>,
    mcp_handle: Option<McpHandle>,
    mcp_config_errors: McpConfigErrors,
    available_models: Arc<ArcSwapOption<ModelList>>,
    picker_memory: Arc<PickerMemory>,
    storage_writer: Arc<StorageWriter>,
    model_policy: Arc<ModelPolicy>,
    trust: TrustState,
    host_prompt: Arc<HostPrompt>,
}

impl SpawnCtx {
    fn spawn_runtime(&self, open: OpenSession, slot: Arc<ModelSlot>) -> SessionRuntime {
        let session = &open.session;
        let resumed = !session.messages().is_empty();
        let permissions = Arc::new(self.permissions.fork());
        let cell = Arc::new(ArcSwap::from(Arc::clone(&slot)));
        let handles = AgentHandles::spawn(
            &cell,
            Resumed {
                id: SessionRef::from(session.id),
                history: session.messages().to_vec(),
                context_size: session.meta.context_size,
                frame: session.frame().cloned(),
                // The tab owns the session and persists it through
                // `StorageWriter`, so the agent only gets the transcript and
                // the frame it was sent under.
                session: None,
            },
            self.config.clone(),
            self.ui_config.tool_output_lines,
            &permissions,
            AgentDeps {
                mcp_handle: self.mcp_handle.clone(),
                mcp_config_errors: self.mcp_config_errors.clone(),
                timeouts: self.timeouts,
                model_policy: Arc::clone(&self.model_policy),
                host_prompt: Arc::clone(&self.host_prompt),
            },
        );
        let mut app = App::new(
            &slot.model,
            open,
            self.storage.clone(),
            Arc::clone(&self.available_models),
            Arc::clone(&self.picker_memory),
            handles.mcp_reader(),
            Arc::clone(&self.storage_writer),
            self.ui_config.clone(),
            self.input_history_size,
            permissions,
            Arc::clone(&self.custom_commands),
        );
        app.trust = self.trust.clone();
        handles.apply_to_app(&mut app);
        if resumed {
            app.restore_resumed_session();
        }
        let (shell_tx, shell_rx) = unbounded_channel::<ShellEvent>();
        let last_title = app.state.session.title.clone();
        SessionRuntime {
            app,
            handles,
            shell_tx,
            shell_rx,
            last_status: SessionStatus::Idle,
            last_title,
            last_tasks: TaskWatch::default(),
            notifications: RunNotificationState::default(),
            slot: cell,
        }
    }
}

pub(crate) struct EventLoop<'t> {
    terminal: &'t mut ratatui::DefaultTerminal,
    sessions: Vec<SessionRuntime>,
    focused: usize,
    /// The `(session, task)` pair whose transcript was on screen last frame.
    last_focus: Option<(MakiId, Arc<str>)>,
    focus: Focus,
    notifier: Option<terminal::TerminalNotifier>,
    program_status: Option<ProgramStatusReporter>,
    ctx: SpawnCtx,
    slots: ModelSlots,
    input: InputReader,
    warn_rx: UnboundedReceiver<String>,
    warn_tx: UnboundedSender<String>,
    models_fetched: Arc<Notify>,
    /// Picks waiting for a slot [`ModelSlots`] is building.
    waiting: SlotWaiters,
    /// Writes to sessions no tab has open, which shutdown waits for like it
    /// waits for the storage writer.
    stored_writes: TaskTracker,
    /// Whether the cwd was gone last frame, so the flash shows once per loss.
    cwd_lost: bool,
    _model_fetch_task: AbortOnDropHandle<()>,
}

/// A model picked for the tab focused at the time.
struct Pick {
    /// The tab's slot cell, which stays the same when `/new` gives the tab
    /// another session while the build is out.
    tab: Weak<ArcSwap<ModelSlot>>,
    origin: PickOrigin,
}

/// Who hears how a pick went.
enum PickOrigin {
    /// The model picker or a login, which flash a failure.
    Picker,
}

/// What a slot is wanted for.
enum Wanted {
    Pick(Pick),
}

struct Waiter {
    spec: String,
    built: Option<Result<Arc<ModelSlot>, String>>,
    wanted: Wanted,
}

/// Everything waiting for a slot, in the order it asked. A session comes up
/// as soon as its slot is there. A pick also waits for the picks made before
/// it, so they apply in order and the last one wins.
#[derive(Default)]
struct SlotWaiters(VecDeque<Waiter>);

impl SlotWaiters {
    fn push(&mut self, slots: &mut ModelSlots, spec: String, wanted: Wanted) {
        let built = slots.get(&spec).map(Ok);
        if built.is_none() {
            slots.request(&spec);
        }
        self.0.push_back(Waiter {
            spec,
            built,
            wanted,
        });
    }

    fn landed(&mut self, spec: &str, built: &Result<Arc<ModelSlot>, String>) {
        for waiter in self.0.iter_mut().filter(|waiter| waiter.spec == spec) {
            waiter.built.get_or_insert_with(|| built.clone());
        }
    }

    /// After an invalidate nothing a waiter holds is current, so each asks
    /// again.
    fn restart(&mut self, slots: &mut ModelSlots) {
        for waiter in &mut self.0 {
            waiter.built = None;
            slots.request(&waiter.spec);
        }
    }

    fn take_ready(&mut self) -> Vec<(Waiter, Result<Arc<ModelSlot>, String>)> {
        let mut ready = Vec::new();
        let mut pick_ahead = false;
        for mut waiter in mem::take(&mut self.0) {
            let is_pick = matches!(waiter.wanted, Wanted::Pick(_));
            match waiter.built.take_if(|_| !(is_pick && pick_ahead)) {
                Some(built) => ready.push((waiter, built)),
                None => {
                    pick_ahead |= is_pick;
                    self.0.push_back(waiter);
                }
            }
        }
        ready
    }

    /// The spec `tab` ends up on once its picks have settled: the last one
    /// made for it.
    fn pending_pick(&self, tab: &Arc<ArcSwap<ModelSlot>>) -> Option<&str> {
        let tab = Arc::downgrade(tab);
        self.0
            .iter()
            .rfind(|waiter| matches!(&waiter.wanted, Wanted::Pick(pick) if Weak::ptr_eq(&pick.tab, &tab)))
            .map(|waiter| waiter.spec.as_str())
    }
}

/// One item from any of the event loop's sources; `None` from `next_wake`
/// means the wait timed out (animation/idle tick).
enum Wake {
    Input(Event),
    InputGone,
    /// Nothing to handle. The tick takes in what the worker finished for the
    /// chat input.
    Decor,
    Agent(usize, Box<pi_agent::Envelope>),
    Shell(usize, ShellEvent),
    Warn(String),
    ModelsDiscovered,
    SlotBuilt(Landed),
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

/// What a task answered, `None` when it panicked, or never, when none is
/// running. Cleared only once it answered, like [`pack_done`].
async fn answered<T>(task: &mut Option<AbortOnDropHandle<T>>) -> Option<T> {
    let Some(handle) = task else {
        return pending().await;
    };
    let answer = handle.await.ok();
    *task = None;
    answer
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

struct BackgroundModels {
    available: Arc<ArcSwapOption<ModelList>>,
    warn_rx: UnboundedReceiver<String>,
    warn_tx: UnboundedSender<String>,
    models_fetched: Arc<Notify>,
    task: AbortOnDropHandle<()>,
}

/// The one way discovery starts, so startup and `/models refresh` cannot drift
/// apart. It only reports that it finished and leaves rebuilding to the UI
/// thread, over a `Notify` so the loop wakes on it instead of noticing at the
/// next tick. It keeps one permit, which collapses overlapping fetches into a
/// single rebuild.
fn fetch_models(
    available: Arc<ArcSwapOption<ModelList>>,
    policy: Arc<ModelPolicy>,
    warn_tx: UnboundedSender<String>,
    models_fetched: Arc<Notify>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        fetch_all_models_cached(&policy, |list, warning| {
            if let Some(warning) = warning {
                let _ = warn_tx.send(warning);
            }
            available.store(Some(Arc::new(list)));
        })
        .await;
        models_fetched.notify_one();
    })
}

fn spawn_model_fetch(policy: Arc<ModelPolicy>) -> BackgroundModels {
    let available: Arc<ArcSwapOption<ModelList>> = Arc::new(ArcSwapOption::empty());
    let (warn_tx, warn_rx) = unbounded_channel::<String>();
    let models_fetched = Arc::new(Notify::new());
    let task = AbortOnDropHandle::new(fetch_models(
        Arc::clone(&available),
        policy,
        warn_tx.clone(),
        Arc::clone(&models_fetched),
    ));
    BackgroundModels {
        available,
        warn_rx,
        warn_tx,
        models_fetched,
        task,
    }
}

impl<'t> EventLoop<'t> {
    pub(crate) async fn new(
        terminal: &'t mut ratatui::DefaultTerminal,
        params: EventLoopParams,
    ) -> Result<Self> {
        let EventLoopParams {
            mut model,
            needs_login,
            commands,
            sessions,
            focused,
            mut startup_warnings,
            startup_notice,
            startup_alert,
            storage,
            config,
            ui_config,
            input_history_size,
            max_log_bytes: _,
            permissions,
            timeouts,
            exit_on_done,
            background_wait,
            model_policy,
            project_config,
            trust,
            handed_over,
            host_prompt,
        } = params;
        // Apply the config theme before the warmup thread spawns, or warmup
        // could bake the syntax palette from the old theme. It is not
        // persisted, so the user's saved pick survives.
        if let Some(ref pair) = ui_config.theme {
            let background = appearance::background();
            if pair.follows_background() && background.is_none() {
                startup_warnings.push(RESTART_FOR_BACKGROUND.to_owned());
            }
            let name = pair.name(background == Some(Background::Light));
            match crate::theme::load_by_name(name) {
                Ok(theme) => crate::theme::set(theme),
                Err(e) => startup_warnings.push(format!("config ui.theme: {e}")),
            }
        }

        static PROCESS_WARMUP: std::sync::Once = std::sync::Once::new();
        PROCESS_WARMUP.call_once(|| {
            pi_highlight::pool::spawn(crate::highlight::warmup);
            crate::update::spawn_check();
        });

        let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
        let (mcp_handle, mcp_config_errors) = mcp::start(&cwd, project_config).await;

        let provider: Arc<dyn Provider> = if needs_login {
            Arc::from(pi_providers::provider::from_model_fallback(
                &mut model, timeouts,
            ))
        } else {
            Arc::from(from_model(&mut model, timeouts).context("create provider")?)
        };
        let startup_slot = Arc::new(ModelSlot {
            model: model.clone(),
            provider,
        });
        let mut slots = ModelSlots::new(startup_slot, Arc::clone(&model_policy), timeouts);
        let bg = spawn_model_fetch(Arc::clone(&model_policy));
        let storage_writer = Arc::new(StorageWriter::new(storage.clone(), bg.warn_tx.clone()));

        let notifier = terminal::TerminalNotifier::new(ui_config.notifications).await;
        let program_status = ui_config.program_status.then(ProgramStatusReporter::new);
        let recent_models = read_recents(&storage)
            .into_iter()
            .filter(|spec| model_policy.allows(spec))
            .collect();
        let picker_memory = PickerMemory::new(recent_models, read_expanded_providers(&storage));
        let ctx = SpawnCtx {
            storage,
            config,
            ui_config,
            input_history_size,
            permissions,
            timeouts,
            custom_commands: Arc::from(commands),
            mcp_handle,
            mcp_config_errors,
            available_models: bg.available,
            picker_memory: Arc::new(picker_memory),
            storage_writer,
            model_policy,
            trust,
            host_prompt: Arc::new(host_prompt),
        };

        let mut runtimes: Vec<SessionRuntime> = sessions
            .into_iter()
            .map(|open| {
                let (slot, reason) = slots.get_or_fallback(&open.session.model);
                let mut rt = ctx.spawn_runtime(open, slot);
                if let Some(reason) = reason {
                    rt.app.flash(reason);
                }
                rt
            })
            .collect();
        drop(handed_over);
        if runtimes.is_empty() {
            return Err(eyre!("event loop needs at least one session"));
        }
        let focused = focused.min(runtimes.len() - 1);
        let app = &mut runtimes[focused].app;
        if exit_on_done {
            app.exit_when_done(background_wait);
        }
        if needs_login {
            app.flash(crate::app::PROVIDER_LOGIN_HINT_MSG.to_owned());
        }
        if !ctx.mcp_config_errors.is_empty() {
            let msg = format!("MCP config error: {}", ctx.mcp_config_errors);
            app.queue_flash(msg);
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

        Ok(Self {
            terminal,
            sessions: runtimes,
            focused,
            last_focus: None,
            focus: Focus::default(),
            notifier,
            program_status,
            ctx,
            slots,
            input: InputReader::new().context("watch terminal input")?,
            warn_rx: bg.warn_rx,
            warn_tx: bg.warn_tx,
            models_fetched: bg.models_fetched,
            waiting: SlotWaiters::default(),
            stored_writes: TaskTracker::new(),
            cwd_lost: false,
            _model_fetch_task: bg.task,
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
                style: app.cursor_style().map(cursor_style),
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
            self.checkpoint_all();
            for rt in &self.sessions {
                rt.handles.publish_chat_settings(&rt.app);
            }
            if dirty.take()
                && let Err(e) = self.paint()
            {
                break Err(e);
            }

            if let Some(i) = self.sessions.iter().position(|rt| {
                rt.app.exit_request != ExitRequest::None
                    && !rt.notifications.waiting_for_drain()
                    && !rt.app.awaits_background(Instant::now())
            }) {
                // A result settling since the drain above both clears its
                // receipt and wakes the session, so the wake is claimed after
                // the read: its run goes first, and that run's drain exits.
                if self.sessions[i].app.exits_on_done() {
                    dirty |= self.start_woken_runs();
                }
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
            Some(warning) = self.warn_rx.recv() => Wake::Warn(warning),
            Some(landed) = self.slots.next_built() => Wake::SlotBuilt(landed),
            () = self.models_fetched.notified() => Wake::ModelsDiscovered,
            wake = session_wake(&mut self.sessions) => wake,
        }
    }

    fn handle_wake(&mut self, wake: Wake) -> Result<()> {
        match wake {
            Wake::Input(ev) => self.handle_input(ev),
            Wake::InputGone => return Err(eyre!("terminal input reader stopped")),
            Wake::Decor => {}
            Wake::Agent(i, envelope) => self.handle_agent(i, envelope),
            Wake::Shell(i, event) => self.sessions[i].app.handle_shell_event(event),
            Wake::Warn(warning) => self.focused_app().flash(warning),
            Wake::ModelsDiscovered => self.rebuild_models(),
            Wake::SlotBuilt(landed) => self.land_slot(landed),
        }
        Ok(())
    }

    /// The one save trigger. A checkpoint writes only on a real change, so
    /// every tool result reaches disk within a frame while an idle session
    /// writes nothing.
    fn checkpoint_all(&mut self) {
        for rt in &mut self.sessions {
            rt.app.checkpoint();
        }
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

    /// Only the focused session is drawn, so only it can owe a frame; focusing
    /// another is an event, and events always repaint. The rest get
    /// [`App::tick_background`].
    fn tick(&mut self) -> Dirty {
        let mut dirty = self.watch_cwd();
        // A quit ends the whole process, so each session's double press
        // counts the background tasks of all of them.
        let running: usize = self
            .sessions
            .iter()
            .map(|rt| rt.app.running_background_tasks().count())
            .sum();
        for rt in &mut self.sessions {
            rt.app.background_elsewhere = running - rt.app.running_background_tasks().count();
        }
        for (i, rt) in self.sessions.iter_mut().enumerate() {
            if i == self.focused {
                dirty |= rt.app.tick();
            } else {
                rt.app.tick_background();
            }
        }
        // A plan form row outlives the key press that picked it: its handler
        // runs on the Lua thread, and the built-in outcome the row kept
        // follows only once that answers.
        for i in 0..self.sessions.len() {
            let actions = std::mem::take(&mut self.sessions[i].app.pending_actions);
            self.dispatch(i, actions);
        }
        dirty
    }

    fn handle_agent(&mut self, idx: usize, envelope: Box<pi_agent::Envelope>) {
        let rt = &mut self.sessions[idx];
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

        dirty |= self.start_woken_runs();
        for rt in &mut self.sessions {
            rt.app.settle_stranded_parts();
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
        let Some(reporter) = &mut self.program_status else {
            return;
        };
        let focused = self.focused;
        let candidates = self.sessions.iter().enumerate().map(|(i, rt)| {
            let (state, msg) = rt.program_state();
            (
                state,
                i == focused,
                (rt.app.state.session.title.as_str(), msg),
            )
        });
        let Some((state, (title, msg))) = select_program_status(candidates) else {
            return;
        };
        if let Err(error) = reporter.report(state, title, msg.as_deref()) {
            warn!(%error, "program status reporting disabled after write failure");
            self.program_status = None;
        }
    }

    fn start_woken_runs(&mut self) -> Dirty {
        let mut dirty = Dirty::NO;
        for index in 0..self.sessions.len() {
            if let Some(request) = self.sessions[index].app.take_requested_compact() {
                self.sessions[index].app.mark_compacting();
                self.queue_compact(index, request.instructions, CompactReason::Requested);
                dirty = Dirty::YES;
            }
            let actions = self.sessions[index].app.start_woken_run();
            dirty |= Dirty::from(!actions.is_empty());
            self.dispatch(index, actions);
        }
        dirty
    }

    /// Pushes a compaction to the queue, so a mid-run request lands at the
    /// run's next boundary instead of racing its history.
    fn queue_compact(&mut self, idx: usize, instructions: Option<String>, reason: CompactReason) {
        let rt = &mut self.sessions[idx];
        rt.reset_run_notifications();
        rt.handles.queue.push(QueueItem::Compact(Compaction {
            run_id: rt.app.run_id,
            instructions,
            reason,
            workflow: rt.app.state.workflow,
        }));
    }

    /// `List` replies from a background task (the scan can be slow); every
    /// other request is answered synchronously by the event loop, which owns
    /// the live runtimes.
    /// The single place that removes a runtime: keeps `focused` pointing at
    /// the same session afterwards. The focused runtime itself is never
    /// removable, so `sessions` stays non-empty.
    fn remove_runtime(&mut self, idx: usize) -> SessionRuntime {
        debug_assert_ne!(idx, self.focused);
        let rt = self.sessions.remove(idx);
        if idx < self.focused {
            self.focused -= 1;
        }
        rt
    }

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

    fn push_runtime(&mut self, rt: SessionRuntime) -> usize {
        self.sessions.push(rt);
        self.sessions.len() - 1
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

    /// The only writer of a runtime's model, so the cell the agent reads, the
    /// app that draws and persists it and the per provider usage panel all move
    /// together. Spread over callers, one of them always forgets a piece.
    fn apply_model(&mut self, idx: usize, slot: Arc<ModelSlot>) {
        let rt = &mut self.sessions[idx];
        rt.app.state.update_model(&slot.model);
        rt.app.usage_slot.store(None);
        rt.slot.store(slot);
    }

    /// Discovery landed or a provider was re-authenticated. Invalidating alone
    /// would leave the tabs on stale providers, so every session's spec builds
    /// again, one build per spec, and [`Self::land_slot`] moves the tabs over.
    fn rebuild_models(&mut self) {
        self.slots.invalidate();
        for rt in &self.sessions {
            self.slots.request(&rt.app.state.model.spec());
        }
        self.waiting.restart(&mut self.slots);
    }

    fn respawn_agent(&mut self, idx: usize, history: Vec<Message>, reason: Respawn) {
        let rt = &mut self.sessions[idx];
        rt.reset_run_notifications();
        rt.handles.respawn(
            history,
            &rt.slot,
            self.ctx.config.clone(),
            self.ctx.ui_config.tool_output_lines,
            &mut rt.app,
            reason,
        );
    }

    /// The fork runs on the model of the session it came from, whose slot is
    /// already built.
    fn open_fork(&mut self, idx: usize, open: OpenSession) {
        let slot = self.sessions[idx].slot.load_full();
        let fork = self.push_runtime(self.ctx.spawn_runtime(open, slot));
        self.set_focused(fork);
        let id = self.sessions[self.focused].id();
        pi_otel::emit::session_started(pi_otel::emit::START_FRESH, Some(&id.to_string()));
        self.focused_app()
            .flash(FORKED_MSG.replace("{key}", key::SESSIONS.label));
    }

    fn handle_action(&mut self, idx: usize, action: Action) {
        match action {
            Action::SendMessage(input) => {
                let rt = &mut self.sessions[idx];
                rt.reset_run_notifications();
                let mut input = *input;
                prepend_preamble(&mut input.preamble, rt.app.shell.drain_results());
                let run_id = rt.app.run_id;
                rt.handles.queue.push(QueueItem::Message(QueuedInput {
                    text: input.message.clone(),
                    input,
                    run_id,
                    displayed: true,
                }));
            }
            Action::CancelAgent { run_id } => {
                let rt = &mut self.sessions[idx];
                rt.notifications.reset();
                rt.handles.cancel_run(run_id);
            }
            Action::CancelSubagent { tool_use_id } => {
                self.sessions[idx]
                    .handles
                    .cancel_subagent(tool_use_id.clone());
            }
            Action::RestartAgent(history) => self.respawn_agent(idx, history, Respawn::Restart),
            Action::OpenFork(open) => self.open_fork(idx, *open),
            Action::ChangeModel(spec) => self.change_model(spec, PickOrigin::Picker),
            Action::RefreshProvider { slug } => self.refresh_provider(slug),
            Action::AssignTier(spec, tier) => {
                self.persist_tiers(model_registry::set(spec, tier));
            }
            Action::UnassignTier(spec, tier) => {
                self.persist_tiers(model_registry::unset(&spec, tier));
            }
            Action::Compact(instructions) => {
                self.queue_compact(idx, instructions, CompactReason::Manual);
            }
            Action::ToggleMcp(server_name, enabled) => {
                self.sessions[idx].handles.send_mcp(McpCommand::Toggle {
                    server: server_name,
                    enabled,
                });
            }
            Action::ShellCommand {
                id,
                command,
                visible,
            } => {
                let rt = &mut self.sessions[idx];
                let (trigger, cancel) = CancelToken::new();
                rt.app.shell.add_trigger(trigger);
                spawn_shell(
                    command,
                    id,
                    visible,
                    rt.shell_tx.clone(),
                    cancel,
                    self.ctx.config.clone(),
                );
            }
            Action::OpenEditor(path) => {
                self.open_editor(idx, &path);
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
            Action::Btw(question) => {
                let slot = self.sessions[idx].slot.load_full();
                self.sessions[idx].app.start_btw(
                    question,
                    Arc::clone(&slot.provider),
                    slot.model.clone(),
                );
            }
            Action::Suspend => {
                self.clear_program_status();
                let _pause = self.input.pause();
                terminal::suspend(self.terminal);
                self.focus.on_resume();
            }
            Action::RefreshModels => self.refresh_models(),
            Action::RefreshUsage => self.refresh_usage(),
            Action::ManualExit => self.sessions[idx].notifications.on_manual_exit(),
        }
    }

    fn wait_for_slot(&mut self, spec: String, wanted: Wanted) {
        self.waiting.push(&mut self.slots, spec, wanted);
        self.settle_waiters();
    }

    /// A slot that landed goes to whoever waits for it and to every tab on
    /// its spec, which is how a rebuild reaches them. A tab that picked
    /// another model in the meantime is on another spec and stays.
    fn land_slot(&mut self, landed: Landed) {
        let Some((spec, built)) = self.slots.land(landed) else {
            return;
        };
        let on_spec = |rt: &SessionRuntime| rt.app.state.model.spec() == spec;
        match &built {
            Ok(slot) => {
                for idx in 0..self.sessions.len() {
                    let rt = &self.sessions[idx];
                    if on_spec(rt) && !Arc::ptr_eq(&rt.slot.load(), slot) {
                        self.apply_model(idx, Arc::clone(slot));
                    }
                }
            }
            Err(error) if self.sessions.iter().any(on_spec) => {
                warn!(%spec, %error, "keeping the previous model");
            }
            Err(_) => {}
        }
        self.waiting.landed(&spec, &built);
        self.settle_waiters();
    }

    fn settle_waiters(&mut self) {
        for (Waiter { spec, wanted, .. }, built) in self.waiting.take_ready() {
            match (wanted, built) {
                (Wanted::Pick(pick), Ok(slot)) => self.apply_pick(pick, spec, slot),
                (Wanted::Pick(pick), Err(error)) => self.refuse_pick(pick.origin, error),
            }
        }
        for rt in &mut self.sessions {
            rt.app.picking = self.waiting.pending_pick(&rt.slot).map(str::to_owned);
        }
    }

    fn change_model(&mut self, spec: String, origin: PickOrigin) {
        let tab = Arc::downgrade(&self.sessions[self.focused].slot);
        self.wait_for_slot(spec, Wanted::Pick(Pick { tab, origin }));
    }

    /// The one explicit pick, which is why it alone writes the last-used file.
    /// Opening an old session must not change what the next `maki` starts on.
    fn apply_pick(&mut self, pick: Pick, spec: String, slot: Arc<ModelSlot>) {
        let Some(idx) = self
            .sessions
            .iter()
            .position(|rt| Weak::ptr_eq(&Arc::downgrade(&rt.slot), &pick.tab))
        else {
            return self.refuse_pick(pick.origin, NOT_LIVE_ERR.to_owned());
        };
        let picked = slot.model.spec();
        self.apply_model(idx, slot);
        self.ctx
            .picker_memory
            .record_recent(&spec, &self.ctx.model_policy);
        self.ctx.storage_writer.persist(move |dir| {
            persist_model(dir, &picked);
            push_recent(dir, &spec);
        });
    }

    fn refuse_pick(&mut self, origin: PickOrigin, error: String) {
        match origin {
            PickOrigin::Picker => self.focused_app().flash(error),
        }
    }

    fn refresh_models(&self) {
        fetch_models(
            Arc::clone(&self.ctx.available_models),
            Arc::clone(&self.ctx.model_policy),
            self.warn_tx.clone(),
            Arc::clone(&self.models_fetched),
        );
    }

    fn refresh_usage(&mut self) {
        let rt = &self.sessions[self.focused];
        let provider = Arc::clone(&rt.slot.load().provider);
        let slot = Arc::clone(&rt.app.usage_slot);
        slot.store(Some(Arc::new(UsageFetchState::Loading)));
        tokio::spawn(async move {
            let state = match provider.fetch_usage().await {
                Ok(Some(usage)) => UsageFetchState::Ready(usage),
                Ok(None) => UsageFetchState::Unsupported,
                Err(e) => UsageFetchState::Error(e.user_message()),
            };
            slot.store(Some(Arc::new(state)));
        });
    }

    /// Re-login rebuilds the provider for every tab on it, not just the focused
    /// one. A tab the user has not looked at would otherwise keep using the
    /// credentials that just failed.
    fn refresh_provider(&mut self, slug: String) {
        if self
            .sessions
            .iter()
            .any(|rt| *rt.app.state.model.provider == *slug)
        {
            self.rebuild_models();
        } else if let Some(default_model) =
            pi_config::providers::builtin_provider(&slug).and_then(|b| b.default_model)
        {
            self.change_model(default_model.to_owned(), PickOrigin::Picker);
        }
    }

    fn persist_tiers(&self, overrides: BTreeMap<ModelTier, String>) {
        self.ctx
            .storage_writer
            .persist(move |dir| model_registry::persist_overrides(dir, &overrides));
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
        if let Some(ref h) = self.ctx.mcp_handle {
            mcp::kill_process_groups(&h.reader().load().pids);
        }
        for rt in &self.sessions {
            rt.handles.cancel_all();
        }
        let kill_mcp_ms = lap();
        let mut tabs = Vec::with_capacity(self.sessions.len());
        let mut mailboxes = Vec::with_capacity(self.sessions.len());
        let mut agent_tasks = Vec::with_capacity(self.sessions.len());
        for rt in self.sessions.drain(..) {
            let SessionRuntime {
                mut app, handles, ..
            } = rt;
            app.checkpoint_now();
            // `app` drops at the end of this iteration, closing the
            // channels the agent loop waits on, so `join_all` can finish.
            tabs.push(OpenSession {
                session: Arc::unwrap_or_clone(app.state.session),
                claim: app.state.claim,
            });
            mailboxes.push(handles.mailbox().clone());
            agent_tasks.push(handles.into_task());
        }
        let save_sessions_ms = lap();
        crate::agent::join_all(agent_tasks, AGENT_SHUTDOWN_TIMEOUT).await;
        let join_agents_ms = lap();
        if let Some(ref h) = self.ctx.mcp_handle {
            h.shutdown().await;
        }
        let mcp_shutdown_ms = lap();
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
            kill_mcp_ms,
            save_sessions_ms,
            join_agents_ms,
            mcp_shutdown_ms,
            storage_drain_ms,
            total_ms = started.elapsed().as_millis() as u64,
            "ui shutdown phases"
        );
        ShutdownReport {
            exit,
            tabs,
            focused: self.focused,
            unsaved,
            mailboxes,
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
