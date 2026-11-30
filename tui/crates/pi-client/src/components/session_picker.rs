//! The session picker: one row per session, filtered as the user types.
//!
//! pi's RPC has no session *list* — `switch_session` takes a path — so the rows come from two scans, both
//! newest first: `pi_storage::sessions::scan_sessions` over the client's own directory, and
//! `pi_storage::pi_sessions::scan` over pi's store for this working directory, which is what `pi -r` draws
//! (`results/wire-storage-models.md` §5.6).
//!
//! A conversation the client has rendered has a file in both stores, and it is one row: the client's,
//! because that one carries the transcript, the costs, the subagent tabs and the draft, and its
//! `host_session` names the pi file to hide.
//!
//! A row is `title · age · cwd`: what the header record carries and nothing that needs a transcript read
//! to draw. Selecting a client row hands its id to the event loop, which opens the file and tells the host
//! to switch to the session file that tab mirrors; selecting a pi row hands over its path, and the host is
//! the one that reads it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use crate::components::Overlay;
use crate::components::list_picker::{ListPicker, PickerAction, PickerItem};
use crate::repaint::Cadence;
use pi_storage::id::MakiId;
use pi_storage::pi_sessions::PiSession;
use pi_storage::sessions::{SessionSummary, title_from};

const TITLE: &str = " Sessions ";
/// Rows visible at once. The picker's own cap is the terminal's height; a session list is long, and the
/// search field is the way through it.
const MAX_VISIBLE: u16 = 16;

/// Which store a row's file belongs to, and how the event loop opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionSource {
    /// A file this client wrote: its own transcript, plus the pi file its record names.
    Client(MakiId),
    /// pi's own session file, which this client never saw: the host is the only witness.
    Pi(PathBuf),
}

/// One session as a picker row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub source: SessionSource,
    pub title: String,
    pub cwd: String,
    /// Epoch seconds: the file's meta record, or the file's mtime for pi's.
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
            source: SessionSource::Client(summary.id),
            title: title_of(summary.title),
            cwd: summary.cwd,
            updated_at: summary.updated_at,
            current,
        }
    }

    /// A row for pi's own file. The client's title rules still apply, so a session nothing named reads
    /// `(untitled)` here as well.
    pub fn from_pi(session: PiSession, now: u64, current: bool) -> Self {
        Self {
            age: age_of(session.updated_at, now),
            source: SessionSource::Pi(session.path),
            title: title_of(session.title),
            cwd: session.cwd,
            updated_at: session.updated_at,
            current,
        }
    }
}

/// The two scans as one list, newest first.
///
/// A pi row whose file is the `host_session` of a client row is dropped: that conversation is already in
/// the list, under the row that can draw its transcript. `current_host` is the pi file the focused tab is
/// on, so a tab resumed straight from pi's store still accents its own row. Ties keep the client's rows
/// first, because the sort is stable and they are pushed first.
pub fn merge_rows(
    client: Vec<SessionSummary>,
    pi: Vec<PiSession>,
    current: MakiId,
    current_host: Option<&Path>,
    now: u64,
) -> Vec<SessionRow> {
    let mirrored: BTreeSet<PathBuf> = client
        .iter()
        .filter_map(|summary| summary.host_session.as_deref())
        .map(PathBuf::from)
        .collect();
    let mut rows: Vec<SessionRow> = client
        .into_iter()
        .map(|summary| {
            let current = summary.id == current;
            SessionRow::new(summary, now, current)
        })
        .collect();
    rows.extend(
        pi.into_iter()
            .filter(|session| !mirrored.contains(&session.path))
            .map(|session| {
                let current = current_host == Some(session.path.as_path());
                SessionRow::from_pi(session, now, current)
            }),
    );
    rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    rows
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
    Select(SessionSource),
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
            PickerAction::Select(row) => SessionPickerAction::Select(row.source),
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
            source: SessionSource::Client(id(tail)),
            title: title_of(title.to_string()),
            cwd: cwd.to_string(),
            updated_at: NOW - age,
            current: false,
            age: age_of(NOW - age, NOW),
        }
    }

    fn summary(tail: u32, title: &str, age: u64, host_session: Option<&str>) -> SessionSummary {
        SessionSummary {
            id: id(tail),
            title: title.to_string(),
            cwd: "/workspace/pi".to_string(),
            updated_at: NOW - age,
            host_session: host_session.map(str::to_string),
        }
    }

    fn pi(path: &str, title: &str, age: u64) -> PiSession {
        PiSession {
            path: PathBuf::from(path),
            cwd: "/workspace/pi".to_string(),
            title: title.to_string(),
            updated_at: NOW - age,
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
        assert!(
            matches!(action, SessionPickerAction::Select(selected) if selected == SessionSource::Client(id(8)))
        );
        assert!(!picker.is_open(), "a pick closes the list");
    }

    #[test]
    fn enter_on_the_first_row_selects_the_newest() {
        let mut picker = SessionPicker::new();
        picker.open(rows());
        let action = picker.handle_key(key(KeyCode::Enter));
        assert!(
            matches!(action, SessionPickerAction::Select(selected) if selected == SessionSource::Client(id(9)))
        );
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

    /// The merge: pi's rows join the client's by age, the twin of a client row is dropped, and the tab's
    /// own pi file is accented even when no client row mirrors it.
    #[test]
    fn pi_rows_join_the_list_and_a_client_row_hides_its_twin() {
        let client = vec![
            summary(9, "the merged picker", 30, Some("/pi/twin.jsonl")),
            summary(8, "older work", 7_200, None),
        ];
        let pi = vec![
            // The twin of row 9: hidden, because that conversation is already in the list.
            pi("/pi/twin.jsonl", "the merged picker", 20),
            // Newest of all, and the file this tab is on: shown, accented.
            pi("/pi/current.jsonl", "resumed from pi", 5),
            // Older than both client rows.
            pi("/pi/ancient.jsonl", "ancient", 900_000),
        ];
        let rows = merge_rows(client, pi, id(8), Some(Path::new("/pi/current.jsonl")), NOW);
        let labels: Vec<&str> = rows.iter().map(|row| row.label()).collect();
        assert_eq!(
            labels,
            vec!["resumed from pi", "the merged picker", "older work", "ancient"]
        );
        assert!(rows[0].is_highlighted(), "the tab's own pi file");
        assert!(matches!(&rows[1].source, SessionSource::Client(id) if *id == self::id(9)));

        // A pi row survives the picker and names its path, which is what the event loop opens.
        let mut picker = SessionPicker::new();
        picker.open(rows);
        let action = picker.handle_key(key(KeyCode::Enter));
        assert!(matches!(
            action,
            SessionPickerAction::Select(SessionSource::Pi(path)) if path == Path::new("/pi/current.jsonl")
        ));
    }
}
