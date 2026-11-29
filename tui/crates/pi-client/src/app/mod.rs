//! Elm-style `update(Msg) -> Vec<Action>`; side effects are dispatched by the caller.
//! Double-esc: first esc flashes a hint, second within `flash_duration` cancels/rewinds.
//! `run_id` invalidates in-flight agent events. It bumps in exactly three
//! places, one per transition: `start_run`, `handle_cancel`, and
//! `AgentHandles::respawn`. Everything else only reads it.

mod agent_events;
mod btw;
mod commands;
mod image_paste;
pub(crate) mod mode;
mod mouse;
mod queue;
mod session;
pub(crate) mod session_state;
pub(crate) mod shell;
pub(crate) mod tasks;
pub(crate) mod typeahead;
pub(crate) mod view;

use std::collections::{HashMap, HashSet};
use std::env;
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

use crate::OpenSession;
use crate::app::tasks::{TaskOutcome, TaskStatus, count_phrase};
use crate::chat::Chat;
use crate::chat::{CANCELLED_TEXT, ERROR_TEXT};
use crate::clipboard::ClipboardState;
use crate::components::alert_modal::AlertModal;
use crate::components::btw_modal::BtwModal;
use crate::components::command::{CommandAction, CommandPalette};
use crate::components::file_picker::{FilePickerModal, FilePickerModalAction};
use crate::components::help_modal::HelpModal;
use crate::components::input::{InputAction, InputBox, Placeholder, Submission};
use crate::components::keybindings::key;
use crate::components::model_picker::{ModelPicker, ModelPickerAction, PickerMemory};
use crate::components::permission_prompt::PermissionPrompt;
use crate::components::rewind_picker::{RewindPicker, RewindPickerAction};
use crate::components::scrollbar;
use crate::components::search_modal::{SearchAction, SearchModal};
use crate::components::status_bar::{Motion, StatusBar};
use crate::components::theme_picker::{ThemePicker, ThemePickerAction};
use crate::components::usage_modal::{UsageFetchState, UsageModal};
use crate::components::{
    Action, DisplayMessage, DisplayRole, ExitRequest, Overlay, RetryInfo, Status, is_ctrl,
};
use crate::repaint::{Cadence, Dirty};
use crate::selection::{SelectionState, SelectionZone, ZoneRegistry};
use crate::text_buffer::{RuleSet, normalize_line_endings};
use arc_swap::ArcSwapOption;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent};
use pi_agent::permissions::{PermissionManager, TaggedAnswer};
use pi_agent::{
    AgentEvent, Envelope, McpConfigErrors, McpSnapshotReader, SessionMailbox, SharedBuf,
    SharedMessages, ToolPart,
};
use pi_config::UiConfig;
use pi_config::project::{self, GatedFile, TrustState};
use crate::components::command::BuiltinAction;
use pi_providers::models_cache::ModelList;
use pi_providers::{ContentBlock, Message, Model, ThinkingConfig};
use pi_storage::StateDir;
use pi_storage::input_history::InputHistory;
use pi_storage::model::{persist_expanded_providers, persist_thinking};
use pi_storage::sessions::StoredThinking;

use crate::storage_writer::StorageWriter;
use ratatui::layout::Position;
use strum::{EnumIter, IntoEnumIterator};
use tokio::sync::oneshot;

pub(crate) use crate::agent::QueuedMessage;
use image_paste::PastedContent;
pub(crate) use mode::{Mode, PlanState, PlanTrigger};
pub(crate) use queue::MessageQueue;
use session::Sent;
pub(crate) use session::session_has_content;
use session_state::SessionState;
use shell::ShellPrefix;
use typeahead::InputMode;

const CANCEL_MSG: &str = "Cancelled.";
const MAIN_CHAT: usize = 0;
const EXIT_WORD: &str = "exit";
const EXIT_COMMAND: &str = "/exit";
const FLASH_CANCEL: &str = "Press esc again to stop...";
const FLASH_REWIND: &str = "Press esc again to rewind...";
// Short, because the flash shares the status bar with the model and cost.
const ESC_ONE_RUNNING: &str = "1 task in background";
const ESC_MANY_RUNNING_SUFFIX: &str = " tasks in background";
const QUIT_ONE_RUNNING: &str = "1 background task stops if you quit again";
const QUIT_MANY_RUNNING_SUFFIX: &str = " background tasks stop if you quit again";
const RELOAD_ONE_RUNNING: &str = "1 background task would stop. /reload! reloads anyway";
const RELOAD_MANY_RUNNING_SUFFIX: &str = " background tasks would stop. /reload! reloads anyway";
const NEW_ONE_RUNNING: &str = "1 background task would stop. /new! starts anyway";
const NEW_MANY_RUNNING_SUFFIX: &str = " background tasks would stop. /new! starts anyway";
const AUTH_EXPIRED_MSG: &str =
    "Token expired. Run `maki auth login` in another terminal, then press Enter to retry.";
const FLASH_NO_PLAN: &str = "No plan file";
/// A provider login is pi's own business: the plugin seam carried the login
/// picker that used to run it from here.
pub(crate) const PROVIDER_LOGIN_HINT_MSG: &str =
    "Log in with pi's own auth, outside this client";
/// The MCP picker died with the plugin seam; the servers themselves are pi's.
const MCP_CONFIG_HINT_MSG: &str = "MCP servers are pi's, and are not listed here";
const FAST_UNSUPPORTED_MSG: &str = "Fast mode needs Anthropic Opus 4.6+ with an API key, or an eligible Codex model with a ChatGPT subscription";
const THINKING_UNSUPPORTED_MSG: &str = "Thinking requires a model that supports it";
const FAST_ON_MSG: &str = "Fast mode: on";
const FAST_PENDING_MSG: &str = "Fast mode: pending model discovery";
const FAST_OFF_MSG: &str = "Fast mode: off";
const WORKFLOW_ON_MSG: &str = "Workflow mode: on";
const WORKFLOW_OFF_MSG: &str = "Workflow mode: off";
const YOLO_ON_MSG: &str = "YOLO mode enabled";
const YOLO_OFF_MSG: &str = "YOLO mode disabled";
const BTW_USAGE_MSG: &str = "Usage: /btw <question>";
const AGENT_BUSY_MSG: &str = "Agent is busy, try again later";
const SHELL_CD_REFUSED_MSG: &str = "Only /cd can change the working directory";
const UNKNOWN_COMMAND_PREFIX: &str = "Unknown command:";
pub(crate) const NOTHING_TO_TRUST_MSG: &str = "nothing to trust in this folder";
pub(crate) const ALREADY_TRUSTED_MSG: &str = "this folder is already trusted";
pub(crate) const TRUSTED_VACANT_MSG: &str =
    "Trusted this folder, project answers are saved from now on";
const TRUSTED_PREFIX: &str = "Trusted this folder: ";

const MISSING_TOOL_COMPLETION: &str = "Tool did not report completion before the turn ended";
const NOTIFICATION_PREVIEW_CHARS: usize = 200;
/// An API error carries the provider's raw response body, sometimes a whole
/// HTML page from a broken proxy, and the bubble stays for the rest of the
/// session. Well above any real error message, small enough to not drown chat.
const ERROR_BUBBLE_MAX_CHARS: usize = 2_000;

/// Depth budget for `maki.api.run_command` chains. Aliases nest a level or two
/// in practice; the cap only exists so a command aliasing itself reports an
/// error instead of ping-ponging with the Lua thread forever.
pub(crate) const MAX_COMMAND_DEPTH: u8 = 8;
pub(crate) const COMMAND_DEPTH_MSG: &str = "slash command nested too deeply (alias cycle?)";


/// Who the keyboard belongs to. The first variant, in declaration order, whose
/// state holds it answers the key, takes the paste and gets the IME caret, see
/// [`App::keyboard_owner`]. Those used to be three hand-kept lists, and they
/// drifted apart. So a new overlay goes in here, where it answers keys, and the
/// compiler points at every `match` that has to place it.
///
/// This is not the paint order: the permission prompt sits in the bottom
/// panel under every modal and picker, yet answers before them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter)]
enum KeyboardOwner {
    /// Drawn above everything else, so it answers keys before anything else.
    Alert,
    /// A tool is blocked on it and it owns the bottom panel, so it goes before
    /// every picker.
    Permission,
    Help,
    Usage,
    Btw,
    Search,
    FilePicker,
    Queue,
    RewindPicker,
    ThemePicker,
    ModelPicker,
    /// Nothing above holds the keyboard: the chat input, or the transcript of
    /// a tab with no input. It comes last because the command palette it
    /// answers is drawn under every modal above. maki's built-in keys run from
    /// here.
    Chat,
}

