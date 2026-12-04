//! pi's own questionnaire window, drawn by this client.
//!
//! `ask-user-question` sends the whole set through `ExtensionUIContext.request("questionnaire", params)`;
//! pi's rpc mode relays it as a `custom_request`, and the client answers with the result as JSON. pi's TUI
//! draws the same window with `ui.custom`, which cannot cross a wire, so it is drawn here from data.
//!
//! | Key | | Notes |
//! | --- | --- | --- |
//! | `←` `→`, `Tab` `Shift+Tab` | switch questions, Submit last | |
//! | `↑` `↓` | move within the question | |
//! | `Enter` | take the row; on Submit, send the set | a single-select answer is kept, then the walk advances |
//! | `Space` | toggle, on a multi-select question | |
//! | `n` | a note for this question, or the shared note on Submit | one line; Enter keeps it |
//! | `Esc`, `Ctrl-C` | cancel the questionnaire, or close the note editor | pi binds both to `tui.select.cancel` |
//! | `Ctrl+]` | fold to one row, so the transcript behind it can be read | while folded only this and the cancel work |
//!
//! An answered question's tab carries a filled mark, and its answer travels in the result. A preview is drawn
//! as text under the focused option: the side-by-side pane pi's TUI gives it has no room in a band.
//!
//! The cancel chord is the extension's own: `ask-user-question` routes keys through pi's keybindings, and
//! `tui.select.cancel` binds `escape` and `ctrl+c` alike. So both keys decline, in every mode of the window, and
//! only the notes editor turns the chord into "close the note" — which is the extension's notes mode.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;
use serde_json::{Map, Value};

use crate::components::keybindings::{fold_pressed, key};
use crate::components::{hint_line, is_ctrl, render_folded_row, render_field, Overlay};
use crate::theme::{self, Theme};

/// The `kind` `ask-user-question` sends its whole set under.
pub(crate) const QUESTIONNAIRE_KIND: &str = "questionnaire";

/// Rows a preview may take under the focused option.
const PREVIEW_ROWS: usize = 4;
/// Widest a tab's label may be, so four questions still fit a narrow terminal.
const TAB_CHARS: usize = 24;
/// Most rows the window takes, so a tall question cannot push the transcript off the screen.
const MAX_ROWS: u16 = 26;

/// The request's questions, decoded from the extension's params (`{ questions: [...] }`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Questions {
    pub items: Vec<Question>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Question {
    pub header: String,
    pub question: String,
    pub multi: bool,
    pub options: Vec<OptionRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OptionRow {
    pub label: String,
    pub description: String,
    pub preview: Option<String>,
}

impl Questions {
    pub(crate) fn from_params(params: &Value) -> Option<Self> {
        let array = params.get("questions")?.as_array()?;
        let items = array
            .iter()
            .filter_map(|question| {
                let text = question.get("question")?.as_str()?.to_owned();
                let header = question.get("header").and_then(Value::as_str).unwrap_or_default().to_owned();
                let multi = question.get("multiSelect").and_then(Value::as_bool).unwrap_or(false);
                let options = question
                    .get("options")?
                    .as_array()?
                    .iter()
                    .map(|option| OptionRow {
                        label: option.get("label").and_then(Value::as_str).unwrap_or_default().to_owned(),
                        description: option.get("description").and_then(Value::as_str).unwrap_or_default().to_owned(),
                        preview: option.get("preview").and_then(Value::as_str).map(str::to_owned),
                    })
                    .collect();
                Some(Question { header, question: text, multi, options })
            })
            .collect::<Vec<_>>();
        (!items.is_empty()).then_some(Self { items })
    }
}

/// What one question holds.
#[derive(Debug, Clone, PartialEq, Default)]
enum Answer {
    #[default]
    None,
    Option(usize),
    Custom(String),
    Multi(Vec<usize>),
}

/// A row of the list: an option, the typed-answer row, or the row a multi-select question commits with.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Row {
    Option(usize),
    Typed,
    Next,
}

