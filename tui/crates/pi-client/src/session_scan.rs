//! The session picker's background read: the other projects' rows, and the whole-file answer to a row's
//! message count and searchable text.
//!
//! `pi -r` reads every session file in full before it paints a row, and streams a `Loading 12/300`
//! progress line while it does. This client draws its rows from bounded windows first — the head, the
//! tail — and asks for the expensive answers afterwards, on a thread of its own, so the list is usable
//! in milliseconds and fills in behind the cursor.
//!
//! One thread per request, and a request is what one picker open needs:
//!
//! 1. the head of every file in every *other* project's directory (pi's `--cwd--` folders), which is
//!    what Tab's "All" scope draws;
//! 2. the whole file of every row, for the message count and the text a search reaches into.
//!
//! A stale request cannot leak into a newer list: the receiver belongs to the request, so the picker
//! drops it by dropping the [`Receiver`].

use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use pi_agent::UiWaker;
use pi_storage::pi_sessions;

/// How often a scan may wake the event loop. Every row would be a frame of its own; a frame every
/// 50 ms fills the list at the speed the eye reads it.
const WAKE_EVERY: Duration = Duration::from_millis(50);

static WAKER: LazyLock<UiWaker> = LazyLock::new(UiWaker::default);

/// Ready once a scan has something the picker has not drawn yet.
pub fn wakes() -> &'static UiWaker {
    &WAKER
}

/// One file's whole read, as the thread hands it over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanEvent {
    /// A session in a project directory the picker has not listed yet: the All scope's other rows.
    Row(pi_storage::pi_sessions::PiSession),
    /// The whole-file answer for one row, and how far the read has got.
    Scanned {
        path: PathBuf,
        /// Whether this client wrote the file, which decides the envelope the text came from.
        client: bool,
        messages: u32,
        text: String,
        done: usize,
        total: usize,
    },
    /// A file that is no longer there, counted as read: the list must not claim a progress it will never
    /// finish, and the row keeps the count it has rather than being told zero messages.
    Skipped { done: usize, total: usize },
    /// Everything asked for has been read.
    Done,
}

/// What one scan is asked to read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// pi's sessions root: every project directory under it is listed for the All scope.
    pub root: PathBuf,
    /// The project directory already listed, so a scan does not read it twice.
    pub listed: Option<PathBuf>,
    /// Every row to read whole, and whether this client wrote it.
    pub contents: Vec<(PathBuf, bool)>,
}

impl Request {
    /// The scan for one picker open: the other projects' rows, then every row's whole file.
    pub fn new(root: PathBuf, listed: Option<PathBuf>, contents: Vec<(PathBuf, bool)>) -> Self {
        Self {
            root,
            listed,
            contents,
        }
    }
}

/// A scan in flight: the events it has produced so far.
pub struct Scan {
    events: Receiver<ScanEvent>,
}

impl Scan {
    /// Starts the read on its own thread and returns with it running.
    pub fn start(request: Request) -> Self {
        let (events, receiver) = channel();
        std::thread::Builder::new()
            .name("session-scan".to_string())
            .spawn(move || run(request, &events))
            // A thread that cannot start reads nothing: the list keeps the rows the window scan built,
            // and the picker simply never sees a count or a text it does not already have.
            .ok();
        Self { events: receiver }
    }

    /// Everything the thread has produced since the last call.
    pub fn drain(&self) -> Vec<ScanEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            events.push(event);
        }
        events
    }
}

