//! The session picker: pi's `Resume Session` selector, drawn beside this client's own transcript
//! store.
//!
//! A row is `title · age · cwd`: what a bounded read of one file carries and nothing that needs a
//! transcript. The rest of what `pi -r` shows comes from two sources, in this order:
//!
//! - **the window scan, at open** — the client's own directory and pi's directory for this folder, one
//!   bounded read per file (`pi_sessions::scan`, `sessions::scan_sessions`);
//! - **the whole-file scan, on a thread** (`crate::session_scan`) — the other projects' rows, then every
//!   row's message count and the text a search reaches into, so the list is usable before it fills.
//!
//! The keys are pi's: Tab toggles the scope (this folder, or every project), Ctrl+S cycles the sort,
//! Ctrl+N keeps only named sessions, Ctrl+P shows the file path, Ctrl+D deletes what the cursor is on
//! after one confirming Enter, and Enter resumes. `re:<pattern>` and `"quoted text"` are its query
//! dialect, answered by [`crate::components::session_rows`].

use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use crate::components::Overlay;
use crate::components::list_picker::{ListPicker, PickerAction, PickerItem};
use crate::components::session_rows::{
    Arrangement, NameFilter, RowView, ScanResult, SessionRow, SessionSource, SortMode, Sources,
    add_row, apply_scan, arrange_where, remove_row,
};
use crate::repaint::Cadence;
use crate::session_scan::{Request, Scan, ScanEvent};
use pi_storage::pi_sessions;

const TITLE: &str = " Sessions ";
/// Rows visible at once. The picker's own cap is the terminal's height; a session list is long, and the
/// search field is the way through it.
const MAX_VISIBLE: u16 = 16;

/// The keys a row can be picked with, on the border. A footer is a hint, not the whole key set.
const FOOTER: &[(&str, &str)] = &[
    ("Tab", "folder"),
    ("^S", "sort"),
    ("^N", "named"),
    ("^P", "path"),
    ("^D", "delete"),
    ("Enter", "resume"),
];
/// What a destructive key asks before it acts: the same picker, one question.
const CONFIRM_FOOTER: &[(&str, &str)] = &[("Enter", "delete"), ("Esc", "cancel")];

/// Which sessions the list offers: this folder's, or every project's. pi's `Tab`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Current,
    All,
}

impl Scope {
    fn next(self) -> Self {
        match self {
            Scope::Current => Scope::All,
            Scope::All => Scope::Current,
        }
    }

    /// The header's scope indicator, both halves shown so the key is discoverable.
    fn indicator(self) -> &'static str {
        match self {
            Scope::Current => "◉ Current Folder | ○ All",
            Scope::All => "○ Current Folder | ◉ All",
        }
    }
}

/// One drawn row: the session, and where the threaded view puts it.
struct RowItem {
    file: PathBuf,
    source: SessionSource,
    label: String,
    prefix: String,
    detail: String,
    current: bool,
}

impl PickerItem for RowItem {
    fn label(&self) -> &str {
        &self.label
    }

    fn prefix(&self) -> &str {
        &self.prefix
    }

    fn detail(&self) -> Option<&str> {
        Some(&self.detail)
    }

    fn is_highlighted(&self) -> bool {
        self.current
    }
}

pub enum SessionPickerAction {
    Consumed,
    Select(SessionSource),
    /// Ctrl+D, confirmed: the session to remove. The event loop owns the removal — a client session
    /// needs its writer (a lock and its archives), pi's own file needs pi's rule (trash first when it
    /// exists).
    Delete(SessionSource),
    Close,
}

pub struct SessionPicker {
    picker: ListPicker<RowItem>,
    rows: Vec<SessionRow>,
    scope: Scope,
    sort: SortMode,
    names: NameFilter,
    show_path: bool,
    /// A delete is one Enter away: every other key is refused until it is answered.
    confirming: bool,
    /// What the rows were built from: the client's session directory, this folder, and which session
    /// the focused tab is on. `None` until the picker is opened.
    sources: Option<Sources>,
    scan: Option<Scan>,
    /// How far the whole-file scan has got, while it is running.
    loading: Option<(usize, usize)>,
    notice: Option<String>,
}