/// For a typed key `Swallowed` and `Handled` mean the same thing, the key is
/// used up. A plugin's submit has to tell them apart, because a swallowed
/// Enter ran nothing and sent nothing.
enum PaletteKey {
    Passthrough,
    Swallowed,
    Handled(Vec<Action>),
}

/// What Enter does with the input once the command palette passed it on.
/// The send, the check a plugin's send passes first and the check on the
/// plugins that wrote the text all read it here, so they cannot disagree.
enum Sending {
    /// Retries the turn a login cut short, whatever the input holds.
    AuthRetry,
    Nothing,
    /// `exit`, which quits like `/exit`.
    Exit,
    Shell(ShellPrefix),
    Message,
}

impl Sending {
    /// What Enter sends {text} as, once the command palette passed it on
    /// and no login retry waits.
    fn of(text: &str, has_images: bool) -> Self {
        if text.is_empty() && !has_images {
            return Self::Nothing;
        }
        if text.trim() == EXIT_WORD {
            return Self::Exit;
        }
        if let Some(prefix) = shell::parse_shell_prefix(text) {
            return Self::Shell(prefix);
        }
        Self::Message
    }

    /// Whether Enter acts on the text right away rather than handing it to
    /// the model.
    fn runs(&self) -> bool {
        matches!(self, Self::Exit | Self::Shell(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Notification {
    TurnComplete { response: Option<String> },
    PermissionRequested { tool: Option<String> },
    AuthenticationRequired,
    QuestionRequested,
    PlanReady,
    AgentError { message: String },
}
impl Notification {
    /// Prompts blocking the agent outrank turn completions.
    pub(crate) fn is_urgent(&self) -> bool {
        !matches!(self, Self::TurnComplete { .. } | Self::AgentError { .. })
    }

    pub(crate) fn reason(&self) -> &'static str {
        match self {
            Self::TurnComplete { .. } => "Turn complete",
            Self::PermissionRequested { .. } => "Permission requested",
            Self::AuthenticationRequired => "Authentication required",
            Self::QuestionRequested => "Question requested",
            Self::PlanReady => "Plan ready",
            Self::AgentError { .. } => "Agent error",
        }
    }

    pub(crate) fn message(&self) -> String {
        match self {
            Self::TurnComplete { response } => response
                .clone()
                .unwrap_or_else(|| "Agent turn complete".into()),
            Self::PermissionRequested { tool: Some(tool) } => {
                format!("Permission requested: {tool}")
            }
            Self::PermissionRequested { tool: None } => "Permission requested".into(),
            Self::AuthenticationRequired => "Authentication required".into(),
            Self::QuestionRequested => "Question requested".into(),
            Self::PlanReady => "Plan ready".into(),
            Self::AgentError { message } => message.clone(),
        }
    }

    pub(crate) fn error_completion() -> Self {
        Self::AgentError {
            message: "Agent stopped with an error".into(),
        }
    }
}

/// Lazy, so a huge response only costs the first `NOTIFICATION_PREVIEW_CHARS`
/// characters.
fn notification_preview<'a>(chunks: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut preview: String = chunks
        .flat_map(str::split_whitespace)
        .enumerate()
        .flat_map(|(i, word)| (i > 0).then_some(' ').into_iter().chain(word.chars()))
        .take(NOTIFICATION_PREVIEW_CHARS)
        .collect();
    if preview.ends_with(' ') {
        preview.pop();
    }
    (!preview.is_empty()).then_some(preview)
}

fn normalize_preview(text: &str) -> Option<String> {
    notification_preview(std::iter::once(text))
}

pub(crate) fn turn_response(message: &Message) -> Option<String> {
    if message.has_tool_calls() {
        return None;
    }

    notification_preview(message.content.iter().filter_map(|block| match block {
        ContentBlock::Text { text } => Some(text.as_str()),
        _ => None,
    }))
}

pub enum Msg {
    Key(KeyEvent),
    Paste(String),
    Mouse(MouseEvent),
    Scroll { column: u16, row: u16, delta: i32 },
    Agent(Box<Envelope>),
}

/// `--exit-on-done`: the end of a turn exits the app.
struct ExitOnDone {
    /// How long a successful exit waits for background work, `None` for not
    /// at all. One deadline, from the first held exit on, covers the whole
    /// wait, so a chain of woken runs cannot keep the process up.
    background_wait: Option<Duration>,
}

pub struct App {
    pub(super) chats: Vec<Chat>,
    pub(super) active_chat: usize,
    pub(super) chat_index: HashMap<String, usize>,
    /// Cancel marks a task finished while its agent is still shutting down,
    /// so the user can delete it before its last events arrive. Those events
    /// would bring it back, so we drop them.
    pub(super) deleted_tasks: HashSet<String>,
    pub(crate) input_box: InputBox,
    pub(super) command_palette: CommandPalette,
    pub(super) theme_picker: ThemePicker,
    pub(super) model_picker: ModelPicker,
    pub(super) rewind_picker: RewindPicker,
    pub(super) alert_modal: AlertModal,
    pub(super) help_modal: HelpModal,
    pub(super) usage_modal: UsageModal,
    pub(super) btw_modal: BtwModal,
    pub(super) search_modal: SearchModal,
    pub(super) file_picker: FilePickerModal,
    pub(super) permission_prompt: PermissionPrompt,
    pub(super) status_bar: StatusBar,
    pub status: Status,
    pub(crate) state: session_state::SessionState,
    pub exit_request: ExitRequest,
    exit_on_done: Option<ExitOnDone>,
    /// The overall budget of the background wait, armed by the first held
    /// exit and never reset, not even by [`Self::clear_exit_request`].
    background_deadline: Option<Instant>,
    pub(crate) queue: MessageQueue,
    recoverable_queue: Vec<String>,
    pub answer_tx: Option<UnboundedSender<String>>,
    pub(crate) run_id: u64,
    pub(super) retry_info: Option<RetryInfo>,
    pub(super) zones: ZoneRegistry,
    pub(super) selection_state: Option<SelectionState>,
    pub(super) clipboard: ClipboardState,
    pub(super) last_esc: Option<Instant>,
    /// The last key was a `Ctrl+C` that copied, see [`Self::handle_ctrl`].
    quit_copied: bool,
    pub(super) last_quit: Option<Instant>,
    /// Background tasks running in the other open sessions, which a quit
    /// ends too. Only the event loop sees every session, so it keeps this.
    pub(crate) background_elsewhere: usize,
    /// Final results of moved calls whose receipt has not landed yet. The two
    /// travel on different channels, and the receipt opens the tab.
    pub(super) early_finals: HashMap<String, AgentEvent>,
    /// The last parts each call reported, by call id. Kept from the first
    /// report, since a call reports before it moves and `/tasks` lists the
    /// parts only after.
    pub(super) tool_parts: HashMap<String, Vec<ToolPart>>,

    pub(crate) storage: StateDir,
    /// The folder trust state this run was started with. Frozen at startup on
    /// purpose: a kind the project adds mid-session is not something the user
    /// was shown, so `/trust` must not cover it and the next start asks.
    pub(crate) trust: TrustState,
    pub(crate) usage_slot: Arc<ArcSwapOption<UsageFetchState>>,
    /// The model picked for this tab while its provider is still building.
    /// Until it lands a run starts on the old one, so the status bar shows
    /// both.
    pub(crate) picking: Option<String>,
    pub(crate) shared_history: Option<SharedMessages>,
    pub(crate) paste_rx: Vec<oneshot::Receiver<Result<PastedContent, String>>>,
    pub(crate) mouse_paste_rx: Vec<oneshot::Receiver<Option<String>>>,
    storage_writer: Arc<StorageWriter>,
    last_sent: Option<Sent>,
    pub(crate) shell: shell::ShellState,
    pub(crate) ui_config: UiConfig,
    pub(crate) permissions: Arc<PermissionManager>,
    /// Actions produced outside key handling, drained by the event loop.
    pub(super) pending_actions: Vec<Action>,
    pub(super) restoring: Arc<AtomicBool>,
    /// The agent's mailbox, held here so the live session outlives every
    /// write of its receipts.
    pub(crate) mailbox: Option<SessionMailbox>,
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        model: &Model,
        session: OpenSession,
        storage: StateDir,
        available_models: Arc<ArcSwapOption<ModelList>>,
        picker_memory: Arc<PickerMemory>,
        mcp_reader: McpSnapshotReader,
        storage_writer: Arc<StorageWriter>,
        ui_config: UiConfig,
        input_history_size: usize,
        permissions: Arc<PermissionManager>,
        custom_commands: Arc<[pi_agent::command::CustomCommand]>,
    ) -> Self {
        scrollbar::set_enabled(ui_config.scrollbar);
        let state = SessionState::from_session(session, model, &storage);
        let typewriter = ui_config.typewriter_ms_per_char;
        let flash = ui_config.flash_duration();
        let mut input_box = InputBox::new(
            InputHistory::load(
                &storage,
                &env::current_dir().unwrap_or_else(|_| PathBuf::from(&state.session.cwd)),
                input_history_size,
            ),
            ui_config.max_input_lines,
        );
        input_box.buffer.set_rules(RuleSet::shell());
        let app = Self {
            chats: vec![Chat::new(state.session.id, None, "Main".into(), ui_config.clone())],
            active_chat: 0,
            chat_index: HashMap::new(),
            deleted_tasks: HashSet::new(),
            input_box,
            command_palette: CommandPalette::new(custom_commands, mcp_reader),
            theme_picker: ThemePicker::new(),
            model_picker: ModelPicker::new(available_models).sharing(picker_memory),
            rewind_picker: RewindPicker::new(),
            alert_modal: AlertModal::new(),
            help_modal: HelpModal::new(),
            usage_modal: UsageModal::new(),
            btw_modal: BtwModal::new(typewriter, ui_config.thinking_lines),
            search_modal: SearchModal::new(),
            file_picker: FilePickerModal::new(),
            permission_prompt: PermissionPrompt::new(),
            status_bar: StatusBar::new(flash),
            status: Status::Idle,
            state,
            exit_request: ExitRequest::None,
            exit_on_done: None,
            background_deadline: None,
            queue: MessageQueue::default(),
            recoverable_queue: Vec::new(),
            answer_tx: None,
            run_id: 0,
            retry_info: None,
            zones: ZoneRegistry::new(),
            selection_state: None,
            clipboard: ClipboardState::new(),
            last_esc: None,
            quit_copied: false,
            last_quit: None,
            background_elsewhere: 0,
            early_finals: HashMap::new(),
            tool_parts: HashMap::new(),
            storage,
            trust: TrustState::Inert,
            usage_slot: Arc::new(ArcSwapOption::empty()),
            picking: None,
            shared_history: None,
            paste_rx: vec![],
            mouse_paste_rx: vec![],
            storage_writer,
            last_sent: None,
            shell: shell::ShellState::default(),
            ui_config,
            permissions,
            pending_actions: Vec::new(),
            mailbox: None,
            restoring: Arc::new(AtomicBool::new(false)),
        };
        // The manager arrives forked from the prototype the process was
        // started with, so a tab that resumes or spawns blank runs on
        // `--yolo` until its own meta is read back here.
        app.apply_stored_permissions(&app.state.session.meta);
        app
    }

    pub(crate) fn main_chat(&mut self) -> &mut Chat {
        &mut self.chats[MAIN_CHAT]
    }

    fn is_main_chat(&self) -> bool {
        self.active_chat == MAIN_CHAT
    }

    /// Whether the chat in front shows the input box. A running subagent's
    /// chat does, so a message can be queued for that subagent while it is
    /// watched. A finished one, or a task with no inbox like a moved `bash`,
    /// is a transcript, so it does not: Esc leaves it and `/tasks` stops it.
    pub(super) fn chat_accepts_input(&self) -> bool {
        self.is_main_chat() || self.chats[self.active_chat].takes_messages()
    }

    /// Whether the agent behind the chat in front is at work: the main
    /// chat's turn, or a task still working. The main chat waiting on a
    /// background task is not, since a prompt starts right away.
    pub(super) fn active_chat_working(&self) -> bool {
        if self.is_main_chat() {
            self.status == Status::Streaming
        } else {
            self.chats[self.active_chat].task_status() == TaskStatus::Working
        }
    }

    /// Stores this tab's focus into the mode every tab shares, so only the
    /// focused tab may call it. `Insert` only while typed keys reach the chat
    /// input. Pickers count as taking the keyboard even though they have a
    /// search field, because they answer their keys before any binding, and
    /// the mode is about the chat input.
    /// `Insert` only while typed keys reach the chat input. Pickers count as
    /// taking the keyboard even though they have a search field, because they
    /// answer their keys before any built-in binding.
    pub(crate) fn input_mode(&self) -> InputMode {
        if self.input_focused() {
            InputMode::Insert
        } else {
            InputMode::Normal
        }
    }

    /// Whether typed keys reach the chat input. The terminal cursor does not
    /// follow this, it parks wherever [`Self::view`] says.
    fn input_focused(&self) -> bool {
        self.chat_accepts_input() && self.keyboard_owner() == KeyboardOwner::Chat
    }

    fn holds_keyboard(&self, owner: KeyboardOwner) -> bool {
        match owner {
            KeyboardOwner::Queue => self.queue_focused(),
            KeyboardOwner::Chat => true,
            _ => self.overlay(owner).is_some_and(Overlay::is_open),
        }
    }

    fn keyboard_owner(&self) -> KeyboardOwner {
        KeyboardOwner::iter()
            .find(|&owner| self.holds_keyboard(owner))
            .unwrap_or(KeyboardOwner::Chat)
    }

    /// The panel in a subagent chat shows that subagent's inbox, which
    /// the session queue's focus does not reach.
    fn queue_focused(&self) -> bool {
        self.is_main_chat() && self.queue.focus().is_some()
    }

    pub(super) fn input_placeholder(&self) -> Placeholder {
        if !self.is_main_chat() {
            return Placeholder::SubagentQueue;
        }
        if self.status == Status::Streaming {
            return Placeholder::Queue;
        }
        let waiting_on = self.awaited_tasks();
        if waiting_on > 0 {
            Placeholder::Background(waiting_on)
        } else if self.state.session.messages().is_empty() {
            Placeholder::Suggestion
        } else {
            Placeholder::Blank
        }
    }

    /// One input box serves every chat, so the draft in it moves to the chat
    /// being left and the new chat's draft comes back. Without this, `Enter`
    /// in a subagent's chat would send a message typed for the main agent.
    pub(super) fn set_active_chat(&mut self, idx: usize) {
        if idx == self.active_chat {
            return;
        }
        let draft = mem::take(&mut self.chats[idx].draft);
        self.chats[self.active_chat].draft = self.input_box.swap_draft(draft);
        self.active_chat = idx;
    }

    /// The session's draft is the main agent's, which the box only holds while
    /// the main chat is in front.
    pub(super) fn main_draft(&self) -> String {
        if self.is_main_chat() {
            self.input_box.draft_text()
        } else {
            self.chats[MAIN_CHAT].draft.text.clone()
        }
    }

    /// Takes the spelling `maki.model.set` accepts, which is what the
    /// `/thinking` plugin passes through. A blank {input} toggles.
    ///
    /// Stores the clamped value rather than the typed one, so the status bar
    /// can never read `off` on a model that is really sending minimal effort.
    ///
    /// The value is also queued for disk here, and only here: the next run
    /// seeds its sessions from it (`SessionDefaults`), the same way the model
    /// is remembered. A clamp on model change is not the user's choice, so it
    /// does not overwrite the file.
    pub(crate) fn set_thinking(&mut self, input: &str) -> Result<ThinkingConfig, String> {
        if !self.state.model.supports_thinking() {
            return Err(THINKING_UNSUPPORTED_MSG.into());
        }
        // A model that can't turn thinking off stores `off` as its floor, which
        // a toggle has to read as off again or it never turns thinking back on.
        let current = Some(self.state.thinking)
            .filter(|&thinking| thinking != ThinkingConfig::Off.clamped(&self.state.model))
            .unwrap_or(ThinkingConfig::Off);
        self.state.thinking = ThinkingConfig::parse(input.trim(), current)
            .map_err(str::to_owned)?
            .clamped(&self.state.model);
        self.state.pending_thinking = None;
        let stored = StoredThinking::from(self.state.thinking);
        self.storage_writer
            .persist(move |dir| persist_thinking(dir, stored));
        Ok(self.state.thinking)
    }

    pub(crate) fn set_fast(&mut self, fast: bool) -> Result<(), String> {
        let model = &self.state.model;
        if fast && !model.supports_fast() && !model.fast_pending() {
            return Err(FAST_UNSUPPORTED_MSG.into());
        }
        self.state.set_fast(fast);
        Ok(())
    }

    /// What `maki.model.get` hands to Lua.
    pub(crate) fn model_state(&self) -> serde_json::Value {
        let model = &self.state.model;
        serde_json::json!({
            "spec": model.spec(),
            "id": model.id,
            "provider": model.provider.to_string(),
            "thinking": self.state.thinking.to_string(),
            "thinking_shown": self.state.thinking.shown(model).to_string(),
            "thinking_options": model.thinking_options(),
            "fast": self.state.fast,
            "supports_thinking": model.supports_thinking(),
            "supports_fast": model.supports_fast(),
        })
    }

    pub(crate) fn flash(&mut self, msg: String) {
        self.status_bar.flash(msg);
    }

    /// For a warning the user did not ask for, so a run that produced several
    /// shows all of them rather than whichever was reported last.
    pub(crate) fn queue_flash(&mut self, msg: String) {
        self.status_bar.queue_flash(msg);
    }

    pub fn tick_error_expiry(&mut self) -> Dirty {
        if !self.status.is_error_expired() {
            return Dirty::NO;
        }
        self.status = Status::Idle;
        Dirty::YES
    }

    fn active_chat(&mut self) -> &mut Chat {
        &mut self.chats[self.active_chat]
    }

    pub(crate) fn scroll_to_row(&mut self, doc_row: u32) {
        self.active_chat().scroll_to_row(doc_row);
    }

    fn clear_selection_unless_pending_copy(&mut self) {
        if !self
            .selection_state
            .as_ref()
            .is_some_and(|s| s.is_pending_copy())
        {
            self.selection_state = None;
        }
    }

    pub fn update(&mut self, msg: Msg) -> Vec<Action> {
        self.handle_msg(msg)
    }

    fn handle_msg(&mut self, msg: Msg) -> Vec<Action> {
        match msg {
            Msg::Key(key) => self.handle_key(key),
            Msg::Paste(text) => {
                if text.is_empty() {
                    if self.input_focused() && self.paste_rx.is_empty() {
                        self.start_clipboard_paste();
                    }
                } else {
                    self.route_text_paste(&text);
                }
                vec![]
            }
            Msg::Mouse(event) => {
                self.handle_mouse(event);
                vec![]
            }
            Msg::Scroll { column, row, delta } => {
                self.handle_scroll(column, row, delta);
                vec![]
            }
            Msg::Agent(envelope) => {
                self.handle_agent_event(*envelope);
                vec![]
            }
        }
    }

    fn send_to_agent(&self, subagent_id: Option<&str>, answer: String) {
        let idx = subagent_id
            .and_then(|id| self.chat_of_task(id).ok())
            .unwrap_or(MAIN_CHAT);
        if let Some(tx) = self.answer_channel(idx) {
            let _ = tx.send(answer);
        }
    }

    /// Who hears the user's answer to an ask from {idx}. A tool task without a
    /// channel of its own shares its turn's. A plugin task without one has
    /// nobody to ask, so its run fails rather than park, and its caller hears.
    /// A finished chat has no run left to answer, and the turn's channel is
    /// not its to borrow.
    fn answer_channel(&self, idx: usize) -> Option<&UnboundedSender<String>> {
        let chat = &self.chats[idx];
        if chat.is_finished() {
            return None;
        }
        match (&chat.answer_tx, &chat.plugin) {
            (Some(tx), _) => Some(tx),
            (None, None) => self.answer_tx.as_ref(),
            (None, Some(_)) => None,
        }
    }

    /// The main turn waits on expired credentials: its own run or a
    /// subagent still on it. A task off the turn waits without holding it.
    fn turn_awaits_auth(&self) -> bool {
        self.chats
            .iter()
            .any(|chat| chat.auth_parked && chat.plugin.is_none())
    }

    /// One Enter retries every parked run: a lapsed login fails each of
    /// them, and one left out would wait forever.
    fn retry_auth(&mut self) {
        for idx in 0..self.chats.len() {
            if mem::take(&mut self.chats[idx].auth_parked)
                && let Some(tx) = self.answer_channel(idx)
            {
                let _ = tx.send(String::new());
            }
        }
    }

    fn scroll_at(&mut self, column: u16, row: u16, delta: i32) -> Option<SelectionZone> {
        if self.btw_modal.is_open() {
            self.btw_modal.scroll(delta);
            return None;
        }
        if self.help_modal.is_open() {
            self.help_modal.scroll(delta);
            return None;
        }
        if self.usage_modal.is_open() {
            self.usage_modal.scroll(delta);
            return None;
        }
        let pos = Position::new(column, row);
        macro_rules! try_picker {
            ($picker:expr) => {
                if $picker.is_open() {
                    if $picker.contains(pos) {
                        $picker.scroll(delta);
                    }
                    return None;
                }
            };
        }
        try_picker!(self.rewind_picker);
        try_picker!(self.model_picker);
        try_picker!(self.file_picker);
        let zone = self.zone_at(row, column)?.zone;
        self.scroll_zone(zone, delta);
        Some(zone)
    }

    fn handle_ctrl(&mut self, key: KeyEvent) -> Option<Vec<Action>> {
        if !is_ctrl(&key) {
            return None;
        }
        if key::QUIT.matches(key) {
            self.command_palette.close();
            // Copying lets go of the selection, so the next press clears the
            // input and the one after quits, just like without one. A press
            // right after a copy never copies, or a plugin that selects again
            // after every change could keep the user from leaving.
            if !mem::take(&mut self.quit_copied)
                && self.chat_accepts_input()
                && let Some(text) = self.input_box.take_selected_text()
            {
                self.copy(&text);
                self.quit_copied = true;
                return Some(vec![]);
            }
            return Some(if !self.chat_accepts_input() || self.input_box.is_empty() {
                if self.status == Status::Streaming {
                    return Some(self.handle_cancel());
                }
                self.quit()
            } else {
                self.input_box.discard();
                vec![]
            });
        }
        if key::HELP.matches(key) {
            return Some(self.run_builtin(BuiltinAction::Help));
        }
        if key::SCROLL_HALF_UP.matches(key) {
            let half = self.chats[self.active_chat].half_page();
            self.active_chat().scroll(half);
            return Some(vec![]);
        }
        if key::SCROLL_HALF_DOWN.matches(key) {
            let half = self.chats[self.active_chat].half_page();
            self.active_chat().scroll(-half);
            return Some(vec![]);
        }
        if key::SCROLL_TOP.matches(key) {
            self.active_chat().scroll_to_top();
            return Some(vec![]);
        }
        None
    }

    /// The first holder of the keyboard, in [`KeyboardOwner`] order, answers
    /// the key. The chat answers the keys its command palette takes when no
    /// other owner holds the keyboard. For every other key this returns
    /// `None`, leaving it to the rest of [`Self::handle_key`].
    fn dispatch_overlay(&mut self, key: KeyEvent) -> Option<Vec<Action>> {
        KeyboardOwner::iter().find_map(|owner| {
            if !self.holds_keyboard(owner) {
                return None;
            }
            self.dispatch_to_owner(owner, key)
        })
    }

    fn dispatch_to_owner(
        &mut self,
        owner: KeyboardOwner,
        key: KeyEvent,
    ) -> Option<Vec<Action>> {
        match owner {
            KeyboardOwner::Alert => {
                self.alert_modal.handle_key(key);
                Some(vec![])
            }
            // Ctrl+B passes it by, so the user hears why the parked call stays.
            KeyboardOwner::Permission => {
                if let Some(answered) = self.permission_prompt.handle_key(key) {
                    let encoded = TaggedAnswer::new(&answered.id, answered.answer).encode();
                    self.send_to_agent(answered.subagent_id.as_deref(), encoded);
                }
                Some(vec![])
            }
            KeyboardOwner::Help => {
                self.help_modal.handle_key(key);
                Some(vec![])
            }
            KeyboardOwner::Usage => {
                if key::REFRESH.matches(key) {
                    return Some(vec![Action::RefreshUsage]);
                }
                self.usage_modal.handle_key(key);
                Some(vec![])
            }
            KeyboardOwner::Btw => {
                self.btw_modal.handle_key(key);
                Some(vec![])
            }
            KeyboardOwner::Search => {
                match self.search_modal.handle_key(key) {
                    SearchAction::Consumed => self.refresh_search_matches(),
                    SearchAction::Navigate => {
                        sync_search_highlight(
                            &self.search_modal,
                            &mut self.chats[self.active_chat],
                        );
                    }
                    SearchAction::Select(idx) => {
                        let chat = &mut self.chats[self.active_chat];
                        chat.scroll_to_segment(idx);
                        chat.set_highlight_segment(None);
                        self.search_modal.close();
                    }
                    SearchAction::Close(saved) => {
                        let chat = &mut self.chats[self.active_chat];
                        chat.set_highlight_segment(None);
                        if let Some((pos, auto)) = saved {
                            chat.restore_scroll(pos, auto);
                        }
                        self.search_modal.close();
                    }
                }
                Some(vec![])
            }
            KeyboardOwner::FilePicker => Some(match self.file_picker.handle_key(key) {
                FilePickerModalAction::Consumed => vec![],
                FilePickerModalAction::Select(path) => {
                    self.file_picker.close();
                    self.input_box.handle_paste_with_spaces(&path);
                    vec![]
                }
                FilePickerModalAction::Close => {
                    self.file_picker.close();
                    vec![]
                }
            }),
            KeyboardOwner::Queue => {
                match key.code {
                    KeyCode::Up => self.queue.move_focus_up(),
                    KeyCode::Down => self.queue.move_focus_down(),
                    KeyCode::Enter => {
                        self.queue.remove_focused();
                    }
                    KeyCode::Esc => self.queue.unfocus(),
                    _ if key::QUIT.matches(key) => self.queue.unfocus(),
                    _ if key::POP_QUEUE.matches(key) => {
                        self.queue.remove(0);
                    }
                    _ => {}
                }
                Some(vec![])
            }
            KeyboardOwner::RewindPicker => Some(match self.rewind_picker.handle_key(key) {
                RewindPickerAction::Consumed => vec![],
                RewindPickerAction::Select(entry) => self.rewind_to(entry),
                RewindPickerAction::Fork(entry) => self.fork_to(entry),
                RewindPickerAction::Close => vec![],
            }),
            KeyboardOwner::ThemePicker => Some(match self.theme_picker.handle_key(key) {
                ThemePickerAction::Consumed => vec![],
                ThemePickerAction::Closed => vec![],
            }),
            KeyboardOwner::ModelPicker => Some(match self.model_picker.handle_key(key) {
                ModelPickerAction::Consumed => vec![],
                ModelPickerAction::Select(spec) => {
                    vec![Action::ChangeModel(spec)]
                }
                ModelPickerAction::AssignTier(spec, tier) => {
                    vec![Action::AssignTier(spec, tier)]
                }
                ModelPickerAction::UnassignTier(spec, tier) => {
                    vec![Action::UnassignTier(spec, tier)]
                }
                // Saved right here instead of going through an `Action`. A fold
                // only changes how the picker looks, and the writer lives here.
                ModelPickerAction::Folded => {
                    let slugs = self.model_picker.expanded_providers();
                    self.storage_writer
                        .persist(move |dir| persist_expanded_providers(dir, &slugs));
                    vec![]
                }
                // The picker's own login row outlived the login picker the
                // plugin seam carried; a provider login is pi's business now,
                // so the row only re-reads what pi knows about.
                ModelPickerAction::Login(slug) => {
                    self.model_picker.close();
                    vec![Action::RefreshProvider { slug }, Action::RefreshModels]
                }
                ModelPickerAction::Close => vec![],
            }),
            KeyboardOwner::Chat => {
                if key::PLAN_TOGGLE.matches(key) && self.plan_toggle_ready() {
                    return Some(self.run_builtin(BuiltinAction::PlanToggle));
                }

                // The command palette is the host's overlay over the chat
                // input, so it is answered here with the rest of them rather
                // than below the claims.
                match self.dispatch_command_palette(key) {
                    PaletteKey::Passthrough => None,
                    PaletteKey::Swallowed => Some(vec![]),
                    PaletteKey::Handled(actions) => Some(actions),
                }
            }
        }
    }

    /// Ctrl keys pass the palette by, as they always did: `Ctrl+C` closes it
    /// and the rest belong to the input box and the built-in bindings. So does
    /// every key while the chat input is not what the keys reach.
    fn dispatch_command_palette(&mut self, key: KeyEvent) -> PaletteKey {
        if !self.input_focused() || is_ctrl(&key) {
            return PaletteKey::Passthrough;
        }
        match self.command_palette.handle_key(key, &self.input_box.buffer) {
            CommandAction::Consumed => PaletteKey::Swallowed,
            CommandAction::Execute(cmd) => {
                // Commands act on the session, so the main chat comes to
                // front. Clear the box first, or the command would stay
                // behind as the subagent chat's draft.
                self.input_box.discard();
                self.set_active_chat(MAIN_CHAT);
                PaletteKey::Handled(self.execute_command(cmd, 0))
            }
            CommandAction::Complete(text) => {
                self.input_box.rewrite_input(&text);
                self.input_box.buffer.move_to_end();
                PaletteKey::Handled(vec![])
            }
            CommandAction::Passthrough => PaletteKey::Passthrough,
        }
    }

    fn plan_toggle_ready(&self) -> bool {
        self.state.mode == Mode::Plan && self.state.plan.is_ready()
    }

    /// What a default key runs, and what the command palette runs. The `bool`
    /// says whether the action did anything, so a caller can try something
    /// else when it did not.
    pub(crate) fn run_builtin(&mut self, action: BuiltinAction) -> Vec<Action> {
        self.run_builtin_action(action).1
    }

    fn run_builtin_action(&mut self, action: BuiltinAction) -> (bool, Vec<Action>) {
        let handled = match action {
            BuiltinAction::FilePicker => {
                self.file_picker.open(&self.state.session.cwd);
                true
            }
            BuiltinAction::Search => {
                let chat = &self.chats[self.active_chat];
                self.search_modal
                    .open(chat.scroll_pos(), chat.auto_scroll());
                true
            }
            BuiltinAction::Help => {
                self.toggle_prompt(self.help_modal.is_open(), |app| app.help_modal.toggle());
                true
            }
            BuiltinAction::PlanToggle => {
                let ready = self.plan_toggle_ready();
                if ready {
                    self.open_prompt(|app| app.toggle_mode());
                }
                ready
            }
            BuiltinAction::PlanEditor => {
                return match self.state.plan.path() {
                    Some(p) => (true, vec![Action::OpenEditor(p.to_path_buf())]),
                    None => {
                        self.flash(FLASH_NO_PLAN.into());
                        (false, vec![])
                    }
                };
            }
            BuiltinAction::EditInput => return (true, vec![Action::EditInputInEditor]),
            BuiltinAction::PopQueue => {
                self.pop_active_queue();
                true
            }
            BuiltinAction::PrevChat => {
                self.set_active_chat(self.active_chat.saturating_sub(1));
                true
            }
            BuiltinAction::NextChat => {
                self.set_active_chat((self.active_chat + 1).min(self.chats.len() - 1));
                true
            }
            BuiltinAction::ModelPicker => {
                self.model_picker.open(&self.state.model.spec());
                return (true, vec![Action::RefreshModels]);
            }
            BuiltinAction::InputRaw => {
                self.input_box.buffer.toggle_raw();
                true
            }
            BuiltinAction::Undo => self.input_action(InputBox::undo),
            BuiltinAction::Redo => self.input_action(InputBox::redo),
            BuiltinAction::HistoryPrev => self.input_action(InputBox::history_up),
            BuiltinAction::HistoryNext => self.input_action(InputBox::history_down),
            BuiltinAction::Newline => self.input_action(|input| {
                input.newline();
                true
            }),
        };
        (handled, vec![])
    }

    /// The input actions skip the mode check the keys make. The mode decides
    /// what a typed key does; a built-in action runs whatever the mode is.
    fn input_action(&mut self, edit: impl FnOnce(&mut InputBox) -> bool) -> bool {
        if !self.chat_accepts_input() {
            return false;
        }
        edit(&mut self.input_box)
    }

    /// One handler per key, the first match in one order.
    ///
    /// 1. `<C-z>` suspends right here. `Ctrl+C` is answered by the input box
    ///    and by [`Self::handle_ctrl`], so a modal or a prompt that owns the
    ///    keyboard sees it first, and a permission prompt can always be
    ///    denied.
    /// 2. [`Self::dispatch_overlay`]: the holder of the keyboard, in
    ///    [`KeyboardOwner`] order, which for the chat includes the `/` command
    ///    list and `<C-t>` on a ready plan.
    /// 3. maki's built-in keys and the chat input, [`Self::handle_builtin_key`].
    fn handle_key(&mut self, key: KeyEvent) -> Vec<Action> {
        self.clear_selection_unless_pending_copy();
        if !key::QUIT.matches(key) {
            self.quit_copied = false;
        }

        if key::SUSPEND.matches(key) && cfg!(unix) {
            return vec![Action::Suspend];
        }

        if let Some(actions) = self.dispatch_overlay(key) {
            return actions;
        }

        self.handle_builtin_key(key, self.input_mode())
    }

    fn handle_builtin_key(&mut self, key: KeyEvent, mode: InputMode) -> Vec<Action> {
        if let Some(actions) = self.handle_ctrl(key) {
            return actions;
        }

        if key::SCROLL_PAGE_UP.matches(key) {
            let page = self.chats[self.active_chat].page();
            self.active_chat().scroll(page);
            return vec![];
        }
        if key::SCROLL_PAGE_DOWN.matches(key) {
            let page = self.chats[self.active_chat].page();
            self.active_chat().scroll(-page);
            return vec![];
        }
        if key::SCROLL_BOTTOM.matches(key) {
            self.active_chat().enable_auto_scroll();
            return vec![];
        }

        self.handle_chat_key(key, mode)
    }

    /// A message typed while watching a running subagent is for that
    /// subagent, see [`Self::queue_for_subagent`]. `Esc` follows the chat in front
    /// too: armed twice in a running subagent's chat it cancels that subagent
    /// alone. A chat without an input box, see [`Self::chat_accepts_input`],
    /// answers only the mode toggle, and Esc goes back to the main chat.
    ///
    /// While the agent in front works, `Esc` drops a selection and arms the
    /// cancel in the same press, so stopping a turn never takes a second
    /// press. Idle, it only drops the selection, so it never arms the rewind.
    fn handle_chat_key(&mut self, key: KeyEvent, mode: InputMode) -> Vec<Action> {
        if !self.chat_accepts_input() {
            return match key.code {
                KeyCode::Tab if !self.is_bash_input() => self.toggle_mode(),
                KeyCode::Esc => {
                    self.last_esc = None;
                    self.set_active_chat(MAIN_CHAT);
                    vec![]
                }
                // A tab without an input box used to swallow typing, so the
                // keys go to the main chat instead.
                // Without an input box the mode always reads normal, so the
                // real one is read again once the main chat has focus.
                KeyCode::Char(_)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    self.last_esc = None;
                    self.set_active_chat(MAIN_CHAT);
                    let mode = self.input_mode();
                    self.handle_chat_key(key, mode)
                }
                _ => vec![],
            };
        }
        if key::EDIT_INPUT.matches(key) {
            return self.run_builtin(BuiltinAction::EditInput);
        }
        if key::MODEL_PICKER.matches(key) {
            return self.run_builtin(BuiltinAction::ModelPicker);
        }
        if key::UNDO.matches(key) {
            if mode == InputMode::Insert {
                self.input_box.undo();
            }
            return vec![];
        }
        if is_ctrl(&key) {
            if key::POP_QUEUE.matches(key) {
                return self.run_builtin(BuiltinAction::PopQueue);
            } else if key::OPEN_EDITOR.matches(key) {
                return self.run_builtin(BuiltinAction::PlanEditor);
            } else if key::SEARCH.matches(key) {
                return self.run_builtin(BuiltinAction::Search);
            } else if key::FILE_PICKER.matches(key) {
                return self.run_builtin(BuiltinAction::FilePicker);
            } else if key::PASTE.matches(key) && self.paste_rx.is_empty() {
                self.start_clipboard_paste();
            } else {
                self.input_box.handle_key(key, mode);
            }
            return vec![];
        }

        let working = self.active_chat_working();
        if working && key.code == KeyCode::Esc {
            self.input_box.buffer.deselect();
            return self.handle_esc(working);
        }
        match self.input_box.handle_key(key, mode) {
            InputAction::Submit => self.handle_submit(self.input_box.submit().unwrap_or_default()),
            InputAction::Passthrough(key) => {
                if key.code != KeyCode::Esc {
                    self.last_esc = None;
                }
                match key.code {
                    KeyCode::Up if working => {
                        self.active_chat().scroll(1);
                        vec![]
                    }
                    KeyCode::Down if working => {
                        self.active_chat().scroll(-1);
                        vec![]
                    }
                    KeyCode::Tab if !self.is_bash_input() => self.toggle_mode(),
                    KeyCode::Esc => self.handle_esc(working),
                    _ => vec![],
                }
            }
            InputAction::ContinueLine | InputAction::None => vec![],
        }
    }

