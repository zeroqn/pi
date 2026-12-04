//! The host's choice dialogs, `select` and `confirm`, drawn on the carried form frame.
//!
//! pi's RPC mode asks with four dialog methods and blocks an extension's `await` on each: `input`/`editor`
//! are the text dialogs ([`crate::components::text_prompt`]), and these two are the choices. `select` is a
//! titled list of option strings and answers with the one the user picked, **verbatim** — an extension may
//! parse it back (`ask-user-question`'s RPC fallback reads the index out of `"1. Alpha — a"`). `confirm` is
//! yes/no and answers `confirmed`. Neither carries a tool or a rule: pi's wire has no permission concept at
//! all, and this frame used to answer one.
//!
//! Frame: it floats. The card draws in the rows the composer reserved for itself, growing up into the
//! transcript when it is taller, and the transcript keeps every row it had: a question never scrolls the
//! message the user was reading. `render_form` draws the host's text and the rows, with the hints on the
//! last line, as the permission card did before the plugin seam. pi's own TUI puts an extension's select
//! in the editor's container instead (`interactive-mode.ts` mounts `ExtensionSelectorComponent` there),
//! which takes exactly those rows away from the transcript and moves it. `list_picker` was the other
//! candidate and is the wrong frame for a dialog: its search row takes every letter key, so one stray
//! keystroke filters the options away and Enter answers nothing.
//!
//! Key contract:
//!
//! | key | `select` | `confirm` |
//! |---|---|---|
//! | `Up`/`k`, `Down`/`j` | move the selection | nothing |
//! | `Home`/`End` | first / last option | nothing |
//! | `Enter` | answer with the selected option, verbatim | answer `confirmed: true` |
//! | `y`/`Y`, `n`/`N` | nothing | answer `true` / `false` |
//! | `Esc`, `Ctrl-C` | cancel | cancel |
//! | `Ctrl+]` | fold the card to one row, or unfold it | the same |
//! | `Alt+←` | take the row that asks to go back, when the host lists one | nothing |
//!
//! A folded card leaves one row saying the question is hidden, and the transcript takes the rest: the
//! host is still blocked, so the question must be readable behind it. `Ctrl+]` is the chord
//! `ask-user-question` advertises in pi's own TUI, where it hides its overlay the same way, and while
//! folded only that chord and the cancel keys reach the dialog — as pi's own hidden overlay takes `Esc`.
//!
//! `Alt+←` answers whichever row starts with [`BACK_ROW_PREFIX`]. The host marks the row itself — the port of
//! `ask-user-question` labels its back step `← Previous question` — so the chord is a shortcut to something
//! already listed, never a hidden gesture: a card without such a row ignores the key.
//!
//! One request is on the keyboard at a time; the rest wait counted on a queue line, as the text dialogs do.

use std::collections::VecDeque;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::components::form::{FORM_WRAP, render_form, selected_prefix};
use crate::components::modal::BORDER;
use crate::components::keybindings::{fold_pressed, key};
use crate::components::{Overlay, hint_line, is_ctrl, render_folded_row};
use crate::theme;
use crate::wrap;

/// Option rows a `select` shows before the list scrolls under the selection.
pub(crate) const OPTION_ROWS: usize = 10;
/// Rows the host's own text may take. `ask-user-question` folds an option's preview — up to 600 characters each —
/// into `title`, so the prompt can be longer than the card; this keeps the rows that answer it on screen.
pub(crate) const TITLE_ROWS: usize = 10;
const SELECT_TITLE: &str = "Select";
const CONFIRM_TITLE: &str = "Confirm";
const WAITING_ONE: &str = "1 more request waiting";
const WAITING_MANY: &str = "more requests waiting";
const SELECT_HINTS: &[(&str, &str)] = &[("Enter", "Select"), ("Esc", "Cancel"), (key::FOLD.label, "Hide")];
/// The same card, with the row a host offers to step back with: the chord that takes it is advertised only
/// when there is a row to take.
const SELECT_HINTS_WITH_BACK: &[(&str, &str)] = &[
    ("Enter", "Select"),
    ("Esc", "Cancel"),
    (key::BACK.label, "Back"),
    (key::FOLD.label, "Hide"),
];
const CONFIRM_HINTS: &[(&str, &str)] = &[
    ("Enter / y", "Yes"),
    ("n", "No"),
    ("Esc", "Cancel"),
    (key::FOLD.label, "Hide"),
];

