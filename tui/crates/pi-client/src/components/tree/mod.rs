//! The session tree picker: pi's `/tree` selector, drawn by this client.
//!
//! The rows, the filters, the folds and the search are [`model`]'s; this module is the gesture and the
//! frame. A pick answers an entry id, and the event loop asks pi to move its leaf there — this client
//! decides nothing about the session, exactly as pi's own selector decides nothing.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use serde_json::Value;
use unicode_width::UnicodeWidthChar;

use self::model::{FilterMode, Ink, Rows, Segment};
use super::Overlay;
use super::modal::Modal;
use crate::text_buffer::TextBuffer;
use crate::theme;

pub(crate) mod model;

pub(crate) const TITLE: &str = " Session Tree ";
pub(crate) const NO_ENTRIES_MSG: &str = "No entries in session";
const CURSOR: &str = "› ";
const NO_CURSOR: &str = "  ";
const GUTTER_WIDTH: u16 = 2;
const MIN_ROWS: u16 = 5;
const MAX_VISIBLE_ANCHOR: usize = 20;
const MIN_VISIBLE_ANCHOR: usize = 4;
const MAX_ANCHOR_CONTEXT: usize = 12;
const MIN_ANCHOR_CONTEXT: usize = 2;
/// A label has no writer on this wire: pi's RPC has no command that appends a `label` entry, and the
/// extension context's session manager is read-only. The chord says so in the panel rather than doing
/// nothing.
const NO_LABEL_WRITE: &str =
    "pi's wire has no command to write a label, so a row can be read but not named here";

/// What a gesture answered.
pub(crate) enum TreeAction {
    Consumed,
    /// The row under the cursor is the leaf pi already has, so there is nowhere to move.
    AlreadyHere,
    /// Move pi's leaf to this entry, with pi's own summary option. `editor_text` is pi's
    /// `editorText`: a user row's own text, which the composer takes back when it is empty.
    Navigate {
        entry_id: String,
        summarize: bool,
        instructions: Option<String>,
        editor_text: Option<String>,
    },
    /// Put this text on the system clipboard.
    Copy(String),
    Close,
}

/// Where the one panel is: the rows, pi's three-row summary question, or the custom-instruction editor.
///
/// pi closes its selector and asks the question as a second dialog. One overlay with three stages keeps
/// the gesture in one place and keeps the "Esc goes back a step" rule readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Rows,
    Summary,
    Instructions,
}

/// pi's three answers, in pi's order.
const SUMMARY_ROWS: [&str; 3] = ["No summary", "Summarize", "Summarize with custom prompt"];
const SUMMARY_TITLE: &str = " Session Tree · Summarize branch? ";
const INSTRUCTIONS_TITLE: &str = " Session Tree · Custom summarization instructions ";

pub(crate) struct TreeSelector {
    rows: Option<Rows>,
    selected: usize,
    stage: Stage,
    /// Which of pi's three summary answers the cursor is on.
    summary_choice: usize,
    instructions: TextBuffer,
    /// The row the pick commits to, held while the summary question is answered.
    pending_entry: Option<String>,
    /// pi's `editorText` for that row: a user message's text, which the composer takes when it is empty.
    pending_editor_text: Option<String>,
    /// pi's `branchSummarySkipPrompt`: the question is not asked.
    skip_summary: bool,
    show_label_times: bool,
    notice: Option<String>,
    max_rows: u16,
}

impl TreeSelector {
    pub(crate) fn new() -> Self {
        Self {
            rows: None,
            selected: 0,
            stage: Stage::Rows,
            summary_choice: 0,
            instructions: TextBuffer::new(String::new()),
            pending_entry: None,
            pending_editor_text: None,
            skip_summary: false,
            show_label_times: false,
            notice: None,
            max_rows: MIN_ROWS,
        }
    }