    fn handle_esc(&mut self, working: bool) -> Vec<Action> {
        let in_subagent = !self.is_main_chat();
        let armed = self
            .last_esc
            .take()
            .is_some_and(|t| t.elapsed() < self.status_bar.flash_duration);
        if armed {
            return if in_subagent {
                self.handle_subagent_cancel()
            } else if working {
                self.handle_cancel()
            } else {
                self.open_rewind_picker()
            };
        }
        self.last_esc = Some(Instant::now());
        let hint = if in_subagent || working {
            FLASH_CANCEL
        } else {
            FLASH_REWIND
        };
        // Esc never reaches background work, which a flash about stopping
        // would otherwise suggest.
        let running = self.running_background_tasks().count();
        let flash = if in_subagent || running == 0 {
            hint.to_owned()
        } else {
            let still = count_phrase(running, ESC_ONE_RUNNING, ESC_MANY_RUNNING_SUFFIX);
            format!("{hint} {still}")
        };
        self.status_bar.flash(flash);
        vec![]
    }

    /// True while something goes on without the user. Once it turns false
    /// Maki waits on them, and that is when a finished turn notifies. It never
    /// blocks input: the bar spins and the session reads "working", but a new
    /// prompt still starts right away.
    ///
    /// Receipts count, so a task whose tab already closed leaves no idle gap
    /// before its result wakes the agent. A wake that
    /// [`Self::start_woken_run`] is about to claim counts for the same reason.
    pub(crate) fn is_working(&self) -> bool {
        self.runs_turn()
            || self.running_background_tasks().next().is_some()
            || self.live_mailbox().is_some_and(|mailbox| {
                let backlog = mailbox.backlog();
                backlog.running || (backlog.wake && self.takes_wake())
            })
    }