/// How a host marks an option as a step rather than a choice: the arrow leads the label. The convention is
/// `ask-user-question`'s (`rpc-fallback.ts`'s `BACK_ROW_ARROW`), and it is all this card reads of it — the
/// row's words are the host's copy, and a card that never sees the arrow simply has no such step.
pub(crate) const BACK_ROW_PREFIX: &str = "← ";

/// One dialog the host is blocked on.
#[derive(Debug, Clone)]
pub(crate) enum Ask {
    /// `select`: pick one of `options`, in the order the host sent them.
    Select {
        id: String,
        title: String,
        options: Vec<String>,
    },
    /// `confirm`: yes or no, with the host's explanation when it sent one.
    Confirm {
        id: String,
        title: String,
        message: Option<String>,
    },
}

impl Ask {
    fn id(&self) -> &str {
        match self {
            Self::Select { id, .. } | Self::Confirm { id, .. } => id,
        }
    }

    fn title(&self) -> &str {
        match self {
            Self::Select { title, .. } | Self::Confirm { title, .. } => title,
        }
    }
}

/// What the client sends back for a dialog: the wire has one field per kind, and the driver encodes it.
///
/// `pub` only because [`crate::components::Action`] carries it and that enum is `pub` inside a private
/// module; nothing outside this crate sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceAnswer {
    /// `select`'s `value`: the option string exactly as the host sent it.
    Option(String),
    /// `confirm`'s `confirmed`.
    Confirmed(bool),
    /// `Esc`/`Ctrl-C`: the extension's `await` resolves to `undefined`/`false` and its fallback runs.
    Cancelled,
}

/// What a key did. `Answer` carries the dialog it settles and what to write for it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ChoiceAction {
    /// The key went to the dialog, or did nothing.
    Consumed,
    Answer { id: String, answer: ChoiceAnswer },
}

pub(crate) struct ChoicePrompt {
    /// Front first: the one on screen. `selected`/`top` belong to it and reset when it leaves.
    queue: VecDeque<Ask>,
    /// The option row the selection is on, for a `select`.
    selected: usize,
    /// First option row drawn, so a long list keeps the selection in view.
    top: usize,
    /// `Ctrl+]` was pressed: the card is out of the way and the transcript has its rows. Owned per dialog,
    /// so the next one arrives unfolded.
    folded: bool,
}

impl Overlay for ChoicePrompt {
    fn is_open(&self) -> bool {
        !self.queue.is_empty()
    }

    /// A dialog answers a single key, so it is a prompt; it draws in the bottom panel rather than over the
    /// transcript, so a click behind it is still a click the wheel may take.
    fn is_modal(&self) -> bool {
        false
    }

    /// Only reached by a cancel or a session reset, and the dialog takes every key while it holds a
    /// request, so neither runs over one. The host's `await` is left unanswered, which pi resolves when the
    /// extension's own `timeout` fires or the run it belonged to is torn down.
    fn close(&mut self) {
        self.queue.clear();
        self.reset_entry();
        // A dialog nobody answers must not leave the fold behind for the next one.
        self.folded = false;
    }
}

