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
//! Key contract (pi's `ExtensionInputComponent`/`ExtensionEditorComponent`):
//!
//! | key | `input` | `editor` |
//! |---|---|---|
//! | `Enter` | answer with the text | answer with the text |
//! | `Alt-Enter`, `Ctrl-Enter`, `Ctrl-Shift-Enter`, `Ctrl-J` | nothing | newline |
//! | `Esc`, `Ctrl-C` | cancel | cancel |
//! | anything else | the buffer's own editing keys | the buffer's own editing keys |

use std::collections::VecDeque;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::components::keybindings::key;
use crate::components::modal::{Modal, inset};
use crate::components::{Caret, Overlay, field_line, hint_footer, painted_caret};
use crate::text_buffer::{TextBuffer, is_newline_key};
use crate::theme;

/// Rows an `editor` field shows before it scrolls under the caret.
pub(crate) const EDITOR_ROWS: usize = 10;
const H_PAD: u16 = 2;
const WIDTH_PERCENT: u16 = 62;
const MIN_WIDTH: u16 = 0;
const MAX_HEIGHT_PERCENT: u16 = 80;
const INPUT_TITLE: &str = " Input ";
const EDITOR_TITLE: &str = " Editor ";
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
    /// First field row drawn, so a long `editor` keeps the caret in view.
    top: usize,
}

impl Overlay for TextPrompt {
    fn is_prompting(&self) -> bool {
        self.is_open()
    }

    fn is_open(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Only a cancel or a session reset reaches this, and the dialog takes every key while it holds a
    /// request, so neither runs over one. The host's `await` is left unanswered, which pi resolves when the
    /// extension's own `timeout` fires or the run it belonged to is torn down.
    fn close(&mut self) {
        self.queue.clear();
        self.reset_entry();
    }
}

impl TextPrompt {
    pub(crate) fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            buffer: TextBuffer::new(String::new()),
            top: 0,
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
        let first = self.queue.is_empty();
        self.queue.push_back(Ask {
            id,
            title,
            placeholder,
            prefill,
            multiline,
        });
        if first {
            self.adopt_front();
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.queue.is_empty()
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

    /// One key. `Enter` answers, `Esc`/`Ctrl-C` cancel, a newline key adds a line in `editor`, and
    /// everything else is the buffer's.
    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> PromptAction {
        let Some(ask) = self.queue.front() else {
            return PromptAction::Consumed;
        };
        let multiline = ask.multiline;
        if key::QUIT.matches(key) || key.code == KeyCode::Esc {
            return self.answer(None);
        }
        if key.code == KeyCode::Enter && !is_newline_key(&key) {
            let value = self.buffer.value().to_string();
            return self.answer(Some(value));
        }
        if is_newline_key(&key) {
            if multiline {
                self.buffer.add_line();
            }
            return PromptAction::Consumed;
        }
        self.buffer.handle_key(key);
        PromptAction::Consumed
    }

    pub(crate) fn handle_paste(&mut self, text: &str) {
        if self.is_open() {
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
    fn scroll_to_caret(&mut self, rows: usize) {
        let y = self.buffer.y();
        if y < self.top {
            self.top = y;
        } else if y >= self.top + rows {
            self.top = y + 1 - rows;
        }
        self.top = self.top.min(self.buffer.line_count().saturating_sub(rows));
    }

    fn build_lines(&mut self) -> (Vec<Line<'static>>, Option<FieldCaret>) {
        let Some(ask) = self.queue.front() else {
            return (vec![], None);
        };
        // Copy what the render needs out of the ask: scrolling borrows the buffer mutably.
        let multiline = ask.multiline;
        let placeholder = ask.placeholder.clone().filter(|p| !p.is_empty());
        // The ask on screen is not waiting; the ones behind it are.
        let waiting = self.waiting() - 1;
        let t = theme::current();
        let rows = if multiline {
            self.buffer.line_count().clamp(1, EDITOR_ROWS)
        } else {
            1
        };
        self.scroll_to_caret(rows);
        let top = self.top;
        let muted = t.tool_dim;

        let mut lines = vec![Line::raw("")];
        let mut field = None;

        if self.buffer.is_empty() && !multiline && placeholder.is_some() {
            // A single-line input's hint goes where the user would type, dim, with the caret over its
            // first char so the field still reads as focused.
            let hint = placeholder.unwrap_or_default();
            let (line, caret) = field_line(
                vec![],
                &hint,
                0,
                muted.add_modifier(Modifier::REVERSED),
                muted,
            );
            field = Some(FieldCaret {
                row: lines.len(),
                caret,
            });
            lines.push(line);
        } else {
            let end = (top + rows).min(self.buffer.line_count());
            for y in top..end {
                let text = self.buffer.line(y).to_string();
                if y == self.buffer.y() {
                    let byte = TextBuffer::char_to_byte(&text, self.buffer.x());
                    let (line, caret) =
                        field_line(vec![], &text, byte, Style::new().reversed(), Style::default());
                    field = Some(FieldCaret {
                        row: lines.len(),
                        caret,
                    });
                    lines.push(line);
                } else {
                    lines.push(Line::from(Span::styled(
                        text,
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
        (lines, field)
    }

    /// Draws the dialog and returns its rectangle plus the cell the field painted its caret in.
    pub(crate) fn view(&mut self, frame: &mut Frame, area: Rect) -> (Rect, Option<Position>) {
        if !self.is_open() {
            return (Rect::default(), None);
        }
        let (lines, field) = self.build_lines();
        let hints: &[(&str, &str)] = if self.queue.front().is_some_and(|ask| ask.multiline) {
            &[("Enter", "Submit"), ("Alt-Enter", "Newline"), ("Esc", "Cancel")]
        } else {
            &[("Enter", "Submit"), ("Esc", "Cancel")]
        };
        let modal = Modal {
            title: modal_title(self.queue.front()),
            width_percent: WIDTH_PERCENT,
            min_width: MIN_WIDTH,
            max_height_percent: MAX_HEIGHT_PERCENT,
        };
        let content_height = lines.len() as u16;
        let (popup, inner) =
            modal.render_with_footer(frame, area, content_height, Some(hint_footer(hints)));
        let text_area = inset(inner, H_PAD);
        // No wrap: a row of the field is a row of the screen, which is what keeps the caret's row
        // arithmetic honest. A line longer than the modal is clipped by the paragraph.
        frame.render_widget(Paragraph::new(lines), text_area);
        let Some(field) = field else {
            return (popup, None);
        };
        let caret = painted_caret(frame.buffer_mut(), text_area, &field.caret, field.row);
        (popup, caret)
    }
}

/// The frame's title: the host's own, or what kind of dialog it is when the host named none.
fn modal_title(ask: Option<&Ask>) -> &str {
    match ask {
        Some(ask) if !ask.title.trim().is_empty() => ask.title.as_str(),
        Some(ask) if ask.multiline => EDITOR_TITLE,
        _ => INPUT_TITLE,
    }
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

    /// A single-line `input` has nowhere to put a newline, so the key does nothing rather than answer.
    #[test]
    fn an_input_ignores_a_newline_key() {
        let mut prompt = opened(false);
        typed(&mut prompt, "one");
        let alt_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
        assert_eq!(prompt.handle_key(alt_enter), PromptAction::Consumed);
        assert!(prompt.is_open());
        assert_eq!(answer(prompt.handle_key(key_ev(KeyCode::Enter))), (ID.to_string(), Some("one".into())));
    }
}
