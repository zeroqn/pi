//! The host's text dialogs, `input` and `editor`, drawn on the carried modal frame.
//!
//! pi blocks an extension's `await` on these, so the request is state (a queue, its front on screen) and the
//! answer is a command the event loop writes — nothing here waits, and a second request never overwrites
//! the first. This is pi's own TUI's discipline (`interactive-mode.ts`: "Dialogs form a stack: a new dialog
//! hides the visible one … Every dialog stays answerable"), reduced to what RPC mode needs: one dialog on
//! screen, the rest counted on a waiting line.
//!
//! The field is the composer's [`TextBuffer`], not a second text editor: multi-byte input, word motions,
//! undo and selection behave exactly as they do in the input box. What is deliberately *not* reused is
//! [`crate::components::input::InputBox`], which owns history, placeholders, shell rules and a bordered box:
//! the draft the user is typing into must not be borrowed for the host.
//!
//! The field wraps: an answer longer than the dialog continues on the next row instead of running off
//! the edge, and the rows are measured here rather than by the renderer so the caret's row is the row
//! that paints. A field taller than [`FIELD_ROWS`] scrolls under the caret, as the editor always has.
//!
//! The host's own `title` is drawn above the field, wrapped the same way. `ask-user-question`'s RPC fallback
//! asks a multi-select question with the option table and the instruction line in it, and a border holds one
//! clipped line, so a dialog that showed only the border would hide what the user is being asked.
//!
//! Key contract (pi's `ExtensionInputComponent`/`ExtensionEditorComponent`):
//!
//! | key | `input` | `editor` |
//! |---|---|---|
//! | `Enter` | answer with the text | answer with the text |
//! | `Alt-Enter`, `Ctrl-Enter`, `Ctrl-Shift-Enter`, `Ctrl-J` | newline | newline |
//! | `Esc`, `Ctrl-C` | cancel | cancel |
//! | `Ctrl+]` | fold the popup, or unfold it | the same |
//! | anything else | the buffer's own editing keys | the buffer's own editing keys |
//!
//! A newline in `input` is this client's extension: pi's own TUI draws that dialog as one line, and an
//! answer with a line break in it is still a string on the wire.
//!
//! The popup covers the middle of the screen, which is where the message being answered sits, so `Ctrl+]`
//! folds it away: the transcript takes the screen, the composer keeps its band under a row saying the
//! question is hidden, and `Ctrl+]` brings the popup back. While folded only that chord and the cancel
//! keys reach the dialog, as pi's own hidden overlay takes `Esc`.

use std::collections::VecDeque;
use std::ops::Range;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::buffer::CellWidth;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_segmentation::UnicodeSegmentation;

use crate::components::keybindings::{fold_pressed, key};
use crate::components::modal::{BORDER, Modal, inset};
use crate::components::{Caret, Overlay, field_line, hint_footer, painted_caret};
use crate::text_buffer::{TextBuffer, is_newline_key};
use crate::theme;

/// Rows the field shows before it scrolls under the caret.
pub(crate) const FIELD_ROWS: usize = 10;
const H_PAD: u16 = 2;
const WIDTH_PERCENT: u16 = 62;
const MIN_WIDTH: u16 = 0;
const MAX_HEIGHT_PERCENT: u16 = 80;
const INPUT_TITLE: &str = " Input ";
const EDITOR_TITLE: &str = " Editor ";
/// The border and the `Enter` hint of a card this client pops for itself, not one the host asked for.
const ANSWER_TITLE: &str = " Answer ";
const ANSWER_ENTER: &str = "Answer";
const WAITING_ONE: &str = "1 more request waiting";
const WAITING_MANY: &str = "more requests waiting";

/// One dialog the host is waiting on.
#[derive(Debug, Clone)]
struct Ask {
    id: String,
    title: String,
    placeholder: Option<String>,
    prefill: Option<String>,
    /// `editor`: a newline key types a newline instead of answering.
    multiline: bool,
    /// The host's own dialog, whose `Enter` answers its `await`, or a card this client opened for itself,
    /// whose `Enter` keeps the text for whoever asked. The border and the hint say which.
    keeps: bool,
}

/// What a key did. `Answer` carries the text, or `None` for a cancel.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PromptAction {
    /// The key went to the field, or did nothing.
    Consumed,
    Answer { id: String, value: Option<String> },
}