impl ChoicePrompt {
    pub(crate) fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            selected: 0,
            top: 0,
            folded: false,
        }
    }

    /// A request arrives. One already on screen keeps the keyboard; the new one waits behind it.
    pub(crate) fn push(&mut self, ask: Ask) {
        self.queue.push_back(ask);
        self.reset_entry();
    }

    /// How many dialogs the host is waiting on, the one on screen included.
    pub(crate) fn waiting(&self) -> usize {
        self.queue.len()
    }

    fn reset_entry(&mut self) {
        self.selected = 0;
        self.top = 0;
    }

    /// One key: the selection moves, Enter answers, `Esc`/`Ctrl-C` cancel, `Ctrl+]` folds the card.
    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> ChoiceAction {
        let Some(ask) = self.queue.front() else {
            return ChoiceAction::Consumed;
        };
        if fold_pressed(key) {
            self.folded = !self.folded;
            return ChoiceAction::Consumed;
        }
        if key::BACK.matches(key) {
            return self.answer_back();
        }
        // Cancelling works folded or not: the extension's `await` must never be left with no way out.
        if key.code == KeyCode::Esc || (is_ctrl(&key) && key.code == KeyCode::Char('c')) {
            return self.answer(ChoiceAnswer::Cancelled);
        }
        // Folded, the rows that answer the dialog are off screen, so nothing else reaches it.
        if self.folded {
            return ChoiceAction::Consumed;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return ChoiceAction::Consumed;
        }
        match ask {
            Ask::Select { .. } => self.key_select(key),
            Ask::Confirm { .. } => self.key_confirm(key),
        }
    }

    fn key_select(&mut self, key: KeyEvent) -> ChoiceAction {
        let Some(Ask::Select { options, .. }) = self.queue.front() else {
            return ChoiceAction::Consumed;
        };
        let count = options.len();
        match key.code {
            KeyCode::Enter => {
                let Some(option) = options.get(self.selected).cloned() else {
                    return ChoiceAction::Consumed;
                };
                // Verbatim: an extension parses the index back out of the string it was given.
                self.answer(ChoiceAnswer::Option(option))
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected = if self.selected == 0 {
                    count.saturating_sub(1)
                } else {
                    self.selected - 1
                };
                self.keep_in_window(count);
                ChoiceAction::Consumed
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = if count == 0 {
                    0
                } else {
                    (self.selected + 1) % count
                };
                self.keep_in_window(count);
                ChoiceAction::Consumed
            }
            KeyCode::Home => {
                self.selected = 0;
                self.keep_in_window(count);
                ChoiceAction::Consumed
            }
            KeyCode::End => {
                self.selected = count.saturating_sub(1);
                self.keep_in_window(count);
                ChoiceAction::Consumed
            }
            _ => ChoiceAction::Consumed,
        }
    }

    fn key_confirm(&mut self, key: KeyEvent) -> ChoiceAction {
        match key.code {
            KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.answer(ChoiceAnswer::Confirmed(true))
            }
            KeyCode::Char('n') | KeyCode::Char('N') => self.answer(ChoiceAnswer::Confirmed(false)),
            _ => ChoiceAction::Consumed,
        }
    }

    /// Answers the row the host marked as a step backwards, if it listed one. The row's own string goes back
    /// verbatim, exactly as a picked row does: the host decides what the step means. Folded, nothing here
    /// fires: a step the user cannot see is not one they took.
    fn answer_back(&mut self) -> ChoiceAction {
        let Some(ask) = self.queue.front().filter(|_| !self.folded) else {
            return ChoiceAction::Consumed;
        };
        let Some(row) = back_row(ask) else {
            return ChoiceAction::Consumed;
        };
        self.answer(ChoiceAnswer::Option(row.clone()))
    }

    /// Hands back the front dialog's answer and gives the panel to the next one.
    fn answer(&mut self, answer: ChoiceAnswer) -> ChoiceAction {
        let Some(ask) = self.queue.pop_front() else {
            return ChoiceAction::Consumed;
        };
        self.reset_entry();
        // The next question is a new one to read, so it opens on screen.
        self.folded = false;
        ChoiceAction::Answer {
            id: ask.id().to_string(),
            answer,
        }
    }

    /// Keeps the selected row inside the [`OPTION_ROWS`] window the form draws.
    fn keep_in_window(&mut self, count: usize) {
        let rows = visible_rows(count);
        if self.selected < self.top {
            self.top = self.selected;
        }
        if self.selected >= self.top + rows {
            self.top = self.selected + 1 - rows;
        }
        self.top = self.top.min(count.saturating_sub(rows));
    }

    fn build_lines(&self, width: u16) -> Vec<Line<'static>> {
        let Some(ask) = self.queue.front() else {
            return vec![];
        };
        let t = theme::current();
        let mut lines = vec![Line::raw("")];
        // The host's own text is drawn here, not in the border: a border holds one line, and
        // `ask-user-question`'s RPC fallback puts the question, the option list and, for a previewed option,
        // the preview itself in `title`. A paragraph wraps them; a title never could.
        let title = ask.title().trim();
        if !title.is_empty() {
            lines.extend(title_lines(title, width, &t));
            lines.push(Line::raw(""));
        }
        match ask {
            Ask::Select { options, .. } => {
                let end = (self.top + visible_rows(options.len())).min(options.len());
                for (i, option) in options.iter().enumerate().take(end).skip(self.top) {
                    let selected = i == self.selected;
                    let (prefix, _) = selected_prefix(&t, selected);
                    let style = if selected { t.item_selected } else { t.item };
                    lines.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(prefix, style),
                        Span::styled(option.clone(), style),
                    ]));
                }
            }
            Ask::Confirm { message, .. } => {
                let message = message.as_deref().unwrap_or_default();
                for line in message.lines().filter(|line| !line.trim().is_empty()) {
                    lines.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(line.to_string(), Style::new().fg(t.foreground)),
                    ]));
                }
            }
        }
        // The dialog on screen is not waiting; the ones behind it are.
        let waiting = self.waiting() - 1;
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
        lines.push(hint_line(hints(ask)));
        lines.push(Line::raw(""));
        lines
    }

    /// Draws the dialog in the bottom band. A choice has no text field, so there is never a caret cell even
    /// though the panel's own hook asks for one.
    pub(crate) fn view(&self, frame: &mut Frame, area: Rect) -> Option<Position> {
        if !self.is_open() {
            return None;
        }
        if self.folded {
            render_folded_row(frame, area);
            return None;
        }
        let title = modal_title(self.queue.front());
        let t = theme::current();
        let width = area.width.saturating_sub(BORDER);
        render_form(&t, &title, frame, area, self.build_lines(width), (0, 0));
        None
    }

    pub(crate) fn height(&self, width: u16) -> u16 {
        if self.folded {
            return 1;
        }
        let inner_width = width.saturating_sub(BORDER);
        let para = Paragraph::new(self.build_lines(inner_width)).wrap(FORM_WRAP);
        para.line_count(inner_width) as u16 + 2
    }
}

