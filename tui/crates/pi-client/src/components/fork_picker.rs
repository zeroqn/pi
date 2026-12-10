use crate::components::Overlay;
use crate::components::keybindings::key;
use crate::components::list_picker::{ListPicker, PickerAction, PickerItem};
use crate::repaint::Cadence;

use crossterm::event::KeyEvent;
use pi_providers::{Message, Role};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};

const PREVIEW_MAX_LEN: usize = 80;
pub(crate) const NO_TURNS_MSG: &str = "No user turns to fork from";
/// A footer is a hint, not the whole key set: `Ctrl-F` is the same pick, and the help screen lists it.
const FOOTER: &[(&str, &str)] = &[("Enter", "fork")];

pub enum ForkPickerAction {
    Consumed,
    Fork(ForkEntry),
    Close,
}

/// One row: a prompt this client showed, and where it sits in pi's own fork list.
pub struct ForkEntry {
    pub prompt_preview: String,
    pub prompt_text: String,
    /// How many prompts come after this one, counting from the newest: the index pi's fork list is
    /// addressed by, because a compaction drops the head of that list and of these rows alike.
    pub prompt_from_end: usize,
}

impl PickerItem for ForkEntry {
    fn label(&self) -> &str {
        &self.prompt_preview
    }
}

/// The prompts a fork can branch at, newest first.
///
/// A row names a turn; it does not cut one. Which turns exist is pi's fact, so the pick becomes its own
/// `fork` (`driver::fork_at`) and this picker holds no message index, no task bookkeeping and no
/// transcript of its own — nothing here can disagree with what pi holds.
pub struct ForkPicker {
    picker: ListPicker<ForkEntry>,
}

impl ForkPicker {
    pub fn new() -> Self {
        Self {
            picker: ListPicker::new().with_footer(FOOTER),
        }
    }

    pub fn open(&mut self, messages: &[Message]) -> Result<(), String> {
        let mut turn_num = 0usize;
        let mut entries: Vec<ForkEntry> = Vec::new();
        for msg in messages {
            if !matches!(msg.role, Role::User) || msg.is_observation() || msg.is_context_update() {
                continue;
            }
            // The prompt a fork branches at is what the user typed, not what the model was handed when the
            // two differ; `Some("")` marks a message the transcript never shows.
            if msg.display_text.as_deref() == Some("") {
                continue;
            }
            let Some(full_text) = msg.display_text.as_deref().or_else(|| msg.user_text()) else {
                continue;
            };
            turn_num += 1;
            let first_line = full_text.lines().next().unwrap_or("");
            let preview = if first_line.len() > PREVIEW_MAX_LEN {
                format!(
                    "{turn_num}: {}...",
                    &first_line[..first_line.floor_char_boundary(PREVIEW_MAX_LEN)]
                )
            } else {
                format!("{turn_num}: {first_line}")
            };
            entries.push(ForkEntry {
                prompt_preview: preview,
                prompt_text: full_text.to_owned(),
                prompt_from_end: 0,
            });
        }
        if entries.is_empty() {
            return Err(NO_TURNS_MSG.into());
        }
        // The count runs from the newest: the one index a compaction cannot shift, because it drops the
        // head of both lists.
        let total = entries.len();
        for (index, entry) in entries.iter_mut().enumerate() {
            entry.prompt_from_end = total - 1 - index;
        }
        entries.reverse();
        self.picker.set_error_text(None);
        self.picker.open(entries);
        Ok(())
    }

    pub fn is_open(&self) -> bool {
        self.picker.is_open()
    }

    pub fn close(&mut self) {
        self.picker.close();
    }

    pub fn contains(&self, pos: Position) -> bool {
        self.picker.contains(pos)
    }

    pub fn scroll(&mut self, delta: i32) {
        self.picker.scroll(delta);
    }

    pub fn handle_paste(&mut self, text: &str) {
        self.picker.handle_paste(text);
    }