    /// Open on `get_tree`'s answer, starting in pi's configured filter mode.
    ///
    /// {skip_summary} is pi's own `branchSummarySkipPrompt`: with it set, a pick moves the leaf without
    /// the question.
    pub(crate) fn open(&mut self, wire: &Value, mode: FilterMode, skip_summary: bool) -> Result<(), String> {
        let tree = model::Tree::from_wire(wire);
        if tree.len() == 0 {
            return Err(NO_ENTRIES_MSG.into());
        }
        let (rows, selected) = Rows::new(tree, mode);
        self.rows = Some(rows);
        self.selected = selected;
        self.stage = Stage::Rows;
        self.pending_entry = None;
        self.pending_editor_text = None;
        self.instructions = TextBuffer::new(String::new());
        self.skip_summary = skip_summary;
        self.notice = None;
        Ok(())
    }

    /// The rows stage's `Enter`: pi's own order, which is to say the summary question first and the
    /// leaf move after it. Picking the leaf the session already has is answered, not sent.
    fn pick(&mut self) -> TreeAction {
        if self.selected_is_leaf() {
            return TreeAction::AlreadyHere;
        }
        let Some(id) = self.selected_id().map(str::to_owned) else {
            return TreeAction::Consumed;
        };
        self.pending_entry = Some(id);
        self.pending_editor_text = self.rows.as_ref().and_then(|rows| rows.user_text(self.selected));
        self.notice = None;
        if self.skip_summary {
            return self.navigate(false, None);
        }
        self.stage = Stage::Summary;
        self.summary_choice = 0;
        TreeAction::Consumed
    }

    /// Answer the move with the pick's own facts: the entry, the summary option, and the text a user
    /// row gives back to the composer.
    fn navigate(&mut self, summarize: bool, instructions: Option<String>) -> TreeAction {
        TreeAction::Navigate {
            entry_id: self.pending_entry.take().unwrap_or_default(),
            summarize,
            instructions,
            editor_text: self.pending_editor_text.take(),
        }
    }

    fn handle_summary_key(&mut self, key: KeyEvent) -> TreeAction {
        match key.code {
            KeyCode::Esc => {
                // Back to the rows, as pi re-shows the selector when the question is escaped.
                self.stage = Stage::Rows;
            }
            KeyCode::Up => self.summary_choice = self.summary_choice.saturating_sub(1),
            KeyCode::Down => self.summary_choice = (self.summary_choice + 1).min(SUMMARY_ROWS.len() - 1),
            KeyCode::Enter => match self.summary_choice {
                0 => return self.navigate(false, None),
                1 => return self.navigate(true, None),
                _ => {
                    self.instructions = TextBuffer::new(String::new());
                    self.stage = Stage::Instructions;
                }
            },
            _ => {}
        }
        TreeAction::Consumed
    }

    fn handle_instructions_key(&mut self, key: KeyEvent) -> TreeAction {
        match key.code {
            KeyCode::Esc => self.stage = Stage::Summary,
            KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.instructions.insert_text("
");
            }
            KeyCode::Enter => {
                let text = self.instructions.value().trim().to_owned();
                return self.navigate(true, (!text.is_empty()).then_some(text));
            }
            _ => {
                let _ = self.instructions.handle_key(key);
            }
        }
        TreeAction::Consumed
    }

    /// The entry under the cursor, if any.
    pub(crate) fn selected_id(&self) -> Option<&str> {
        self.rows.as_ref().and_then(|rows| rows.node_id(self.selected))
    }

    /// Whether the cursor sits on the entry pi's leaf already is, which pi answers with a notice rather
    /// than a move.
    pub(crate) fn selected_is_leaf(&self) -> bool {
        let Some(rows) = self.rows.as_ref() else {
            return false;
        };
        self.selected_id() == rows.tree().leaf()
    }

    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> TreeAction {
        if self.rows.is_none() {
            return TreeAction::Consumed;
        }
        match self.stage {
            Stage::Rows => self.handle_rows_key(key),
            Stage::Summary => self.handle_summary_key(key),
            Stage::Instructions => self.handle_instructions_key(key),
        }
    }

