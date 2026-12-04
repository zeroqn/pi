//! `[ui]` settings edited while the client runs.
//!
//! The file is read once at the start of a UI generation ([`crate::run`]), and `/reload` reads it again
//! only by rebuilding the whole generation — a new host, a new handshake, seconds of work. This watches
//! it instead, so a changed setting lands in the UI that is already on screen.
//!
//! Two ways to hear about a change, because one of them is not always there:
//!
//! - inotify, through `notify`, on the file's directory. A save that replaces the file (a rename) is
//!   still an event on the directory, which is why the watch is on the parent and not on the file.
//! - an mtime poll, every [`POLL`]. A write made on the *other* side of a virtiofs mount never reaches
//!   this kernel's inotify, and neither does a network filesystem's, so the poll is what makes the
//!   feature work there rather than what it falls back to. It costs the event's responsiveness, not the
//!   reload.
//!
//! What is *not* polled for is a same-length write whose mtime this filesystem reports unchanged. Both
//! btrfs and virtiofs answer in nanoseconds, an editor save replaces the file, and the event path
//! covers the rest, so the gap needs a write this guest cannot see and a timestamp it cannot tell
//! apart.
//!
//! `RPI_CONFIG_WATCH` is the escape hatch: `event` (the default) is both mechanisms, `poll` is the
//! clock alone — one round trip per [`POLL`] — for a mount where an inotify watch costs more than it
//! returns, and `off` reads the file only at the start of a generation, as a client with no watcher did.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant, SystemTime};

use notify::{Config, Event, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use pi_config::UiConfig;
use tracing::warn;

/// The name of the file inside [`pi_storage::paths::config_dir`]. `lib.rs` reads it at startup and this
/// reads it again, so the name is spelled in one place.
pub(crate) const CONFIG_FILE: &str = "config.toml";

/// How often the file is compared when no watcher event arrives.
const POLL: Duration = Duration::from_millis(500);

/// Which mechanisms are allowed to notice a write, from `RPI_CONFIG_WATCH`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sources {
    /// A watcher event, and the poll for what it misses.
    Event,
    /// The poll alone.
    Poll,
    /// Neither: the file is read at the start of a UI generation and nowhere else.
    Off,
}

impl Sources {
    fn from_env() -> Self {
        match std::env::var("RPI_CONFIG_WATCH").as_deref() {
            Ok("poll") => Self::Poll,
            Ok("off") => Self::Off,
            _ => Self::Event,
        }
    }

    /// Whether the file is read again at all.
    fn reading(self) -> bool {
        self != Self::Off
    }
}

/// How many polls a file that does not parse is given before its read is applied anyway. One save in
/// progress truncates before it writes, and applying that would reset every setting the file has not
/// reached yet; a file left broken has to say so once rather than never.
const UNREADABLE_POLLS: u8 = 3;

/// The file the `[ui]` table is read from. `lib.rs` reports the error; the watcher lives without it.
pub(crate) fn path() -> std::io::Result<PathBuf> {
    pi_storage::paths::config_dir().map(|dir| dir.join(CONFIG_FILE))
}

/// What a reload found: the whole `[ui]` table again, the lines it had to ignore, and which of the two
/// ways noticed — the difference the two mechanisms exist for.
pub(crate) struct Reloaded {
    pub config: UiConfig,
    pub warnings: Vec<String>,
    /// `true` when a watcher event woke the poll, `false` when only the clock found it.
    pub from_event: bool,
}

/// The file as far as a reload is concerned: how long it is, and when it was last written. A stat is one
/// round trip; hashing the contents every half second to catch an edit this cannot see would be a read
/// of the file forever.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Signature {
    /// No file there. Its absence is a state like any other: deleting the file puts every setting back
    /// to its default, so it has to be noticed.
    Absent,
    /// A file, by its length and its modification time.
    File {
        len: u64,
        modified: Option<SystemTime>,
    },
}

impl Signature {
    fn of(path: &Path) -> Self {
        match std::fs::metadata(path) {
            Ok(meta) => Self::File {
                len: meta.len(),
                modified: meta.modified().ok(),
            },
            Err(_) => Self::Absent,
        }
    }
}

pub(crate) struct ConfigWatch {
    path: PathBuf,
    /// What the running UI was configured from, so an event that decides nothing costs no frame.
    seen: Signature,
    /// The `[ui]` the running UI has, so a rewrite that says the same thing applies nothing.
    loaded: UiConfig,
    /// notify's events. Dropping the watcher closes its fd, so it is held even when never read.
    fired: Option<Receiver<()>>,
    _watcher: Option<RecommendedWatcher>,
    /// When the file was last stat-ed, so the poll costs one round trip per [`POLL`] rather than one
    /// per frame.
    last_stat: Option<Instant>,
    unreadable_polls: u8,
}