/// The one-line editor over the question: a note about it, or the text of a `Type something.` answer. Either
/// way the question stays on screen behind it.
#[derive(Debug, Clone, PartialEq)]
struct Editor {
    /// The question it belongs to, or `None` for the shared note on the Submit tab.
    for_question: Option<usize>,
    kind: EditorKind,
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum EditorKind {
    /// `n`: a note about this question, kept beside its answer.
    Note,
    /// Enter on `Type something.`: the answer itself.
    Answer,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum QuestionnaireAction {
    /// The window is done: `Some` is the result as JSON, `None` the cancellation Esc sent.
    Answer { id: String, value: Option<String> },
    Consumed,
}

#[derive(Default)]
pub(crate) struct QuestionnairePrompt {
    /// One request at a time, as the other host dialogs: the extension asks once for the whole set.
    queue: std::collections::VecDeque<(String, Questions)>,
    /// A question index, or the index one past the last question for the Submit tab.
    tab: usize,
    selected: Vec<usize>,
    answers: Vec<Answer>,
    notes: Vec<String>,
    global_note: String,
    editor: Option<Editor>,
    folded: bool,
}

impl QuestionnairePrompt {
    pub(crate) fn push(&mut self, id: String, questions: Questions) {
        let tabs = questions.items.len();
        if self.queue.is_empty() {
            self.reset(tabs);
        }
        self.queue.push_back((id, questions));
    }

    fn reset(&mut self, tabs: usize) {
        self.tab = 0;
        self.selected = vec![0; tabs];
        self.answers = vec![Answer::None; tabs];
        self.notes = vec![String::new(); tabs];
        self.global_note.clear();
        self.editor = None;
        self.folded = false;
    }

    /// The request on screen, copied: a key handler needs the questions and a mutable window at once.
    fn snapshot(&self) -> Option<(String, Questions)> {
        self.queue.front().cloned()
    }

    pub(crate) fn is_folded(&self) -> bool {
        self.folded && !self.queue.is_empty()
    }

    fn on_submit_tab(&self, questions: &Questions) -> bool {
        self.tab >= questions.items.len()
    }

    fn rows(&self, questions: &Questions) -> Vec<Row> {
        if self.on_submit_tab(questions) {
            return Vec::new();
        }
        let question = &questions.items[self.tab];
        let mut rows: Vec<Row> = (0..question.options.len()).map(Row::Option).collect();
        rows.push(Row::Typed);
        if question.multi {
            rows.push(Row::Next);
        }
        rows
    }

    fn focus(&self, questions: &Questions) -> usize {
        let rows = self.rows(questions).len();
        self.selected.get(self.tab).copied().unwrap_or(0).min(rows.saturating_sub(1))
    }

    pub(crate) fn handle_key(&mut self, event: KeyEvent) -> QuestionnaireAction {
        if fold_pressed(event) {
            self.folded = !self.folded;
            return QuestionnaireAction::Consumed;
        }
        if self.folded {
            // Folded, the window is one row: only the fold and the cancel are reachable, because an answer
            // given to a question nobody can see is not one the user took.
            return if cancel_pressed(event) { self.decline() } else { QuestionnaireAction::Consumed };
        }
        if self.editor.is_some() {
            return self.edit_key(event);
        }
        let Some((id, questions)) = self.snapshot() else {
            return QuestionnaireAction::Consumed;
        };
        match event.code {
            _ if cancel_pressed(event) => self.decline(),
            KeyCode::Left | KeyCode::BackTab => {
                self.switch_tab(-1, &questions);
                QuestionnaireAction::Consumed
            }
            KeyCode::Right | KeyCode::Tab => {
                self.switch_tab(1, &questions);
                QuestionnaireAction::Consumed
            }
            KeyCode::Up => {
                self.move_focus(-1, &questions);
                QuestionnaireAction::Consumed
            }
            KeyCode::Down => {
                self.move_focus(1, &questions);
                QuestionnaireAction::Consumed
            }
            KeyCode::Char('n') if !is_ctrl(&event) => {
                self.open_notes(&questions);
                QuestionnaireAction::Consumed
            }
            KeyCode::Char(' ') if !is_ctrl(&event) => self.toggle(&questions, id),
            KeyCode::Enter => self.enter(&questions, id),
            _ => QuestionnaireAction::Consumed,
        }
    }

    /// Tabs run question by question and end on Submit; neither end wraps.
    fn switch_tab(&mut self, delta: i32, questions: &Questions) {
        let last = questions.items.len();
        self.tab = (self.tab as i32 + delta).clamp(0, last as i32) as usize;
    }

    fn move_focus(&mut self, delta: i32, questions: &Questions) {
        let rows = self.rows(questions).len();
        if rows == 0 {
            return;
        }
        let next = (self.focus(questions) as i32 + delta).clamp(0, rows as i32 - 1) as usize;
        if let Some(slot) = self.selected.get_mut(self.tab) {
            *slot = next;
        }
    }

    fn open_notes(&mut self, questions: &Questions) {
        let for_question = (!self.on_submit_tab(questions)).then_some(self.tab);
        let text = match for_question {
            Some(question) => self.notes.get(question).cloned().unwrap_or_default(),
            None => self.global_note.clone(),
        };
        self.editor = Some(Editor { for_question, kind: EditorKind::Note, text });
    }

    fn edit_key(&mut self, event: KeyEvent) -> QuestionnaireAction {
        let Some(kind) = self.editor.as_ref().map(|editor| editor.kind) else {
            return QuestionnaireAction::Consumed;
        };
        // The extension's own split: in the notes editor the cancel chord closes the note, and everywhere else
        // it ends the whole questionnaire, so a drafted answer is not lost to a key that means "cancel".
        if cancel_pressed(event) {
            return match kind {
                EditorKind::Note => {
                    self.editor = None;
                    QuestionnaireAction::Consumed
                }
                EditorKind::Answer => self.decline(),
            };
        }
        let questions = self.snapshot().map(|(_, questions)| questions);
        let Some(editor) = self.editor.as_mut() else {
            return QuestionnaireAction::Consumed;
        };
        match event.code {
            KeyCode::Enter => {
                let Some(done) = self.editor.take() else {
                    return QuestionnaireAction::Consumed;
                };
                match (done.kind, done.for_question) {
                    (EditorKind::Note, Some(question)) => {
                        if let Some(slot) = self.notes.get_mut(question) {
                            *slot = done.text;
                        }
                    }
                    (EditorKind::Note, None) => self.global_note = done.text,
                    (EditorKind::Answer, Some(question)) => {
                        // An empty answer writes nothing: the row keeps what the user already had, which for
                        // `Type something.` is no answer at all.
                        if done.text.trim().is_empty() {
                            return QuestionnaireAction::Consumed;
                        }
                        if let Some(slot) = self.answers.get_mut(question) {
                            *slot = Answer::Custom(done.text);
                        }
                        if let Some(questions) = &questions {
                            self.advance(questions);
                        }
                    }
                    (EditorKind::Answer, None) => {}
                }
            }
            KeyCode::Backspace => {
                editor.text.pop();
            }
            KeyCode::Char(c) if !is_ctrl(&event) => editor.text.push(c),
            _ => {}
        }
        QuestionnaireAction::Consumed
    }

    /// Space toggles a multi-select option; on a single-select question it is the Enter the user meant.
    fn toggle(&mut self, questions: &Questions, id: String) -> QuestionnaireAction {
        let Some(row) = self.rows(questions).get(self.focus(questions)).copied() else {
            return QuestionnaireAction::Consumed;
        };
        if !questions.items[self.tab].multi {
            return self.enter(questions, id);
        }
        let Row::Option(index) = row else {
            return QuestionnaireAction::Consumed;
        };
        let mut picked = match self.answers.get(self.tab) {
            Some(Answer::Multi(picked)) => picked.clone(),
            _ => Vec::new(),
        };
        match picked.iter().position(|&p| p == index) {
            Some(at) => {
                picked.remove(at);
            }
            None => picked.push(index),
        }
        picked.sort_unstable();
        if let Some(slot) = self.answers.get_mut(self.tab) {
            *slot = Answer::Multi(picked);
        }
        QuestionnaireAction::Consumed
    }

    fn enter(&mut self, questions: &Questions, id: String) -> QuestionnaireAction {
        if self.on_submit_tab(questions) {
            let value = self.result_json(questions, false);
            return self.answer(Some(value));
        }
        match self.rows(questions).get(self.focus(questions)).copied() {
            Some(Row::Option(_)) if questions.items[self.tab].multi => self.toggle(questions, id),
            Some(Row::Option(index)) => {
                if let Some(slot) = self.answers.get_mut(self.tab) {
                    *slot = Answer::Option(index);
                }
                self.advance(questions);
                QuestionnaireAction::Consumed
            }
            Some(Row::Typed) => {
                self.editor = Some(Editor {
                    for_question: Some(self.tab),
                    kind: EditorKind::Answer,
                    text: String::new(),
                });
                QuestionnaireAction::Consumed
            }
            Some(Row::Next) => {
                self.advance(questions);
                QuestionnaireAction::Consumed
            }
            None => QuestionnaireAction::Consumed,
        }
    }

    /// After an answer: the next question without one, wrapping once, else the Submit tab. The question the
    /// user just acted on counts as answered, so the search skips it — and a multi-select question whose
    /// picks were cleared counts as unanswered, so the walk stays on it.
    fn advance(&mut self, questions: &Questions) {
        let tabs = questions.items.len();
        self.tab = (self.tab..tabs)
            .chain(0..self.tab)
            .find(|&question| !self.answered(question))
            .unwrap_or(tabs);
    }

    /// Whether this question has an answer. A multi-select question whose picks were all cleared is
    /// unanswered again: an empty pick set is not a choice, and the tab, the review and the result all have
    /// to agree about that.
    fn answered(&self, question: usize) -> bool {
        match self.answers.get(question) {
            Some(Answer::Option(_)) | Some(Answer::Custom(_)) => true,
            Some(Answer::Multi(picked)) => !picked.is_empty(),
            _ => false,
        }
    }

    /// The result the extension's `isQuestionnaireResult` accepts: one entry per answered question, in
    /// question order, `cancelled`, and the shared note when one was written.
    fn result_json(&self, questions: &Questions, cancelled: bool) -> String {
        let answers: Vec<Value> = questions
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, question)| {
                let mut entry = Map::new();
                match self.answers.get(index)? {
                    Answer::Option(pick) => {
                        let option = question.options.get(*pick)?;
                        entry.insert("kind".into(), Value::from("option"));
                        entry.insert("answer".into(), Value::from(option.label.clone()));
                        if let Some(preview) = option.preview.clone() {
                            entry.insert("preview".into(), Value::from(preview));
                        }
                    }
                    Answer::Custom(text) => {
                        entry.insert("kind".into(), Value::from("custom"));
                        entry.insert("answer".into(), Value::from(text.clone()));
                    }
                    Answer::Multi(picked) if picked.is_empty() => return None,
                    Answer::Multi(picked) => {
                        let labels: Vec<String> = picked
                            .iter()
                            .filter_map(|&p| question.options.get(p).map(|option| option.label.clone()))
                            .collect();
                        entry.insert("kind".into(), Value::from("multi"));
                        entry.insert("answer".into(), Value::Null);
                        entry.insert("selected".into(), Value::from(labels));
                    }
                    Answer::None => return None,
                }
                entry.insert("questionIndex".into(), Value::from(index));
                entry.insert("question".into(), Value::from(question.question.clone()));
                if let Some(note) = self.notes.get(index).filter(|note| !note.trim().is_empty()) {
                    entry.insert("notes".into(), Value::from(note.trim().to_owned()));
                }
                Some(Value::Object(entry))
            })
            .collect();
        let mut result = Map::new();
        result.insert("answers".into(), Value::Array(answers));
        result.insert("cancelled".into(), Value::from(cancelled));
        if !self.global_note.trim().is_empty() {
            result.insert("globalNote".into(), Value::from(self.global_note.trim().to_owned()));
        }
        Value::Object(result).to_string()
    }

