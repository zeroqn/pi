//! The session picker: one row per session this client wrote, filtered as the user types.
//!
//! pi's RPC has no session *list* — `switch_session` takes a path — so the rows come from
//! `pi_storage::sessions::scan_sessions` over the client's own session directory, newest first. That is
//! the documented approach (`results/wire-storage-models.md` §5.6), not a workaround, and it is why the
//! client keeps a session file of its own at all.
//!
//! A row is `title · age · cwd`: what the header record carries and nothing that needs a transcript read
//! to draw. Selecting one hands its id to the event loop, which opens the file and tells the host to
//! switch to the session file that tab mirrors.

use std::time::{SystemTime, UNIX_EPOCH};

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use crate::components::Overlay;
use crate::components::list_picker::{ListPicker, PickerAction, PickerItem};
use crate::repaint::Cadence;
use pi_storage::id::MakiId;
use pi_storage::sessions::{SessionSummary, title_from};

const TITLE: &str = " Sessions ";
/// Rows visible at once. The picker's own cap is the terminal's height; a session list is long, and the
/// search field is the way through it.
const MAX_VISIBLE: u16 = 16;

/// One session as a picker row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub id: MakiId,
    pub title: String,
    pub cwd: String,
    /// Epoch seconds, from the file's meta record.
    pub updated_at: u64,
    /// The session this tab already has open: accented rather than hidden, so the list still reads in
    /// time order and `Enter` on it is a no-op instead of a reload.
    pub current: bool,
    /// The age as words, computed once when the row is built: a row rebuilt every frame would age under
    /// the cursor, and the value only matters at the moment the list is drawn.
    age: String,
}

impl SessionRow {
    pub fn new(summary: SessionSummary, now: u64, current: bool) -> Self {
        Self {
            age: age_of(summary.updated_at, now),
            id: summary.id,
            title: title_of(summary.title),
            cwd: summary.cwd,
            updated_at: summary.updated_at,
            current,
        }
    }
}

impl PickerItem for SessionRow {
    fn label(&self) -> &str {
        &self.title
    }

    fn suffix(&self) -> Option<&str> {
        Some(&self.age)
    }

    fn detail(&self) -> Option<&str> {
        Some(&self.cwd)
    }

    fn is_highlighted(&self) -> bool {
        self.current
    }
}

/// A session nothing has named yet says so, rather than repeating the name storage gives every file it
/// writes: a row reading "New session" in a list of sessions is noise, and it is what every session
/// written before its first prompt named it used to say.
fn title_of(title: String) -> String {
    let title = title.trim();
    if title.is_empty() || title == title_from(None) {
        "(untitled)".to_string()
    } else {
        title.to_string()
    }
}

/// How long ago {at} was, in one short cell: `now`, `7m`, `3h`, `2d`, `5w`.
pub fn age_of(at: u64, now: u64) -> String {
    let seconds = now.saturating_sub(at);
    match seconds {
        0..=59 => "now".to_string(),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86_399 => format!("{}h", seconds / 3600),
        86_400..=604_799 => format!("{}d", seconds / 86_400),
        _ => format!("{}w", seconds / 604_800),
    }
}

/// Epoch seconds now, for a caller building rows: the picker does not read the clock itself.
pub fn epoch_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default()
}

pub enum SessionPickerAction {
    Consumed,
    Select(MakiId),
    Close,
}

pub struct SessionPicker {
    picker: ListPicker<SessionRow>,
}

impl SessionPicker {
    pub fn new() -> Self {
        Self {
            picker: ListPicker::new().with_max_visible(MAX_VISIBLE),
        }
    }

    /// Opens on {rows}. The list comes newest first from the scan, so the cursor starts on the most
    /// recent session, which is the one `--continue` would have picked.
    pub fn open(&mut self, rows: Vec<SessionRow>) {
        self.picker.open(rows, TITLE);
    }

    pub fn is_open(&self) -> bool {
        self.picker.is_open()
    }