/// The row of a `select` that asks to step back, when the host listed one.
fn back_row(ask: &Ask) -> Option<&String> {
    match ask {
        Ask::Select { options, .. } => options.iter().find(|row| row_label(row).starts_with(BACK_ROW_PREFIX)),
        Ask::Confirm { .. } => None,
    }
}

/// The label a host's row carries. The port numbers its rows (`4. ← Previous question`), so the number and
/// the separator before it are dropped; a row without one is its own label.
fn row_label(row: &str) -> &str {
    match row.split_once(". ") {
        Some((number, rest)) if number.chars().all(|c| c.is_ascii_digit()) => rest,
        _ => row,
    }
}

/// The hints a dialog draws: the back chord joins them only when the host offered a row for it.
fn hints(ask: &Ask) -> &'static [(&'static str, &'static str)] {
    match ask {
        Ask::Select { .. } if back_row(ask).is_some() => SELECT_HINTS_WITH_BACK,
        Ask::Select { .. } => SELECT_HINTS,
        Ask::Confirm { .. } => CONFIRM_HINTS,
    }
}

/// Rows the list draws: at least one (so an empty `select` still has a body), at most [`OPTION_ROWS`].
fn visible_rows(count: usize) -> usize {
    count.clamp(1, OPTION_ROWS)
}

/// The host's prompt text as drawn rows, cut to [`TITLE_ROWS`]: whole lines while they fit, then one row that says
/// the rest was cut. The first line is drawn even when it is longer than the budget, so the card always shows the
/// question rather than only its cut tail.
fn title_lines(title: &str, width: u16, t: &theme::Theme) -> Vec<Line<'static>> {
    let style = Style::new().fg(t.foreground);
    let mut rows: Vec<Line<'static>> = Vec::new();
    let mut used = 0u16;
    for line in title.lines() {
        let row = if line.trim().is_empty() {
            Line::raw("")
        } else {
            Line::from(vec![Span::raw("  "), Span::styled(line.to_string(), style)])
        };
        let height = wrap::total_rows(std::slice::from_ref(&row), width);
        if used + height > TITLE_ROWS as u16 && !rows.is_empty() {
            rows.push(Line::from(vec![Span::raw("  "), Span::styled("…", t.tool_dim)]));
            return rows;
        }
        used += height;
        rows.push(row);
    }
    rows
}