    /// Esc: a decline, sent as the extension's own result with `cancelled: true` — not as a wire-level
    /// cancel, which is what a client that does not know the kind sends. The difference matters: the
    /// extension falls back to its dialogs on the latter and ends the questionnaire on the former.
    fn decline(&mut self) -> QuestionnaireAction {
        let Some((_, questions)) = self.snapshot() else {
            return QuestionnaireAction::Consumed;
        };
        let value = self.result_json(&questions, true);
        self.answer(Some(value))
    }

    /// Hands the result back and gives the window to the next request, when one waits.
    fn answer(&mut self, value: Option<String>) -> QuestionnaireAction {
        let Some((id, _)) = self.queue.pop_front() else {
            return QuestionnaireAction::Consumed;
        };
        match self.queue.front().map(|(_, questions)| questions.items.len()) {
            Some(tabs) => self.reset(tabs),
            None => {
                self.editor = None;
                self.folded = false;
            }
        }
        QuestionnaireAction::Answer { id, value }
    }

    pub(crate) fn view(&self, frame: &mut Frame, area: Rect) -> Option<Position> {
        let Some((_, questions)) = self.snapshot() else {
            return None;
        };
        if self.folded {
            render_folded_row(frame, area);
            return None;
        }
        let theme = theme::current();
        let inner = area.width.saturating_sub(2);
        let (lines, editor_row) = self.build_lines(&questions, &theme);
        // The window floats over the transcript, and a Paragraph writes only the cells its own text reaches:
        // without this the rows behind it run on past the end of every line it draws, which is what the first
        // user test saw. Clearing alone is not enough — the window is a card and not a hole — so the block
        // carries the window's background across the whole rect.
        frame.render_widget(Clear, area);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(theme.panel_border)
            .style(Style::new().fg(theme.foreground).bg(theme::background()));
        // Every line carries its own indent, so a wrapped continuation keeps it: `trim` would drop it and
        // land the rest of a description against the left border.
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(block), area);
        let (editor_row, editor) = (editor_row?, self.editor.as_ref()?);
        let row = Rect::new(area.x + 1, area.y + 1 + editor_row as u16, inner, 1);
        let prefix = match editor.kind {
            EditorKind::Note => "  note> ",
            EditorKind::Answer => "  type> ",
        };
        render_field(
            frame,
            row,
            vec![Span::styled(prefix, theme.keybind_key)],
            &editor.text,
            editor.text.len(),
            theme.cursor,
        )
    }

    /// The window's rows, and the row the note editor sits on when one is open.
    fn build_lines(&self, questions: &Questions, theme: &Theme) -> (Vec<Line<'static>>, Option<usize>) {
        let mut lines = vec![self.tab_bar(questions, theme), Line::default()];
        if self.on_submit_tab(questions) {
            lines.extend(self.submit_lines(questions, theme));
        } else {
            lines.extend(self.question_lines(questions, theme));
        }
        let mut editor_row = None;
        if let Some(editor) = &self.editor {
            lines.push(Line::default());
            editor_row = Some(lines.len());
            let prefix = match editor.kind {
                EditorKind::Note => "  note> ",
                EditorKind::Answer => "  type> ",
            };
            lines.push(Line::from(vec![
                Span::styled(prefix, theme.keybind_key),
                Span::styled(editor.text.clone(), Style::new().fg(theme.foreground)),
            ]));
        }
        lines.push(Line::default());
        lines.push(hint_line(self.hints(questions)));
        (lines, editor_row)
    }

    fn hints(&self, questions: &Questions) -> &'static [(&'static str, &'static str)] {
        if let Some(editor) = &self.editor {
            return match editor.kind {
                EditorKind::Note => &[("Enter", "Keep note"), ("Esc", "Discard"), (key::FOLD.label, "Hide")],
                EditorKind::Answer => &[("Enter", "Answer"), ("Esc", "Discard"), (key::FOLD.label, "Hide")],
            };
        }
        if self.on_submit_tab(questions) {
            return &[
                ("Enter", "Submit"),
                ("←/→", "Review"),
                ("n", "Note"),
                ("Esc", "Cancel"),
                (key::FOLD.label, "Hide"),
            ];
        }
        &[
            ("Enter", "Select"),
            ("↑/↓", "Move"),
            ("←/→", "Question"),
            ("n", "Note"),
            ("Esc", "Cancel"),
            (key::FOLD.label, "Hide"),
        ]
    }

    /// The tab strip: `← ▢ Header  ■ Header  ✓ Submit →`. The open tab is reversed, an answered question is
    /// filled, and Submit carries its own mark.
    fn tab_bar(&self, questions: &Questions, theme: &Theme) -> Line<'static> {
        let mut spans = vec![Span::styled("  ← ", theme.tool_dim)];
        for (index, question) in questions.items.iter().enumerate() {
            let answered = self.answered(index);
            spans.push(Span::styled(
                if answered { "■ " } else { "▢ " },
                if answered { theme.item_match } else { theme.tool_dim },
            ));
            let label = if question.header.is_empty() {
                format!("{}/{}", index + 1, questions.items.len())
            } else {
                question.header.chars().take(TAB_CHARS).collect()
            };
            let style = if self.tab == index { theme.item_selected } else { theme.item };
            spans.push(Span::styled(format!(" {label} "), style));
        }
        let submit_style = if self.on_submit_tab(questions) { theme.item_selected } else { theme.item };
        // The mark is the set's state, not the tab's: `✓` once every question has an answer, and a blank of
        // the same width while it does not, so the strip does not move when the last answer lands.
        let ready = (0..questions.items.len()).all(|index| self.answered(index));
        spans.push(Span::styled(if ready { "✓ " } else { "  " }, theme.item_match));
        spans.push(Span::styled(" Submit ", submit_style));
        spans.push(Span::styled("→", theme.tool_dim));
        Line::from(spans)
    }

    fn question_lines(&self, questions: &Questions, theme: &Theme) -> Vec<Line<'static>> {
        let question = &questions.items[self.tab];
        let focused = self.focus(questions);
        let mut lines = vec![Line::from(Span::styled(format!("  {}", question.question), theme.heading))];
        if question.multi {
            lines.push(Line::from(Span::styled(
                "  Select one or more: Space toggles, Enter on Next moves on.",
                theme.tool_dim,
            )));
        }
        lines.push(Line::default());
        let picked = match self.answers.get(self.tab) {
            Some(Answer::Multi(picked)) => picked.clone(),
            _ => Vec::new(),
        };
        for (index, option) in question.options.iter().enumerate() {
            let arrow = if focused == index { "▸ " } else { "  " };
            let style = if focused == index { theme.item_selected } else { theme.item };
            let check = match (question.multi, picked.contains(&index)) {
                (true, true) => "[✓] ",
                (true, false) => "[ ] ",
                (false, _) => "",
            };
            lines.push(Line::from(Span::styled(
                format!("  {arrow}{}. {check}{}", index + 1, option.label),
                style,
            )));
            lines.push(Line::from(Span::styled(
                format!("        {}", option.description),
                theme.item_desc,
            )));
            if focused == index
                && let Some(preview) = &option.preview
            {
                for row in preview.lines().take(PREVIEW_ROWS) {
                    lines.push(Line::from(Span::styled(format!("        {row}"), theme.tool_dim)));
                }
            }
        }
        let typed_at = question.options.len();
        let arrow = if focused == typed_at { "▸ " } else { "  " };
        let style = if focused == typed_at { theme.item_selected } else { theme.item };
        lines.push(Line::from(Span::styled(
            format!("  {arrow}{}. Type something.", typed_at + 1),
            style,
        )));
        if let Some(Answer::Custom(text)) = self.answers.get(self.tab) {
            lines.push(Line::from(Span::styled(format!("        {text}"), theme.item_desc)));
        }
        if question.multi {
            let next_at = typed_at + 1;
            let arrow = if focused == next_at { "▸ " } else { "  " };
            let style = if focused == next_at { theme.item_selected } else { theme.item };
            lines.push(Line::from(Span::styled(
                format!("  {arrow}{}. Next", next_at + 1),
                style,
            )));
        }
        if let Some(note) = self.notes.get(self.tab).filter(|note| !note.trim().is_empty()) {
            lines.push(Line::from(Span::styled(format!("  note: {note}"), theme.tool_dim)));
        }
        lines
    }

    fn submit_lines(&self, questions: &Questions, theme: &Theme) -> Vec<Line<'static>> {
        let mut lines = vec![
            Line::from(Span::styled("  Ready to send?", theme.heading)),
            Line::default(),
        ];
        for (index, question) in questions.items.iter().enumerate() {
            let answer = self.shown_answer(questions, index).filter(|answer| !answer.is_empty());
            let header = if question.header.is_empty() { "?" } else { question.header.as_str() };
            let body = match &answer {
                Some(answer) => format!("{header}: {answer}"),
                None => format!("{header}: not answered"),
            };
            lines.push(Line::from(vec![
                Span::styled(
                    if answer.is_some() { "  ✓ " } else { "  ○ " },
                    if answer.is_some() { theme.item_match } else { theme.tool_dim },
                ),
                Span::styled(body, theme.item),
            ]));
        }
        if !self.global_note.trim().is_empty() {
            lines.push(Line::from(Span::styled(format!("  note: {}", self.global_note), theme.tool_dim)));
        }
        lines
    }

    /// What one question's answer reads as on the Submit tab.
    fn shown_answer(&self, questions: &Questions, index: usize) -> Option<String> {
        let question = questions.items.get(index)?;
        Some(match self.answers.get(index)? {
            Answer::Option(pick) => question.options.get(*pick)?.label.clone(),
            Answer::Custom(text) => text.clone(),
            Answer::Multi(picked) => picked
                .iter()
                .filter_map(|&p| question.options.get(p).map(|option| option.label.clone()))
                .collect::<Vec<_>>()
                .join(", "),
            Answer::None => return None,
        })
    }

    /// The rows the window needs: its content plus the border, capped by [`MAX_ROWS`].
    pub(crate) fn height(&self, width: u16) -> u16 {
        if self.folded {
            return 1;
        }
        let Some((_, questions)) = self.snapshot() else {
            return 0;
        };
        let theme = theme::current();
        let inner = width.saturating_sub(2);
        let (lines, _) = self.build_lines(&questions, &theme);
        let count = Paragraph::new(lines).wrap(Wrap { trim: false }).line_count(inner) as u16;
        count.saturating_add(2).min(MAX_ROWS)
    }
}