    pub fn close(&mut self) {
        self.picker.close();
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> SessionPickerAction {
        match self.picker.handle_key(key) {
            PickerAction::Consumed | PickerAction::Toggle(..) => SessionPickerAction::Consumed,
            PickerAction::Select(row) => SessionPickerAction::Select(row.id),
            PickerAction::Close => SessionPickerAction::Close,
        }
    }

    pub fn handle_paste(&mut self, text: &str) {
        self.picker.handle_paste(text);
    }

    pub fn view(&mut self, frame: &mut Frame, area: Rect) -> (Rect, Option<Position>) {
        self.picker.view(frame, area)
    }
}

impl Overlay for SessionPicker {
    fn is_prompting(&self) -> bool {
        false
    }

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
    use crate::components::keybindings::key as kb;
    use crossterm::event::KeyCode;
    use test_case::test_case;

    const NOW: u64 = 1_800_000_000;

    /// A session id with a fixed tail, so a test can name the row it means.
    fn id(tail: u32) -> MakiId {
        format!("01a2271f-0b7c-71bf-93fb-{tail:012x}")
            .parse()
            .expect("a hyphenated uuid parses")
    }

    fn row(tail: u32, title: &str, cwd: &str, age: u64) -> SessionRow {
        SessionRow {
            id: id(tail),
            title: title_of(title.to_string()),
            cwd: cwd.to_string(),
            updated_at: NOW - age,
            current: false,
            age: age_of(NOW - age, NOW),
        }
    }

    fn rows() -> Vec<SessionRow> {
        vec![
            row(9, "the picker", "/workspace/pi", 30),
            row(8, "older work", "/workspace/maki", 7_200),
            row(7, "", "/tmp", 200_000),
            // What storage writes for a session nothing has named: the row must not repeat it.
            row(6, &title_from(None), "/tmp", 300_000),
        ]
    }

    #[test_case(0 => "now" ; "just_now")]
    #[test_case(90 => "1m" ; "a_minute")]
    #[test_case(3_600 => "1h" ; "an_hour")]
    #[test_case(90_000 => "1d" ; "a_day")]
    #[test_case(1_209_600 => "2w" ; "a_fortnight")]
    fn ages_read_as_one_cell(seconds: u64) -> String {
        age_of(NOW.saturating_sub(seconds), NOW)
    }

    #[test]
    fn a_row_is_title_age_and_cwd() {
        let rows = rows();
        assert_eq!(rows[0].label(), "the picker");
        assert_eq!(rows[0].suffix(), Some("now"));
        assert_eq!(rows[0].detail(), Some("/workspace/pi"));
        // A session the picker has no title for still says what it is.
        assert_eq!(rows[2].label(), "(untitled)");
        // And one carrying storage's default says it too, rather than "New session".
        assert_eq!(rows[3].label(), "(untitled)");
    }

    #[test]
    fn the_row_the_tab_is_on_is_accented_not_hidden() {
        let mut r = rows();
        r[1].current = true;
        assert!(!r[0].is_highlighted());
        assert!(r[1].is_highlighted());
        assert!(!r[1].is_hidden());
    }

    #[test]
    fn typing_filters_the_list_down_to_one_row() {
        let mut picker = SessionPicker::new();
        picker.open(rows());
        for ch in "older".chars() {
            picker.handle_key(key(KeyCode::Char(ch)));
        }
        let action = picker.handle_key(key(KeyCode::Enter));
        assert!(matches!(action, SessionPickerAction::Select(selected) if selected == id(8)));
        assert!(!picker.is_open(), "a pick closes the list");
    }

    #[test]
    fn enter_on_the_first_row_selects_the_newest() {
        let mut picker = SessionPicker::new();
        picker.open(rows());
        let action = picker.handle_key(key(KeyCode::Enter));
        assert!(matches!(action, SessionPickerAction::Select(selected) if selected == id(9)));
    }

    #[test_case(key(KeyCode::Esc) ; "escape")]
    #[test_case(kb::QUIT.to_key_event() ; "ctrl_c")]
    fn cancelling_closes(cancel: crossterm::event::KeyEvent) {
        let mut picker = SessionPicker::new();
        picker.open(rows());
        picker.handle_key(key(KeyCode::Down));
        assert!(matches!(picker.handle_key(cancel), SessionPickerAction::Close));
        assert!(!picker.is_open());
    }
}