    /// The tree itself: pi's selector keys.
    fn handle_rows_key(&mut self, key: KeyEvent) -> TreeAction {
        let Some(rows) = self.rows.as_mut() else {
            return TreeAction::Consumed;
        };

        // A branch jump, in pi's two default chords (ctrl+arrow and alt+arrow).
        let arrow = matches!(key.code, KeyCode::Left | KeyCode::Right)
            && key.modifiers.intersects(KeyModifiers::ALT | KeyModifiers::CONTROL);
        if arrow {
            let up = key.code == KeyCode::Left;
            return self.fold_or_move(up);
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return self.handle_control(key.code);
        }

        match key.code {
            KeyCode::Esc => {
                let anchor = rows.node_id(self.selected).map(str::to_owned);
                if rows.query().is_empty() {
                    return TreeAction::Close;
                }
                self.selected = rows.set_query(String::new(), anchor.as_deref());
                self.notice = None;
            }
            KeyCode::Up if rows.len() > 0 => {
                self.selected = if self.selected == 0 {
                    rows.len() - 1
                } else {
                    self.selected - 1
                };
            }
            KeyCode::Down if rows.len() > 0 => {
                self.selected = if self.selected + 1 >= rows.len() {
                    0
                } else {
                    self.selected + 1
                };
            }
            KeyCode::PageUp => self.selected = self.selected.saturating_sub(usize::from(self.max_rows)),
            KeyCode::PageDown => {
                self.selected = (self.selected + usize::from(self.max_rows)).min(rows.len().saturating_sub(1));
            }
            KeyCode::Enter => return self.pick(),
            KeyCode::Backspace => {
                if !rows.query().is_empty() {
                    let mut query = rows.query().to_owned();
                    query.pop();
                    let anchor = rows.node_id(self.selected).map(str::to_owned);
                    self.selected = rows.set_query(query, anchor.as_deref());
                }
            }
            KeyCode::Char(character) => {
                // Shifted letter keys are pi's own chords, so a capital cannot be typed into the
                // search — the same limit pi's selector has.
                match character {
                    'T' if key.modifiers.contains(KeyModifiers::SHIFT) => {
                        self.show_label_times = !self.show_label_times;
                    }
                    'L' if key.modifiers.contains(KeyModifiers::SHIFT) => {
                        self.notice = Some(NO_LABEL_WRITE.into());
                    }
                    _ => {
                        let mut query = rows.query().to_owned();
                        query.push(character);
                        let anchor = rows.node_id(self.selected).map(str::to_owned);
                        self.selected = rows.set_query(query, anchor.as_deref());
                    }
                }
            }
            _ => {}
        }
        TreeAction::Consumed
    }

    /// The four filter picks, the cycle walk, and copy — pi's `app.tree.*` chords.
    fn handle_control(&mut self, code: KeyCode) -> TreeAction {
        let KeyCode::Char(character) = code else {
            return TreeAction::Consumed;
        };
        let Some(rows) = self.rows.as_mut() else {
            return TreeAction::Consumed;
        };
        let anchor = rows.node_id(self.selected).map(str::to_owned);
        let anchor = anchor.as_deref();
        let mode = rows.mode();
        let toggled = |wanted: FilterMode| if mode == wanted { FilterMode::Default } else { wanted };
        match character.to_ascii_lowercase() {
            'd' => self.selected = rows.set_mode(FilterMode::Default, anchor),
            't' => self.selected = rows.set_mode(toggled(FilterMode::NoTools), anchor),
            'u' => self.selected = rows.set_mode(toggled(FilterMode::UserOnly), anchor),
            'l' => self.selected = rows.set_mode(toggled(FilterMode::LabeledOnly), anchor),
            'a' => self.selected = rows.set_mode(toggled(FilterMode::All), anchor),
            'o' => {
                // `shift+ctrl+o` walks backwards, so a shifted capital is the backward step.
                let next = if character == 'O' {
                    mode.previous()
                } else {
                    mode.next()
                };
                self.selected = rows.set_mode(next, anchor);
            }
            'x' => {
                return match rows.copy_text(self.selected) {
                    Some(text) => TreeAction::Copy(text),
                    None => {
                        self.notice = Some("the selected entry has no text to copy".into());
                        TreeAction::Consumed
                    }
                };
            }
            _ => {}
        }
        TreeAction::Consumed
    }