/// The frame's title: what kind of dialog it is. The host's own text is the body's first rows
/// ([`ChoicePrompt::build_lines`]), because a border cannot wrap it.
fn modal_title(ask: Option<&Ask>) -> String {
    match ask {
        Some(Ask::Confirm { .. }) => format!(" {CONFIRM_TITLE} "),
        Some(Ask::Select { .. }) | None => format!(" {SELECT_TITLE} "),
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use super::*;
    use crate::components::folded_dialog_line;

    const ID: &str = "uuid-1";

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl_c() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
    }

    /// The real ask this client failed: the ask-user-question fallback sends option strings it parses the
    /// index back out of, so the answer must be the host's own string and nothing else.
    fn select_prompt() -> ChoicePrompt {
        let mut prompt = ChoicePrompt::new();
        prompt.push(Ask::Select {
            id: ID.into(),
            title: "[H] Pick one".into(),
            options: vec![
                "1. Alpha — a".into(),
                "2. Beta — b".into(),
                "3. Type something.".into(),
            ],
        });
        prompt
    }

    fn confirm_prompt() -> ChoicePrompt {
        let mut prompt = ChoicePrompt::new();
        prompt.push(Ask::Confirm {
            id: ID.into(),
            title: "Clear session?".into(),
            message: Some("All messages will be lost.".into()),
        });
        prompt
    }

    fn answered(action: ChoiceAction) -> (String, ChoiceAnswer) {
        match action {
            ChoiceAction::Answer { id, answer } => (id, answer),
            ChoiceAction::Consumed => panic!("expected an answer"),
        }
    }

    fn rendered(prompt: &ChoicePrompt) -> String {
        prompt
            .build_lines(120)
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect()
    }

    #[test]
    fn enter_answers_with_the_first_option_verbatim() {
        let mut prompt = select_prompt();
        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Enter))),
            (ID.to_string(), ChoiceAnswer::Option("1. Alpha — a".into()))
        );
        assert!(!prompt.is_open(), "the answer closes the dialog");
    }

    #[test]
    fn the_selection_moves_with_the_arrows_and_with_j_and_k() {
        let mut prompt = select_prompt();
        prompt.handle_key(key(KeyCode::Down));
        prompt.handle_key(key(KeyCode::Char('j')));
        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Enter))),
            (ID.to_string(), ChoiceAnswer::Option("3. Type something.".into()))
        );

        let mut other = select_prompt();
        other.handle_key(key(KeyCode::End));
        other.handle_key(key(KeyCode::Up));
        assert_eq!(
            answered(other.handle_key(key(KeyCode::Enter))),
            (ID.to_string(), ChoiceAnswer::Option("2. Beta — b".into()))
        );

        let mut wrapped = select_prompt();
        wrapped.handle_key(key(KeyCode::Up));
        assert_eq!(
            answered(wrapped.handle_key(key(KeyCode::Enter))),
            (ID.to_string(), ChoiceAnswer::Option("3. Type something.".into())),
            "up from the first row wraps to the last"
        );
    }

    #[test]
    fn esc_and_ctrl_c_cancel() {
        let mut prompt = select_prompt();
        prompt.handle_key(key(KeyCode::Down));
        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Esc))),
            (ID.to_string(), ChoiceAnswer::Cancelled)
        );
        let mut other = select_prompt();
        assert_eq!(
            answered(other.handle_key(ctrl_c())),
            (ID.to_string(), ChoiceAnswer::Cancelled)
        );
    }

    #[test]
    fn the_option_rows_are_the_hosts_strings_in_the_order_it_sent_them() {
        let prompt = select_prompt();
        let text = rendered(&prompt);
        let alpha = text.find("1. Alpha — a").expect("the first option is drawn");
        let beta = text.find("2. Beta — b").expect("the second option is drawn");
        let other = text.find("3. Type something.").expect("the third option is drawn");
        assert!(alpha < beta && beta < other, "sent order kept: {text}");
        assert!(
            text.contains("[H] Pick one"),
            "the host's title is drawn above the options: {text}"
        );
        assert_eq!(modal_title(prompt.queue.front()), " Select ", "the border names the kind");
        assert!(!text.contains("Permission"), "no permission card: {text}");
    }

    /// Both dialog kinds share one queue, so a `confirm` asks only after the `select` on screen is
    /// answered, and the second dialog never inherits the first one's selection.
    #[test]
    fn the_two_kinds_queue_behind_one_another() {
        let mut prompt = select_prompt();
        prompt.push(Ask::Confirm {
            id: "uuid-2".into(),
            title: "Proceed?".into(),
            message: None,
        });
        assert_eq!(prompt.waiting(), 2);
        assert!(rendered(&prompt).contains(WAITING_ONE));

        prompt.handle_key(key(KeyCode::Down));
        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Enter))),
            (ID.to_string(), ChoiceAnswer::Option("2. Beta — b".into()))
        );

        assert!(prompt.is_open(), "the confirm takes the panel");
        let text = rendered(&prompt);
        assert!(text.contains("Proceed?"), "its own title, in the body: {text}");
        assert_eq!(modal_title(prompt.queue.front()), " Confirm ", "the border names the kind");
        assert!(!text.contains(WAITING_ONE), "nothing waits behind it: {text}");
        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Char('n')))),
            ("uuid-2".to_string(), ChoiceAnswer::Confirmed(false))
        );
        assert!(!prompt.is_open());
    }

    /// `confirm` answers the `confirmed` field, one key each way, and cancels on Esc.
    #[test]
    fn confirm_answers_yes_and_no_and_cancels() {
        for yes in [KeyCode::Enter, KeyCode::Char('y'), KeyCode::Char('Y')] {
            let mut prompt = confirm_prompt();
            assert_eq!(
                answered(prompt.handle_key(key(yes))),
                (ID.to_string(), ChoiceAnswer::Confirmed(true))
            );
        }
        for no in [KeyCode::Char('n'), KeyCode::Char('N')] {
            let mut prompt = confirm_prompt();
            assert_eq!(
                answered(prompt.handle_key(key(no))),
                (ID.to_string(), ChoiceAnswer::Confirmed(false))
            );
        }
        let mut prompt = confirm_prompt();
        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Esc))),
            (ID.to_string(), ChoiceAnswer::Cancelled)
        );
    }

    /// A `confirm`'s message is the host's explanation and is drawn above the hints; a bare one is just
    /// the question.
    #[test]
    fn a_confirm_draws_its_message_when_it_has_one() {
        let prompt = confirm_prompt();
        let text = rendered(&prompt);
        assert!(text.contains("Clear session?"), "the question is the body's first row: {text}");
        assert!(text.contains("All messages will be lost."), "{text}");
        assert_eq!(modal_title(prompt.queue.front()), " Confirm ");
        assert!(text.contains("Yes"), "the hints say what the keys do: {text}");

        let mut bare = ChoicePrompt::new();
        bare.push(Ask::Confirm {
            id: "c2".into(),
            title: "Continue?".into(),
            message: None,
        });
        assert!(!rendered(&bare).contains("lost"), "nothing invented");
    }

    /// A list longer than the window scrolls with the selection instead of drawing an unbounded card.
    #[test]
    fn a_long_list_keeps_the_selected_row_in_its_window() {
        let mut prompt = ChoicePrompt::new();
        let options: Vec<String> = (0..25).map(|i| format!("option {i}")).collect();
        prompt.push(Ask::Select {
            id: ID.into(),
            title: "Many".into(),
            options: options.clone(),
        });
        for _ in 0..20 {
            prompt.handle_key(key(KeyCode::Down));
        }
        assert_eq!(prompt.selected, 20);
        assert!(prompt.top <= 20 && prompt.top + OPTION_ROWS > 20, "top {}", prompt.top);
        let text = rendered(&prompt);
        assert!(text.contains("option 20"), "{text}");
        assert!(text.contains("option 11"), "the window ends on the selection: {text}");
        assert!(!text.contains("option 5"), "the window starts late: {text}");
        assert!(!text.contains("option 21"), "and stops at the selection: {text}");
        assert_eq!(prompt.handle_key(key(KeyCode::Enter)), ChoiceAction::Answer {
            id: ID.into(),
            answer: ChoiceAnswer::Option(options[20].clone()),
        });
    }

    /// A `select` with no options answers nothing: there is no string to send, and a fabricated one would
    /// resolve the extension's `await` with a value it never offered.
    #[test]
    fn an_empty_select_answers_nothing_until_it_is_cancelled() {
        let mut prompt = ChoicePrompt::new();
        prompt.push(Ask::Select {
            id: ID.into(),
            title: "Nothing to pick".into(),
            options: vec![],
        });
        assert_eq!(prompt.handle_key(key(KeyCode::Enter)), ChoiceAction::Consumed);
        assert_eq!(prompt.handle_key(key(KeyCode::Down)), ChoiceAction::Consumed);
        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Esc))),
            (ID.to_string(), ChoiceAnswer::Cancelled)
        );
    }

    /// The border names the kind of dialog, so the card never reads as a blank box.
    #[test]
    fn the_border_names_the_kind() {
        assert_eq!(modal_title(Some(&Ask::Select { id: "a".into(), title: "  ".into(), options: vec![] })), " Select ");
        assert_eq!(
            modal_title(Some(&Ask::Confirm { id: "b".into(), title: String::new(), message: None })),
            " Confirm "
        );
        assert_eq!(modal_title(None), " Select ");
    }

    /// `ask-user-question` folds up to 600 characters of preview per option into `title` — more rows than the card
    /// has. The prompt is cut at [`TITLE_ROWS`] with a visible mark, so the rows that answer it are still drawn.
    #[test]
    fn a_preview_heavy_title_is_cut_so_the_options_survive() {
        let preview = "lorem ipsum ".repeat(60);
        let mut prompt = ChoicePrompt::new();
        prompt.push(Ask::Select {
            id: ID.into(),
            title: format!(
                "[Pick] Which one?\n\n--- 1. Alpha preview ---\n{preview}\n\n--- 2. Beta preview ---\n{preview}"
            ),
            options: vec!["1. Alpha — a".into(), "2. Beta — b".into()],
        });
        let lines = prompt.build_lines(60);
        let text: String = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect();
        assert!(text.contains("[Pick] Which one?"), "the question is drawn: {text}");
        assert!(text.contains("…"), "the cut is visible: {text}");
        assert!(text.contains("1. Alpha — a") && text.contains("2. Beta — b"), "every option is drawn: {text}");
        let first_option = lines
            .iter()
            .position(|line| line.spans.iter().any(|span| span.content.contains("1. Alpha — a")))
            .expect("an option row");
        assert!(
            first_option <= TITLE_ROWS + 3,
            "the title took {first_option} rows, past the budget: {text}"
        );
    }

    /// `ask-user-question`'s RPC fallback sends the whole question in `title`, and a multi-select one puts the
    /// number-to-label table there too. A border clips it to one line, so every line is drawn in the body.
    #[test]
    fn a_multi_line_title_is_drawn_in_full() {
        let mut prompt = ChoicePrompt::new();
        prompt.push(Ask::Select {
            id: ID.into(),
            title: "[Features] Which features?\n\n1. WAL — write-ahead log\n2. Backup — nightly dumps\n\nPick one."
                .into(),
            options: vec!["1. WAL — write-ahead log".into(), "2. Backup — nightly dumps".into()],
        });
        let text = rendered(&prompt);
        assert!(text.contains("[Features] Which features?"), "{text}");
        assert!(text.contains("1. WAL — write-ahead log"), "{text}");
        assert!(text.contains("Pick one."), "the last line survives too: {text}");
    }

    #[test]
    fn a_closed_prompt_draws_nothing() {
        let prompt = ChoicePrompt::new();
        assert!(!prompt.is_open());
        assert_eq!(prompt.waiting(), 0);
        assert!(prompt.build_lines(40).is_empty());
    }

    /// `Ctrl+]`, the chord `ask-user-question` advertises in pi's own TUI.
    fn fold() -> KeyEvent {
        KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL)
    }

    /// A card of ten option rows leaves the transcript the app's floor of two, which is where the message
    /// the question is about sits. The fold gives those rows back and the same chord returns the card.
    #[test]
    fn ctrl_bracket_folds_the_card_to_one_row_and_back() {
        let mut prompt = select_prompt();
        let tall = prompt.height(80);
        assert!(tall > 1, "the card has rows to give: {tall}");

        assert_eq!(prompt.handle_key(fold()), ChoiceAction::Consumed);
        assert_eq!(prompt.height(80), 1, "one row says where the question went");
        assert!(prompt.is_open(), "the host is still waiting on it");

        assert_eq!(prompt.handle_key(fold()), ChoiceAction::Consumed);
        assert_eq!(prompt.height(80), tall, "the card comes back the size it was");
    }

    /// Folded, the rows that answer the dialog are off screen, so nothing but the fold chord and the
    /// cancel keys reaches it: a keystroke must not answer a question nobody is reading.
    #[test]
    fn a_folded_card_takes_only_the_fold_and_the_cancel_keys() {
        let mut prompt = select_prompt();
        prompt.handle_key(key(KeyCode::Down));
        prompt.handle_key(fold());

        assert_eq!(prompt.handle_key(key(KeyCode::Enter)), ChoiceAction::Consumed);
        assert_eq!(prompt.handle_key(key(KeyCode::Char('j'))), ChoiceAction::Consumed);
        assert_eq!(prompt.selected, 1, "the folded card moved nothing");
        assert!(prompt.is_open(), "and answered nothing");

        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Esc))),
            (ID.to_string(), ChoiceAnswer::Cancelled),
            "the way out of a host's await is never folded away"
        );
    }

    /// The fold belongs to the question on screen. The next one arrives with its rows drawn, as pi's own
    /// overlay does when the hidden one is answered.
    #[test]
    fn the_next_question_opens_unfolded() {
        let mut prompt = select_prompt();
        prompt.push(Ask::Confirm {
            id: "uuid-2".into(),
            title: "Proceed?".into(),
            message: None,
        });
        prompt.handle_key(fold());
        assert_eq!(
            answered(prompt.handle_key(key(KeyCode::Esc))),
            (ID.to_string(), ChoiceAnswer::Cancelled)
        );
        assert!(prompt.is_open(), "the confirm takes the panel");
        assert!(prompt.height(60) > 1, "on screen, not folded");
        assert!(rendered(&prompt).contains("Proceed?"));
    }

    /// The chord is advertised on the card, so the fold is discoverable without reading the keybindings:
    /// pi's own TUI draws the same hint in the same place.
    #[test]
    fn the_card_advertises_the_fold_chord() {
        for prompt in [select_prompt(), confirm_prompt()] {
            let text = rendered(&prompt);
            assert!(text.contains("Ctrl+]"), "{text}");
            assert!(text.contains("Hide"), "{text}");
        }
        let row: String = folded_dialog_line()
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert!(row.contains("question hidden"), "{row}");
        assert!(row.contains("Ctrl+]"), "the folded row says how to get back: {row}");
    }

    /// A terminal sends the chord two ways and a keyboard says it two ways: a Kitty terminal reports `Ctrl+]`
    /// itself, a legacy one sends the one byte `0x1D` (crossterm's `Ctrl+5`), and a shifted `]` on a layout
    /// that needs the shift layer is the same chord again. Any other modifier is a different key.
    #[test]
    fn the_fold_chord_reads_both_encodings_and_a_shift() {
        let chords = [
            KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('5'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL | KeyModifiers::SHIFT),
        ];
        for chord in chords {
            let mut prompt = select_prompt();
            assert_eq!(prompt.handle_key(chord), ChoiceAction::Consumed);
            assert_eq!(prompt.height(80), 1, "{chord:?} folds the card");
        }

        let mut prompt = select_prompt();
        let alt = KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL | KeyModifiers::ALT);
        prompt.handle_key(alt);
        assert!(prompt.height(80) > 1, "a Ctrl+Alt chord is not the fold");
    }

    /// The port of `ask-user-question` lists its back step as a row with the arrow, and `Alt+←` takes it: the
    /// row's own string goes back verbatim, so the host reads the step exactly as it reads a picked row.
    #[test]
    fn alt_left_takes_the_row_that_asks_to_go_back() {
        let mut prompt = ChoicePrompt::new();
        prompt.push(Ask::Select {
            id: ID.into(),
            title: "[Two] Second one? (2/2)".into(),
            options: vec![
                "1. Alpha — a".into(),
                "2. Beta — b".into(),
                "3. Type something.".into(),
                "4. ← Previous question".into(),
            ],
        });
        let back = KeyEvent::new(KeyCode::Left, KeyModifiers::ALT);
        assert_eq!(
            answered(prompt.handle_key(back)),
            (ID.to_string(), ChoiceAnswer::Option("4. ← Previous question".into()))
        );
        assert!(!prompt.is_open());
    }

    /// Without such a row the chord is nothing: it must not answer, and it must not move the selection.
    #[test]
    fn alt_left_does_nothing_when_the_host_offered_no_back_row() {
        let mut prompt = select_prompt();
        let back = KeyEvent::new(KeyCode::Left, KeyModifiers::ALT);
        assert_eq!(prompt.handle_key(back), ChoiceAction::Consumed);
        assert!(prompt.is_open(), "nothing was answered");
        assert_eq!(prompt.selected, 0, "and nothing moved");

        let mut confirm = confirm_prompt();
        assert_eq!(confirm.handle_key(back), ChoiceAction::Consumed);
        assert!(confirm.is_open());
    }

    /// The chord is advertised only where it works, and the menu row the host lists is not mistaken for it.
    #[test]
    fn the_back_chord_is_advertised_only_for_a_card_that_lists_the_row() {
        let plain = rendered(&select_prompt());
        assert!(!plain.contains("Alt+←"), "{plain}");

        let mut with_back = ChoicePrompt::new();
        with_back.push(Ask::Select {
            id: ID.into(),
            title: "[Two] Second one?".into(),
            options: vec!["1. Alpha — a".into(), "2. ≡ All questions".into(), "3. ← Previous question".into()],
        });
        let text = rendered(&with_back);
        assert!(text.contains("Alt+←"), "the chord is advertised: {text}");
        assert_eq!(modal_title(with_back.queue.front()), " Select ");

        // The menu's own arrow is a different mark, so the chord leaves those rows to the arrows.
        let mut menu_only = ChoicePrompt::new();
        menu_only.push(Ask::Select {
            id: ID.into(),
            title: "[One] First one?".into(),
            options: vec!["1. Alpha — a".into(), "2. ≡ All questions".into()],
        });
        assert_eq!(
            menu_only.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::ALT)),
            ChoiceAction::Consumed
        );
        assert!(!rendered(&menu_only).contains("Alt+←"));

        // Folded, the chord answers nothing, as every other row key does while folded.
        let mut folded = ChoicePrompt::new();
        folded.push(Ask::Select {
            id: ID.into(),
            title: "[Two] Second one?".into(),
            options: vec!["1. Alpha — a".into(), "2. ← Previous question".into()],
        });
        folded.handle_key(fold());
        assert_eq!(
            folded.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::ALT)),
            ChoiceAction::Consumed
        );
        assert!(folded.is_open(), "the host is still waiting");
    }
}