/// `Esc` and `Ctrl-C` are one chord, not two keys: pi binds both to `tui.select.cancel`, the extension routes
/// its whole window through that binding, and this client answers the same in every mode of the window.
fn cancel_pressed(event: KeyEvent) -> bool {
    event.code == KeyCode::Esc || (is_ctrl(&event) && event.code == KeyCode::Char('c'))
}

impl Overlay for QuestionnairePrompt {
    fn is_open(&self) -> bool {
        !self.queue.is_empty()
    }

    /// The window floats over the transcript's rows, so a click behind it is still the wheel's.
    fn is_modal(&self) -> bool {
        false
    }

    /// Cancel and a session reset both close the window; the extension's `await` is pi's to resolve.
    fn close(&mut self) {
        self.queue.clear();
        self.reset(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn params() -> Value {
        serde_json::json!({
            "questions": [
                {"question": "Which storage engine?", "header": "Store", "options": [
                    {"label": "SQLite", "description": "One file, no server."},
                    {"label": "Postgres", "description": "A real server."}
                ]},
                {"question": "Which features?", "header": "Features", "multiSelect": true, "options": [
                    {"label": "WAL", "description": "write-ahead log"},
                    {"label": "Backup", "description": "nightly dumps"},
                    {"label": "Metrics", "description": "prometheus"}
                ]}
            ]
        })
    }

    fn opened() -> QuestionnairePrompt {
        let mut prompt = QuestionnairePrompt::default();
        let questions = Questions::from_params(&params()).expect("the fixture parses");
        prompt.push("q1".into(), questions);
        prompt
    }

    /// What the answer carried, decoded, so a test reads the result the extension will.
    fn answered(action: QuestionnaireAction) -> (String, Value) {
        match action {
            QuestionnaireAction::Answer { id, value } => {
                let json = value.expect("a submitted window sends a result");
                (id, serde_json::from_str(&json).expect("valid JSON"))
            }
            QuestionnaireAction::Consumed => panic!("expected an answer"),
        }
    }

    #[test]
    fn the_params_decode_into_tabs_and_rows() {
        let questions = Questions::from_params(&params()).expect("the fixture parses");
        assert_eq!(questions.items.len(), 2);
        assert_eq!(questions.items[0].header, "Store");
        assert!(questions.items[0].options.len() == 2);
        assert!(!questions.items[0].multi);
        assert!(questions.items[1].multi);
        assert_eq!(questions.items[1].options[2].label, "Metrics");
        assert!(Questions::from_params(&serde_json::json!({"questions": []})).is_none());
        assert!(Questions::from_params(&serde_json::json!({"none": 1})).is_none());
    }

    /// A single-select answer is kept and the walk advances by itself; the Submit tab sends it all.
    #[test]
    fn an_answer_advances_the_walk_and_submit_sends_every_answer() {
        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Down));
        assert_eq!(prompt.handle_key(key(KeyCode::Enter)), QuestionnaireAction::Consumed);
        assert_eq!(prompt.answers[0], Answer::Option(1), "Postgres");
        assert_eq!(prompt.tab, 1, "the walk moved to the next question");

        prompt.handle_key(key(KeyCode::Char(' '))); // WAL, the first row the tab starts on
        prompt.handle_key(key(KeyCode::Down)); // Backup
        prompt.handle_key(key(KeyCode::Char(' '))); // toggle
        assert_eq!(prompt.answers[1], Answer::Multi(vec![0, 1]));

        prompt.handle_key(key(KeyCode::Right)); // Submit
        let (id, value) = answered(prompt.handle_key(key(KeyCode::Enter)));
        assert_eq!(id, "q1");
        assert_eq!(value["cancelled"], Value::Bool(false));
        let answers = value["answers"].as_array().expect("a list");
        assert_eq!(answers.len(), 2);
        assert_eq!(answers[0]["kind"], Value::from("option"));
        assert_eq!(answers[0]["answer"], Value::from("Postgres"));
        assert_eq!(answers[0]["questionIndex"], Value::from(0));
        assert_eq!(answers[1]["kind"], Value::from("multi"));
        assert_eq!(answers[1]["answer"], Value::Null);
        assert_eq!(answers[1]["selected"], serde_json::json!(["WAL", "Backup"]));
    }