    /// Queued input counts as a turn. The agent loop starts its run by itself,
    /// and restored queue items never pass through `start_run`, so the status
    /// alone would miss them.
    fn runs_turn(&self) -> bool {
        self.status == Status::Streaming || !self.queue.is_empty()
    }

    /// Whether a pending wake may start its run now. [`Self::is_working`] and
    /// [`Self::start_woken_run`] both ask here, so the session never looks
    /// busy for a wake that will not run, or idle for one that will.
    ///
    /// A turn that runs or is queued picks up the notices by itself, and a
    /// prompt means the user goes first. A woken run would also wipe two
    /// things the user still needs: the text kept for recovery after an agent
    /// error (`start_run` clears it), and the error a failed `--exit-on-done`
    /// turn exits with.
    fn takes_wake(&self) -> bool {
        !self.runs_turn()
            && !self.awaiting_input()
            && self.recoverable_queue.is_empty()
            && self.exit_request != ExitRequest::Error
    }

    fn status_motion(&self) -> Motion<'_> {
        Motion {
            working: self.is_working(),
            restoring: self.restoring.load(Ordering::Relaxed),
            retry: self.retry_info.as_ref(),
        }
    }

    /// Background tasks of every open session. They all run in the one Lua
    /// host, which a quit or a reload ends.
    fn background_everywhere(&self) -> usize {
        self.running_background_tasks().count() + self.background_elsewhere
    }

    /// Flashes how many background tasks are {running}, if any, and says
    /// whether it did, so the caller holds off.
    fn warn_if_running(&mut self, running: usize, one: &str, many_suffix: &str) -> bool {
        if running == 0 {
            return false;
        }
        self.flash(count_phrase(running, one, many_suffix));
        true
    }

    /// With background tasks running, quitting takes a second press, the way
    /// Esc does.
    fn quit(&mut self) -> Vec<Action> {
        let running = self.background_everywhere();
        let armed = self
            .last_quit
            .take()
            .is_some_and(|t| t.elapsed() < self.status_bar.flash_duration);
        if !armed && self.warn_if_running(running, QUIT_ONE_RUNNING, QUIT_MANY_RUNNING_SUFFIX) {
            self.last_quit = Some(Instant::now());
            return vec![];
        }
        self.quit_with(ExitRequest::Success)
    }

    /// A press is easy to repeat, a typed command is not, so with background
    /// tasks running a reload takes the bang.
    fn reload(&mut self, force: bool) -> Vec<Action> {
        let running = self.background_everywhere();
        if !force && self.warn_if_running(running, RELOAD_ONE_RUNNING, RELOAD_MANY_RUNNING_SUFFIX) {
            return vec![];
        }
        self.quit_with(ExitRequest::Reload)
    }

    /// `/new` ends this session, and its background tasks with it. Only the
    /// tab's own count: other tabs keep running.
    fn start_new_session(&mut self, force: bool) -> Vec<Action> {
        let running = self.running_background_tasks().count();
        if !force && self.warn_if_running(running, NEW_ONE_RUNNING, NEW_MANY_RUNNING_SUFFIX) {
            return vec![];
        }
        self.reset_session()
    }

    /// `maki trust` lives outside the TUI, so without this a "not now" or a
    /// `.maki/` created mid-session is unrecoverable without quitting.
    fn trust_folder(&mut self) -> Vec<Action> {
        let Some(question) = self.trust.grantable().cloned() else {
            let reason = match self.trust {
                TrustState::Trusted => ALREADY_TRUSTED_MSG,
                _ => NOTHING_TO_TRUST_MSG,
            };
            self.flash(reason.into());
            return Vec::new();
        };
        if let Err(error) = project::grant(&self.storage, &question) {
            self.flash(error);
            return Vec::new();
        }
        if question.present.is_empty() {
            self.flash(TRUSTED_VACANT_MSG.into());
        } else {
            let covered: Vec<String> = question.present.iter().map(GatedFile::to_string).collect();
            self.flash(format!("{TRUSTED_PREFIX}{}", covered.join(", ")));
        }
        self.quit_with(ExitRequest::Reload)
    }

    /// An exit the user asks for goes now, never held by
    /// [`Self::awaits_background`].
    fn quit_with(&mut self, req: ExitRequest) -> Vec<Action> {
        self.save_input_history();
        self.exit_request = req;
        self.exit_on_done = None;
        vec![Action::ManualExit]
    }

    /// `--exit-on-done` holds a successful exit while work a run moved to the
    /// background is out: its result wakes a run, and that run's drain exits.
    /// A failed turn exits with its error. Once the deadline lapses the exit
    /// goes, the work stops with the process and the meta keeps its receipts.
    pub(crate) fn awaits_background(&self, now: Instant) -> bool {
        self.exits_on_done()
            && self.exit_request == ExitRequest::Success
            && self
                .background_deadline
                .is_some_and(|deadline| now < deadline)
            && self
                .live_mailbox()
                .is_some_and(|mailbox| mailbox.outstanding() > 0)
    }

    pub(crate) fn exit_when_done(&mut self, background_wait: Option<Duration>) {
        self.exit_on_done = Some(ExitOnDone { background_wait });
    }

    pub(crate) fn exits_on_done(&self) -> bool {
        self.exit_on_done.is_some()
    }

    pub(crate) fn clear_exit_request(&mut self) {
        self.exit_request = ExitRequest::None;
    }

    fn sending(&self, text: &str, has_images: bool) -> Sending {
        if self.turn_awaits_auth() {
            return Sending::AuthRetry;
        }
        Sending::of(text, has_images)
    }

    pub(crate) fn handle_submit(&mut self, sub: Submission) -> Vec<Action> {
        let sending = self.sending(&sub.text, !sub.images.is_empty());
        self.retry_auth();
        match sending {
            Sending::AuthRetry | Sending::Nothing => vec![],
            Sending::Exit => self.quit(),
            Sending::Shell(prefix) => self.run_shell_line(prefix),
            Sending::Message if self.is_main_chat() => self.submit_or_queue(sub.into()),
            Sending::Message => self.queue_for_subagent(sub.into()),
        }
    }

    fn run_shell_line(&mut self, prefix: ShellPrefix) -> Vec<Action> {
        // The shell belongs to the session, not to the subagent being watched,
        // so the main chat comes to front where the output lands.
        self.set_active_chat(MAIN_CHAT);
        let cmd = prefix.command.trim();
        if cmd == "cd" || cmd.starts_with("cd ") {
            self.flash(SHELL_CD_REFUSED_MSG.into());
        }
        let id = self.shell.reserve_id();
        let sigil = if prefix.visible { "!" } else { "!!" };
        let display = format!("{sigil} {}", prefix.command);
        self.main_chat().show_user_message(display, Vec::new());
        vec![Action::ShellCommand {
            id,
            command: prefix.command,
            visible: prefix.visible,
        }]
    }

    fn handle_cancel(&mut self) -> Vec<Action> {
        let cancelled_run = self.run_id;
        self.run_id += 1;
        self.retry_info = None;
        self.close_all_overlays();
        self.finish_subagents(TaskOutcome::Cancelled, CANCELLED_TEXT);
        self.chats[MAIN_CHAT].auth_parked = false;
        self.shell.cancel_all();
        for chat in self.chats.iter_mut().filter(|c| c.plugin.is_none()) {
            chat.flush();
            chat.cancel_in_progress();
        }
        self.main_chat()
            .push(DisplayMessage::new(DisplayRole::Error, CANCEL_MSG.into()));
        self.queue.clear();
        self.recoverable_queue.clear();
        self.status = Status::Idle;
        vec![Action::CancelAgent {
            run_id: cancelled_run,
        }]
    }

    fn handle_subagent_cancel(&mut self) -> Vec<Action> {
        let id = self.active_task_id();
        self.stop_task(&id).into_iter().collect()
    }

    /// `None` means the owner has no [`Overlay`] of its own, as for the queue
    /// focus and the chat.
    fn overlay(&self, owner: KeyboardOwner) -> Option<&dyn Overlay> {
        Some(match owner {
            KeyboardOwner::Alert => &self.alert_modal,
            KeyboardOwner::Permission => &self.permission_prompt,
            KeyboardOwner::Help => &self.help_modal,
            KeyboardOwner::Usage => &self.usage_modal,
            KeyboardOwner::Btw => &self.btw_modal,
            KeyboardOwner::Search => &self.search_modal,
            KeyboardOwner::FilePicker => &self.file_picker,
            KeyboardOwner::RewindPicker => &self.rewind_picker,
            KeyboardOwner::ThemePicker => &self.theme_picker,
            KeyboardOwner::ModelPicker => &self.model_picker,
            KeyboardOwner::Queue | KeyboardOwner::Chat => return None,
        })
    }

    fn overlay_mut(&mut self, owner: KeyboardOwner) -> Option<&mut dyn Overlay> {
        Some(match owner {
            KeyboardOwner::Alert => &mut self.alert_modal,
            KeyboardOwner::Permission => &mut self.permission_prompt,
            KeyboardOwner::Help => &mut self.help_modal,
            KeyboardOwner::Usage => &mut self.usage_modal,
            KeyboardOwner::Btw => &mut self.btw_modal,
            KeyboardOwner::Search => &mut self.search_modal,
            KeyboardOwner::FilePicker => &mut self.file_picker,
            KeyboardOwner::RewindPicker => &mut self.rewind_picker,
            KeyboardOwner::ThemePicker => &mut self.theme_picker,
            KeyboardOwner::ModelPicker => &mut self.model_picker,
            KeyboardOwner::Queue | KeyboardOwner::Chat => return None,
        })
    }

    fn overlays(&self) -> impl Iterator<Item = &dyn Overlay> {
        KeyboardOwner::iter().filter_map(|owner| self.overlay(owner))
    }

    pub fn any_overlay_open(&self) -> bool {
        self.overlays().any(Overlay::is_open)
    }

    /// True when the agent is parked on user input. Drives the `needs_input`
    /// session status.
    pub(crate) fn awaiting_input(&self) -> bool {
        self.permission_prompt.is_open() || self.turn_awaits_auth()
    }

    pub(crate) fn attention(&self) -> Option<Notification> {
        if let Some(tool) = self.permission_prompt.tool() {
            let tool = (!matches!(tool, pi_config::ToolKey::Wildcard))
                .then(|| normalize_preview(&tool.to_string()))
                .flatten();
            return Some(Notification::PermissionRequested { tool });
        }
        if self.turn_awaits_auth() {
            return Some(Notification::AuthenticationRequired);
        }
        (self.status != Status::Streaming && self.state.mode == Mode::Plan)
            .then_some(Notification::PlanReady)
    }

    pub fn has_modal_overlay(&self) -> bool {
        self.overlays()
            .any(|overlay| overlay.is_open() && overlay.is_modal())
    }

    /// Derived fresh every time rather than snapshotted on open: output can
    /// land behind the modal, and a `!` shell command streams into a segment
    /// that already existed without ever setting [`Status::Streaming`]. The
    /// copy is cheaper than the match pass that follows it over the same bytes.
    fn refresh_search_matches(&mut self) {
        let chat = &mut self.chats[self.active_chat];
        self.search_modal
            .update_matches(|| chat.segment_search_texts());
        sync_search_highlight(&self.search_modal, chat);
    }

    pub fn close_all_overlays(&mut self) {
        for owner in KeyboardOwner::iter() {
            if let Some(overlay) = self.overlay_mut(owner) {
                overlay.close();
            }
        }
    }

    /// Every poller that feeds the screen, in one place and never in `view`;
    /// see [`crate::repaint`] for why.
    pub fn tick(&mut self) -> Dirty {
        // `|` never short-circuits: every poller must run on every tick.
        self.tick_edge_scroll()
            | self.tick_error_expiry()
            | self.poll_paste()
            | self.poll_mouse_paste()
            | self.btw_modal.poll()
            | self.status_bar.poll_branch_update()
            | self.status_bar.clear_expired_hint()
            | self.model_picker.refresh()
            | self.usage_modal.poll(&self.usage_slot)
            | Dirty::from(self.input_box.poll_decor())
            | self.tick_file_picker()
            | Dirty::any(self.chats.iter_mut().map(Chat::tick))
    }

    pub(crate) fn open_alert(&mut self, message: String) {
        self.open_prompt(|app| app.alert_modal.open(message));
    }

    /// Every prompt opens through here.
    fn open_prompt(&mut self, open: impl FnOnce(&mut Self)) {
        open(self);
    }

    fn toggle_prompt(&mut self, is_open: bool, toggle: impl FnOnce(&mut Self)) {
        if is_open {
            toggle(self);
        } else {
            self.open_prompt(toggle);
        }
    }

    /// What a tab nobody is looking at still owes the frame: the replies to a
    /// Ctrl+B pressed just before the user switched away, and the decorations
    /// of its draft.
    pub fn tick_background(&mut self) {
        let _ = self.input_box.poll_decor();
    }

    fn tick_file_picker(&mut self) -> Dirty {
        let (dirty, flash) = self.file_picker.tick();
        if let Some(flash) = flash {
            self.status_bar.flash(flash);
        }
        dirty
    }

    /// What moves with the clock alone; changes that come from arriving data
    /// are reported by [`Self::tick`] instead. Overlays answer as a group, so
    /// giving one a [`KeyboardOwner`] is enough.
    pub fn cadence(&self) -> Cadence {
        Cadence::any([
            Cadence::any(self.overlays().map(Overlay::cadence)),
            self.status_bar.cadence(&self.status_motion()),
            self.selection_state
                .as_ref()
                .map_or(Cadence::IDLE, SelectionState::cadence),
            // Only the chat on screen draws motion. The rest only take data,
            // which `tick` polls in every chat.
            self.chats[self.active_chat].cadence(),
        ])
    }

    fn finish_subagents(&mut self, outcome: TaskOutcome, text: &str) {
        self.retain_resolved_subagents(outcome, text);
        self.chat_index.clear();
    }

    /// Terminalizes every tool left in progress when a turn ends, sparing
    /// shell commands that outlive the agent.
    fn terminalize_turn(&mut self, message: &str) {
        self.retain_resolved_subagents(TaskOutcome::Error, ERROR_TEXT);
        self.chats[MAIN_CHAT].fail_in_progress_except(message.into(), self.shell.active_ids());
        for chat in self.chats.iter_mut().skip(1).filter(|c| c.plugin.is_none()) {
            chat.fail_in_progress_with_message(message.into());
        }
    }

    /// Marks unfinished subagent chats as ended and drops them from
    /// `chat_index`.
    fn retain_resolved_subagents(&mut self, outcome: TaskOutcome, text: &str) {
        self.chat_index.retain(|_, &mut sub_idx| {
            if self.chats[sub_idx].is_finished() {
                true
            } else {
                self.chats[sub_idx].mark_finished(outcome, text);
                false
            }
        });
        self.forget_untasked_parts();
    }

    /// A paste walks the steps of [`Self::handle_key`] as the `<Paste>` key.
    /// The host's prompts and pickers have no bindings, they just take the
    /// text. Every route gets `\n` line endings.
    ///
    /// The owner of the keyboard, [`KeyboardOwner`], takes the paste as well,
    /// and one with no field for it drops it. The chat input gets none of the
    /// pastes a modal answers.
    fn route_text_paste(&mut self, text: &str) {
        let text = &normalize_line_endings(text);
        match self.keyboard_owner() {
            KeyboardOwner::Alert
            | KeyboardOwner::Help
            | KeyboardOwner::Usage
            | KeyboardOwner::Btw
            | KeyboardOwner::Queue => {}
            KeyboardOwner::Permission => self.permission_prompt.handle_paste(text),
            KeyboardOwner::Search => {
                self.search_modal.handle_paste(text);
                self.refresh_search_matches();
            }
            KeyboardOwner::FilePicker => self.file_picker.handle_paste(text),
            KeyboardOwner::RewindPicker => self.rewind_picker.handle_paste(text),
            KeyboardOwner::ThemePicker => self.theme_picker.handle_paste(text),
            KeyboardOwner::ModelPicker => self.model_picker.handle_paste(text),
            KeyboardOwner::Chat => self.builtin_paste(text),
        }
    }
}

fn sync_search_highlight(modal: &SearchModal, chat: &mut Chat) {
    let idx = modal.current_segment_index();
    if let Some(i) = idx {
        chat.scroll_to_segment(i);
    }
    chat.set_highlight_segment(idx);
}
