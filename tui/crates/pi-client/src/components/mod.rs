pub(crate) mod alert_modal;
pub(crate) mod choice_prompt;
pub(crate) mod questionnaire_prompt;
pub(crate) mod code_view;
pub mod command;
pub(crate) mod extension_widgets;
pub(crate) mod file_picker;
pub(crate) mod fork_picker;
pub(crate) mod form;
pub(crate) mod help_modal;
pub mod input;
pub mod keybindings;
pub(crate) mod list_picker;
pub(crate) mod mention;
pub mod messages;
pub(crate) mod modal;
pub(crate) mod model_picker;
pub mod queue_panel;
pub(crate) mod scrollbar;
pub(crate) mod search_modal;
pub(crate) mod session_picker;
pub(crate) mod session_rows;
pub mod status_bar;
pub(crate) mod streaming_content;
pub(crate) mod text_prompt;
pub(crate) mod theme_picker;
pub(crate) mod thinking;
pub(crate) mod thinking_picker;
pub(crate) mod toast;
pub(crate) mod tool_display;
pub(crate) mod tree;
pub(crate) mod usage_modal;

use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pi_agent::{TaskEnd, ToolInput, ToolOutput};
use pi_providers::{ImageSource, ModelTier, ThinkingConfig};
use ratatui::Frame;
use ratatui::buffer::{Buffer, CellWidth};
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use crate::styled::BufferSnapshot;

pub(crate) use pi_providers::IMAGE_PLACEHOLDER;

pub(crate) const CHEVRON: &str = "❯ ";

pub(crate) fn chevron_span() -> ratatui::text::Span<'static> {
    ratatui::text::Span::styled(CHEVRON, crate::theme::current().tool_dim)
}

/// A field's caret: the span it paints and the display column it should land
/// on, measured from the start of its line.
pub(crate) struct Caret {
    pub col: usize,
    pub span: Span<'static>,
}

/// Cells {spans} take once painted, the way ratatui counts them: it drops
/// every grapheme holding a control char, such as a pasted newline.
pub(crate) fn painted_width(spans: &[Span]) -> usize {
    spans
        .iter()
        .flat_map(|span| span.styled_graphemes(Style::default()))
        .map(|grapheme| usize::from(grapheme.symbol.cell_width()))
        .sum()
}

/// Lays {text} out as a field line after {prefix}, the char at {cursor_byte}
/// in {caret_style} and what follows it in {tail_style}. A caret on a control
/// char or at the end is painted as a space, the only thing that shows.
pub(crate) fn field_line(
    prefix: Vec<Span<'static>>,
    text: &str,
    cursor_byte: usize,
    caret_style: Style,
    tail_style: Style,
) -> (Line<'static>, Caret) {
    let (before, rest) = text.split_at(cursor_byte);
    let mut chars = rest.chars();
    let caret_char = chars.next().filter(|c| !c.is_control()).unwrap_or(' ');
    let mut spans = prefix;
    spans.push(Span::raw(before.to_owned()));
    let col = painted_width(&spans);
    let span = Span::styled(caret_char.to_string(), caret_style);
    spans.push(span.clone());
    spans.push(Span::styled(chars.as_str().to_owned(), tail_style));
    (Line::from(spans), Caret { col, span })
}

/// The cell of {caret} on {row} of {area}, but only if {buf} really holds the
/// caret there. ratatui decides whether text clips, wraps or merges into its
/// neighbour, and a copy of those rules would drift. So the cell is read back,
/// and a mismatch reports nothing rather than a guess. An overlay painted over
/// the field later is not seen.
pub(crate) fn painted_caret(
    buf: &Buffer,
    area: Rect,
    caret: &Caret,
    row: usize,
) -> Option<Position> {
    let x = u16::try_from(usize::from(area.x) + caret.col).ok()?;
    let y = u16::try_from(usize::from(area.y) + row).ok()?;
    let pos = Position::new(x, y);
    let cell = buf.cell(pos).filter(|_| area.contains(pos))?;
    let style = cell.style();
    let painted = caret.span.styled_graphemes(Style::default()).next()?;
    (cell.symbol() == painted.symbol && style.patch(caret.span.style) == style).then_some(pos)
}