    /// The typed answer row is the third kind of answer, and it advances like a pick.
    #[test]
    fn type_something_sends_a_custom_answer() {
        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Down));
        prompt.handle_key(key(KeyCode::Down)); // Type something.
        assert_eq!(prompt.handle_key(key(KeyCode::Enter)), QuestionnaireAction::Consumed);
        assert!(prompt.editor.is_some(), "the editor is open");
        for c in "mysql".chars() {
            prompt.handle_key(key(KeyCode::Char(c)));
        }
        prompt.handle_key(key(KeyCode::Enter));
        assert_eq!(prompt.answers[0], Answer::Custom("mysql".into()));
        assert!(prompt.editor.is_none(), "Enter keeps it and closes");
        assert_eq!(prompt.tab, 1);

        prompt.handle_key(key(KeyCode::Char(' ')));
        prompt.handle_key(key(KeyCode::Right));
        let (_, value) = answered(prompt.handle_key(key(KeyCode::Enter)));
        assert_eq!(value["answers"][0]["kind"], Value::from("custom"));
        assert_eq!(value["answers"][0]["answer"], Value::from("mysql"));
    }

    /// `n` writes a note beside the question; the Submit tab's `n` writes the shared one.
    #[test]
    fn a_note_travels_with_the_answer_and_the_shared_note_with_the_result() {
        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Char('n')));
        for c in "keep it short".chars() {
            prompt.handle_key(key(KeyCode::Char(c)));
        }
        prompt.handle_key(key(KeyCode::Enter));
        assert_eq!(prompt.notes[0], "keep it short");

        prompt.handle_key(key(KeyCode::Enter)); // pick SQLite on tab 0
        prompt.handle_key(key(KeyCode::Down));
        prompt.handle_key(key(KeyCode::Char(' '))); // WAL
        prompt.handle_key(key(KeyCode::Right)); // Submit
        prompt.handle_key(key(KeyCode::Char('n')));
        for c in "shipped".chars() {
            prompt.handle_key(key(KeyCode::Char(c)));
        }
        prompt.handle_key(key(KeyCode::Enter));
        let (_, value) = answered(prompt.handle_key(key(KeyCode::Enter)));
        assert_eq!(value["globalNote"], Value::from("shipped"));
        assert_eq!(value["answers"][0]["notes"], Value::from("keep it short"));
        assert_eq!(value["answers"][1]["notes"], Value::Null);
    }

    /// The tabs are the questions and then Submit, arrow keys and Tab both switch, and neither end wraps.
    #[test]
    fn the_arrows_and_tab_switch_questions_and_stop_at_the_ends() {
        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Left));
        assert_eq!(prompt.tab, 0, "the first question is the leftmost");
        prompt.handle_key(key(KeyCode::Tab));
        assert_eq!(prompt.tab, 1);
        prompt.handle_key(key(KeyCode::BackTab));
        assert_eq!(prompt.tab, 0);
        prompt.handle_key(key(KeyCode::Right));
        prompt.handle_key(key(KeyCode::Right));
        assert_eq!(prompt.tab, 2, "Submit is the last tab");
        prompt.handle_key(key(KeyCode::Right));
        assert_eq!(prompt.tab, 2, "and the right end");
    }

    /// Only the questions the user answered travel: an unfinished set still sends what it has, and Esc sends
    /// what it has as cancelled.
    #[test]
    fn what_is_unanswered_never_reaches_the_result() {
        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Enter)); // SQLite, then tab 1
        prompt.handle_key(key(KeyCode::Right)); // Submit
        let (_, value) = answered(prompt.handle_key(key(KeyCode::Enter)));
        assert_eq!(value["answers"].as_array().expect("a list").len(), 1);
        assert_eq!(value["answers"][0]["answer"], Value::from("SQLite"));
        assert_eq!(value["cancelled"], Value::Bool(false));

        let mut cancelled = opened();
        cancelled.handle_key(key(KeyCode::Enter));
        let (id, value) = answered(cancelled.handle_key(key(KeyCode::Esc)));
        assert_eq!(id, "q1");
        assert_eq!(value["cancelled"], Value::Bool(true));
        assert_eq!(value["answers"][0]["answer"], Value::from("SQLite"));
    }

    /// A question with a preview shows it for the focused option only.
    #[test]
    fn a_preview_is_drawn_for_the_focused_option() {
        let mut params = params();
        params["questions"][0]["options"][0]["preview"] = Value::from("line one\nline two");
        let mut prompt = QuestionnairePrompt::default();
        prompt.push("q1".into(), Questions::from_params(&params).expect("parses"));
        let theme = theme::current();
        let (lines, _) = prompt.build_lines(&prompt.snapshot().unwrap().1, &theme);
        let drawn: String = lines.iter().map(|line| format!("{line:?}")).collect();
        assert!(drawn.contains("line one"));
        assert!(drawn.contains("line two"));

        prompt.handle_key(key(KeyCode::Down)); // Postgres, which has no preview
        let (lines, _) = prompt.build_lines(&prompt.snapshot().unwrap().1, &theme);
        let drawn: String = lines.iter().map(|line| format!("{line:?}")).collect();
        assert!(!drawn.contains("line one"));
    }

    /// Folded, the window is one row and answers nothing: the transcript is what it is for.
    #[test]
    fn folded_it_answers_nothing_until_the_fold_is_undone() {
        let mut prompt = opened();
        prompt.handle_key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL));
        assert!(prompt.is_folded());
        assert_eq!(prompt.handle_key(key(KeyCode::Enter)), QuestionnaireAction::Consumed);
        assert_eq!(prompt.tab, 0);
        assert_eq!(prompt.answers[0], Answer::None);
        prompt.handle_key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL));
        assert!(!prompt.is_folded());
        prompt.handle_key(key(KeyCode::Enter));
        assert_eq!(prompt.answers[0], Answer::Option(0));
    }

    /// Closing the window unsends nothing: the host keeps waiting, and a queued request comes next.
    #[test]
    fn a_second_request_waits_its_turn() {
        let mut prompt = opened();
        let questions = Questions::from_params(&params()).expect("parses");
        prompt.push("q2".into(), questions);
        prompt.handle_key(key(KeyCode::Enter));
        prompt.handle_key(key(KeyCode::Right));
        let (id, _) = answered(prompt.handle_key(key(KeyCode::Enter)));
        assert_eq!(id, "q1");
        // The next question is the window's now, reset to its own first tab.
        prompt.handle_key(key(KeyCode::Enter));
        prompt.handle_key(key(KeyCode::Right));
        let (id, _) = answered(prompt.handle_key(key(KeyCode::Enter)));
        assert_eq!(id, "q2");
        assert!(!prompt.is_open());
    }

    /// The first view says a question takes more than one answer: every option row of a multi-select
    /// question carries a box, empty until it is picked.
    #[test]
    fn a_multi_select_question_shows_its_boxes_before_anything_is_picked() {
        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Right)); // the multi-select question
        let theme = theme::current();
        let (lines, _) = prompt.build_lines(&prompt.snapshot().unwrap().1, &theme);
        let drawn: String = lines.iter().map(|line| format!("{line:?}")).collect();
        assert!(drawn.contains("Select one or more"), "the question says it takes several");
        assert_eq!(drawn.matches("[ ] ").count(), 3, "a box for each option, all of them empty");
        assert!(drawn.contains("Next"), "and a row that commits the picks");
        assert!(!prompt.answered(1), "a question with no picks is unanswered");
    }

    /// Clearing every pick leaves the question unanswered again: its tab, the review's mark, the strip's
    /// `✓` and the result all have to say so.
    #[test]
    fn clearing_every_pick_unanswers_the_question_again() {
        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Right)); // the multi-select question
        prompt.handle_key(key(KeyCode::Char(' '))); // WAL
        assert!(prompt.answered(1), "one pick is an answer");
        prompt.handle_key(key(KeyCode::Char(' '))); // and off again
        assert!(!prompt.answered(1), "clearing it is not");
        let theme = theme::current();
        let bar: String = prompt
            .tab_bar(&prompt.snapshot().unwrap().1, &theme)
            .spans
            .iter()
            .map(|span| span.content.to_string())
            .collect();
        assert!(!bar.contains('■'), "its tab is empty again: {bar}");

        // `Next` with nothing picked commits nothing, so the walk comes back to it rather than on to Submit.
        // It is four rows down: the three options, then `Type something.`, then `Next`.
        for _ in 0..4 {
            prompt.handle_key(key(KeyCode::Down));
        }
        prompt.handle_key(key(KeyCode::Enter));
        assert_eq!(prompt.tab, 1, "the walk stays on the question the user left empty");

        // And nothing travels for it: a window declined with no picks carries no answer at all.
        let (_, value) = answered(prompt.handle_key(key(KeyCode::Esc)));
        assert_eq!(value["answers"].as_array().expect("a list").len(), 0);
    }

    /// `Ctrl-C` is the cancel the extension itself listens for: it routes its window through pi's
    /// keybindings, and `tui.select.cancel` binds `escape` and `ctrl+c` alike, so both keys decline — except
    /// in the notes editor, where the chord closes the note and the question stays.
    #[test]
    fn ctrl_c_cancels_wherever_escape_does() {
        let ctrl_c = || KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);

        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Enter)); // a decline carries what the user already answered
        let (id, value) = answered(prompt.handle_key(ctrl_c()));
        assert_eq!(id, "q1");
        assert_eq!(value["cancelled"], Value::Bool(true));
        assert_eq!(value["answers"][0]["answer"], Value::from("SQLite"));

        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Right)); // Submit is the last tab
        let (_, value) = answered(prompt.handle_key(ctrl_c()));
        assert_eq!(value["cancelled"], Value::Bool(true));

        let mut prompt = opened();
        prompt.handle_key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL)); // folded
        let (_, value) = answered(prompt.handle_key(ctrl_c()));
        assert_eq!(value["cancelled"], Value::Bool(true));

        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Char('n'))); // the notes editor
        prompt.handle_key(ctrl_c());
        assert!(prompt.editor.is_none(), "the chord closes the note");
        assert!(prompt.is_open(), "and leaves the question where it was");
        assert!(!prompt.answered(0), "a closed note is not an answer");

        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Down));
        prompt.handle_key(key(KeyCode::Down)); // Type something.
        prompt.handle_key(key(KeyCode::Enter));
        for c in "mysql".chars() {
            prompt.handle_key(key(KeyCode::Char(c)));
        }
        let (_, value) = answered(prompt.handle_key(ctrl_c()));
        assert_eq!(value["cancelled"], Value::Bool(true), "the typed-answer editor cancels the set");
        assert_eq!(value["answers"], serde_json::json!([]), "and the draft goes with it");

        // Escape in that editor is the same chord, not a discard: the extension reads one key, not two.
        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Down));
        prompt.handle_key(key(KeyCode::Down));
        prompt.handle_key(key(KeyCode::Enter));
        let (_, value) = answered(prompt.handle_key(key(KeyCode::Esc)));
        assert_eq!(value["cancelled"], Value::Bool(true));
    }

    /// The window floats over the transcript, so it must cover it. A Paragraph writes only the cells its own
    /// text reaches, so without clearing them first the transcript's rows run on past the end of every line
    /// the window draws — which is what the first user test saw.
    #[test]
    fn the_window_covers_the_transcript_behind_it() {
        let area = Rect::new(0, 0, 100, 24);
        let transcript = Line::from(Span::raw("TRANSCRIPT-BLEED ".repeat(8)));
        let mut prompt = opened();
        let draw = |prompt: &QuestionnairePrompt| {
            let height = prompt.height(area.width);
            let rect = Rect::new(area.x, area.bottom() - height, area.width, height);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(area.width, area.height))
                    .expect("a test backend");
            terminal
                .draw(|frame| {
                    // The transcript, as the app paints it before any overlay goes over it.
                    frame.render_widget(
                        Paragraph::new(vec![transcript.clone(); area.height as usize]),
                        area,
                    );
                    prompt.view(frame, rect);
                })
                .expect("the frame draws");
            let buffer = terminal.backend().buffer();
            let rows: Vec<String> = (rect.y..rect.bottom())
                .map(|row| row_text(buffer, area.width, row))
                .collect();
            rows
        };

        let rows = draw(&prompt);
        assert!(
            rows.join("").contains("Which storage engine?"),
            "the window draws its own text: {rows:?}"
        );
        for row in &rows {
            assert!(!row.contains("TRANSCRIPT-BLEED"), "the transcript shows through: {row:?}");
        }

        // Folded to one row, that row covers what it lands on in the same way.
        prompt.handle_key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL));
        let rows = draw(&prompt);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].contains("question hidden"));
        assert!(!rows[0].contains("TRANSCRIPT-BLEED"), "the folded row shows through: {:?}", rows[0]);
    }

    /// One row of a buffer, as text, so a test asks what the user would see on it.
    fn row_text(buffer: &ratatui::buffer::Buffer, width: u16, row: u16) -> String {
        (0..width)
            .filter_map(|col| buffer.cell(ratatui::layout::Position::new(col, row)))
            .map(|cell| cell.symbol().chars().next().unwrap_or(' '))
            .collect()
    }

    /// The Submit tab's `✓` is the set's state: it appears once every question has an answer, and the
    /// review never puts a check beside `not answered`.
    #[test]
    fn the_submit_mark_and_the_review_marks_follow_what_is_answered() {
        let theme = theme::current();
        let prompt = opened();
        let questions = prompt.snapshot().unwrap().1;
        let bar: String = prompt
            .tab_bar(&questions, &theme)
            .spans
            .iter()
            .map(|span| span.content.to_string())
            .collect();
        assert!(!bar.contains('✓'), "Submit carries no check while nothing is answered: {bar}");
        assert!(bar.contains("Submit"), "and the tab is there all the same");

        let mut prompt = opened();
        prompt.handle_key(key(KeyCode::Enter)); // the single-select question
        prompt.handle_key(key(KeyCode::Char(' '))); // the first row of the multi-select one
        let questions = prompt.snapshot().unwrap().1;
        let bar: String = prompt
            .tab_bar(&questions, &theme)
            .spans
            .iter()
            .map(|span| span.content.to_string())
            .collect();
        assert!(bar.contains('✓'), "every question has an answer, so Submit carries its check: {bar}");
    }
}