    /// pi's `foldOrUp`/`unfoldOrDown`: fold the row when it can be folded, else jump a branch segment.
    fn fold_or_move(&mut self, up: bool) -> TreeAction {
        let Some(rows) = self.rows.as_mut() else {
            return TreeAction::Consumed;
        };
        let Some(id) = rows.node_id(self.selected).map(str::to_owned) else {
            return TreeAction::Consumed;
        };
        let anchor = Some(id.clone());
        if up {
            if rows.is_foldable(&id) && !rows.is_folded(&id) {
                self.selected = rows.fold(&id, anchor.as_deref());
            } else {
                self.selected = rows.segment_start(true, self.selected);
            }
        } else if rows.is_folded(&id) {
            self.selected = rows.unfold(&id, anchor.as_deref());
        } else {
            self.selected = rows.segment_start(false, self.selected);
        }
        TreeAction::Consumed
    }

    /// The rows the panel draws at once: a window centred on the cursor.
    fn window(&self, rows: &Rows) -> (usize, usize) {
        let limit = usize::from(self.max_rows);
        let start = self
            .selected
            .saturating_sub(limit / 2)
            .min(rows.len().saturating_sub(limit));
        (start, (start + limit).min(rows.len()))
    }
}

impl Overlay for TreeSelector {
    fn is_open(&self) -> bool {
        self.rows.is_some()
    }

    fn close(&mut self) {
        self.rows = None;
        self.stage = Stage::Rows;
        self.pending_entry = None;
        self.notice = None;
    }
}

/// One row before the panel clips it.
struct Rendered {
    gutter: &'static str,
    prefix: String,
    path_marker: bool,
    fold_marker: bool,
    label: Option<String>,
    label_time: Option<String>,
    segments: Vec<Segment>,
    selected: bool,
    /// The display column where the entry's own text starts, past the prefix and its markers.
    anchor: usize,
}

impl TreeSelector {
    /// Draw the panel. `&mut` for one fact: the row window is half the terminal, and the terminal's
    /// height is only known here, at the frame.
    pub(crate) fn view(&mut self, frame: &mut Frame, area: Rect) {
        self.max_rows = (area.height / 2).max(MIN_ROWS);
        match self.stage {
            Stage::Rows => self.view_rows(frame, area),
            Stage::Summary => self.view_summary(frame, area),
            Stage::Instructions => self.view_instructions(frame, area),
        }
    }