/// Paints a one row text field into {area} and returns the cell of its caret.
pub(crate) fn render_field(
    frame: &mut Frame,
    area: Rect,
    prefix: Vec<Span<'static>>,
    text: &str,
    cursor_byte: usize,
    caret_style: Style,
) -> Option<Position> {
    let (line, caret) = field_line(prefix, text, cursor_byte, caret_style, Style::default());
    frame.render_widget(Paragraph::new(line), area);
    painted_caret(frame.buffer_mut(), area, &caret, 0)
}

pub(crate) trait Overlay {
    fn is_open(&self) -> bool;
    fn close(&mut self);
    /// Modal overlays block clicks behind them. The wheel ignores this flag:
    /// `App::scroll_at` decides per overlay where it goes.
    fn is_modal(&self) -> bool {
        true
    }
    /// Override when the overlay draws something that moves on the clock
    /// alone, like a spinner or a reveal. `App::cadence` asks every overlay,
    /// so this is the only place one has to say so.
    fn cadence(&self) -> crate::repaint::Cadence {
        crate::repaint::Cadence::IDLE
    }
}

/// The one row a folded host dialog leaves behind: the card or the popup is gone, the transcript has its
/// rows, and the host is still blocked. Both dialogs draw this row, so the question reads the same
/// wherever it came from, and it names the key that brings the dialog back.
pub(crate) fn folded_dialog_line() -> Line<'static> {
    let t = crate::theme::current();
    Line::from(vec![
        Span::styled("  question hidden", t.tool_dim),
        Span::styled(" · ", t.tool_dim),
        Span::styled(keybindings::key::FOLD.label, t.keybind_key),
        Span::styled(" to show it", t.tool_dim),
    ])
}

/// Paints [`folded_dialog_line`] into {area}, clearing what is under it first: a Paragraph writes only the
/// cells its text reaches, so the transcript row it lands on would otherwise run on to the right of the hint.
pub(crate) fn render_folded_row(frame: &mut Frame, area: Rect) {
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(folded_dialog_line()).style(Style::new().bg(crate::theme::background())),
        area,
    );
}

pub(crate) fn hint_line<K: AsRef<str>, V: AsRef<str>>(pairs: &[(K, V)]) -> Line<'static> {
    Line::from(hint_spans(pairs, "  "))
}

/// The same hints, sized for a bottom border: tighter gaps, and a space at
/// each end so they never touch a corner.
pub(crate) fn hint_footer<K: AsRef<str>, V: AsRef<str>>(pairs: &[(K, V)]) -> Line<'static> {
    let mut spans = hint_spans(pairs, " ");
    spans.push(Span::raw(" "));
    Line::from(spans).right_aligned()
}

fn hint_spans<K: AsRef<str>, V: AsRef<str>>(
    pairs: &[(K, V)],
    gap: &'static str,
) -> Vec<Span<'static>> {
    let t = crate::theme::current();
    let mut spans = Vec::with_capacity(pairs.len() * 3 + 1);
    for (key, desc) in pairs {
        spans.push(Span::raw(gap));
        for (i, part) in key.as_ref().split('/').enumerate() {
            if i > 0 {
                spans.push(Span::styled("/", t.tool_dim));
            }
            spans.push(Span::styled(part.to_string(), t.keybind_key));
        }
        spans.push(Span::styled(format!(" {}", desc.as_ref()), t.tool_dim));
    }
    spans
}

pub(crate) fn apply_scroll_delta(offset: u16, delta: i32) -> u16 {
    if delta > 0 {
        offset.saturating_sub(delta as u16)
    } else {
        offset.saturating_add(delta.unsigned_abs() as u16)
    }
}

pub fn is_ctrl(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT)
}

pub(crate) struct ModalScroll {
    offset: u16,
    max_offset: u16,
    viewport_h: u16,
    auto_scroll: bool,
}

impl ModalScroll {
    pub fn new() -> Self {
        Self {
            offset: 0,
            max_offset: 0,
            viewport_h: 0,
            auto_scroll: true,
        }
    }

    pub fn new_top() -> Self {
        Self {
            auto_scroll: false,
            ..Self::new()
        }
    }