impl ConfigWatch {
    /// Starts on the file `loaded` came from. A watcher that cannot be installed is a warning and no
    /// more: the poll is the mechanism, the event is its latency.
    pub(crate) fn start(path: Option<PathBuf>, loaded: UiConfig) -> Option<Self> {
        let path = path?;
        let sources = Sources::from_env();
        if !sources.reading() {
            return None;
        }
        let (fired, watcher) = match sources {
            Sources::Poll => (None, None),
            _ => watch_parent(&path).unzip(),
        };
        Some(Self {
            seen: Signature::of(&path),
            path,
            loaded,
            fired,
            _watcher: watcher,
            // The baseline was read a moment ago, so the poll is not due yet: the file cannot have
            // changed hands between the two reads except by an event, which the watcher reports.
            last_stat: Some(Instant::now()),
            unreadable_polls: 0,
        })
    }

    /// The settings to apply now, when the file changed since the last read of it.
    pub(crate) fn changed(&mut self) -> Option<Reloaded> {
        let from_event = self.drain();
        // An event means the file just moved, so it is worth the stat; without one, the poll decides
        // whether the stat is due at all.
        if !from_event && self.last_stat.is_some_and(|at| at.elapsed() < POLL) {
            return None;
        }
        self.last_stat = Some(Instant::now());

        let seen = Signature::of(&self.path);
        if seen == self.seen {
            return None;
        }
        if !self.reads_whole() {
            self.unreadable_polls += 1;
            if self.unreadable_polls < UNREADABLE_POLLS {
                return None;
            }
        }
        self.unreadable_polls = 0;
        // Recorded before the read, so a file being written again while it is read is one more reload
        // rather than a reload loop.
        self.seen = seen;
        let (config, warnings) = UiConfig::load(&self.path);
        if config == self.loaded {
            // The file moved and says the same thing: a reformat or a comment. No frame owed.
            self.loaded = config;
            return None;
        }
        self.loaded = config.clone();
        Some(Reloaded {
            config,
            warnings,
            from_event,
        })
    }

    /// Whether the file is one `UiConfig::load` can read whole. Absent counts: `load` answers the
    /// defaults for it, which is what deleting the file should do.
    fn reads_whole(&self) -> bool {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => toml::from_str::<toml::Table>(&text).is_ok(),
            Err(error) => matches!(error.kind(), ErrorKind::NotFound),
        }
    }

    fn drain(&self) -> bool {
        let Some(rx) = self.fired.as_ref() else {
            return false;
        };
        let mut fired = false;
        while let Ok(()) = rx.try_recv() {
            fired = true;
        }
        fired
    }
}