/// Where the field's caret sits in the modal's content lines.
struct FieldCaret {
    row: usize,
    caret: Caret,
}

pub(crate) struct TextPrompt {
    /// Front first: the one on screen. `buffer` holds its text and is rebuilt when it leaves.
    queue: VecDeque<Ask>,
    buffer: TextBuffer,
    /// First field row drawn, so a field taller than its window keeps the caret in view.
    top: usize,
    /// `Ctrl+]` was pressed: the popup is out of the way and the transcript has the screen. Owned per
    /// dialog, so the next one arrives unfolded.
    folded: bool,
}

impl Overlay for TextPrompt {
    fn is_open(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Folded, the popup is off screen, so a click behind it is the transcript's again.
    fn is_modal(&self) -> bool {
        !self.folded
    }

    /// Only a cancel or a session reset reaches this, and the dialog takes every key while it holds a
    /// request, so neither runs over one. The host's `await` is left unanswered, which pi resolves when the
    /// extension's own `timeout` fires or the run it belonged to is torn down.
    fn close(&mut self) {
        self.queue.clear();
        self.reset_entry();
        // A dialog nobody answers must not leave the fold behind for the next one.
        self.folded = false;
    }
}

impl TextPrompt {
    pub(crate) fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            buffer: TextBuffer::new(String::new()),
            top: 0,
            folded: false,
        }
    }

    /// A request arrives. One already on screen keeps the keyboard; the new one waits behind it.
    pub(crate) fn push(
        &mut self,
        id: String,
        title: String,
        placeholder: Option<String>,
        prefill: Option<String>,
        multiline: bool,
    ) {
        self.add(Ask {
            id,
            title,
            placeholder,
            prefill,
            multiline,
            keeps: false,
        });
    }

    /// The card this client pops for itself — the questionnaire's typed answer — so no host `await` is
    /// behind it: its border names it, and `Enter` keeps the text for the question instead of answering.
    pub(crate) fn open_answer(&mut self, body: String, prefill: Option<String>) {
        self.add(Ask {
            id: String::new(),
            title: body,
            placeholder: None,
            prefill,
            multiline: false,
            keeps: true,
        });
    }

    fn add(&mut self, ask: Ask) {
        let first = self.queue.is_empty();
        self.queue.push_back(ask);
        if first {
            self.adopt_front();
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Whether the popup is folded away, which the layout reads to give the hint row its band. A dialog
    /// nobody holds is not folded, whatever it left behind.
    pub(crate) fn is_folded(&self) -> bool {
        self.folded && !self.queue.is_empty()
    }

    /// How many dialogs the host is waiting on, the one on screen included.
    pub(crate) fn waiting(&self) -> usize {
        self.queue.len()
    }

    /// Puts the front ask's prefill in the field. Called when a dialog takes the screen.
    fn adopt_front(&mut self) {
        let prefill = self.queue.front().and_then(|ask| ask.prefill.clone());
        self.buffer = TextBuffer::new(prefill.unwrap_or_default());
        self.buffer.move_to_end();
        self.top = 0;
        // The next question is a new one to read, so it opens on screen.
        self.folded = false;
    }

    fn reset_entry(&mut self) {
        self.buffer = TextBuffer::new(String::new());
        self.top = 0;
    }

    /// Drops a dialog the host has given up on (its `timeout` fired, or the extension was cancelled):
    /// answering a request nobody holds would be a stray line on the wire.
    #[allow(dead_code)]
    pub(crate) fn forget(&mut self, id: &str) {
        let front = self.queue.front().is_some_and(|ask| ask.id == id);
        self.queue.retain(|ask| ask.id != id);
        if front {
            self.adopt_front();
        }
    }

    /// One key. `Enter` answers, `Esc`/`Ctrl-C` cancel, a newline key adds a line in either dialog,
    /// `Ctrl+]` folds the popup, and everything else is the buffer's.
    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> PromptAction {
        if self.queue.front().is_none() {
            return PromptAction::Consumed;
        }
        if fold_pressed(key) {
            self.folded = !self.folded;
            return PromptAction::Consumed;
        }
        // Cancelling works folded or not: the extension's `await` must never be left with no way out.
        if key::QUIT.matches(key) || key.code == KeyCode::Esc {
            return self.answer(None);
        }
        // Folded, the field is off screen: a keystroke would edit text the user cannot see, and Enter
        // would answer a question they are not reading.
        if self.folded {
            return PromptAction::Consumed;
        }
        if key.code == KeyCode::Enter && !is_newline_key(&key) {
            let value = self.buffer.value().to_string();
            return self.answer(Some(value));
        }
        // `input` is pi's one-line dialog, but a line break is the user's to make: the composer's own
        // newline keys work here too, and the field draws the lines it gains.
        if is_newline_key(&key) {
            self.buffer.add_line();
            return PromptAction::Consumed;
        }
        self.buffer.handle_key(key);
        PromptAction::Consumed
    }

    pub(crate) fn handle_paste(&mut self, text: &str) {
        if self.is_open() && !self.folded {
            self.buffer.insert_text(text);
        }
    }

    /// Hands back the front dialog's answer and gives the screen to the next one.
    fn answer(&mut self, value: Option<String>) -> PromptAction {
        let Some(ask) = self.queue.pop_front() else {
            return PromptAction::Consumed;
        };
        if self.is_open() {
            self.adopt_front();
        } else {
            self.reset_entry();
        }
        PromptAction::Answer {
            id: ask.id,
            value,
        }
    }

    /// Keeps the caret's row inside the window the field draws.
    fn scroll_to_caret(&mut self, caret: usize, rows: usize, visible: usize) {
        if caret < self.top {
            self.top = caret;
        } else if caret >= self.top + visible {
            self.top = caret + 1 - visible;
        }
        self.top = self.top.min(rows.saturating_sub(visible));
    }

    /// The field's rows at `width` columns, and where the caret falls among them.
    fn field(&self, width: usize) -> Field {
        let width = width.max(1);
        let mut rows = Vec::new();
        let mut caret = (0, 0);
        for y in 0..self.buffer.line_count() {
            let text = self.buffer.line(y);
            let starts = wrapped(text, width);
            let base = rows.len();
            for bytes in &starts {
                rows.push(Row {
                    line: y,
                    bytes: bytes.clone(),
                });
            }
            if y == self.buffer.y() {
                let byte = TextBuffer::char_to_byte(text, self.buffer.x());
                let (index, offset) = row_of(&starts, byte);
                caret = (base + index, offset);
            }
        }
        // A caret in a row's last cell moves to the next row's first: the same place in the text, and
        // the only cell left that can paint it.
        let col = {
            let row = &rows[caret.0];
            let text = self.buffer.line(row.line);
            columns(&text[row.bytes.start..row.bytes.start + caret.1])
        };
        if col >= width {
            let (line, end) = {
                let row = &rows[caret.0];
                (row.line, row.bytes.end)
            };
            caret = (caret.0 + 1, 0);
            if caret.0 == rows.len() {
                rows.push(Row {
                    line,
                    bytes: end..end,
                });
            }
        }
        Field { rows, caret }
    }

    fn build_lines(&mut self, width: usize) -> (Vec<Line<'static>>, Option<FieldCaret>) {
        let Some(ask) = self.queue.front() else {
            return (vec![], None);
        };
        // Copy what the render needs out of the ask: measuring borrows the buffer.
        let multiline = ask.multiline;
        let title = ask.title.trim().to_owned();
        let placeholder = ask.placeholder.clone().filter(|p| !p.is_empty());
        // The ask on screen is not waiting; the ones behind it are.
        let waiting = self.waiting() - 1;
        let t = theme::current();
        let muted = t.tool_dim;
        let field = self.field(width);
        let visible = field.rows.len().clamp(1, FIELD_ROWS);
        self.scroll_to_caret(field.caret.0, field.rows.len(), visible);

        let mut lines = vec![Line::raw("")];
        // The host's own prompt text, wrapped: `ask-user-question`'s RPC fallback asks its multi-select questions
        // with an `input` whose `title` is the question, the numbered options and the instruction line. A border
        // holds one clipped line of that, so the body carries it.
        if !title.is_empty() {
            lines.extend(title_rows(&title, width, Style::new().fg(t.foreground)));
            lines.push(Line::raw(""));
        }
        let mut caret = None;

        if self.buffer.is_empty() && !multiline && placeholder.is_some() {
            // A single-line input's hint goes where the user would type, dim, with the caret over its
            // first char so the field still reads as focused.
            let hint = placeholder.unwrap_or_default();
            let (line, painted) = field_line(
                vec![],
                &hint,
                0,
                muted.add_modifier(Modifier::REVERSED),
                muted,
            );
            caret = Some(FieldCaret {
                row: lines.len(),
                caret: painted,
            });
            lines.push(line);
        } else {
            let top = self.top;
            let end = (top + visible).min(field.rows.len());
            for (index, row) in field.rows.iter().enumerate().take(end).skip(top) {
                let text = &self.buffer.line(row.line)[row.bytes.clone()];
                if index == field.caret.0 {
                    let (line, painted) = field_line(
                        vec![],
                        text,
                        field.caret.1,
                        Style::new().reversed(),
                        Style::default(),
                    );
                    caret = Some(FieldCaret {
                        row: lines.len(),
                        caret: painted,
                    });
                    lines.push(line);
                } else {
                    lines.push(Line::from(Span::styled(
                        text.to_owned(),
                        Style::new().fg(t.foreground),
                    )));
                }
            }
        }

        if waiting > 0 {
            let suffix = if waiting == 1 {
                WAITING_ONE.to_string()
            } else {
                format!("{waiting} {WAITING_MANY}")
            };
            lines.push(Line::from(vec![
                Span::styled("  queue ", t.tool_dim),
                Span::styled(suffix, t.item_desc),
            ]));
        }
        lines.push(Line::raw(""));
        (lines, caret)
    }

    /// Draws the dialog and returns its rectangle plus the cell the field painted its caret in.
    pub(crate) fn view(&mut self, frame: &mut Frame, area: Rect) -> (Rect, Option<Position>) {
        if !self.is_open() || self.folded {
            // Folded, the bottom panel draws the one row that says where the dialog went.
            return (Rect::default(), None);
        }
        // The popup's width never depends on its height, so the wrap is measured before the content
        // height that sizes the popup.
        let (lines, field) = self.build_lines(field_width(area.width));
        let front = self.queue.front();
        let enter: &str = if front.is_some_and(|ask| ask.keeps) { ANSWER_ENTER } else { "Submit" };
        let hints: &[(&str, &str)] = if front.is_some_and(|ask| ask.multiline) {
            &[
                ("Enter", enter),
                ("Alt-Enter", "Newline"),
                ("Esc", "Cancel"),
                (key::FOLD.label, "Hide"),
            ]
        } else {
            &[
                ("Enter", enter),
                ("Ctrl-J", "Newline"),
                ("Esc", "Cancel"),
                (key::FOLD.label, "Hide"),
            ]
        };
        let modal = dialog(modal_title(self.queue.front()));
        let content_height = lines.len() as u16;
        let (popup, inner) =
            modal.render_with_footer(frame, area, content_height, Some(hint_footer(hints)));
        let text_area = inset(inner, H_PAD);
        // Every row already fits the width it was wrapped to, so the paragraph draws them as they are
        // and the caret's row stays the row the field measured.
        frame.render_widget(Paragraph::new(lines), text_area);
        let Some(field) = field else {
            return (popup, None);
        };
        let caret = painted_caret(frame.buffer_mut(), text_area, &field.caret, field.row);
        (popup, caret)
    }
}

/// The popup this dialog draws in: a frame in the middle of the screen, `title` in its border.
fn dialog(title: &str) -> Modal<'_> {
    Modal {
        title,
        width_percent: WIDTH_PERCENT,
        min_width: MIN_WIDTH,
        max_height_percent: MAX_HEIGHT_PERCENT,
    }
}