    pub fn reset(&mut self) {
        let auto_scroll = self.auto_scroll;
        *self = Self::new();
        self.auto_scroll = auto_scroll;
    }

    pub fn offset(&self) -> u16 {
        self.offset
    }

    pub fn update_dimensions(&mut self, total: u16, viewport_h: u16) {
        self.viewport_h = viewport_h;
        self.max_offset = total.saturating_sub(viewport_h);
        if self.auto_scroll {
            self.offset = self.max_offset;
        } else {
            self.clamp();
            if self.offset >= self.max_offset {
                self.auto_scroll = true;
            }
        }
    }

    pub fn scroll(&mut self, delta: i32) {
        self.offset = apply_scroll_delta(self.offset, delta);
        self.clamp();
        self.auto_scroll = self.offset >= self.max_offset;
    }

    pub fn handle_key(&mut self, key_event: KeyEvent) -> bool {
        use keybindings::key;
        match key_event.code {
            KeyCode::Up => self.scroll(1),
            KeyCode::Down => self.scroll(-1),
            _ if key::SCROLL_HALF_UP.matches(key_event) => self.scroll(self.half_page()),
            _ if key::SCROLL_HALF_DOWN.matches(key_event) => self.scroll(-self.half_page()),
            _ if key::SCROLL_PAGE_UP.matches(key_event) => self.scroll(self.page()),
            _ if key::SCROLL_PAGE_DOWN.matches(key_event) => self.scroll(-self.page()),
            _ if key::SCROLL_LINE_UP.matches(key_event) => self.scroll(1),
            _ if key::SCROLL_LINE_DOWN.matches(key_event) => self.scroll(-1),
            _ if key::SCROLL_HOME.matches(key_event) || key::SCROLL_TOP.matches(key_event) => {
                self.offset = 0;
                self.auto_scroll = false;
            }
            _ if key::SCROLL_END.matches(key_event) || key::SCROLL_BOTTOM.matches(key_event) => {
                self.auto_scroll = true;
                self.offset = self.max_offset;
            }
            _ => return false,
        }
        true
    }

    fn half_page(&self) -> i32 {
        (self.viewport_h / 2).max(1) as i32
    }

    fn page(&self) -> i32 {
        self.viewport_h.max(1) as i32
    }

    fn clamp(&mut self) {
        self.offset = self.offset.min(self.max_offset);
    }
}

use std::path::PathBuf;

pub enum Action {
    ManualExit,
    ShellCommand {
        id: String,
        command: String,
        visible: bool,
    },
    /// Esc: the tab has already stopped drawing the run, and this names the `abort` the driver sends.
    CancelAgent {
        run_id: u64,
    },
    /// The user answered a `select`/`confirm` dialog (`extension_ui_request`): the driver writes the
    /// `extension_ui_response`, and the answer names the wire's own field — `value` for a picked option,
    /// `confirmed` for a yes/no, `cancelled` for a dismissal.
    AnswerChoice {
        id: String,
        answer: choice_prompt::ChoiceAnswer,
    },
    /// A text dialog's answer (`input`/`editor`): `Some` is the `value` the extension's `await` resolves
    /// with, `None` the cancellation Esc and Ctrl-C send.
    AnswerText {
        id: String,
        value: Option<String>,
    },
    /// A `custom_request`'s answer: `Some` is the JSON the extension's `await` resolves with, `None` the
    /// cancellation — Esc, or a kind this client does not draw.
    AnswerQuestionnaire {
        id: String,
        value: Option<String>,
    },
    /// The fork picker's fork, sent as pi's own `fork`: the tab adopts the branch pi cuts before the
    /// prompt `prompt`, counted `from_end` back from the newest so a compaction cannot shift it.
    ForkOnHost {
        from_end: usize,
        prompt: String,
    },
    /// Read pi's session tree for the picker: `get_tree`, once, when the picker opens.
    ReadTree,
    /// The tree picker's pick: pi's own in-session navigation, which moves the leaf and keeps the file.
    /// `summarize` and `instructions` are pi's branch-summary options for what is left behind.
    NavigateTree {
        entry_id: String,
        summarize: bool,
        instructions: Option<String>,
        /// pi's `editorText`: a user row's own text, which the composer takes back when it is empty.
        editor_text: Option<String>,
    },
    /// `set_model`, by `provider/id`. The host applies it; the client moves its own tab in step.
    ChangeModel(String),
    /// `set_thinking_level`: the level the next model call runs with. The tab keeps the same level as its
    /// intent, which is what the footer and the session file read.
    SetThinkingLevel(ThinkingConfig),
    /// The client's own role for a model in its picker. pi has no tiers, so this is client state.
    AssignTier(String, ModelTier),
    UnassignTier(String, ModelTier),
    /// `/compact`: the host rewrites its own history, so the request is a `compact` command.
    Compact(Option<String>),
    /// `<alt+up>`: the client took its queue back to the composer, and the host drops what it still
    /// holds as a queued `steer` so the withdrawal cannot deliver the same text twice.
    ClearQueue,
    /// The read-only switch, sent as the host's own `/readonly` extension command.
    ToggleReadOnly,
    /// A session the user picked from this client's own store: the tab opens that file and the host is
    /// told to follow it.
    SwitchSession(pi_storage::id::MakiId),
    /// A session the user picked from pi's store: nothing of it is on disk here, so the host opens the file
    /// and the tab is built from the conversation it then holds.
    OpenHostSession(PathBuf),
    /// `/new`: the host starts an empty session, so the tab and its conversation stay in step.
    NewSession,
    /// The session picker's Ctrl+D: remove the file the row draws. The event loop performs it — the
    /// client's own through its writer (a lock and its archives), pi's with pi's own rule (trash
    /// first when the tool is installed, then an unlink).
    DeleteSession(session_rows::SessionSource),
    /// `/resume`'s other mutation: give a session a name, in the store that owns it.
    RenameSession(session_rows::SessionSource, String),
    /// A URL to open in the user's browser, e.g. a provider's keys page.
    OpenUrl(String),
    EditInputInEditor,
    Suspend,
}

