//! Elm-style `update(Msg) -> Vec<Action>`; side effects are dispatched by the caller.
//! Double-esc: first esc flashes a hint, second within `flash_duration` cancels or forks.
//! `run_id` invalidates in-flight agent events. Only a cancel bumps it now: with
//! no in-process loop there is nothing to start, so the bump that used to open a
//! run is the driver's, when it sends a prompt. Everything else only reads it.

mod agent_events;
mod commands;
mod image_paste;
pub(crate) mod readonly;
mod mouse;
mod queue;
mod session;
mod tree;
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
use std::time::Instant;

use crate::OpenSession;
use crate::app::tasks::{TaskOutcome, TaskStatus};
use crate::chat::Chat;
use crate::chat::{CANCELLED_TEXT, ERROR_TEXT};
use crate::clipboard::ClipboardState;
use crate::components::alert_modal::AlertModal;
use crate::components::command::{CommandAction, CommandPalette};
use crate::components::file_picker::{FilePickerModal, FilePickerModalAction};
use crate::components::help_modal::HelpModal;
use crate::components::input::{InputAction, InputBox, Placeholder, Submission};
use crate::components::keybindings::key;
use crate::components::mention::{MentionAction, MentionPopup};
use crate::components::model_picker::{ModelPicker, ModelPickerAction, PickerMemory};
use crate::components::extension_widgets::ExtensionWidgets;
use crate::components::choice_prompt::{ChoiceAction, ChoicePrompt};
use crate::components::questionnaire_prompt::{QuestionnaireAction, QuestionnairePrompt};
use crate::components::fork_picker::{ForkPicker, ForkPickerAction};
use crate::components::tree::{TreeAction, TreeSelector};
use crate::components::scrollbar;
use crate::components::search_modal::{SearchAction, SearchModal};
use crate::components::session_picker::{SessionPicker, SessionPickerAction};
use crate::components::session_rows::SessionSource;
use crate::components::status_bar::{Motion, StatusBar};
use crate::components::text_prompt::{PromptAction, TextPrompt};
use crate::components::theme_picker::{ThemePicker, ThemePickerAction};
use crate::components::thinking_picker::{ThinkingPicker, ThinkingPickerAction};
use crate::components::usage_modal::UsageModal;
use crate::components::{
    Action, DisplayMessage, DisplayRole, ExitRequest, Overlay, RetryInfo, Status, is_ctrl,
};
use crate::repaint::{Cadence, Dirty};
use crate::selection::{SelectionState, SelectionZone, ZoneRegistry};
use crate::text_buffer::{RuleSet, normalize_line_endings};
use arc_swap::ArcSwapOption;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent};
use pi_agent::Envelope;
use pi_config::UiConfig;
use pi_config::project::TrustState;
use crate::components::command::BuiltinAction;
use pi_providers::ModelList;
use pi_providers::{ContentBlock, Message, Model};
use pi_storage::StateDir;
use pi_storage::input_history::InputHistory;
use pi_storage::model::persist_expanded_providers;

use crate::storage_writer::StorageWriter;
use ratatui::layout::Position;
use strum::{EnumIter, IntoEnumIterator};
use tokio::sync::oneshot;

pub(crate) use queue::QueuedMessage;
use image_paste::PastedContent;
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

/// A provider login is pi's own business: the plugin seam carried the login
/// picker that used to run it from here.
pub(crate) const PROVIDER_LOGIN_HINT_MSG: &str =
    "Log in with pi's own auth, outside this client";
/// The MCP picker died with the plugin seam; the servers themselves are pi's.
const MCP_CONFIG_HINT_MSG: &str = "MCP servers are pi's, and are not listed here";
/// pi's permission extension asks through the TUI's dialog, and enforces its own answer: there is no
/// client-side rule table left to toggle.
pub(crate) const YOLO_HINT_MSG: &str =
    "Permission rules are pi's: answer its dialog, or run pi with its own flags";
/// pi's wire carries one request flag, so a fast/priority tier is not a client setting any more.
pub(crate) const FAST_HINT_MSG: &str = "pi has no fast mode on its wire";
/// pi's own words for `shift+tab` on a model with one rung.
pub(crate) const THINKING_UNSUPPORTED_MSG: &str = "Current model does not support thinking";
const SHELL_CD_REFUSED_MSG: &str = "Only /cd can change the working directory";
/// pi's own words for a pick that lands where the leaf already is.
const ALREADY_HERE_MSG: &str = "Already at this point";
const UNKNOWN_COMMAND_PREFIX: &str = "Unknown command:";
const MISSING_TOOL_COMPLETION: &str = "Tool did not report completion before the turn ended";
const NOTIFICATION_PREVIEW_CHARS: usize = 200;
/// An API error carries the provider's raw response body, sometimes a whole
/// HTML page from a broken proxy, and the bubble stays for the rest of the
/// session. Well above any real error message, small enough to not drown chat.
const ERROR_BUBBLE_MAX_CHARS: usize = 2_000;