    /// pi's three answers, as a list over the same panel: Esc goes back to the rows, exactly as pi
    /// re-shows its selector when the question is escaped.
    fn view_summary(&self, frame: &mut Frame, area: Rect) {
        let modal = Modal {
            title: SUMMARY_TITLE,
            width_percent: 60,
            min_width: 44,
            max_height_percent: 60,
        };
        let (_popup, inner) = modal.render(frame, area, (SUMMARY_ROWS.len() as u16) + 2);
        if inner.height < 3 {
            return;
        }
        let [list, hint] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
        let t = theme::current();
        let lines: Vec<Line<'static>> = SUMMARY_ROWS
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let chosen = index == self.summary_choice;
                Line::from(vec![
                    Span::styled(if chosen { CURSOR } else { NO_CURSOR }, t.accent),
                    Span::styled(
                        (*row).to_owned(),
                        if chosen { t.item_selected } else { t.item },
                    ),
                ])
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), list);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled("  Enter go · Esc back to the tree", t.tool_dim))),
            hint,
        );
    }

    /// pi's custom-instruction editor. Enter commits and Shift+Enter adds a line; pi's own editor is
    /// multi-line and commits with its own chord, which this panel cannot know.
    fn view_instructions(&self, frame: &mut Frame, area: Rect) {
        let modal = Modal {
            title: INSTRUCTIONS_TITLE,
            width_percent: 70,
            min_width: 48,
            max_height_percent: 70,
        };
        let text_rows = (self.instructions.value().lines().count().max(1) as u16).min(self.max_rows);
        let (_popup, inner) = modal.render(frame, area, text_rows + 2);
        if inner.height < 3 {
            return;
        }
        let [text, hint] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
        let t = theme::current();
        let mut lines: Vec<Line<'static>> = Vec::new();
        for line in self.instructions.value().lines() {
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(line.to_owned(), t.item),
            ]));
        }
        if self.instructions.value().is_empty() {
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled("how the abandoned branch should be summarised", t.input_placeholder),
            ]));
        }
        frame.render_widget(Paragraph::new(lines), text);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  Enter go · Shift+Enter new line · Esc back",
                t.tool_dim,
            ))),
            hint,
        );
    }

    fn view_rows(&self, frame: &mut Frame, area: Rect) {
        let Some(rows) = self.rows.as_ref() else {
            return;
        };
        let (start, end) = self.window(rows);
        let shown = end.saturating_sub(start);
        let content_height = (shown as u16) + 4;
        let modal = Modal {
            title: TITLE,
            width_percent: 85,
            min_width: 60,
            max_height_percent: 90,
        };
        let (_popup, inner) = modal.render(frame, area, content_height);
        if inner.height < 4 || inner.width < 8 {
            return;
        }

        let [help, search, list, counter] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(shown as u16),
            Constraint::Min(0),
        ])
        .areas(inner);

        frame.render_widget(Paragraph::new(help_line()), help);
        frame.render_widget(Paragraph::new(search_line(rows.query())), search);

        let rendered: Vec<Rendered> = (start..end).map(|index| self.render_row(rows, index)).collect();
        let lines = clip_rows(&rendered, list.width);
        frame.render_widget(Paragraph::new(lines), list);

        let position = if rows.len() == 0 { 0 } else { self.selected + 1 };
        let mut counter_text = format!("  ({position}/{}){}", rows.len(), rows.mode().tag());
        if let Some(notice) = &self.notice {
            counter_text = format!("  {notice}");
        }
        let style = if self.notice.is_some() {
            theme::current().error
        } else {
            theme::current().tool_dim
        };
        frame.render_widget(Paragraph::new(Line::from(Span::styled(counter_text, style))), counter);
    }

    fn render_row(&self, rows: &Rows, index: usize) -> Rendered {
        let row = rows.row(index).expect("a row inside the window");
        let node = rows.tree().node(row.node);
        let id = node.id.as_str();
        let foldable = rows.is_foldable(id);
        let folded = rows.is_folded(id);
        let multiple_roots = rows.tree().multiple_roots();
        let display_indent = if multiple_roots {
            row.indent.saturating_sub(1)
        } else {
            row.indent
        };

        let mut prefix = String::new();
        let connector = row.show_connector && !row.is_virtual_root_child;
        let connector_level = display_indent.saturating_sub(1).min(u8::MAX as usize);
        for level in 0..display_indent {
            for cell in 0..3 {
                let gutter = row.gutters.iter().find(|(position, _)| *position == level);
                if let Some((_, keeps)) = gutter {
                    prefix.push(if cell == 0 && *keeps { '│' } else { ' ' });
                } else if connector && level == connector_level {
                    prefix.push(match cell {
                        0 => {
                            if row.is_last {
                                '└'
                            } else {
                                '├'
                            }
                        }
                        1 => {
                            if folded {
                                '⊞'
                            } else if foldable {
                                '⊟'
                            } else {
                                '─'
                            }
                        }
                        _ => ' ',
                    });
                } else {
                    prefix.push(' ');
                }
            }
        }

        let fold_marker = folded && !connector;
        let path_marker = rows.tree().is_on_active_path(id);
        let label = node.label.clone();
        let label_time = if self.show_label_times {
            rows.label_timestamp(index)
        } else {
            None
        };
        let segments = rows.display(index);
        let anchor = width(&prefix) + usize::from(fold_marker) * 2 + usize::from(path_marker) * 2;

        Rendered {
            gutter: if index == self.selected { CURSOR } else { NO_CURSOR },
            prefix,
            path_marker,
            fold_marker,
            label,
            label_time,
            segments,
            selected: index == self.selected,
            anchor,
        }
    }
}