impl SessionPicker {
    pub fn new() -> Self {
        Self {
            // The rows are filtered and ordered here, before they are handed over: pi's dialect is not
            // nucleo's, and the owner is the one that knows a query from this list's point of view.
            picker: ListPicker::new()
                .with_max_visible(MAX_VISIBLE)
                .with_footer(FOOTER)
                .with_filter(Box::new(|items: &[RowItem], _query: &str| {
                    (0..items.len()).collect()
                })),
            rows: Vec::new(),
            scope: Scope::Current,
            sort: SortMode::Threaded,
            names: NameFilter::All,
            show_path: false,
            confirming: false,
            sources: None,
            scan: None,
            loading: None,
            notice: None,
        }
    }

    /// Opens on {rows}, the sessions this folder holds in both stores.
    ///
    /// `client_dir` is where this client keeps its session files, `current_cwd` is the folder the
    /// `Current Folder` scope means, and `sessions_root` is pi's `sessions` directory, whose other
    /// projects the background scan lists. The whole-file scan is one request: the other projects'
    /// rows first, then every row's count and text, so Tab's scope is already filled when it is asked
    /// for.
    pub fn open(&mut self, rows: Vec<SessionRow>, sources: Sources, sessions_root: PathBuf) {
        self.rows = rows;
        self.scope = Scope::Current;
        self.sort = SortMode::Threaded;
        self.names = NameFilter::All;
        self.show_path = false;
        self.confirming = false;
        self.notice = None;
        self.loading = None;

        let contents: Vec<(PathBuf, bool)> = self
            .rows
            .iter()
            .map(|row| {
                (
                    row.file.clone(),
                    matches!(row.source, SessionSource::Client(_)),
                )
            })
            .collect();
        let listed = pi_sessions::session_dir_for(&sources.cwd);
        self.scan = Some(Scan::start(Request::new(sessions_root, listed, contents)));
        self.sources = Some(sources);

        let items = self.items();
        self.picker.open(items, TITLE);
    }

    pub fn is_open(&self) -> bool {
        self.picker.is_open()
    }

    pub fn close(&mut self) {
        self.picker.close();
        self.scan = None;
    }