/// The field's width in cells at `screen` columns: the popup's width less its border and the field's
/// own padding.
fn field_width(screen: u16) -> usize {
    usize::from(dialog("").width(screen).saturating_sub(BORDER + H_PAD * 2))
}

/// One row the field draws: bytes of buffer line `line`.
struct Row {
    line: usize,
    bytes: Range<usize>,
}

/// The rows the field draws at one width, and where the caret lands among them.
struct Field {
    rows: Vec<Row>,
    /// The caret's row, and its byte offset inside that row's text.
    caret: (usize, usize),
}

/// Byte ranges of `text` broken into rows of at most `width` columns.
///
/// A break falls on the last whitespace that fits when one does, and the whitespace at a break is
/// swallowed, as the transcript's own wrapping swallows it. A grapheme wider than the whole field still
/// takes a row, so a narrow dialog loses no text.
fn wrapped(text: &str, width: usize) -> Vec<Range<usize>> {
    let width = width.max(1);
    let mut rows = Vec::new();
    let mut start = 0;
    loop {
        if start >= text.len() {
            if rows.is_empty() {
                rows.push(0..0);
            }
            return rows;
        }
        let mut col = 0;
        let mut end = start;
        let mut space = None;
        for (at, grapheme, cells) in drawn(&text[start..]) {
            if col + cells > width {
                break;
            }
            col += cells;
            end = start + at + grapheme.len();
            if is_whitespace(grapheme) {
                space = Some(start + at);
            }
        }
        if end == text.len() {
            rows.push(start..text.len());
            return rows;
        }
        // One grapheme wider than the field: it takes a row of its own, or nothing would advance.
        if end == start {
            end = start + text[start..].graphemes(true).next().map_or(0, str::len);
        }
        let at = space.filter(|at| *at > start).unwrap_or(end);
        rows.push(start..at);
        // The whitespace a break landed on is swallowed, so the row below starts on a word.
        start = at;
        while let Some(grapheme) = text[start..].graphemes(true).next() {
            if !is_whitespace(grapheme) {
                break;
            }
            start += grapheme.len();
        }
    }
}

