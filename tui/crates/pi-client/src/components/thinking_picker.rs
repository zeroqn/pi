//! `/thinking`'s level list: the levels the model honours, with the one it runs on marked.
//!
//! The rows are the model's own ladder (`Model::thinking_levels`, pi's `getSupportedThinkingLevels`), so a
//! level the host would clamp is never offered here. `Tab` is the read-only switch and `Shift+Tab` cycles
//! this same ladder; this window is where a level is picked outright.

use crossterm::event::KeyEvent;
use pi_providers::ThinkingConfig;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use crate::components::Overlay;
use crate::components::list_picker::{ListPicker, PickerAction, PickerItem};
use crate::repaint::Cadence;

const MAX_VISIBLE: u16 = 7;
const CURRENT_MARK: &str = "current";
const FOOTER: &[(&str, &str)] = &[("Enter", "select"), ("Esc", "close")];

pub enum ThinkingPickerAction {
    Consumed,
    /// The level Enter picked. The caller sends it and closes the window.
    Select(ThinkingConfig),
    Close,
}

struct LevelRow {
    level: ThinkingConfig,
    label: String,
    current: bool,
}

impl PickerItem for LevelRow {
    fn label(&self) -> &str {
        &self.label
    }

    fn detail(&self) -> Option<&str> {
        self.current.then_some(CURRENT_MARK)
    }
}

pub struct ThinkingPicker {
    picker: ListPicker<LevelRow>,
}

impl ThinkingPicker {
    pub fn new() -> Self {
        Self {
            picker: ListPicker::new().with_max_visible(MAX_VISIBLE).with_footer(FOOTER),
        }
    }

    /// Opens on {levels}, the ladder {current} is marked in. A `current` the ladder does not hold (a stored
    /// `auto`, whose level pi's wire does not have) marks nothing and leaves the cursor at the top.
    pub fn open(&mut self, levels: &[ThinkingConfig], current: ThinkingConfig) {
        let rows: Vec<LevelRow> = levels
            .iter()
            .map(|&level| LevelRow {
                level,
                label: level.to_string(),
                current: level == current,
            })
            .collect();
        let selected = levels.iter().position(|level| *level == current).unwrap_or(0);
        self.picker.open(rows);
        self.picker.select(selected);
    }

    pub fn is_open(&self) -> bool {
        self.picker.is_open()
    }

    pub fn close(&mut self) {
        self.picker.close();
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ThinkingPickerAction {
        match self.picker.handle_key(key) {
            PickerAction::Select(row) => ThinkingPickerAction::Select(row.level),
            PickerAction::Close => ThinkingPickerAction::Close,
            PickerAction::Consumed | PickerAction::Toggle => ThinkingPickerAction::Consumed,
            // This list asks for no text: the two prompt actions belong to a picker that does.
            PickerAction::Submit(_) | PickerAction::CancelPrompt => ThinkingPickerAction::Consumed,
        }
    }

    pub fn handle_paste(&mut self, text: &str) {
        self.picker.handle_paste(text);
    }

    pub fn view(&mut self, frame: &mut Frame, area: Rect) -> (Rect, Option<Position>) {
        self.picker.view(frame, area)
    }
}

impl Overlay for ThinkingPicker {
    fn is_open(&self) -> bool {
        self.is_open()
    }

    fn close(&mut self) {
        self.close()
    }

    fn cadence(&self) -> Cadence {
        self.picker.cadence()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::key;
    use crossterm::event::KeyCode;
    use pi_providers::Effort;

    fn thinking_ladder() -> Vec<ThinkingConfig> {
        vec![
            ThinkingConfig::Off,
            ThinkingConfig::Effort(Effort::Low),
            ThinkingConfig::Effort(Effort::High),
        ]
    }

    /// The window opens on the level the session runs with, so `Enter` twice is a no-op and the mark is
    /// where the cursor already is.
    #[test]
    fn the_current_level_is_preselected_and_marked() {
        let mut picker = ThinkingPicker::new();
        picker.open(&thinking_ladder(), ThinkingConfig::Effort(Effort::High));
        assert_eq!(
            picker.picker.selected_item().map(|row| row.level),
            Some(ThinkingConfig::Effort(Effort::High))
        );
        assert_eq!(
            picker.picker.selected_item().and_then(PickerItem::detail),
            Some(CURRENT_MARK)
        );
    }

    #[test]
    fn enter_answers_the_level_under_the_cursor_and_closes() {
        let mut picker = ThinkingPicker::new();
        picker.open(&thinking_ladder(), ThinkingConfig::Off);
        picker.handle_key(key(KeyCode::Down));
        match picker.handle_key(key(KeyCode::Enter)) {
            ThinkingPickerAction::Select(level) => {
                assert_eq!(level, ThinkingConfig::Effort(Effort::Low))
            }
            _ => panic!("a pick answers the level it picked"),
        }
        assert!(!picker.is_open());
    }

    #[test]
    fn esc_closes_without_a_pick() {
        let mut picker = ThinkingPicker::new();
        picker.open(&thinking_ladder(), ThinkingConfig::Off);
        assert!(matches!(
            picker.handle_key(key(KeyCode::Esc)),
            ThinkingPickerAction::Close
        ));
        assert!(!picker.is_open());
    }

    /// Typing filters, so a name narrows the list like every other picker.
    #[test]
    fn typing_filters_the_ladder() {
        let mut picker = ThinkingPicker::new();
        picker.open(&thinking_ladder(), ThinkingConfig::Off);
        for c in "high".chars() {
            picker.handle_key(key(KeyCode::Char(c)));
        }
        assert_eq!(
            picker.picker.selected_item().map(|row| row.label.as_str()),
            Some("high")
        );
    }

    /// The level a model lacks is not in the list at all: the ladder is the model's, not pi's whole one.
    #[test]
    fn only_the_models_own_levels_are_rows() {
        let mut picker = ThinkingPicker::new();
        picker.open(&[ThinkingConfig::Off], ThinkingConfig::Off);
        picker.handle_key(key(KeyCode::Down));
        match picker.handle_key(key(KeyCode::Enter)) {
            ThinkingPickerAction::Select(level) => assert_eq!(level, ThinkingConfig::Off),
            _ => panic!("one row is still a row"),
        }
    }
}