fn run(request: Request, events: &std::sync::mpsc::Sender<ScanEvent>) {
    let mut last_wake = Instant::now();
    let mut total = request.contents.len();
    let mut done = 0usize;

    // 1. The other projects' rows. Their files join the whole-file pass below, so a row drawn from
    //    another folder fills in its count like any other.
    let mut foreign = Vec::new();
    for dir in pi_sessions::project_dirs(&request.root) {
        if request.listed.as_ref() == Some(&dir) {
            continue;
        }
        let Ok(rows) = pi_sessions::scan(&dir) else {
            continue;
        };
        total += rows.len();
        for row in rows {
            foreign.push(row.path.clone());
            if events.send(ScanEvent::Row(row)).is_err() {
                return;
            }
            if last_wake.elapsed() >= WAKE_EVERY {
                WAKER.wake();
                last_wake = Instant::now();
            }
        }
    }

    // 2. The whole files: the rows the picker already had, and the ones just found.
    let mut contents = request.contents;
    contents.extend(foreign.into_iter().map(|path| (path, false)));
    for (path, client) in contents {
        let scanned = if client {
            pi_storage::sessions::scanned(&path)
        } else {
            pi_sessions::scanned(&path)
        };
        let Some(scanned) = scanned else {
            // A file that vanished between the scan and the read counts as read, and says nothing about
            // the row: zero messages is a fact about a file nobody can open.
            done += 1;
            if events.send(ScanEvent::Skipped { done, total }).is_err() {
                return;
            }
            continue;
        };
        done += 1;
        if events
            .send(ScanEvent::Scanned {
                path,
                client,
                messages: scanned.messages,
                text: scanned.text,
                done,
                total,
            })
            .is_err()
        {
            return;
        }
        if last_wake.elapsed() >= WAKE_EVERY {
            WAKER.wake();
            last_wake = Instant::now();
        }
    }
    let _ = events.send(ScanEvent::Done);
    WAKER.wake();
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMEOUT: Duration = Duration::from_secs(60);

    /// The scan runs on its own thread, so a test waits for its events rather than for the thread.
    fn collect(scan: &Scan) -> Vec<ScanEvent> {
        let deadline = Instant::now() + TIMEOUT;
        let mut events = Vec::new();
        loop {
            if let Ok(event) = scan.events.recv_timeout(Duration::from_millis(50)) {
                let done = event == ScanEvent::Done;
                events.push(event);
                if done {
                    return events;
                }
                continue;
            }
            assert!(Instant::now() < deadline, "the scan never finished");
        }
    }

    #[test]
    fn a_scan_reports_another_projects_rows_and_reads_every_file() {
        let root = std::env::temp_dir().join(format!(
            "pi-session-scan-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let listed = root.join("--here--");
        let other = root.join("--there--");
        std::fs::create_dir_all(&listed).unwrap();
        std::fs::create_dir_all(&other).unwrap();

        let ours =
            listed.join("2026-12-04T10-00-00-000Z_01a40000-0000-7000-8000-000000000001.jsonl");
        std::fs::write(
            &ours,
            [
                r#"{"type":"session","version":3,"id":"01a40000","timestamp":"2026-12-04T10:00:00.000Z","cwd":"/here"}"#,
                r#"{"type":"message","id":"u1","parentId":null,"timestamp":"2026-12-04T10:00:01.000Z","message":{"role":"user","content":"here it is"}}"#,
            ]
            .join("\n"),
        )
        .unwrap();
        let theirs =
            other.join("2026-12-05T10-00-00-000Z_01a40000-0000-7000-8000-000000000002.jsonl");
        std::fs::write(
            &theirs,
            [
                r#"{"type":"session","version":3,"id":"01a40000","timestamp":"2026-12-05T10:00:00.000Z","cwd":"/there"}"#,
                r#"{"type":"message","id":"u1","parentId":null,"timestamp":"2026-12-05T10:00:01.000Z","message":{"role":"user","content":"over there"}}"#,
                r#"{"type":"message","id":"a1","parentId":"u1","timestamp":"2026-12-05T10:00:02.000Z","message":{"role":"assistant","content":[{"type":"text","text":"BEHIND the cursor"}]}}"#,
            ]
            .join("\n"),
        )
        .unwrap();

        let scan = Scan::start(Request::new(
            root.clone(),
            Some(listed.clone()),
            vec![(ours.clone(), false)],
        ));
        let events = collect(&scan);

        let rows: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Row(row) => Some(row.path.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            rows,
            vec![theirs.clone()],
            "only the unlisted project is headed"
        );
        let reads: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Scanned {
                    path,
                    messages,
                    text,
                    client,
                    ..
                } => Some((path.clone(), *messages, text.clone(), *client)),
                _ => None,
            })
            .collect();
        assert_eq!(
            reads.len(),
            2,
            "the listed row and the found one are both read"
        );
        assert_eq!(
            reads
                .iter()
                .find(|(path, ..)| *path == ours)
                .map(|(_, messages, text, _)| (*messages, text.as_str())),
            Some((1, "here it is"))
        );
        assert_eq!(
            reads
                .iter()
                .find(|(path, ..)| *path == theirs)
                .map(|(_, messages, text, _)| (*messages, text.as_str())),
            Some((2, "over there behind the cursor"))
        );
        // Every read reports its progress, and the last one counts them all.
        let progress = events
            .iter()
            .filter_map(|event| match event {
                ScanEvent::Scanned { done, total, .. } => Some((*done, *total)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(progress.last(), Some(&(2, 2)));

        assert!(matches!(events.last(), Some(ScanEvent::Done)));
        std::fs::remove_dir_all(&root).unwrap();
    }
    /// A file that vanished between the scan and the read is counted as read and says nothing else: a row
    /// told zero messages would read `0 now` for a session nobody can open.
    #[test]
    fn a_file_that_vanished_is_counted_and_says_nothing_about_a_row() {
        let root = std::env::temp_dir().join(format!(
            "pi-session-scan-gone-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let gone = root.join("gone.jsonl");
        let scan = Scan::start(Request::new(root.clone(), None, vec![(gone, true)]));
        let events = collect(&scan);
        assert!(
            matches!(
                events.first(),
                Some(ScanEvent::Skipped { done: 1, total: 1 })
            ),
            "{events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ScanEvent::Scanned { .. })),
            "a file nobody can open has no count to give"
        );
    }
}