fn help_line() -> Line<'static> {
    let t = theme::current();
    let key = |label: &'static str| Span::styled(label, t.keybind_key);
    let word = |label: &'static str| Span::styled(label, t.tool_dim);
    Line::from(vec![
        Span::raw("  "),
        key("↑↓"),
        word(" move · "),
        key("Enter"),
        word(" go · "),
        key("PgUp/PgDn"),
        word(" page · "),
        key("Ctrl+←/→"),
        word(" branch · "),
        key("Ctrl+X"),
        word(" copy · "),
        key("Ctrl+D/T/U/L/A"),
        word(" filters · "),
        key("Ctrl+O"),
        word(" cycle · "),
        key("Esc"),
        word(" close"),
    ])
}

fn search_line(query: &str) -> Line<'static> {
    let t = theme::current();
    let mut spans = vec![
        Span::raw("  "),
        Span::styled("Type to search: ", t.tool_dim),
        Span::styled(query.to_owned(), t.accent),
    ];
    if query.is_empty() {
        spans.push(Span::styled(" ", t.input_placeholder));
    }
    Line::from(spans)
}

fn ink_style(ink: Ink) -> Style {
    let t = theme::current();
    match ink {
        Ink::Accent => t.accent,
        Ink::Success => t.tool_success,
        Ink::Muted => t.tool_dim,
        Ink::Warning => t.status_notice,
        Ink::Error => t.error,
        Ink::BorderAccent => t.accent,
        Ink::Custom => t.accent,
    }
}

fn width(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// pi's `renderHorizontalViewport`: the cursor column stays, and the body's text is shifted left only
/// when the selected row's anchor would otherwise be out of view. Every other row shifts with it, so the
/// rows stay aligned with the one being read.
fn clip_rows(rows: &[Rendered], area_width: u16) -> Vec<Line<'static>> {
    let viewport = usize::from(area_width).saturating_sub(usize::from(GUTTER_WIDTH));
    if viewport == 0 {
        return Vec::new();
    }
    let body_width = |row: &Rendered| {
        width(&row.prefix)
            + usize::from(row.fold_marker) * 2
            + usize::from(row.path_marker) * 2
            + row.label.as_deref().map_or(0, |label| width(label) + 3)
            + row.label_time.as_deref().map_or(0, |time| width(time) + 1)
            + row.segments.iter().map(|segment| width(&segment.text)).sum::<usize>()
    };
    let max_body = rows.iter().map(body_width).max().unwrap_or(0);
    let max_scroll = max_body.saturating_sub(viewport);
    let mut scroll = 0;
    if max_scroll > 0
        && let Some(selected) = rows.iter().find(|row| row.selected)
    {
        let needed = MAX_VISIBLE_ANCHOR.min(MAX_VISIBLE_ANCHOR.min(viewport / 3).max(MIN_VISIBLE_ANCHOR));
        if selected.anchor > viewport.saturating_sub(needed) {
            let context = MAX_ANCHOR_CONTEXT.min(MAX_ANCHOR_CONTEXT.min(viewport / 4).max(MIN_ANCHOR_CONTEXT));
            scroll = max_scroll.min(selected.anchor.saturating_sub(context));
        }
    }

    rows.iter()
        .map(|row| {
            let t = theme::current();
            let mut spans: Vec<Span<'static>> = Vec::new();
            let emphasised = |style: Style| if row.selected { style.add_modifier(Modifier::BOLD) } else { style };
            spans.push(Span::styled(row.gutter, if row.selected { t.item_selected } else { t.tool_dim }));
            let mut body: Vec<Span<'static>> = Vec::new();
            body.push(Span::styled(row.prefix.clone(), emphasised(t.tool_dim)));
            if row.fold_marker {
                body.push(Span::styled("⊞ ", emphasised(t.accent)));
            }
            if row.path_marker {
                body.push(Span::styled("• ", emphasised(t.accent)));
            }
            if let Some(label) = &row.label {
                body.push(Span::styled(format!("[{label}] "), emphasised(t.status_notice)));
            }
            if let Some(time) = &row.label_time {
                body.push(Span::styled(format!("{time} "), emphasised(t.tool_dim)));
            }
            for segment in &row.segments {
                body.push(Span::styled(segment.text.clone(), emphasised(ink_style(segment.ink))));
            }
            spans.extend(clip(&body, scroll, viewport));
            Line::from(spans)
        })
        .collect()
}