const ERROR_DISPLAY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ExitRequest {
    #[default]
    None,
    Success,
    Error,
    Reload,
}

impl ExitRequest {
    pub fn code(&self) -> i32 {
        match self {
            Self::None | Self::Success | Self::Reload => 0,
            Self::Error => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Status {
    Idle,
    Streaming,
    Error { message: String, since: Instant },
}

impl Status {
    pub fn error(message: String) -> Self {
        Self::Error {
            message,
            since: Instant::now(),
        }
    }

    pub fn is_error_expired(&self) -> bool {
        matches!(self, Self::Error { since, .. } if since.elapsed() >= ERROR_DISPLAY)
    }
}

impl PartialEq for Status {
    fn eq(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (Self::Idle, Self::Idle)
                | (Self::Streaming, Self::Streaming)
                | (Self::Error { .. }, Self::Error { .. })
        )
    }
}

pub struct RetryInfo {
    pub attempt: u32,
    pub message: String,
    pub deadline: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToolStatus {
    InProgress,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub struct DisplayMessage {
    pub role: DisplayRole,
    pub text: String,
    pub images: Vec<ImageSource>,
    pub tool_input: Option<Arc<ToolInput>>,
    pub tool_raw_input: Option<Arc<serde_json::Value>>,
    pub tool_output: Option<Arc<ToolOutput>>,
    pub live_output: Option<String>,
    pub annotation: Option<String>,
    pub timestamp: Option<String>,
    pub turn_usage: Option<String>,
    pub truncated_lines: usize,
    pub render_snapshot: Option<BufferSnapshot>,
    pub snapshot_theme_gen: u64,
    /// Only a click sets it, so thinking starts the way `ui.thinking_lines`
    /// says however the message got here.
    pub thinking_expanded: bool,
    /// A running row a Ctrl+B press would move now.
    pub movable: bool,
    /// Set once the call moved: the row keeps its receipt and follows the task.
    pub background: Option<BackgroundBadge>,
    /// The full body behind a one-line notice, shown when the row expands.
    pub detail: Option<NoticeDetail>,
    /// Whether [`Self::detail`] is shown. Only a click sets it, so a notice
    /// starts collapsed however it got here.
    pub detail_expanded: bool,
    /// On a notice that answers a background task: how the task ended.
    pub task_end: Option<BackgroundOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeDetail {
    pub text: String,
    pub markdown: bool,
}

/// How a moved call's row tracks its background task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundBadge {
    pub id: String,
    /// `None` after a restore: the row shows a neutral marker.
    pub started_at: Option<Instant>,
    pub outcome: Option<BackgroundOutcome>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundOutcome {
    Done,
    Error,
    Cancelled,
    /// The task died with the maki that ran it and never reported back.
    Lost,
}

impl From<TaskEnd> for BackgroundOutcome {
    fn from(end: TaskEnd) -> Self {
        match end {
            TaskEnd::Finished => Self::Done,
            TaskEnd::Failed => Self::Error,
            TaskEnd::Cancelled => Self::Cancelled,
            TaskEnd::Lost => Self::Lost,
        }
    }
}

impl DisplayMessage {
    pub fn new(role: DisplayRole, text: String) -> Self {
        Self {
            role,
            text,
            images: Vec::new(),
            tool_input: None,
            tool_raw_input: None,
            tool_output: None,
            live_output: None,
            annotation: None,
            timestamp: None,
            turn_usage: None,
            truncated_lines: 0,
            render_snapshot: None,
            snapshot_theme_gen: 0,
            thinking_expanded: false,
            movable: false,
            background: None,
            detail: None,
            detail_expanded: false,
            task_end: None,
        }
    }

    pub fn with_images(role: DisplayRole, text: String, images: Vec<ImageSource>) -> Self {
        let text = if text.trim().is_empty() && !images.is_empty() {
            IMAGE_PLACEHOLDER.into()
        } else {
            text
        };
        Self {
            images,
            ..Self::new(role, text)
        }
    }

    /// Whether its call still writes to the buf the row draws: a moved call
    /// until its badge has an outcome, any other one while it runs.
    pub fn streams(&self) -> bool {
        match (&self.background, &self.role) {
            (Some(badge), _) => badge.outcome.is_none(),
            (None, DisplayRole::Tool(tool)) => tool.status == ToolStatus::InProgress,
            (None, _) => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolRole {
    pub id: String,
    pub status: ToolStatus,
    pub name: Arc<str>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DisplayRole {
    User,
    Assistant,
    Thinking,
    Tool(Box<ToolRole>),
    Error,
    Done,
    /// One dim line about what the host told the model on the user's behalf.
    Notice,
}

impl DisplayRole {
    pub fn tool_name(&self) -> Option<&str> {
        match self {
            DisplayRole::Tool(t) => Some(&t.name),
            _ => None,
        }
    }
}

#[cfg(test)]
use pi_providers::ModelPricing;

#[cfg(test)]
pub(crate) const TEST_CONTEXT_WINDOW: u32 = 200_000;

/// `get_available_models`-shaped pricing: dollars per million, standard rates, with the cache columns pi
/// sends alongside.
#[cfg(test)]
pub(crate) fn test_pricing() -> ModelPricing {
    ModelPricing {
        input: 3.0,
        output: 15.0,
        cache_read: 0.30,
        cache_write: 3.75,
    }
}

/// A model as `get_available_models` reports one. Every field is the wire's, so a test that renders from it
/// exercises the same shape the host sends.
#[cfg(test)]
pub(crate) fn test_model() -> pi_providers::Model {
    pi_providers::Model {
        provider: "anthropic".into(),
        id: "test-model".into(),
        name: "Test Model".into(),
        api: None,
        context_window: TEST_CONTEXT_WINDOW,
        max_tokens: 8192,
        pricing: test_pricing(),
        input: vec![
            pi_providers::model::InputModality::Text,
            pi_providers::model::InputModality::Image,
        ],
        reasoning: true,
        thinking_level_map: Default::default(),
    }
}

/// Every symbol in the buffer, row by row, for `assert!(screen.contains(..))`.
#[cfg(test)]
pub(crate) fn buffer_text(buf: &ratatui::buffer::Buffer) -> String {
    buf.content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

#[cfg(test)]
pub(crate) fn key(code: crossterm::event::KeyCode) -> crossterm::event::KeyEvent {
    crossterm::event::KeyEvent {
        code,
        modifiers: crossterm::event::KeyModifiers::NONE,
        kind: crossterm::event::KeyEventKind::Press,
        state: crossterm::event::KeyEventState::NONE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::widgets::Widget;
    use test_case::test_case;

    const FIELD_PREFIX: &str = "❯ ";
    const FIELD_AREA: Rect = Rect::new(5, 7, 10, 3);
    const FIELD_SCREEN: Rect = Rect::new(0, 0, 40, 20);

    fn field_cell(col: u16, row: u16) -> Option<Position> {
        Some(Position::new(FIELD_AREA.x + col, FIELD_AREA.y + row))
    }

    #[test_case(10, 3, 7   ; "scroll_up")]
    #[test_case(10, -3, 13 ; "scroll_down")]
    #[test_case(0, 5, 0    ; "clamp_underflow")]
    fn apply_scroll_delta_cases(offset: u16, delta: i32, expected: u16) {
        assert_eq!(apply_scroll_delta(offset, delta), expected);
    }

    #[test_case("abc", 1 => ("❯ abc".to_string(), 3, "b".to_string()) ; "ascii_mid_text")]
    #[test_case("abc", 3 => ("❯ abc ".to_string(), 5, " ".to_string()) ; "ascii_at_the_end")]
    #[test_case("", 0 => ("❯  ".to_string(), 2, " ".to_string()) ; "empty_text")]
    #[test_case("a漢b", 4 => ("❯ a漢b".to_string(), 5, "b".to_string()) ; "after_a_wide_char")]
    #[test_case("a漢b", 1 => ("❯ a漢b".to_string(), 3, "漢".to_string()) ; "on_a_wide_char")]
    #[test_case("ab\ncd", 5 => ("❯ abcd ".to_string(), 6, " ".to_string()) ; "after_a_newline")]
    #[test_case("ab\n", 3 => ("❯ ab ".to_string(), 4, " ".to_string()) ; "after_a_trailing_newline")]
    #[test_case("ab\ncd", 2 => ("❯ ab cd".to_string(), 4, " ".to_string()) ; "on_a_newline")]
    #[test_case("ｶﾞx", 6 => ("❯ ｶﾞx".to_string(), 5, "x".to_string()) ; "after_a_halfwidth_voiced_mark")]
    fn field_line_places_the_caret(text: &str, cursor_byte: usize) -> (String, usize, String) {
        let (line, caret) = field_line(
            vec![Span::raw(FIELD_PREFIX)],
            text,
            cursor_byte,
            Style::new().reversed(),
            Style::default(),
        );
        let painted: String = line
            .spans
            .iter()
            .flat_map(|span| span.styled_graphemes(Style::default()))
            .map(|grapheme| grapheme.symbol)
            .collect();
        (painted, caret.col, caret.span.content.to_string())
    }

    fn painted_caret_in(text: &str, cursor_byte: usize, width: u16) -> Option<Position> {
        let area = Rect {
            width,
            ..FIELD_AREA
        };
        let mut buf = Buffer::empty(FIELD_SCREEN);
        let (line, caret) = field_line(
            vec![Span::raw(FIELD_PREFIX)],
            text,
            cursor_byte,
            Style::new().reversed(),
            Style::default(),
        );
        Paragraph::new(line).render(area, &mut buf);
        painted_caret(&buf, area, &caret, 0)
    }

    #[test_case("abc", 1, 10 => field_cell(3, 0) ; "mid_text")]
    #[test_case("abc", 3, 10 => field_cell(5, 0) ; "end_of_text_space")]
    #[test_case("a漢b", 4, 10 => field_cell(5, 0) ; "after_a_wide_char")]
    #[test_case("ｶﾞx", 6, 10 => field_cell(5, 0) ; "after_a_halfwidth_voiced_mark")]
    #[test_case("abcdefghij", 8, 10 => None ; "clipped_past_the_right_edge")]
    #[test_case("xxxxxx漢", 6, 9 => None ; "wide_caret_cut_by_the_edge")]
    #[test_case("a\u{301}b", 1, 10 => None ; "zero_width_caret_merges_into_its_neighbour")]
    fn painted_caret_reports_only_what_ratatui_painted(
        text: &str,
        cursor_byte: usize,
        width: u16,
    ) -> Option<Position> {
        painted_caret_in(text, cursor_byte, width)
    }
}