/// The row `byte` is drawn on, and its byte offset inside that row's text. A byte in whitespace a break
/// swallowed belongs to the row after it: the same place in the text, and the row that paints.
fn row_of(rows: &[Range<usize>], byte: usize) -> (usize, usize) {
    let Some(last) = rows.len().checked_sub(1) else {
        return (0, 0);
    };
    let i = rows.iter().position(|row| byte < row.end).unwrap_or(last);
    let row = &rows[i];
    (i, byte.saturating_sub(row.start).min(row.end - row.start))
}

/// The graphemes `text` draws, each with the byte it starts at and the cells it takes. A grapheme holding
/// a control char is dropped here exactly as `Span::styled_graphemes` drops it, so a row measured here is
/// the row the renderer paints.
fn drawn(text: &str) -> impl Iterator<Item = (usize, &str, usize)> {
    text.grapheme_indices(true)
        .filter(|(_, grapheme)| !grapheme.contains(char::is_control))
        .map(|(at, grapheme)| (at, grapheme, usize::from(grapheme.cell_width())))
}

/// Columns `text` takes when drawn.
fn columns(text: &str) -> usize {
    drawn(text).map(|(_, _, cells)| cells).sum()
}

/// Whether `grapheme` is whitespace and nothing else, which is what a wrap may swallow.
fn is_whitespace(grapheme: &str) -> bool {
    grapheme.chars().all(char::is_whitespace)
}