/// Cut styled spans to the columns `[skip, skip + width)`, keeping their styles.
fn clip(spans: &[Span<'static>], skip: usize, width: usize) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let mut column = 0;
    let end = skip + width;
    for span in spans {
        let mut text = String::new();
        for character in span.content.chars() {
            let cells = character.width().unwrap_or(0);
            let start = column;
            column += cells;
            if column <= skip {
                continue;
            }
            if start >= end {
                break;
            }
            if start < skip {
                // A wide character straddling the cut is dropped rather than half drawn.
                continue;
            }
            if column > end {
                break;
            }
            text.push(character);
        }
        if !text.is_empty() {
            out.push(Span::styled(text, span.style));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEventKind, KeyEventState};
    use serde_json::json;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent {
            code,
            modifiers,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    fn plain(code: KeyCode) -> KeyEvent {
        key(code, KeyModifiers::NONE)
    }

    /// A session: a user prompt, a tool result, and the assistant answer the leaf sits on.
    fn wire() -> serde_json::Value {
        json!({
            "tree": [{
                "entry": { "id": "u", "parentId": null, "type": "message", "timestamp": "2026-12-04T00:00:00Z",
                    "message": { "role": "user", "content": [{ "type": "text", "text": "hello" }] } },
                "children": [{
                    "entry": { "id": "t", "parentId": "u", "type": "message", "timestamp": "2026-12-04T00:00:00Z",
                        "message": { "role": "toolResult", "toolName": "read",
                            "content": [{ "type": "text", "text": "file" }] } },
                    "children": [{
                        "entry": { "id": "a", "parentId": "t", "type": "message", "timestamp": "2026-12-04T00:00:00Z",
                            "message": { "role": "assistant", "content": [{ "type": "text", "text": "answer" }] } },
                        "children": [],
                    }],
                }],
            }],
            "leafId": "a",
        })
    }

    fn opened(skip_summary: bool) -> TreeSelector {
        let mut selector = TreeSelector::new();
        selector.open(&wire(), FilterMode::Default, skip_summary).expect("a session to open");
        selector
    }

    #[test]
    fn the_selector_opens_on_the_leafs_nearest_visible_row() {
        let selector = opened(false);
        assert_eq!(selector.selected_id(), Some("a"));
        assert!(selector.selected_is_leaf());
        assert_eq!(selector.rows.as_ref().expect("open").len(), 3);
    }

    #[test]
    fn picking_the_leaf_answers_already_here() {
        let mut selector = opened(false);
        assert!(matches!(selector.handle_key(plain(KeyCode::Enter)), TreeAction::AlreadyHere));
    }

    #[test]
    fn a_pick_asks_pis_summary_question_and_no_summary_moves_without_one() {
        let mut selector = opened(false);
        selector.handle_key(plain(KeyCode::Up)); // the tool result row
        selector.handle_key(plain(KeyCode::Up)); // the user row
        assert_eq!(selector.selected_id(), Some("u"));
        assert!(matches!(selector.handle_key(plain(KeyCode::Enter)), TreeAction::Consumed));
        assert_eq!(selector.stage, Stage::Summary);
        let action = selector.handle_key(plain(KeyCode::Enter));
        match action {
            TreeAction::Navigate {
                entry_id,
                summarize,
                instructions,
                editor_text,
            } => {
                assert_eq!(entry_id, "u");
                assert!(!summarize);
                assert!(instructions.is_none());
                assert_eq!(editor_text.as_deref(), Some("hello"), "a user row gives its text back");
            }
            _ => panic!("the first answer moves without a summary"),
        }
    }

    #[test]
    fn a_skip_prompt_setting_moves_without_the_question() {
        let mut selector = opened(true);
        selector.handle_key(plain(KeyCode::Up));
        selector.handle_key(plain(KeyCode::Up));
        match selector.handle_key(plain(KeyCode::Enter)) {
            TreeAction::Navigate { entry_id, summarize, .. } => {
                assert_eq!(entry_id, "u");
                assert!(!summarize);
            }
            _ => panic!("the setting skips the question"),
        }
    }

    #[test]
    fn summarize_and_custom_instructions_are_pis_own_answers() {
        let mut selector = opened(false);
        selector.handle_key(plain(KeyCode::Up));
        selector.handle_key(plain(KeyCode::Up));
        selector.handle_key(plain(KeyCode::Enter));
        selector.handle_key(plain(KeyCode::Down)); // "Summarize"
        match selector.handle_key(plain(KeyCode::Enter)) {
            TreeAction::Navigate { summarize, instructions, .. } => {
                assert!(summarize);
                assert!(instructions.is_none());
            }
            _ => panic!("the second answer summarises"),
        }

        let mut selector = opened(false);
        selector.handle_key(plain(KeyCode::Up));
        selector.handle_key(plain(KeyCode::Up));
        selector.handle_key(plain(KeyCode::Enter));
        selector.handle_key(plain(KeyCode::Down));
        selector.handle_key(plain(KeyCode::Down)); // the custom-instruction row
        selector.handle_key(plain(KeyCode::Enter));
        assert_eq!(selector.stage, Stage::Instructions);
        for character in "keep the plan".chars() {
            selector.handle_key(plain(KeyCode::Char(character)));
        }
        match selector.handle_key(plain(KeyCode::Enter)) {
            TreeAction::Navigate { summarize, instructions, .. } => {
                assert!(summarize);
                assert_eq!(instructions.as_deref(), Some("keep the plan"));
            }
            _ => panic!("the custom instructions travel with the navigation"),
        }
    }

    #[test]
    fn escaping_the_summary_question_goes_back_to_the_rows() {
        let mut selector = opened(false);
        selector.handle_key(plain(KeyCode::Up));
        selector.handle_key(plain(KeyCode::Up));
        selector.handle_key(plain(KeyCode::Enter));
        assert_eq!(selector.stage, Stage::Summary);
        selector.handle_key(plain(KeyCode::Esc));
        assert_eq!(selector.stage, Stage::Rows);
        assert_eq!(selector.selected_id(), Some("u"));
    }

    #[test]
    fn escape_clears_a_query_before_it_closes() {
        let mut selector = opened(false);
        selector.handle_key(plain(KeyCode::Char('z')));
        selector.handle_key(plain(KeyCode::Char('z')));
        assert!(matches!(selector.handle_key(plain(KeyCode::Esc)), TreeAction::Consumed));
        assert!(matches!(selector.handle_key(plain(KeyCode::Esc)), TreeAction::Close));
    }

    #[test]
    fn the_copy_chord_answers_the_whole_message() {
        let mut selector = opened(false);
        selector.handle_key(plain(KeyCode::Up));
        match selector.handle_key(key(KeyCode::Char('x'), KeyModifiers::CONTROL)) {
            TreeAction::Copy(text) => assert_eq!(text, "file"),
            _ => panic!("ctrl+x copies the selected entry"),
        }
    }

    #[test]
    fn a_fold_chord_hides_the_subtree_and_a_filter_chord_cycles() {
        let mut selector = opened(false);
        selector.handle_key(plain(KeyCode::Up)); // the tool result
        selector.handle_key(plain(KeyCode::Up)); // the user row, which has children
        assert_eq!(selector.rows.as_ref().expect("open").len(), 3);
        selector.handle_key(key(KeyCode::Left, KeyModifiers::CONTROL));
        assert_eq!(selector.rows.as_ref().expect("open").len(), 1, "the fold hides its descendants");
        selector.handle_key(key(KeyCode::Right, KeyModifiers::CONTROL));
        assert_eq!(selector.rows.as_ref().expect("open").len(), 3, "and unfolding brings them back");

        selector.handle_key(key(KeyCode::Char('t'), KeyModifiers::CONTROL));
        assert_eq!(selector.rows.as_ref().expect("open").mode(), FilterMode::NoTools);
        selector.handle_key(key(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert_eq!(selector.rows.as_ref().expect("open").mode(), FilterMode::UserOnly);
    }

    #[test]
    fn a_label_edit_says_the_wire_has_no_writer() {
        let mut selector = opened(false);
        selector.handle_key(key(KeyCode::Char('L'), KeyModifiers::SHIFT));
        assert_eq!(selector.notice.as_deref(), Some(NO_LABEL_WRITE));
    }
}