/// Who the keyboard belongs to. The first variant, in declaration order, whose
/// state holds it answers the key, takes the paste and gets the IME caret, see
/// [`App::keyboard_owner`]. Those used to be three hand-kept lists, and they
/// drifted apart. So a new overlay goes in here, where it answers keys, and the
/// compiler points at every `match` that has to place it.
///
/// This is not the paint order: a host dialog sits in the bottom panel under
/// every modal and picker, yet answers before them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter)]
enum KeyboardOwner {
    /// Drawn above everything else, so it answers keys before anything else.
    Alert,
    /// The whole questionnaire in one window (`custom_request`): the host is blocked on it, and it owns the
    /// bottom panel the way the card does, so it goes before every picker.
    Questionnaire,
    /// A host dialog (`select`/`confirm`) is blocked on it and it owns the
    /// bottom panel, so it goes before every picker.
    Choice,
    /// A text dialog the host is blocked on (`input`/`editor`). It is a modal over everything, and one
    /// nobody answers leaves an extension's `await` hanging, so it answers before any picker.
    TextPrompt,
    Help,
    Usage,
    Search,
    FilePicker,
    Queue,
    TreePicker,
    ForkPicker,
    ThemePicker,
    ThinkingPicker,
    ModelPicker,
    SessionPicker,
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

}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Notification {
    TurnComplete { response: Option<String> },
    AuthenticationRequired,
    QuestionRequested,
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
            Self::AuthenticationRequired => "Authentication required",
            Self::QuestionRequested => "Question requested",
            Self::AgentError { .. } => "Agent error",
        }
    }

    pub(crate) fn message(&self) -> String {
        match self {
            Self::TurnComplete { response } => response
                .clone()
                .unwrap_or_else(|| "Agent turn complete".into()),
            Self::AuthenticationRequired => "Authentication required".into(),
            Self::QuestionRequested => "Question requested".into(),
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
    /// The `@`-mention file list over the composer. Not an overlay: it answers keys while the composer has
    /// them, draws above the box, and is never queued as a dialog the host is waiting on.
    pub(super) mention_popup: MentionPopup,
    pub(super) theme_picker: ThemePicker,
    pub(super) thinking_picker: ThinkingPicker,
    pub(super) model_picker: ModelPicker,
    pub(super) session_picker: SessionPicker,
    pub(super) fork_picker: ForkPicker,
    /// pi's session tree, drawn for `/tree` and `Esc Esc`.
    pub(super) tree_selector: TreeSelector,
    pub(super) alert_modal: AlertModal,
    pub(super) help_modal: HelpModal,
    pub(super) usage_modal: UsageModal,
    pub(super) search_modal: SearchModal,
    pub(super) file_picker: FilePickerModal,
    /// The host's `select`/`confirm` dialogs, oldest on screen.
    pub(super) choice_prompt: ChoicePrompt,
    /// The whole questionnaire in one window, for a client that can draw it (`custom_request`, kind
    /// `questionnaire`). Its typed answer pops [`TextPrompt`]'s card over it.
    pub(super) questionnaire_prompt: QuestionnairePrompt,
    /// Actions an event handler produced: agent events arrive through `Msg::Agent`, which has no return value,
    /// so what they have to send waits here for the update to take.
    pub(super) deferred: Vec<Action>,
    /// The host's `input`/`editor` dialogs, oldest on screen.
    pub(super) text_prompt: TextPrompt,
    /// Extension widgets pinned above and below the composer (`setWidget`).
    pub(super) widgets: ExtensionWidgets,
    /// The window title an extension set (`setTitle`), which the program status reports and OSC 2 writes.
    /// `None` means the session's own name is still the title.
    pub(super) extension_title: Option<String>,
    pub(super) status_bar: StatusBar,
    /// The rows the message took on screen last frame: the bar's one, or the card's own when it wrapped.
    /// It is what the message's time is counted in ([`StatusBar::clear_expired_hint`]), and only the frame
    /// knows it: the wrap depends on a width the tick never sees.
    flash_rows: u16,
    pub status: Status,
    pub(crate) state: session_state::SessionState,
    pub exit_request: ExitRequest,
    /// `--exit-on-done`: the end of a turn exits the app.
    exit_on_done: bool,
    pub(crate) queue: MessageQueue,
    recoverable_queue: Vec<String>,
    pub(crate) run_id: u64,
    pub(super) retry_info: Option<RetryInfo>,
    /// The host's transcript moved while this tab was not idle, so the screen still owes a repaint of it.
    /// [`Self::take_owed_repaint`] decides when it is paid.
    repaint_owed: bool,
    pub(super) zones: ZoneRegistry,
    pub(super) selection_state: Option<SelectionState>,
    pub(super) clipboard: ClipboardState,
    pub(super) last_esc: Option<Instant>,
    /// The last key was a `Ctrl+C` that copied, see [`Self::handle_ctrl`].
    quit_copied: bool,
    pub(super) last_quit: Option<Instant>,
    pub(crate) storage: StateDir,
    /// The folder trust state this run was started with. Frozen at startup on
    /// purpose: a kind the project adds mid-session is not something the user
    /// was shown, so `/trust` must not cover it and the next start asks.
    pub(crate) trust: TrustState,
    pub(crate) paste_rx: Vec<oneshot::Receiver<Result<PastedContent, String>>>,
    pub(crate) mouse_paste_rx: Vec<oneshot::Receiver<Option<String>>>,
    storage_writer: Arc<StorageWriter>,
    last_sent: Option<Sent>,
    pub(crate) shell: shell::ShellState,
    pub(crate) ui_config: UiConfig,
    /// Actions produced outside key handling, drained by the event loop.
    pub(super) pending_actions: Vec<Action>,
    pub(super) restoring: Arc<AtomicBool>,
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        model: &Model,
        session: OpenSession,
        storage: StateDir,
        available_models: Arc<ArcSwapOption<ModelList>>,
        picker_memory: Arc<PickerMemory>,
        storage_writer: Arc<StorageWriter>,
        ui_config: UiConfig,
        input_history_size: usize,
        custom_commands: Arc<[pi_agent::command::CustomCommand]>,
    ) -> Self {
        scrollbar::set_enabled(ui_config.scrollbar);
        let state = SessionState::from_session(session, model);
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
        Self {
            chats: vec![Chat::new(state.session.id, None, "Main".into(), ui_config.clone())],
            active_chat: 0,
            chat_index: HashMap::new(),
            deleted_tasks: HashSet::new(),
            input_box,
            command_palette: CommandPalette::new(custom_commands),
            mention_popup: MentionPopup::new(),
            theme_picker: ThemePicker::new(),
            thinking_picker: ThinkingPicker::new(),
            model_picker: ModelPicker::new(available_models).sharing(picker_memory),
            session_picker: SessionPicker::new(),
            fork_picker: ForkPicker::new(),
            tree_selector: TreeSelector::new(),
            alert_modal: AlertModal::new(),
            help_modal: HelpModal::new(),
            usage_modal: UsageModal::new(),
            search_modal: SearchModal::new(),
            file_picker: FilePickerModal::new(),
            choice_prompt: ChoicePrompt::new(),
            questionnaire_prompt: QuestionnairePrompt::default(),
            deferred: Vec::new(),
            text_prompt: TextPrompt::new(),
            widgets: ExtensionWidgets::new(),
            extension_title: None,
            status_bar: StatusBar::new(flash),
            flash_rows: 1,
            status: Status::Idle,
            state,
            exit_request: ExitRequest::None,
            exit_on_done: false,
            queue: MessageQueue::default(),
            recoverable_queue: Vec::new(),
            run_id: 0,
            retry_info: None,
            repaint_owed: false,
            zones: ZoneRegistry::new(),
            selection_state: None,
            clipboard: ClipboardState::new(),
            last_esc: None,
            quit_copied: false,
            last_quit: None,
            storage,
            trust: TrustState::Inert,
            paste_rx: vec![],
            mouse_paste_rx: vec![],
            storage_writer,
            last_sent: None,
            shell: shell::ShellState::default(),
            ui_config,
            pending_actions: Vec::new(),
            restoring: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn main_chat(&mut self) -> &mut Chat {
        &mut self.chats[MAIN_CHAT]
    }

    fn is_main_chat(&self) -> bool {
        self.active_chat == MAIN_CHAT
    }

    /// Whether the chat in front shows the input box. A task tab is a transcript and nothing else: pi's
    /// subagents are sessions of their own, so a message typed here has no inbox to reach.
    pub(super) fn chat_accepts_input(&self) -> bool {
        self.is_main_chat()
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
        if self.status == Status::Streaming {
            return Placeholder::Queue;
        }
        if self.state.session.messages().is_empty() {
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

    /// The host answered `get_commands` after the tab was already on screen: the custom half of the `/`
    /// palette is the host's, and it arrives with everything else a late connect fills in.
    pub(crate) fn set_commands(&mut self, commands: Arc<[pi_agent::command::CustomCommand]>) {
        self.command_palette.set_commands(commands);
    }

    /// `[ui]` re-applied while the client runs. Everything the app reads per use (`ui.shell`, the
    /// mouse's scroll lines) follows from the copy this stores; the input box and the flash keep theirs,
    /// and each chat is told, since a panel copied the settings when it was built.
    pub(crate) fn set_ui_config(&mut self, config: UiConfig) {
        self.input_box.set_max_lines(config.max_input_lines);
        self.status_bar.flash_duration = config.flash_duration();
        for chat in &mut self.chats {
            chat.set_ui_config(&config);
        }
        self.ui_config = config;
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
                std::mem::take(&mut self.deferred)
            }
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
        // The retry itself is a `prompt` on the driver's command channel; all this side still owns is the
        // park flag, which every chat that had one drops here so a second Enter cannot park again.
        for chat in &mut self.chats {
            chat.auth_parked = false;
        }
    }

    fn scroll_at(&mut self, column: u16, row: u16, delta: i32) -> Option<SelectionZone> {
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
        if self.tree_selector.is_open() {
            return None;
        }
        try_picker!(self.fork_picker);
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
        if key::SESSIONS.matches(key) {
            return Some(self.run_builtin(BuiltinAction::SessionPicker));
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
        if key::SCROLL_HOME.matches(key) || key::SCROLL_TOP.matches(key) {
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
            // The host is blocked on this dialog, so the selection keys and Enter answer it here rather
            // than reaching anything behind it. The answer leaves as a command, `extension_ui_response`.
            KeyboardOwner::Questionnaire => Some(match self.questionnaire_prompt.handle_key(key) {
                QuestionnaireAction::Answer { id, value } => vec![Action::AnswerQuestionnaire { id, value }],
                QuestionnaireAction::Consumed => vec![],
            }),
            KeyboardOwner::Choice => Some(match self.choice_prompt.handle_key(key) {
                ChoiceAction::Answer { id, answer } => vec![Action::AnswerChoice { id, answer }],
                ChoiceAction::Consumed => vec![],
            }),
            // The host is blocked on this dialog, so Enter answers it and Esc cancels it here rather than
            // reaching anything behind it. The answer leaves as a command, `extension_ui_response`.
            KeyboardOwner::TextPrompt => Some(match self.text_prompt.handle_key(key) {
                PromptAction::Answer { id, value } => vec![Action::AnswerText { id, value }],
                PromptAction::Consumed => vec![],
            }),
            KeyboardOwner::Help => {
                self.help_modal.handle_key(key);
                Some(vec![])
            }
            KeyboardOwner::Usage => {
                self.usage_modal.handle_key(key);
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
                // A deleted row the host already holds goes with `clear_queue`: the host would deliver it
                // after the user deleted it, which is the one thing a delete must not do.
                let delivered = match key.code {
                    KeyCode::Up => {
                        self.queue.move_focus_up();
                        false
                    }
                    KeyCode::Down => {
                        self.queue.move_focus_down();
                        false
                    }
                    KeyCode::Enter => self.queue.remove_focused(),
                    KeyCode::Esc => {
                        self.queue.unfocus();
                        false
                    }
                    _ if key::QUIT.matches(key) => {
                        self.queue.unfocus();
                        false
                    }
                    _ if key::POP_QUEUE.matches(key) => self.queue.remove(0),
                    _ => false,
                };
                Some(if delivered {
                    vec![Action::ClearQueue]
                } else {
                    Vec::new()
                })
            }
            KeyboardOwner::TreePicker => Some(match self.tree_selector.handle_key(key) {
                TreeAction::Consumed => vec![],
                TreeAction::AlreadyHere => {
                    self.tree_selector.close();
                    self.status_bar.flash(ALREADY_HERE_MSG.into());
                    vec![]
                }
                // pi closes the selector before it moves; the row is redrawn from the new leaf when the
                // host answers, so the panel has nothing left to say.
                TreeAction::Navigate {
                    entry_id,
                    summarize,
                    instructions,
                    editor_text,
                } => {
                    self.tree_selector.close();
                    vec![Action::NavigateTree {
                        entry_id,
                        summarize,
                        instructions,
                        editor_text,
                    }]
                }
                TreeAction::Copy(text) => {
                    self.copy(&text);
                    vec![]
                }
                TreeAction::Close => {
                    self.tree_selector.close();
                    vec![]
                }
            }),
            KeyboardOwner::ForkPicker => Some(match self.fork_picker.handle_key(key) {
                ForkPickerAction::Consumed => vec![],
                ForkPickerAction::Fork(entry) => self.fork_to(entry),
                ForkPickerAction::Close => vec![],
            }),
            KeyboardOwner::ThemePicker => Some(match self.theme_picker.handle_key(key) {
                ThemePickerAction::Consumed => vec![],
                ThemePickerAction::Closed => vec![],
            }),
            KeyboardOwner::ThinkingPicker => Some(match self.thinking_picker.handle_key(key) {
                ThinkingPickerAction::Select(level) => {
                    self.thinking_picker.close();
                    vec![Action::SetThinkingLevel(level)]
                }
                ThinkingPickerAction::Consumed | ThinkingPickerAction::Close => vec![],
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
                ModelPickerAction::Close => vec![],
            }),
            KeyboardOwner::SessionPicker => Some(match self.session_picker.handle_key(key) {
                SessionPickerAction::Consumed => vec![],
                SessionPickerAction::Select(source) => vec![match source {
                    SessionSource::Client(id) => Action::SwitchSession(id),
                    SessionSource::Pi(path) => Action::OpenHostSession(path),
                }],
                SessionPickerAction::Delete(source) => vec![Action::DeleteSession(source)],
                SessionPickerAction::Rename { source, name } => {
                    vec![Action::RenameSession(source, name)]
                }
                SessionPickerAction::Close => vec![],
            }),
            KeyboardOwner::Chat => {
                // The command palette is the host's overlay over the chat
                // input, so it is answered here with the rest of them rather
                // than below the claims. The `@`-mention list is the composer's
                // own and answers only what the palette passed on: its token
                // starts with `@` and the palette's with `/`, so the two never
                // want the same key.
                match self.dispatch_command_palette(key) {
                    PaletteKey::Passthrough => match self.dispatch_mention(key) {
                        PaletteKey::Passthrough => None,
                        PaletteKey::Swallowed => Some(vec![]),
                        PaletteKey::Handled(actions) => Some(actions),
                    },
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
                PaletteKey::Handled(self.execute_command(cmd))
            }
            CommandAction::Complete(done) => {
                // An unchanged box is left alone, so the caret `Tab` already put after the name stays there
                // instead of being recomputed from a text that never moved.
                if done.text != self.input_box.buffer.value() {
                    self.input_box.rewrite_input_at(&done.text, done.caret);
                }
                // A completion is the palette's last word, as `Esc` is: pi's editor cancels its menu the
                // moment `Tab` or `Enter` applies a row, and an Enter after a completion is the composer's
                // send of what the box shows, not the palette's run of a row the user cannot see any more.
                self.command_palette.settle(&self.input_box.buffer);
                PaletteKey::Handled(vec![])
            }
            CommandAction::Passthrough => PaletteKey::Passthrough,
        }
    }

    /// The `@`-mention list, answered the way the command palette is: Ctrl keys and a composer without the
    /// keyboard pass by, and an accepted row puts the box back without sending it. `Tab` belongs to the
    /// read-only toggle everywhere else, which is why the list answers it only while it is on screen.
    fn dispatch_mention(&mut self, key: KeyEvent) -> PaletteKey {
        if !self.input_focused() || is_ctrl(&key) {
            return PaletteKey::Passthrough;
        }
        // Caught up before the key is answered, as the palette catches up: this dispatcher runs before the
        // frame that would read the box, so a `Tab` pressed the moment a token is typed would otherwise
        // meet a list built for the token before it — and pass on to the input, which accepts nothing.
        let buffer = &self.input_box.buffer;
        self.mention_popup.follow(buffer, &self.state.session.cwd);
        match self.mention_popup.handle_key(key, buffer) {
            MentionAction::Consumed => PaletteKey::Swallowed,
            MentionAction::Complete(done) => {
                if done.text != self.input_box.buffer.value() {
                    self.input_box.rewrite_input_at(&done.text, done.caret);
                }
                PaletteKey::Handled(vec![])
            }
            MentionAction::Passthrough => PaletteKey::Passthrough,
        }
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
            BuiltinAction::EditInput => return (true, vec![Action::EditInputInEditor]),
            BuiltinAction::PopQueue => {
                if self.pop_active_queue() {
                    return (true, vec![Action::ClearQueue]);
                }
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
                // The picker draws from the catalogue the host already answered; asking for it again is the
                // driver's `get_available_models`.
                self.model_picker
                    .open(&self.state.model.spec(), &self.state.tier_assignments);
                true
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
            BuiltinAction::SessionPicker => {
                self.open_session_picker(true);
                true
            }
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
    ///    keyboard sees it first, and a host dialog can always be cancelled.
    /// 2. [`Self::dispatch_overlay`]: the holder of the keyboard, in
    ///    [`KeyboardOwner`] order, which for the chat includes the `/` command
    ///    list.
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
        if key::SCROLL_END.matches(key) || key::SCROLL_BOTTOM.matches(key) {
            self.active_chat().enable_auto_scroll();
            return vec![];
        }

        self.handle_chat_key(key, mode)
    }

    /// A tab without an input box, see [`Self::chat_accepts_input`], answers only
    /// the mode toggle, and Esc goes back to the main chat.
    ///
    /// While the agent in front works, `Esc` drops a selection and arms the
    /// cancel in the same press, so stopping a turn never takes a second
    /// press. Idle, it only drops the selection, so it never arms the fork.
    fn handle_chat_key(&mut self, key: KeyEvent, mode: InputMode) -> Vec<Action> {
        if !self.chat_accepts_input() {
            return match key.code {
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

        // pi's `app.thinking.cycle`: a terminal sends `shift+tab` as `BackTab`, and it steps this
        // model's level ladder without leaving the composer. It runs before the input box, which answers
        // no `BackTab` at all, and `Tab` alone stays the read-only switch below.
        if key.code == KeyCode::BackTab {
            return self.cycle_thinking();
        }

        // pi's `app.message.dequeue`: the queued messages go back to the composer. It runs before the
        // input box, whose `Up` on the first line would recall history and leave the queue in place.
        if key::DEQUEUE.matches(key) {
            return self.restore_queue_to_editor();
        }

        let working = self.active_chat_working();
        if working && key.code == KeyCode::Esc {
            self.input_box.buffer.deselect();
            return self.handle_esc(working);
        }
        let input_action = self.input_box.handle_key(key, mode);
        match input_action {
            InputAction::Submit => {
                let sub = self.input_box.submit().unwrap_or_default();
                self.handle_submit(sub)
            }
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
                    KeyCode::Tab if !self.is_bash_input() => self.toggle_read_only(),
                    KeyCode::Esc => self.handle_esc(working),
                    _ => vec![],
                }
            }
            InputAction::ContinueLine | InputAction::Changed | InputAction::None => vec![],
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
                // pi's own `doubleEscapeAction`, whose default is the tree: the second escape rewinds,
                // and a user who set `fork` there gets the fork picker from both clients.
                match tree::double_escape_action() {
                    tree::DoubleEscape::Tree => self.open_tree_picker(),
                    tree::DoubleEscape::Fork => self.open_fork_picker(),
                    tree::DoubleEscape::None => vec![],
                }
            };
        }
        self.last_esc = Some(Instant::now());
        let hint = if in_subagent || working {
            FLASH_CANCEL
        } else {
            tree::double_escape_hint(tree::double_escape_action())
        };
        self.status_bar.flash(hint.to_owned());
        vec![]
    }

    /// True while something goes on without the user. Once it turns false Maki waits on them, and that is
    /// when a finished turn notifies. It never blocks input: the bar spins and the session reads "working",
    /// but a new prompt still queues right away.
    ///
    /// Only the turn and the queue count. maki also counted background tasks and a wake waiting in the
    /// session mailbox; those were its own agent's, and pi's subagents report into their own sessions.
    pub(crate) fn is_working(&self) -> bool {
        self.runs_turn()
    }

    /// Queued input counts as a turn: a restored queue item never passes through a run start here, so the
    /// status alone would miss it.
    fn runs_turn(&self) -> bool {
        self.status == Status::Streaming || !self.queue.is_empty()
    }

    fn status_motion(&self) -> Motion<'_> {
        Motion {
            working: self.is_working(),
            restoring: self.restoring.load(Ordering::Relaxed),
            retry: self.retry_info.as_ref(),
        }
    }

    /// `--exit-on-done`: the end of a turn exits the app. There is nothing to hold the exit for any more —
    /// maki waited on its own background tasks and mailbox receipts, and pi's agent is a child process whose
    /// death is the exit.
    pub(crate) fn exit_when_done(&mut self) {
        self.exit_on_done = true;
    }

    pub(crate) fn exits_on_done(&self) -> bool {
        self.exit_on_done
    }

    pub(crate) fn clear_exit_request(&mut self) {
        self.exit_request = ExitRequest::None;
    }

    fn quit(&mut self) -> Vec<Action> {
        self.quit_with(ExitRequest::Success)
    }

    /// A reload keeps the tab's in-memory session and rebuilds the UI around it.
    fn reload(&mut self) -> Vec<Action> {
        self.quit_with(ExitRequest::Reload)
    }

    /// `/new` swaps a fresh session under this tab.
    /// `/new`: a fresh session here, and on the host too — pi's `new_session` replaces its session
    /// object, so the two cannot drift into one tab rendering an empty transcript while the host still
    /// holds the conversation.
    fn start_new_session(&mut self) -> Vec<Action> {
        self.reset_session();
        vec![Action::NewSession]
    }

    /// An exit the user asks for goes now, never held.
    fn quit_with(&mut self, req: ExitRequest) -> Vec<Action> {
        self.save_input_history();
        self.exit_request = req;
        self.exit_on_done = false;
        vec![Action::ManualExit]
    }

    fn sending(&self, text: &str, has_images: bool) -> Sending {
        if self.turn_awaits_auth() {
            return Sending::AuthRetry;
        }
        Sending::of(text, has_images)
    }

    pub(crate) fn handle_submit(&mut self, mut sub: Submission) -> Vec<Action> {
        // The palette is the command *name* menu and shuts at the first space, so a built-in whose
        // arguments are in the box arrives here as a line rather than a row. It runs in the client, with
        // them, the way its row did. An image in the box keeps the line the host's: a command takes none,
        // and dropping what the user attached is not this route's to decide.
        let builtin = if sub.images.is_empty() {
            self.command_palette.command_line(&sub.text)
        } else {
            None
        };
        if let Some(cmd) = builtin {
            self.set_active_chat(MAIN_CHAT);
            return self.execute_command(cmd);
        }
        // A completed host command lands in the box under the name the palette lists it by, which carries
        // the client's own scope: the host expands the command line itself, and no scope is part of it.
        if let Some(line) = self.command_palette.host_command_line(&sub.text) {
            sub.text = line;
        }
        let sending = self.sending(&sub.text, !sub.images.is_empty());
        self.retry_auth();
        match sending {
            Sending::AuthRetry | Sending::Nothing => vec![],
            Sending::Exit => self.quit(),
            Sending::Shell(prefix) => self.run_shell_line(prefix),
            // Only the main chat has an input box, see [`Self::chat_accepts_input`].
            Sending::Message => self.submit_or_queue(sub.into()),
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
        let _ = self.stop_task(&id);
        vec![]
    }

    /// `None` means the owner has no [`Overlay`] of its own, as for the queue
    /// focus and the chat.
    fn overlay(&self, owner: KeyboardOwner) -> Option<&dyn Overlay> {
        Some(match owner {
            KeyboardOwner::Alert => &self.alert_modal,
            KeyboardOwner::Questionnaire => &self.questionnaire_prompt,
            KeyboardOwner::Choice => &self.choice_prompt,
            KeyboardOwner::TextPrompt => &self.text_prompt,
            KeyboardOwner::Help => &self.help_modal,
            KeyboardOwner::Usage => &self.usage_modal,
            KeyboardOwner::Search => &self.search_modal,
            KeyboardOwner::FilePicker => &self.file_picker,
            KeyboardOwner::TreePicker => &self.tree_selector,
            KeyboardOwner::ForkPicker => &self.fork_picker,
            KeyboardOwner::ThemePicker => &self.theme_picker,
            KeyboardOwner::ThinkingPicker => &self.thinking_picker,
            KeyboardOwner::ModelPicker => &self.model_picker,
            KeyboardOwner::SessionPicker => &self.session_picker,
            KeyboardOwner::Queue | KeyboardOwner::Chat => return None,
        })
    }

    fn overlay_mut(&mut self, owner: KeyboardOwner) -> Option<&mut dyn Overlay> {
        Some(match owner {
            KeyboardOwner::Alert => &mut self.alert_modal,
            KeyboardOwner::Questionnaire => &mut self.questionnaire_prompt,
            KeyboardOwner::Choice => &mut self.choice_prompt,
            KeyboardOwner::TextPrompt => &mut self.text_prompt,
            KeyboardOwner::Help => &mut self.help_modal,
            KeyboardOwner::Usage => &mut self.usage_modal,
            KeyboardOwner::Search => &mut self.search_modal,
            KeyboardOwner::FilePicker => &mut self.file_picker,
            KeyboardOwner::TreePicker => &mut self.tree_selector,
            KeyboardOwner::ForkPicker => &mut self.fork_picker,
            KeyboardOwner::ThemePicker => &mut self.theme_picker,
            KeyboardOwner::ThinkingPicker => &mut self.thinking_picker,
            KeyboardOwner::ModelPicker => &mut self.model_picker,
            KeyboardOwner::SessionPicker => &mut self.session_picker,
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
        self.choice_prompt.is_open()
            || self.questionnaire_prompt.is_open()
            || self.text_prompt.is_open()
            || self.turn_awaits_auth()
    }

    pub(crate) fn attention(&self) -> Option<Notification> {
        // Any of the host's four dialog methods blocks until the user answers, so each one rings while the
        // user is away and says so in the program status. None of them names a tool: pi's wire has no
        // permission to request.
        if self.choice_prompt.is_open() || self.questionnaire_prompt.is_open() || self.text_prompt.is_open() {
            return Some(Notification::QuestionRequested);
        }
        if self.turn_awaits_auth() {
            return Some(Notification::AuthenticationRequired);
        }
        None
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

            | self.status_bar.poll_branch_update()
            | self.status_bar.clear_expired_hint(self.flash_rows)
            | self.model_picker.refresh(&self.state.tier_assignments)

            | Dirty::from(self.input_box.poll_decor())
            | self.tick_file_picker()
            | self.mention_popup.tick()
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
            | KeyboardOwner::Choice
            | KeyboardOwner::Help
            | KeyboardOwner::Usage
            | KeyboardOwner::Queue => {}
            // Only the typed answer has a field: the window's own rows take no text.
            KeyboardOwner::Questionnaire => self.questionnaire_prompt.handle_paste(text),
            KeyboardOwner::TextPrompt => self.text_prompt.handle_paste(text),
            KeyboardOwner::Search => {
                self.search_modal.handle_paste(text);
                self.refresh_search_matches();
            }
            KeyboardOwner::FilePicker => self.file_picker.handle_paste(text),
            KeyboardOwner::TreePicker => {}
            KeyboardOwner::ForkPicker => self.fork_picker.handle_paste(text),
            KeyboardOwner::ThemePicker => self.theme_picker.handle_paste(text),
            KeyboardOwner::ThinkingPicker => self.thinking_picker.handle_paste(text),
            KeyboardOwner::ModelPicker => self.model_picker.handle_paste(text),
            KeyboardOwner::SessionPicker => self.session_picker.handle_paste(text),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench_support::{app, input_value};
    use crate::components::command::ParsedCommand;
    use pi_agent::command::CustomCommand;
    use pi_providers::{Effort, ThinkingConfig};
    use pi_storage::StateDir;

    /// A model that reasons and names every rung, so a test can walk the whole ladder.
    fn thinking_model(app: &mut App) {
        app.state.model.reasoning = true;
        app.state.model.thinking_level_map = ThinkingConfig::LADDER
            .into_iter()
            .filter_map(|level| match level {
                ThinkingConfig::Off => Some(("off".to_string(), Some("off".to_string()))),
                ThinkingConfig::Effort(effort) => {
                    Some((effort.as_str().to_string(), Some(effort.as_str().to_string())))
                }
                ThinkingConfig::Adaptive => None,
            })
            .collect();
    }

    fn command(name: &str, args: &str) -> ParsedCommand {
        ParsedCommand {
            name: name.to_string(),
            args: args.to_string(),
        }
    }

    /// `/thinking <level>` is the client's line for pi's `set_thinking_level`: the tab carries the level
    /// (the footer and the session file read it) and the action sends it to the host.
    #[tokio::test]
    async fn the_thinking_command_sets_the_level_the_model_has() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        thinking_model(&mut app);

        let actions = app.execute_command(command("/thinking", "max"));

        assert!(
            matches!(
                actions.as_slice(),
                [Action::SetThinkingLevel(ThinkingConfig::Effort(Effort::Max))]
            ),
            "the level has to reach the host, or the tab and the run disagree"
        );
    }

    /// A level the model does not have is refused with the ones it does, before anything is sent: pi's own
    /// command answers the same way, and a silent clamp would leave the footer saying `max` while the run
    /// uses `high`.
    #[tokio::test]
    async fn a_level_the_model_lacks_is_refused_with_what_it_has() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.state.model.reasoning = true;

        let actions = app.execute_command(command("/thinking", "max"));

        assert!(actions.is_empty(), "nothing was asked of the host");
        assert_eq!(app.state.thinking, ThinkingConfig::Off, "the level did not move");
        let flash = app.status_bar.flash_text().unwrap_or_default();
        assert!(
            flash.contains("Available levels: off, minimal, low, medium, high."),
            "the refusal names what the model has: {flash}"
        );
    }

    /// A bare name is pi's selector, drawn from this model's ladder with the level it runs on marked.
    #[tokio::test]
    async fn a_bare_thinking_opens_the_level_window() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        thinking_model(&mut app);
        app.state.thinking = ThinkingConfig::Effort(Effort::High);

        let actions = app.execute_command(command("/thinking", ""));

        assert!(actions.is_empty(), "opening a window asks the host nothing");
        assert!(app.thinking_picker.is_open());
    }

    /// `shift+tab` is pi's `app.thinking.cycle`: it steps the ladder without leaving the composer, and a
    /// model with one rung says so instead of cycling in place.
    #[tokio::test]
    async fn shift_tab_cycles_the_models_ladder() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        thinking_model(&mut app);
        app.state.thinking = ThinkingConfig::Effort(Effort::High);

        let actions = app.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE));

        assert!(
            matches!(
                actions.as_slice(),
                [Action::SetThinkingLevel(ThinkingConfig::Effort(Effort::XHigh))]
            ),
            "the next rung is the one after the level the tab runs on"
        );
    }

    /// A model that cannot reason has one rung, so the chord says what pi says rather than sending a level
    /// the host would clamp away.
    #[tokio::test]
    async fn shift_tab_on_a_model_without_thinking_says_so() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));

        let actions = app.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE));

        assert!(actions.is_empty());
        assert_eq!(app.status_bar.flash_text(), Some(THINKING_UNSUPPORTED_MSG));
    }

    /// `Tab` applies the row and cancels the menu, the way pi's editor does: the composer keeps the
    /// completed line, and the palette leaves the next Enter to it.
    #[tokio::test]
    async fn tab_applies_the_row_and_closes_the_menu() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.set_commands(Arc::from([CustomCommand::host_command(
            "skill:deep-research",
            "Multi-agent deep research",
        )]));

        for ch in "/skill:deep".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

        assert_eq!(
            input_value(&app),
            "/user:skill:deep-research ",
            "the name the row holds, with the space its arguments start after"
        );
        assert!(app.queue.is_empty(), "nothing went out");
        assert!(
            !app.command_palette.is_active(&app.input_box.buffer),
            "the menu is done, so the next Enter is the composer's"
        );
    }

    /// A draft the client lands whole takes the caret at its end, where pi's `setText` puts it: a command
    /// restored from a draft opens the list without anyone moving the caret to its head first.
    #[tokio::test]
    async fn a_restored_command_draft_opens_the_menu() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.set_commands(Arc::from([CustomCommand::host_command(
            "skill:deep-research",
            "Multi-agent deep research",
        )]));

        app.fill_composer("/skill:deep");

        assert_eq!(input_value(&app), "/skill:deep");
        assert!(
            app.command_palette.is_active(&app.input_box.buffer),
            "the restored draft is a word just typed, so the list reads it"
        );
    }

    /// The menu reads the caret, not the box: a draft with text already in it opens the list on `/` typed
    /// at its head, so a skill is picked without throwing the draft away first.
    #[tokio::test]
    async fn a_slash_at_the_head_of_a_draft_opens_the_menu() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.set_commands(Arc::from([CustomCommand::host_command(
            "skill:deep-research",
            "Multi-agent deep research",
        )]));

        for ch in "research the diff".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Home, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));

        assert_eq!(input_value(&app), "/research the diff", "the draft stays where it was");
        assert!(
            app.command_palette.is_active(&app.input_box.buffer),
            "the word in front of the caret is the one the list reads"
        );

        for ch in "deep".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(
            input_value(&app),
            "/user:skill:deep-research research the diff",
            "the row takes the word, and the draft behind it stays"
        );
    }

    /// What the menu must not do: come back on the prompt typed behind a completed name. `Tab` wrote
    /// `/user:skill:deep-research `, the space ends the name menu, and the text after it is the user's.
    #[tokio::test]
    async fn typing_behind_a_completion_leaves_the_menu_shut() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.set_commands(Arc::from([CustomCommand::host_command(
            "skill:deep-research",
            "Multi-agent deep research",
        )]));

        for ch in "/skill:deep".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        for ch in " research the diff".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }

        assert!(
            !app.command_palette.is_active(&app.input_box.buffer),
            "the arguments are the user's to type, not another search for the name"
        );
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(
            app.queue.text_messages(),
            vec!["/skill:deep-research research the diff".to_string()],
            "the next Enter is the composer's send of what the box shows"
        );
    }

    /// A built-in whose arguments are typed reaches the client's own run of it, from the submit: the
    /// palette shut at the space, so no row is left to run the argument the user typed.
    #[tokio::test]
    async fn a_builtins_typed_arguments_run_from_the_submit() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));

        for ch in "/compact keep the failing test names".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        let actions = app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        match actions.as_slice() {
            [Action::Compact(Some(instructions))] => {
                assert_eq!(instructions, "keep the failing test names")
            }
            _ => panic!("the typed arguments did not reach /compact"),
        }
        assert!(
            app.queue.is_empty(),
            "a built-in is the client's, not a prompt for the host"
        );
    }

    /// Enter on a bare name that reads arguments fills it in instead of running it, so the arguments the
    /// host waits for are the user's to type. The send waits for an Enter the palette no longer answers.
    #[tokio::test]
    async fn enter_on_a_bare_name_holds_it_for_the_arguments() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.set_commands(Arc::from([CustomCommand::host_command(
            "skill:deep-research",
            "Multi-agent deep research",
        )]));

        for ch in "/skill:deep".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let completed = "/user:skill:deep-research ";
        assert_eq!(input_value(&app), completed, "Enter completes the name it lists");
        assert!(app.queue.is_empty(), "nothing went out");

        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        assert_eq!(
            app.queue.text_messages(),
            vec!["/skill:deep-research".to_string()],
            "the send is the command line the host expands, without the client's own scope"
        );
    }

    /// pi's own tui scrolls to the transcript end on `ctrl+end`, so the key
    /// reaches the scroll rather than the composer's line end.
    #[tokio::test]
    async fn ctrl_end_follows_new_output_again() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.active_chat().scroll_to_top();
        assert!(
            !app.active_chat().auto_scroll(),
            "reading from the top unpins the view"
        );

        app.handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL));

        assert!(
            app.active_chat().auto_scroll(),
            "ctrl+end scrolls to the latest message and follows it"
        );
    }

    /// pi's own tui pairs `ctrl+end` with `ctrl+home`, which unpins the view
    /// and returns to the first message.
    #[tokio::test]
    async fn ctrl_home_returns_to_the_first_message() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        assert!(
            app.active_chat().auto_scroll(),
            "a fresh tab follows new output"
        );

        app.handle_key(KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL));

        let pos = app.active_chat().scroll_pos();
        assert_eq!((pos.seg, pos.row), (0, 0), "ctrl+home reads from the top");
        assert!(
            !app.active_chat().auto_scroll(),
            "reading from the top unpins the view"
        );
    }

    /// `Tab` on an empty box is the read-only switch. The host's `/readonly` command is the only route, so
    /// it leaves as the driver command and never as a queued prompt.
    #[tokio::test]
    async fn tab_on_an_empty_box_toggles_read_only() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.set_commands(Arc::from([CustomCommand::host_command(
            "readonly",
            "Toggle read-only mode",
        )]));

        let actions = app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

        assert!(
            matches!(actions.as_slice(), [Action::ToggleReadOnly]),
            "the switch leaves as the driver command"
        );
        assert!(app.queue.is_empty(), "the switch is a command, not a prompt");
        assert_eq!(app.status_bar.flash_text(), None);
    }

    /// Without the extension's command there is nothing safe to send: a `/readonly` the host does not
    /// register would reach the model as ordinary text. The switch says so and stays off, and the badge
    /// follows the status line the extension publishes.
    #[tokio::test]
    async fn the_read_only_switch_is_off_without_the_extensions_command() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));

        let actions = app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

        assert!(actions.is_empty(), "nothing reaches the host");
        assert!(
            app.status_bar
                .flash_text()
                .is_some_and(|text| text.contains("/readonly")),
            "the refusal names the missing command"
        );
        assert_eq!(
            app.badge().0.as_ref(),
            "[BUILD]",
            "the default is the build label"
        );

        app.status_bar
            .set_status(crate::app::readonly::READ_ONLY_STATUS_KEY, Some("read-only"));
        assert_eq!(app.badge().0.as_ref(), "[READ-ONLY]");

        app.status_bar
            .set_status(crate::app::readonly::READ_ONLY_STATUS_KEY, None);
        assert_eq!(
            app.badge().0.as_ref(),
            "[BUILD]",
            "the extension cleared its status, so the label is back"
        );
    }

    /// The badge names the workflow pstack publishes as a status row, and goes back to the build label when
    /// the row names no mode: a loop count and the `off` note carry other facts, not the mode. Read-only is
    /// the stricter mode, so its label outranks the workflow's.
    #[tokio::test]
    async fn the_badge_names_the_workflow_pstack_says_is_on() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        let theme = crate::theme::current();

        assert_eq!(app.badge().0.as_ref(), "[BUILD]");

        app.status_bar
            .set_status("pstack", Some("🚀 poteto mode"));
        assert_eq!(app.badge().0.as_ref(), "[POTETO]");
        assert_eq!(app.badge().1.fg, Some(theme.mode_poteto));

        app.status_bar
            .set_status("pstack", Some("🔭 wayfinder mode"));
        assert_eq!(app.badge().0.as_ref(), "[WAYFINDER]");
        assert_eq!(app.badge().1.fg, Some(theme.mode_wayfinder));
        assert_ne!(theme.mode_poteto, theme.mode_wayfinder);

        app.status_bar
            .set_status(crate::app::readonly::READ_ONLY_STATUS_KEY, Some("read-only"));
        assert_eq!(
            app.badge().0.as_ref(),
            "[READ-ONLY]",
            "the read-only switch outranks the workflow"
        );
        app.status_bar
            .set_status(crate::app::readonly::READ_ONLY_STATUS_KEY, None);
        assert_eq!(app.badge().0.as_ref(), "[WAYFINDER]", "the workflow is back");

        // An armed loop writes its own key, so the count never takes the badge off the mode.
        app.status_bar
            .set_status("pstack-loop", Some("pstack: loop 3/5"));
        assert_eq!(
            app.badge().0.as_ref(),
            "[WAYFINDER]",
            "a count leaves the workflow in the badge"
        );

        app.status_bar.set_status("pstack", None);
        assert_eq!(app.badge().0.as_ref(), "[BUILD]", "the workflow's row is gone");
    }

    /// The composer frame carries the level the next call reasons with, which is pi's own editor-border
    /// signal: off is the frame's grey rung, and a raised level paints its own. A shell line and the
    /// read-only switch keep the mode's colour, and a running turn dims the frame whatever the level is.
    #[tokio::test]
    async fn the_composer_frame_names_the_thinking_level() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        thinking_model(&mut app);
        let theme = crate::theme::current();

        assert_eq!(
            app.separator_style().fg,
            Some(theme.thinking_border(ThinkingConfig::Off)),
            "off is the frame's own grey"
        );

        app.state.set_thinking(ThinkingConfig::Effort(Effort::Max));
        assert_eq!(
            app.separator_style().fg,
            Some(theme.thinking_border(ThinkingConfig::Effort(Effort::Max))),
            "the frame follows the level the host will run"
        );

        app.status_bar
            .set_status(crate::app::readonly::READ_ONLY_STATUS_KEY, Some("read-only"));
        assert_eq!(
            app.separator_style().fg,
            Some(theme.mode_read_only),
            "the read-only switch outranks the level"
        );
        app.status_bar
            .set_status(crate::app::readonly::READ_ONLY_STATUS_KEY, None);

        for ch in "!ls".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        assert_eq!(
            app.separator_style().fg,
            Some(theme.mode_bash),
            "a shell line keeps its own colour"
        );

        app.status = Status::Streaming;
        assert_eq!(
            app.separator_style(),
            theme.input_border,
            "a running turn dims the frame, level or no level"
        );
    }

    /// `<alt+up>` is pi's dequeue and reaches the queue, not the input box: an `Up` would recall the sent
    /// text from history and leave the original pending, so an edit would go out beside it rather than
    /// replace it.
    #[tokio::test]
    async fn alt_up_takes_the_queue_back_to_the_composer() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        for ch in "wire the picker rows".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(
            app.queue.text_messages(),
            vec!["wire the picker rows".to_string()],
            "the typed line is waiting"
        );

        let actions = app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));

        assert_eq!(input_value(&app), "wire the picker rows");
        assert!(
            app.queue.is_empty(),
            "the composer owns the text now, so the queue must not keep a copy"
        );
        assert!(
            actions.is_empty(),
            "nothing was delivered, so the host holds nothing to withdraw"
        );
    }

    /// Ctrl+Q drops the front of the panel. A front the host already holds is withdrawn with
    /// `clear_queue`, or deleting the row would still send its text.
    #[tokio::test]
    async fn dropping_a_delivered_queue_row_withdraws_it_on_the_host() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.submit_prompt(QueuedMessage {
            text: "wire the picker rows".into(),
            ..QueuedMessage::default()
        });
        app.mark_queued_prompt_delivered();

        let actions = app.handle_key(key::POP_QUEUE.to_key_event());

        assert!(app.queue.is_empty(), "the row is gone");
        assert!(
            matches!(actions.as_slice(), [Action::ClearQueue]),
            "the host must not deliver the message the user deleted"
        );
    }

    /// A row the host never received goes without a command: nothing on the host holds it.
    #[tokio::test]
    async fn dropping_an_undelivered_queue_row_asks_the_host_for_nothing() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.submit_prompt(QueuedMessage {
            text: "wire the picker rows".into(),
            ..QueuedMessage::default()
        });

        let actions = app.handle_key(key::POP_QUEUE.to_key_event());

        assert!(app.queue.is_empty(), "the row is gone");
        assert!(actions.is_empty(), "the host never held it");
    }

    /// With nothing waiting, `<alt+up>` says so instead of recalling history: the key means one thing, as
    /// it does in pi, and `Up` is still there for the history.
    #[tokio::test]
    async fn alt_up_with_nothing_queued_recalls_no_history() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        for ch in "sent earlier".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        app.queue.clear();
        assert!(input_value(&app).is_empty(), "the composer was cleared by the send");

        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));

        assert_eq!(input_value(&app), "", "no recall under the dequeue key");
        assert_eq!(
            app.status_bar.flash_text(),
            Some("No queued messages to restore")
        );
    }

    /// The fold chord reaches whichever host dialog holds the keyboard, through the same routing every
    /// other key takes: pi's overlay is hidden by its own listener, and this client owns the equivalent.
    #[tokio::test]
    async fn ctrl_bracket_folds_the_host_dialog_that_holds_the_keyboard() {
        use crate::components::choice_prompt::Ask;

        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.choice_prompt.push(Ask::Select {
            id: "q1".into(),
            title: "[Storage] Which engine?".into(),
            options: vec!["1. SQLite — one file".into(), "2. Postgres — a server".into()],
        });
        let fold = KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL);

        assert!(app.handle_key(fold).is_empty(), "the fold sends the host nothing");
        assert_eq!(app.choice_prompt.height(80), 1, "the card is one row");
        assert!(
            app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty(),
            "a folded card answers nothing"
        );
        assert!(app.choice_prompt.is_open(), "the host is still waiting");

        assert!(app.handle_key(fold).is_empty());
        assert!(app.choice_prompt.height(80) > 1, "the card is back in full");

        // The questionnaire asks one dialog at a time, so the choice card is gone when an `input` arrives.
        app.close_all_overlays();
        app.text_prompt
            .push("e1".into(), "Type your answer:".into(), None, None, false);
        assert!(app.handle_key(fold).is_empty());
        assert!(app.text_prompt.is_folded(), "the popup folds too");
        assert!(
            !app.has_modal_overlay(),
            "a folded popup covers nothing, so it blocks no click behind it"
        );
    }
}