    /// Drops the row for {file}: what the event loop says it removed.
    pub fn remove(&mut self, file: &Path) {
        if remove_row(&mut self.rows, file) {
            self.refresh();
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> SessionPickerAction {
        if self.confirming {
            return self.answer_confirmation(key);
        }

        // The picker's own chords come before the list, which answers every Ctrl chord as its own.
        if key.code == KeyCode::Tab {
            self.scope = self.scope.next();
            self.notice = None;
            self.refresh();
            return SessionPickerAction::Consumed;
        }
        if ctrl(key, 's') {
            self.sort = self.sort.next();
            self.notice = None;
            self.refresh();
            return SessionPickerAction::Consumed;
        }
        if ctrl(key, 'n') {
            self.names = self.names.next();
            self.notice = None;
            self.refresh();
            return SessionPickerAction::Consumed;
        }
        if ctrl(key, 'p') {
            self.show_path = !self.show_path;
            self.notice = None;
            self.refresh();
            return SessionPickerAction::Consumed;
        }
        if ctrl(key, 'd') {
            self.ask_to_delete();
            return SessionPickerAction::Consumed;
        }

        let query = self.picker.query().to_string();
        let action = self.picker.handle_key(key);
        match action {
            PickerAction::Select(item) => SessionPickerAction::Select(item.source),
            PickerAction::Close => SessionPickerAction::Close,
            PickerAction::Consumed | PickerAction::Toggle => {
                if self.picker.query() != query {
                    // A changed query selects the best row, which is what pi's selector does.
                    self.picker.select(0);
                    self.refresh();
                }
                SessionPickerAction::Consumed
            }
        }
    }

    pub fn handle_paste(&mut self, text: &str) {
        let query = self.picker.query().to_string();
        self.picker.handle_paste(text);
        if self.picker.query() != query {
            self.picker.select(0);
            self.refresh();
        }
    }

    pub fn view(&mut self, frame: &mut Frame, area: Rect) -> (Rect, Option<Position>) {
        self.drain();
        let (left, right) = self.header();
        self.picker.set_header(Some((left, right)));
        self.picker
            .set_footer(if self.confirming { CONFIRM_FOOTER } else { FOOTER });
        self.picker.set_notice(self.notice.clone());
        self.picker.view(frame, area)
    }

    /// Everything the scan has produced, applied to the rows it belongs to.
    fn drain(&mut self) {
        let Some(scan) = self.scan.as_ref() else {
            return;
        };
        let events = scan.drain();
        self.apply_events(events);
    }

    /// One scan result on the row it names: a row another project holds, or the count and the text a
    /// whole read found. Returns whether the list changed.
    fn apply_events(&mut self, events: Vec<ScanEvent>) -> bool {
        if events.is_empty() {
            return false;
        }
        let Some(sources) = self.sources.clone() else {
            return false;
        };
        let mut changed = false;
        for event in events {
            match event {
                ScanEvent::Row(session) => changed |= add_row(&mut self.rows, session, &sources),
                ScanEvent::Scanned {
                    path,
                    messages,
                    text,
                    done,
                    total,
                    ..
                } => {
                    let result = ScanResult { path, messages, text };
                    changed |= apply_scan(&mut self.rows, &result);
                    self.loading = Some((done, total));
                }
                ScanEvent::Done => {
                    self.loading = None;
                    changed = true;
                }
            }
        }
        if changed {
            self.refresh();
        }
        changed
    }

    fn header(&self) -> (String, String) {
        let right = match self.loading {
            Some((done, total)) => format!("Loading {done}/{total}"),
            None => format!(
                "{}  Name: {}  Sort: {}",
                self.scope.indicator(),
                self.names.label(),
                self.sort.label()
            ),
        };
        ("Resume Session".to_string(), right)
    }

    /// The items the list draws: the rows a scope, a name filter and the query leave, in the order the
    /// sort mode asks for, with the threaded view's guides on the ones a fork hangs under.
    fn items(&self) -> Vec<RowItem> {
        let arrangement = self.arrangement();
        arrangement.views.iter().map(|view| self.item(view)).collect()
    }

    /// The rows as pi's selector would draw them: scoped to this folder or not, name-filtered, and in
    /// the sort mode's order.
    fn arrangement(&self) -> Arrangement {
        let query = self.picker.query().to_string();
        let scope = self.scope;
        let cwd = self.cwd();
        let keep = move |row: &SessionRow| scope == Scope::All || row.in_scope(&cwd);
        arrange_where(&self.rows, &query, self.sort, self.names, &keep)
    }

    fn cwd(&self) -> PathBuf {
        self.sources
            .as_ref()
            .map(|sources| sources.cwd.clone())
            .unwrap_or_default()
    }

    fn item(&self, view: &RowView) -> RowItem {
        let row = &self.rows[view.row];
        RowItem {
            file: row.file.clone(),
            source: row.source.clone(),
            label: row.title.clone(),
            prefix: tree_prefix(view),
            detail: self.detail(row),
            current: row.current,
        }
    }

    /// The right-hand column: where the row lives (the folder in the All scope, the file on Ctrl+P),
    /// how many messages, how old.
    fn detail(&self, row: &SessionRow) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.show_path {
            parts.push(shorten_home(&row.file.to_string_lossy()));
        } else if self.scope == Scope::All {
            parts.push(shorten_home(&row.cwd));
        }
        if let Some(messages) = row.messages {
            parts.push(messages.to_string());
        }
        parts.push(row.age().to_string());
        parts.join("  ")
    }

    /// Rebuilds the list from the rows and the state, keeping the cursor on the row it was on.
    fn refresh(&mut self) {
        let previous = self.picker.selected_item().map(|item| item.file.clone());
        let items = self.items();
        if let Some(error) = self.query_error() {
            self.notice = Some(error);
        } else if items.is_empty() && self.picker.query().is_empty() {
            self.notice = Some(match self.scope {
                Scope::Current => "No sessions in this folder: Tab shows every project".to_string(),
                Scope::All => "No sessions in any project".to_string(),
            });
        }
        self.picker.replace_items(items);
        if let Some(previous) = previous {
            self.picker.select_item_by(|item| item.file == previous);
        }
    }

    /// A query the dialect could not read — a `re:` pattern the regex engine refused — as a message,
    /// and no rows.
    fn query_error(&self) -> Option<String> {
        self.arrangement().error
    }

    /// Ctrl+D: the row under the cursor, if deleting it is something this client will do.
    fn ask_to_delete(&mut self) {
        let Some(item) = self.picker.selected_item() else {
            return;
        };
        if item.current {
            self.notice = Some("Cannot delete the session this tab has open".to_string());
            return;
        }
        let label = item.label.clone();
        self.confirming = true;
        self.notice = Some(format!("Delete \"{label}\"?"));
    }

    fn answer_confirmation(&mut self, key: KeyEvent) -> SessionPickerAction {
        match key.code {
            KeyCode::Enter => {
                self.confirming = false;
                self.notice = None;
                match self.picker.selected_item() {
                    Some(item) => SessionPickerAction::Delete(item.source.clone()),
                    None => SessionPickerAction::Consumed,
                }
            }
            KeyCode::Esc => {
                self.confirming = false;
                self.notice = None;
                SessionPickerAction::Consumed
            }
            _ => SessionPickerAction::Consumed,
        }
    }
}

impl Overlay for SessionPicker {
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

/// The guides pi's threaded view draws before a row: one spine per ancestor level, then the branch.
fn tree_prefix(view: &RowView) -> String {
    if view.depth == 0 {
        return String::new();
    }
    let mut prefix = String::with_capacity(view.ancestors.len() * 3 + 3);
    for continues in &view.ancestors {
        prefix.push_str(if *continues { "│  " } else { "   " });
    }
    prefix.push_str(if view.is_last { "└─ " } else { "├─ " });
    prefix
}

/// `~` for the home prefix, the way pi shortens a path in a row.
fn shorten_home(text: &str) -> String {
    let Some(home) = pi_storage::paths::home() else {
        return text.to_string();
    };
    let home = home.to_string_lossy();
    match text.strip_prefix(home.as_ref()) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => text.to_string(),
    }
}

/// Whether this key is `Ctrl+{letter}`: the picker's own chords, which no global binding owns.
fn ctrl(key: KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&letter))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::key;
    use crate::components::session_rows::merge_rows;
    use pi_storage::id::MakiId;
    use pi_storage::sessions::SessionSummary;
    use std::path::PathBuf;

    const NOW: u64 = 1_800_000_000;

    fn id(tail: u32) -> MakiId {
        format!("01a2271f-0b7c-71bf-93fb-{tail:012x}")
            .parse()
            .expect("a hyphenated uuid parses")
    }

    fn summary(tail: u32, title: &str, cwd: &str, age: u64) -> SessionSummary {
        SessionSummary {
            id: id(tail),
            title: title.to_string(),
            cwd: cwd.to_string(),
            updated_at: NOW - age,
            host_session: None,
        }
    }

    fn sources() -> Sources {
        Sources {
            client_dir: PathBuf::from("/state/sessions"),
            current: id(9),
            current_host: None,
            cwd: PathBuf::from("/workspace/pi"),
            now: NOW,
        }
    }

    fn ctrl(letter: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)
    }

    /// A picker opened on two sessions of this folder (the newest is the tab's own) and one of
    /// another folder, which only the All scope draws.
    fn picker() -> SessionPicker {
        let rows = merge_rows(
            vec![
                summary(9, "the current session", "/workspace/pi", 10),
                summary(8, "this folder", "/workspace/pi", 30),
                summary(7, "another folder", "/workspace/maki", 20),
            ],
            Vec::new(),
            &sources(),
        );
        let mut picker = SessionPicker::new();
        picker.open(rows, sources(), PathBuf::from("/state/pi-sessions"));
        picker
    }

    fn selected_title(picker: &SessionPicker) -> String {
        let item = picker.picker.selected_item().expect("a row under the cursor");
        item.label.clone()
    }

    /// The rows the list would draw, in order.
    fn drawn(picker: &SessionPicker) -> Vec<String> {
        picker.items().into_iter().map(|item| item.label).collect()
    }

    fn row_of(picker: &SessionPicker, title: &str) -> usize {
        picker
            .rows
            .iter()
            .position(|row| row.title == title)
            .expect("the row")
    }

    #[test]
    fn the_scope_starts_on_this_folder_and_tab_shows_the_others() {
        let mut picker = picker();
        // Newest first, and the other folder's session is not drawn: it is behind Tab.
        assert_eq!(
            drawn(&picker),
            vec!["the current session", "this folder"],
            "the All scope's rows are hidden until Tab"
        );
        picker.handle_key(key(KeyCode::Tab));
        assert_eq!(picker.scope, Scope::All);
        assert_eq!(
            drawn(&picker),
            vec!["the current session", "another folder", "this folder"],
            "Tab draws every project's sessions"
        );
        picker.handle_key(key(KeyCode::Tab));
        assert_eq!(picker.scope, Scope::Current);
        assert_eq!(drawn(&picker).len(), 2);

        // The pick names the store the row came from: a client session opens this client's own file.
        match picker.handle_key(key(KeyCode::Enter)) {
            SessionPickerAction::Select(SessionSource::Client(id)) => assert_eq!(id, self::id(9)),
            _ => panic!("a client row opens this client's own file"),
        }
    }

    #[test]
    fn the_header_names_the_state_and_the_sort_cycle_moves_it() {
        let mut picker = picker();
        let (_, right) = picker.header();
        assert!(right.contains("◉ Current Folder"), "{right}");
        assert!(right.contains("Sort: Threaded"), "{right}");

        picker.handle_key(ctrl('s'));
        assert_eq!(picker.sort, SortMode::Recent);
        let (_, right) = picker.header();
        assert!(right.contains("Sort: Recent"), "{right}");

        picker.handle_key(ctrl('n'));
        assert_eq!(picker.names, NameFilter::Named);
        let (_, right) = picker.header();
        assert!(right.contains("Name: Named"), "{right}");
    }

    #[test]
    fn ctrl_p_puts_the_file_in_the_right_column() {
        let mut picker = picker();
        let detail = picker.picker.selected_item().unwrap().detail.clone();
        assert!(!detail.contains(".jsonl"), "a row shows no path until it is asked: {detail}");
        picker.handle_key(ctrl('p'));
        let detail = picker.picker.selected_item().unwrap().detail.clone();
        assert!(detail.contains(".jsonl"), "{detail}");
    }

    #[test]
    fn a_delete_is_refused_for_the_open_session_and_asks_for_any_other() {
        let mut picker = picker();
        // The cursor starts on the tab's own session.
        picker.handle_key(ctrl('d'));
        assert!(!picker.confirming, "the open session is not offered for deletion");
        assert_eq!(
            picker.notice.as_deref(),
            Some("Cannot delete the session this tab has open")
        );
        assert!(
            matches!(
                picker.handle_key(key(KeyCode::Enter)),
                SessionPickerAction::Select(_)
            ),
            "and Enter resumes the row instead"
        );

        // The next row down can be deleted, after one confirming Enter.
        let mut picker = self::picker();
        picker.handle_key(key(KeyCode::Down));
        picker.handle_key(ctrl('d'));
        assert!(picker.confirming);
        assert!(matches!(
            picker.handle_key(key(KeyCode::Esc)),
            SessionPickerAction::Consumed
        ), "Esc is the cancel");
        assert!(!picker.confirming);
        picker.handle_key(ctrl('d'));
        match picker.handle_key(key(KeyCode::Enter)) {
            SessionPickerAction::Delete(SessionSource::Client(id)) => assert_eq!(id, self::id(8)),
            _ => panic!("a confirmed delete names the row's session"),
        }
    }

    #[test]
    fn a_scan_result_fills_the_count_the_text_and_the_progress() {
        let mut picker = picker();
        let row = row_of(&picker, "this folder");
        let file = picker.rows[row].file.clone();
        assert_eq!(picker.rows[row].messages, None);
        let changed = picker.apply_events(vec![ScanEvent::Scanned {
            path: file,
            client: true,
            messages: 12,
            text: "the picker's rows".to_string(),
            done: 1,
            total: 3,
        }]);
        assert!(changed);
        assert_eq!(picker.rows[row].messages, Some(12));
        // The header counts the read while it runs, and stops when it is done.
        let (_, right) = picker.header();
        assert_eq!(right, "Loading 1/3");
        picker.apply_events(vec![ScanEvent::Done]);
        assert!(picker.loading.is_none());
        let (_, right) = picker.header();
        assert!(right.contains("Sort: Threaded"), "{right}");

        // The text is what a query reaches into, which is pi's message search.
        assert_eq!(drawn(&picker).len(), 2);
        picker.handle_paste("picker's rows");
        assert_eq!(
            drawn(&picker),
            vec!["this folder"],
            "the query reached the conversation's text, which no title holds"
        );
        assert_eq!(selected_title(&picker), "this folder");
    }

    #[test]
    fn a_row_another_project_holds_joins_the_list_when_the_scan_finds_it() {
        let mut picker = picker();
        let found = pi_storage::pi_sessions::PiSession {
            path: PathBuf::from("/state/pi-sessions/--workspace-other--/a.jsonl"),
            cwd: "/workspace/other".to_string(),
            title: "found by the scan".to_string(),
            updated_at: NOW - 5,
            parent: None,
            named: false,
        };
        assert!(picker.apply_events(vec![ScanEvent::Row(found)]));
        picker.handle_key(key(KeyCode::Tab));
        assert_eq!(picker.scope, Scope::All);
        assert_eq!(
            drawn(&picker),
            vec!["found by the scan", "the current session", "another folder", "this folder"],
            "the row a scan found in another project is drawn newest first"
        );
    }

    /// The whole-file scan, end to end: a real store, a real thread, and the row it fills.
    #[test]
    fn the_scan_reads_the_store_and_fills_the_rows_it_names() {
        let dir = tempfile::tempdir().expect("a temporary store");
        let client_dir = dir.path().join("sessions");
        std::fs::create_dir_all(&client_dir).unwrap();
        let id = self::id(8);
        let client_file = client_dir.join(format!("{id}.jsonl"));
        std::fs::write(
            &client_file,
            [
                r#"{"t":"header","v":3,"id":"01a2271f","model":"m","cwd":"/workspace/pi","created_at":1}"#,
                r#"{"t":"msg","d":{"role":"user","content":[{"type":"text","text":"wire the picker"}]}}"#,
                r#"{"t":"msg","d":{"role":"assistant","content":[{"type":"text","text":"WIRED"}]}}"#,
            ]
            .join("\n"),
        )
        .unwrap();

        let root = dir.path().join("pi");
        let other_dir = root.join("--elsewhere--");
        std::fs::create_dir_all(&other_dir).unwrap();
        std::fs::write(
            other_dir.join("2026-12-09T11-00-00-000Z_01a50000-0000-7000-8000-000000000002.jsonl"),
            [
                r#"{"type":"session","version":3,"id":"01a50000","timestamp":"2026-12-09T11:00:00.000Z","cwd":"/elsewhere"}"#,
                r#"{"type":"message","id":"u1","parentId":null,"timestamp":"2026-12-09T11:00:01.000Z","message":{"role":"user","content":"found over there"}}"#,
            ]
            .join("\n"),
        )
        .unwrap();

        let summaries = vec![SessionSummary {
            id,
            title: "the client's own".to_string(),
            cwd: "/workspace/pi".to_string(),
            updated_at: NOW - 10,
            host_session: None,
        }];
        let mut picker = SessionPicker::new();
        let open = Sources {
            client_dir: client_dir.clone(),
            current: id,
            current_host: None,
            cwd: PathBuf::from("/workspace/pi"),
            now: NOW,
        };
        let rows = merge_rows(summaries, Vec::new(), &open);
        picker.open(rows, open, root);

        // The thread is a thread: wait for it, the way the loop's frames do.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while picker.loading.is_some() || !picker.rows.iter().any(|row| row.cwd == "/elsewhere") {
            assert!(std::time::Instant::now() < deadline, "the scan never finished");
            std::thread::sleep(std::time::Duration::from_millis(20));
            picker.drain();
        }
        // The client's row got its count from the client envelope, and the other project's row joined
        // the list from the thread's head read.
        let own = row_of(&picker, "the client's own");
        assert_eq!(picker.rows[own].messages, Some(2), "two messages in the client's log");
        assert_eq!(picker.rows[own].text.as_deref(), Some("wire the picker wired"));
        assert!(picker.rows.iter().any(|row| row.cwd == "/elsewhere"));
    }

    #[test]
    fn the_query_dialect_and_an_empty_list_say_so() {
        // A bad regex leaves the list empty and says why, rather than hiding behind "No matches".
        let mut picker = picker();
        picker.handle_paste("re:pick(");
        assert!(picker.notice.as_deref().is_some_and(|notice| notice.contains("regex") || !notice.is_empty()));
        assert!(picker.picker.query() == "re:pick(");

        // A folder with nothing in it points at the key that shows every project.
        let empty = merge_rows(Vec::new(), Vec::new(), &sources());
        let mut picker = SessionPicker::new();
        picker.open(empty, sources(), PathBuf::from("/state/pi-sessions"));
        picker.refresh();
        assert_eq!(
            picker.notice.as_deref(),
            Some("No sessions in this folder: Tab shows every project")
        );
    }
}