/// Watches the file's directory, and answers nothing when the platform has no watcher to give. The
/// channel is bounded at one: the event is "look now", and a queue of them would only say it louder.
fn watch_parent(path: &Path) -> Option<(Receiver<()>, RecommendedWatcher)> {
    let dir = path.parent()?;
    let name = path.file_name()?.to_owned();
    let (tx, rx) = sync_channel(1);
    let on_event = move |result: Result<Event, _>| {
        if result.is_ok_and(|event| event.paths.iter().any(|path| path.file_name() == Some(&name))) {
            let _ = tx.try_send(());
        }
    };
    let config = Config::default().with_event_kinds(EventKindMask::CORE);
    let unavailable = |error: &notify::Error| {
        warn!(error = %error, dir = %dir.display(), "config watcher unavailable, polling instead");
    };
    let mut watcher = RecommendedWatcher::new(on_event, config)
        .inspect_err(unavailable)
        .ok()?;
    watcher
        .watch(dir, RecursiveMode::NonRecursive)
        .inspect_err(unavailable)
        .ok()?;
    Some((rx, watcher))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::thread::sleep;

    use tempfile::TempDir;

    use super::*;

    const WAIT: Duration = Duration::from_millis(20);
    const ATTEMPTS: u32 = 100;

    /// A config directory of its own, so parallel tests never share a file.
    fn dir() -> TempDir {
        tempfile::tempdir().expect("a scratch dir")
    }

    fn write(path: &Path, text: &str) {
        fs::write(path, text).expect("write the config");
    }

    /// A watcher that will never fire, which is what a filesystem without inotify events looks like —
    /// a write made outside this guest on a virtiofs mount, for one.
    fn polling_only(path: &Path, loaded: UiConfig) -> ConfigWatch {
        ConfigWatch {
            path: path.to_path_buf(),
            seen: Signature::of(path),
            loaded,
            fired: None,
            _watcher: None,
            last_stat: None,
            unreadable_polls: 0,
        }
    }

    /// The file says `scrollbar = false`; a write that says it again owes nothing, and the one that
    /// changes it owes a reload.
    fn spin(watch: &mut ConfigWatch) -> Option<Reloaded> {
        for _ in 0..ATTEMPTS {
            if let Some(reloaded) = watch.changed() {
                return Some(reloaded);
            }
            sleep(WAIT);
        }
        None
    }

    #[test]
    fn a_written_file_lands_without_waiting_for_the_poll() {
        let dir = dir();
        let path = dir.path().join(CONFIG_FILE);
        write(&path, "[ui]\nscrollbar = true\n");
        let loaded = UiConfig::load(&path).0;
        let mut watch = ConfigWatch::start(Some(path.clone()), loaded).expect("a path");

        write(&path, "[ui]\nscrollbar = false\n");
        let reloaded = spin(&mut watch).expect("the event has to wake the read");

        assert!(!reloaded.config.scrollbar, "the new value has to be the one applied");
        assert!(reloaded.warnings.is_empty(), "{:?}", reloaded.warnings);
        assert!(
            reloaded.from_event,
            "an event on a watched directory has to be what woke this, not the poll"
        );
    }

    /// A rewrite that decides nothing costs no frame: a reformat, a comment, a touch.
    #[test]
    fn a_rewrite_that_says_the_same_thing_applies_nothing() {
        let dir = dir();
        let path = dir.path().join(CONFIG_FILE);
        write(&path, "[ui]\nscrollbar = true\n");
        let mut watch =
            ConfigWatch::start(Some(path.clone()), UiConfig::load(&path).0).expect("a path");

        write(&path, "# the same setting, said again\n[ui]\nscrollbar = true\n");
        assert!(spin(&mut watch).is_none(), "nothing changed, so nothing may be owed");
    }

    /// The fallback is the mechanism where the event never comes: the poll finds the write on its own.
    #[test]
    fn a_silent_watcher_still_finds_the_write() {
        let dir = dir();
        let path = dir.path().join(CONFIG_FILE);
        write(&path, "[ui]\nscrollbar = true\n");
        let mut watch = polling_only(&path, UiConfig::load(&path).0);

        write(&path, "[ui]\nscrollbar = false\n");
        let reloaded = spin(&mut watch).expect("the poll has to find the write");

        assert!(!reloaded.config.scrollbar);
        assert!(!reloaded.from_event, "nothing fired, so the poll is what found it");
    }

    /// A save truncates before it writes. The half-written file is read again rather than applied, so
    /// one save is one reload; a file left broken says so instead of saying nothing forever.
    #[test]
    fn a_half_written_file_waits_and_a_broken_one_reports() {
        let dir = dir();
        let path = dir.path().join(CONFIG_FILE);
        // A file whose settings are the defaults would read as unchanged however broken it is, so the
        // baseline moves one setting off its default.
        write(&path, "[ui]\nscrollbar = false\n");
        let mut watch = polling_only(&path, UiConfig::load(&path).0);

        write(&path, "[ui]\nscrollb");
        for _ in 0..UNREADABLE_POLLS - 1 {
            watch.last_stat = None;
            assert!(watch.changed().is_none(), "an unparseable file is not applied yet");
        }
        watch.last_stat = None;
        let reloaded = watch.changed().expect("a broken file has to be reported");
        assert!(
            reloaded.warnings.iter().any(|w| w.contains("not valid TOML")),
            "{:?}",
            reloaded.warnings
        );
    }

    /// Deleting the file is a state, not an absence of one: every setting goes back to its default.
    #[test]
    fn a_deleted_file_puts_the_defaults_back() {
        let dir = dir();
        let path = dir.path().join(CONFIG_FILE);
        write(&path, "[ui]\nscrollbar = false\nmax_input_lines = 3\n");
        let mut watch =
            ConfigWatch::start(Some(path.clone()), UiConfig::load(&path).0).expect("a path");
        fs::remove_file(&path).expect("remove the config");

        let reloaded = spin(&mut watch).expect("deleting the file has to be noticed");
        assert_eq!(reloaded.config, UiConfig::default());
        assert!(reloaded.warnings.is_empty(), "{:?}", reloaded.warnings);
    }
}