/// The frame's title: what kind of dialog it is. The host's own text is the body's first rows
/// ([`TextPrompt::build_lines`]), because a border cannot wrap it.
fn modal_title(ask: Option<&Ask>) -> &'static str {
    match ask {
        Some(ask) if ask.keeps => ANSWER_TITLE,
        Some(ask) if ask.multiline => EDITOR_TITLE,
        _ => INPUT_TITLE,
    }
}

/// The host's prompt text as body rows: each of its lines broken to `width`, its blank lines kept as gaps.
fn title_rows(title: &str, width: usize, style: Style) -> Vec<Line<'static>> {
    let mut rows = Vec::new();
    for line in title.lines() {
        if line.trim().is_empty() {
            rows.push(Line::raw(""));
            continue;
        }
        for range in wrapped(line, width) {
            rows.push(Line::from(Span::styled(line[range].to_owned(), style)));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::key as key_ev;
    use crossterm::event::KeyModifiers;

    const ID: &str = "uuid-3";

    fn opened(multiline: bool) -> TextPrompt {
        let mut prompt = TextPrompt::new();
        prompt.push(
            ID.into(),
            "Enter a value".into(),
            Some("type something...".into()),
            None,
            multiline,
        );
        prompt
    }

    fn answer(action: PromptAction) -> (String, Option<String>) {
        match action {
            PromptAction::Answer { id, value } => (id, value),
            PromptAction::Consumed => panic!("expected an answer"),
        }
    }

    fn typed(prompt: &mut TextPrompt, text: &str) {
        for c in text.chars() {
            assert_eq!(prompt.handle_key(key_ev(KeyCode::Char(c))), PromptAction::Consumed);
        }
    }

    /// Enter answers with exactly what the field holds, byte for byte: an extension that asked for a
    /// path or a pattern must get what it typed, not a trimmed copy.
    #[test]
    fn enter_answers_with_the_typed_text() {
        let mut prompt = opened(false);
        typed(&mut prompt, " src/main.rs ");
        assert_eq!(answer(prompt.handle_key(key_ev(KeyCode::Enter))), (ID.to_string(), Some(" src/main.rs ".into())));
        assert!(!prompt.is_open(), "the answer closes the dialog");
    }

    #[test]
    fn esc_and_ctrl_c_cancel() {
        let mut prompt = opened(false);
        typed(&mut prompt, "half a thought");
        assert_eq!(answer(prompt.handle_key(key_ev(KeyCode::Esc))), (ID.to_string(), None));

        let mut other = opened(false);
        let quit = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(answer(other.handle_key(quit)), (ID.to_string(), None));
    }

    /// The host waits on each ask, so the second one is the next dialog rather than a replacement.
    #[test]
    fn a_second_request_waits_and_is_answered_next() {
        let mut prompt = opened(false);
        prompt.push("uuid-4".into(), "Second".into(), None, Some("prefilled".into()), true);
        assert_eq!(prompt.waiting(), 2);
        typed(&mut prompt, "first");
        assert_eq!(answer(prompt.handle_key(key_ev(KeyCode::Enter))), (ID.to_string(), Some("first".into())));
        assert!(prompt.is_open(), "the second ask takes the screen");
        assert_eq!(prompt.waiting(), 1);
        // Its own prefill, untouched by the answer that just left.
        assert_eq!(answer(prompt.handle_key(key_ev(KeyCode::Enter))), ("uuid-4".to_string(), Some("prefilled".into())));
        assert!(!prompt.is_open());
    }

    /// `editor` is multi-line: a newline key adds a line, and Enter still submits.
    #[test]
    fn an_editor_takes_a_newline_and_submits_on_enter() {
        let mut prompt = opened(true);
        typed(&mut prompt, "one");
        let alt_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
        assert_eq!(prompt.handle_key(alt_enter), PromptAction::Consumed);
        typed(&mut prompt, "two");
        assert_eq!(answer(prompt.handle_key(key_ev(KeyCode::Enter))), (ID.to_string(), Some("one\ntwo".into())));
    }

    /// `input` is pi's one-line dialog, but a newline key still breaks the line instead of answering:
    /// `Ctrl-J` is the composer's own key for it, and Enter keeps answering.
    #[test]
    fn an_input_takes_a_newline_and_still_answers_on_enter() {
        let mut prompt = opened(false);
        typed(&mut prompt, "one");
        let ctrl_j = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL);
        assert_eq!(prompt.handle_key(ctrl_j), PromptAction::Consumed);
        typed(&mut prompt, "two");
        assert!(prompt.is_open(), "a newline key does not answer");
        assert_eq!(
            answer(prompt.handle_key(key_ev(KeyCode::Enter))),
            (ID.to_string(), Some("one\ntwo".into()))
        );
    }

    /// The rows `text` breaks into at `width`, as strings.
    fn rows(text: &str, width: usize) -> Vec<String> {
        wrapped(text, width)
            .iter()
            .map(|row| text[row.clone()].to_string())
            .collect()
    }

    /// A word that fits moves down whole, and a word that cannot fit is cut.
    #[test]
    fn a_long_line_wraps_on_its_words() {
        assert_eq!(rows("hello world", 5), ["hello", "world"]);
        assert_eq!(rows("hello world", 40), ["hello world"]);
        assert_eq!(rows("abcdefgh", 3), ["abc", "def", "gh"]);
        assert_eq!(rows("", 3), [""]);
    }

    /// A grapheme wider than the field still gets a row, so a narrow dialog loses no text.
    #[test]
    fn a_grapheme_wider_than_the_field_takes_a_row() {
        assert_eq!(rows("漢字漢", 3), ["漢", "字", "漢"]);
    }

    /// A byte inside whitespace a break swallowed belongs to the row below it.
    #[test]
    fn a_swallowed_space_belongs_to_the_row_below() {
        let split = wrapped("hello world", 5);
        assert_eq!(row_of(&split, 4), (0, 4));
        assert_eq!(row_of(&split, 5), (1, 0));
        assert_eq!(row_of(&split, 11), (1, 5));
    }

    /// The caret follows the wrap: past a full row it takes the next row's first cell, the only one
    /// left that can paint it.
    #[test]
    fn the_caret_moves_to_the_row_below_a_full_one() {
        let mut prompt = opened(false);
        typed(&mut prompt, "abcdefghij");
        let field = prompt.field(10);
        assert_eq!(field.rows.len(), 2, "the caret needs a row of its own");
        assert_eq!(field.caret, (1, 0));

        typed(&mut prompt, "k");
        assert_eq!(prompt.field(10).caret, (1, 1));
    }

    /// A field taller than its window scrolls under the caret, so the row being typed stays drawn.
    #[test]
    fn a_tall_field_scrolls_under_the_caret() {
        let mut prompt = opened(true);
        typed(&mut prompt, &"x".repeat(400));
        let rows = prompt.field(20).rows.len();
        assert!(rows > FIELD_ROWS, "{rows} rows at twenty columns");
        let (lines, field) = prompt.build_lines(20);
        // A blank row above, the title and its gap, the field's window, and a blank row below.
        assert_eq!(lines.len(), FIELD_ROWS + 4, "a window, the title, blank rows above and below");
        assert_eq!(
            field.expect("a caret").row,
            FIELD_ROWS + 2,
            "the caret is on the last row drawn"
        );
    }

    /// Draws the dialog on a screen of `width` x `height` and returns the text it painted plus the
    /// cell the field's caret landed in.
    fn rendered(prompt: &mut TextPrompt, width: u16, height: u16) -> (String, Option<Position>) {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let mut caret = None;
        terminal
            .draw(|frame| caret = prompt.view(frame, Rect::new(0, 0, width, height)).1)
            .unwrap();
        let buf = terminal.backend().buffer();
        let mut text = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                text.push_str(buf.cell((x, y)).map_or(" ", ratatui::buffer::Cell::symbol));
            }
            text.push('\n');
        }
        (text, caret)
    }

    /// `ask-user-question`'s RPC fallback asks a multi-select question through `input`, with the question, the
    /// numbered options and the instruction line all in `title`. A border clipped that to one line; the body
    /// must carry every word of it.
    #[test]
    fn a_multi_line_title_is_drawn_in_full() {
        let mut prompt = TextPrompt::new();
        prompt.push(
            ID.into(),
            "[Features] Which features?\n\n1. WAL — write-ahead log\n2. Backup — nightly dumps\n\
             3. Metrics — prometheus\n\nEnter the numbers of all that apply, comma-separated (e.g. \"1,3\"), \
             or type a custom answer as plain text."
                .into(),
            Some("1,3".into()),
            None,
            false,
        );
        let (screen, _) = rendered(&mut prompt, 120, 40);
        assert!(screen.contains("[Features] Which features?"), "{screen}");
        assert!(screen.contains("3. Metrics — prometheus"), "the last option is drawn: {screen}");
        assert!(screen.contains("custom answer as plain text"), "the instruction is drawn: {screen}");
    }

    /// A long answer is drawn in full on the rows below, and the caret is painted where it ended: a
    /// row wider than the dialog used to be clipped, and the caret with it.
    #[test]
    fn a_long_answer_is_drawn_wrapped_with_its_caret() {
        let mut prompt = opened(false);
        typed(&mut prompt, "the answer runs well past the dialog");
        let (screen, caret) = rendered(&mut prompt, 40, 20);
        assert!(screen.contains("the answer runs"), "{screen}");
        assert!(screen.contains("well past the"), "{screen}");
        assert!(screen.contains("dialog"), "{screen}");
        assert!(caret.is_some(), "no caret on the wrapped field\n{screen}");
    }

    /// A card this client pops for itself says what it is and what `Enter` keeps: no host `await` sits
    /// behind it, so "Submit" would name the wrong thing.
    #[test]
    fn an_answer_card_names_itself_and_keeps_what_enter_holds() {
        let mut host = opened(false);
        let (screen, _) = rendered(&mut host, 100, 20);
        assert!(screen.contains(" Input "), "{screen}");
        assert!(screen.contains("Enter Submit"), "{screen}");

        let mut answer = TextPrompt::new();
        answer.open_answer("[Store] Which engine?".into(), Some("mysql".into()));
        let (screen, _) = rendered(&mut answer, 100, 20);
        assert!(screen.contains(" Answer "), "{screen}");
        assert!(screen.contains("Enter Answer"), "{screen}");
        assert!(screen.contains("[Store] Which engine?"), "its body is the question: {screen}");
        assert!(screen.contains("mysql"), "the prefill is in the field: {screen}");
        assert!(matches!(
            answer.handle_key(key_ev(KeyCode::Esc)),
            PromptAction::Answer { value: None, .. }
        ));
    }

    /// `Ctrl+]`, the chord `ask-user-question` advertises in pi's own TUI.
    fn fold() -> KeyEvent {
        KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL)
    }

    /// The popup covers the middle of the screen, which is where the message being answered sits. Folded,
    /// it paints nothing at all and the transcript has the screen; the bottom panel draws the one row that
    /// says where the question went.
    #[test]
    fn ctrl_bracket_folds_the_popup_away_and_back() {
        let mut prompt = opened(false);
        typed(&mut prompt, "half");
        let (screen, _) = rendered(&mut prompt, 60, 20);
        assert!(screen.contains("Enter a value"), "{screen}");

        assert_eq!(prompt.handle_key(fold()), PromptAction::Consumed);
        assert!(prompt.is_folded());
        assert!(!Overlay::is_modal(&prompt), "nothing is left to cover the transcript");
        let (screen, caret) = rendered(&mut prompt, 60, 20);
        assert!(!screen.contains("Enter a value"), "the popup is gone: {screen}");
        assert!(screen.trim().is_empty(), "and nothing drawn in its place: {screen}");
        assert!(caret.is_none());

        assert_eq!(prompt.handle_key(fold()), PromptAction::Consumed);
        assert!(!prompt.is_folded());
        let (screen, _) = rendered(&mut prompt, 60, 20);
        assert!(screen.contains("Enter a value"), "the popup comes back: {screen}");
    }

    /// Folded, the field is off screen, so no keystroke and no paste reaches it: editing text nobody can
    /// see, or answering with it, is the one thing the fold must not allow.
    #[test]
    fn a_folded_popup_takes_only_the_fold_and_the_cancel_keys() {
        let mut prompt = opened(false);
        typed(&mut prompt, "half");
        prompt.handle_key(fold());

        typed(&mut prompt, "more");
        assert_eq!(prompt.buffer.value(), "half", "no keystroke edits a hidden field");
        prompt.handle_paste("pasted");
        assert_eq!(prompt.buffer.value(), "half", "nor does a paste");
        assert_eq!(prompt.handle_key(key_ev(KeyCode::Enter)), PromptAction::Consumed);
        assert!(prompt.is_open(), "and Enter answers nothing");

        assert_eq!(
            answer(prompt.handle_key(key_ev(KeyCode::Esc))),
            (ID.to_string(), None),
            "the way out of a host's await is never folded away"
        );
    }

    /// The fold belongs to the question on screen, so the one behind it arrives drawn.
    #[test]
    fn the_next_dialog_opens_unfolded() {
        let mut prompt = opened(false);
        prompt.push("uuid-4".into(), "Second".into(), None, None, true);
        prompt.handle_key(fold());
        assert_eq!(answer(prompt.handle_key(key_ev(KeyCode::Esc))), (ID.to_string(), None));
        assert!(prompt.is_open(), "the second ask takes the screen");
        assert!(!prompt.is_folded(), "and it is on screen, not folded");
    }

    /// A terminal sends the chord two ways: a Kitty one reports `Ctrl+]` itself, a legacy one the single byte
    /// `0x1D` that crossterm names `Ctrl+5`.
    #[test]
    fn the_fold_chord_reads_both_encodings() {
        for chord in [
            KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('5'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL | KeyModifiers::SHIFT),
        ] {
            let mut prompt = opened(false);
            assert_eq!(prompt.handle_key(chord), PromptAction::Consumed);
            assert!(prompt.is_folded(), "{chord:?} folds the popup");
        }
    }
}