    /// Enter and `Ctrl-F` are one action, written once so the two keys cannot drift apart.
    pub fn handle_key(&mut self, key: KeyEvent) -> ForkPickerAction {
        if key::FORK.matches(key) {
            return self
                .picker
                .take_selected()
                .map_or(ForkPickerAction::Consumed, ForkPickerAction::Fork);
        }
        match self.picker.handle_key(key) {
            PickerAction::Consumed => ForkPickerAction::Consumed,
            PickerAction::Select(entry) => ForkPickerAction::Fork(entry),
            PickerAction::Close => ForkPickerAction::Close,
            PickerAction::Toggle => ForkPickerAction::Consumed,
            // This list asks for no text: the two prompt actions belong to a picker that does.
            PickerAction::Submit(_) | PickerAction::CancelPrompt => ForkPickerAction::Consumed,
        }
    }

    pub fn view(&mut self, frame: &mut Frame, area: Rect) -> (Rect, Option<Position>) {
        self.picker.view(frame, area)
    }
}

impl Overlay for ForkPicker {
    fn is_open(&self) -> bool {
        self.is_open()
    }

    fn close(&mut self) {
        self.close();
    }

    fn cadence(&self) -> Cadence {
        self.picker.cadence()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::buffer_text;
    use crossterm::event::{KeyCode, KeyModifiers};
    use pi_agent::USER_CANCEL_MARKER;
    use pi_providers::{ContentBlock, MessageKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use test_case::test_case;

    fn user_msg(text: &str) -> Message {
        Message::user(text.into())
    }

    fn assistant_msg() -> Message {
        Message {
            role: Role::Assistant,
            content: vec![ContentBlock::Text {
                text: "response".into(),
            }],
            ..Default::default()
        }
    }

    fn press(picker: &mut ForkPicker, code: KeyCode) -> ForkPickerAction {
        picker.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn one_prompt() -> ForkPicker {
        let mut picker = ForkPicker::new();
        picker.open(&[user_msg("first"), assistant_msg()]).unwrap();
        picker
    }

    #[test_case(&[]                                          ; "empty_messages")]
    #[test_case(&[assistant_msg()]                            ; "no_user_turns")]
    #[test_case(&[Message::synthetic("continue".into())]     ; "only_synthetic")]
    fn open_without_user_turns_returns_error(msgs: &[Message]) {
        let mut picker = ForkPicker::new();
        assert_eq!(picker.open(msgs), Err(NO_TURNS_MSG.into()));
    }

    #[test]
    fn entries_are_in_reverse_order() {
        let mut picker = ForkPicker::new();
        let msgs = vec![
            user_msg("first"),
            assistant_msg(),
            user_msg("second"),
            assistant_msg(),
            user_msg("third"),
        ];
        picker.open(&msgs).unwrap();
        let item = picker.picker.selected_item().unwrap();
        assert!(item.label().contains("third"));
        assert_eq!(item.prompt_from_end, 0);
    }

    #[test]
    fn long_prompt_is_truncated_in_preview() {
        let mut picker = ForkPicker::new();
        let long_text = "a".repeat(120);
        picker.open(&[user_msg(&long_text)]).unwrap();
        let item = picker.picker.selected_item().unwrap();
        assert!(item.label().ends_with("..."));
        assert!(item.label().len() < 90);
        assert_eq!(item.prompt_text, long_text);
    }

    #[test]
    fn multiline_prompt_uses_first_line_for_preview() {
        let mut picker = ForkPicker::new();
        picker.open(&[user_msg("first line\nsecond line")]).unwrap();
        let item = picker.picker.selected_item().unwrap();
        assert!(item.label().contains("first line"));
        assert!(!item.label().contains("second"));
        assert_eq!(item.prompt_text, "first line\nsecond line");
    }

    #[test]
    fn display_text_overrides_content() {
        let mut picker = ForkPicker::new();
        let msg = Message::user_display("ai sees this".into(), "user typed this".into());
        picker.open(&[msg]).unwrap();
        let item = picker.picker.selected_item().unwrap();
        assert!(item.label().contains("user typed this"));
        assert_eq!(item.prompt_text, "user typed this");
    }

    #[test]
    fn synthetic_messages_and_observations_are_excluded() {
        let mut picker = ForkPicker::new();
        let msgs = vec![
            Message::observation("build failed".into()),
            user_msg("real prompt"),
            assistant_msg(),
            Message::synthetic(USER_CANCEL_MARKER.into()),
        ];
        picker.open(&msgs).unwrap();
        let item = picker.picker.selected_item().unwrap();
        assert!(item.label().contains("real prompt"));
        assert_eq!(item.prompt_from_end, 0, "the one row a fork can be made at");
    }

    fn context_update() -> Message {
        Message {
            kind: MessageKind::ContextUpdate,
            ..Message::user("context update".into())
        }
    }

    /// The picker's own row order is newest first, and `prompt_from_end` is what pi's fork list is
    /// counted from: the newest prompt is 0 wherever the transcript starts after a compaction.
    #[test]
    fn rows_count_their_prompt_back_from_the_newest() {
        let mut picker = ForkPicker::new();
        let msgs = vec![
            user_msg("first"),
            assistant_msg(),
            user_msg("second"),
            assistant_msg(),
            user_msg("third"),
        ];
        picker.open(&msgs).unwrap();
        assert_eq!(picker.picker.selected_item().unwrap().prompt_from_end, 0);
        press(&mut picker, KeyCode::Down);
        assert_eq!(picker.picker.selected_item().unwrap().prompt_from_end, 1);
        press(&mut picker, KeyCode::Down);
        let oldest = picker.picker.selected_item().unwrap();
        assert_eq!(oldest.prompt_from_end, 2);
        assert_eq!(oldest.prompt_text, "first");
    }

    /// A context update belongs to the prompt it came with, which is the one before it, so a row must
    /// never stand for an update the transcript does not show.
    #[test_case(vec![context_update(), user_msg("first")], "first" ; "before_the_first_prompt")]
    #[test_case(vec![user_msg("first"), assistant_msg(), Message::observation("note".into()), context_update(), context_update(), user_msg("second")], "second" ; "after_an_observation")]
    fn a_context_update_is_not_a_row(msgs: Vec<Message>, newest: &str) {
        let mut picker = ForkPicker::new();
        picker.open(&msgs).unwrap();
        let item = picker.picker.selected_item().unwrap();
        assert_eq!(item.prompt_text, newest);
        assert!(
            !item.label().contains("context update"),
            "an update is context, not a prompt to fork at"
        );
    }

    #[test]
    fn turn_numbers_skip_synthetic() {
        let mut picker = ForkPicker::new();
        let msgs = vec![
            user_msg("first"),
            assistant_msg(),
            Message::synthetic("continue".into()),
            assistant_msg(),
            user_msg("second"),
        ];
        picker.open(&msgs).unwrap();
        let top = picker.picker.selected_item().unwrap();
        assert!(top.label().starts_with("2: second"));
    }

    /// Enter is the pick and `Ctrl-F` is the same pick: the two keys cannot name different turns.
    #[test_case(KeyCode::Enter, KeyModifiers::NONE ; "enter")]
    #[test_case(KeyCode::Char('f'), KeyModifiers::CONTROL ; "the_fork_chord")]
    fn a_pick_forks_at_the_selected_entry_and_closes(code: KeyCode, modifiers: KeyModifiers) {
        let mut picker = ForkPicker::new();
        picker
            .open(&[user_msg("first"), assistant_msg(), user_msg("second")])
            .unwrap();
        let action = picker.handle_key(KeyEvent::new(code, modifiers));
        let ForkPickerAction::Fork(entry) = action else {
            panic!("the pick is a fork at the selected row");
        };
        assert_eq!(entry.prompt_text, "second");
        assert_eq!(entry.prompt_from_end, 0);
        assert!(!picker.is_open());
    }

    #[test]
    fn escape_closes_without_a_pick() {
        let mut picker = one_prompt();
        assert!(matches!(
            press(&mut picker, KeyCode::Esc),
            ForkPickerAction::Close
        ));
        assert!(!picker.is_open());
    }

    /// The footer is the only chrome the row list adds, and it names the pick, not a cut.
    #[test]
    fn the_footer_names_the_fork() {
        const WIDE: u16 = 80;
        const TALL: u16 = 20;
        let mut picker = one_prompt();
        let mut terminal = Terminal::new(TestBackend::new(WIDE, TALL)).unwrap();
        terminal
            .draw(|frame| {
                picker.view(frame, frame.area());
            })
            .unwrap();
        let screen = buffer_text(terminal.backend().buffer());
        assert!(screen.contains("Enter"), "{screen}");
        assert!(screen.contains("fork"), "{screen}");
    }
}
