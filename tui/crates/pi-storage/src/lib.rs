//! The client's own on-disk state: where it lives, how a file is written, and
//! the ids everything is named by.
//!
//! This crate is not a leftover of maki's plugin runtime: pi's RPC has no
//! session list (`switch_session` takes a `sessionPath`, and there is no
//! `get_sessions`), so the sessions the picker offers are the files the client
//! wrote itself — plus pi's own store, which [`pi_sessions`] reads for the rows a
//! `pi` process wrote. Session paths, the single-writer claim on one, the meta
//! record every session carries, the per-project input history, the last model
//! and theme, the trusted-folder vocabulary and the plans directory are all the
//! client's own storage layer, and every one of them has a caller.
//!
//! What is deliberately absent, because maki's agent runtime is: the auth store,
//! the frame/plugin-side session data, the intern table, stdin plumbing and the
//! Lua lock helpers. pi answers all of those itself.

pub mod id;
pub mod input_history;
pub mod lock;
pub mod log;
pub mod model;
pub mod paths;
pub mod pi_sessions;
pub mod plans;
pub mod sessions;
pub mod theme;
pub mod trusted_folders;
pub mod version;

use std::fs;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::panic;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::task::{JoinHandle, spawn_blocking};

use paths::state_dir;

const CANCELLED_JOIN: &str = "joined task was cancelled";
#[cfg(windows)]
const RENAME_ATTEMPTS: usize = 20;
/// Owner-only, like every temp file maki wrote through: a new state file here
/// holds a transcript or a draft, and a umask cannot be relied on to hide it.
const OWNER_ONLY_FILE_MODE: u32 = 0o600;
const TEMP_SUFFIX_BYTES: usize = 8;

/// The one directory this process writes its state under: sessions, per-project
/// history, the last model, the theme name. Created on [`Self::resolve`], so
/// callers never have to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateDir(PathBuf);

impl StateDir {
    pub fn resolve() -> Result<Self, StorageError> {
        Ok(Self(state_dir()?))
    }

    pub fn from_path(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn ensure_subdir(&self, name: &str) -> Result<PathBuf, StorageError> {
        let dir = self.0.join(name);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }
}

#[derive(Debug)]
pub enum StorageError {
    HomeNotSet,
    Io(std::io::Error),
    Json(serde_json::Error),
    NotFound(String),
    SlugCollision,
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HomeNotSet => f.write_str("home directory not found"),
            Self::Io(error) => error.fmt(f),
            Self::Json(error) => error.fmt(f),
            Self::NotFound(what) => write!(f, "not found: {what}"),
            Self::SlugCollision => f.write_str("slug collision after max attempts"),
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::HomeNotSet | Self::NotFound(_) | Self::SlugCollision => None,
        }
    }
}

impl From<std::io::Error> for StorageError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// Replaces `path` with `data` in one step: the bytes land in a temp file beside
/// it, are flushed, and only then is the name switched over. A crash mid-write
/// therefore leaves the old file whole instead of a truncated one, which is the
/// difference between losing a keystroke and losing a session.
///
/// A symlinked destination is followed, so writing through a link updates what
/// it points at rather than replacing the link with a plain file.
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<(), StorageError> {
    let target = fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_symlink())
        .then(|| fs::canonicalize(path).ok())
        .flatten();
    let path = target.as_deref().unwrap_or(path);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp_path = parent.join(temp_name(path));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(OWNER_ONLY_FILE_MODE);
    let mut tmp = options.open(&tmp_path)?;
    if let Err(error) = write_and_persist(&mut tmp, &tmp_path, data, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(error);
    }
    Ok(())
}

fn write_and_persist(
    tmp: &mut fs::File,
    tmp_path: &Path,
    data: &[u8],
    path: &Path,
) -> Result<(), StorageError> {
    tmp.write_all(data)?;
    if let Ok(metadata) = fs::metadata(path) {
        fs::set_permissions(tmp_path, metadata.permissions())?;
    }
    tmp.sync_data()?;
    retry_rename(tmp_path, path)?;
    sync_parent_dir(path);
    Ok(())
}

fn temp_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!(".{name}.tmp-{}", random_token())
}

/// A name no second writer picks: `getrandom` rather than the pid, because two
/// threads of one process can write the same file in the same millisecond.
fn random_token() -> String {
    let mut bytes = [0u8; TEMP_SUFFIX_BYTES];
    getrandom::fill(&mut bytes).expect("the OS has no entropy source");
    bytes.iter().fold(String::new(), |mut token, byte| {
        token.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        token.push(char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
        token
    })
}

/// A rename is durable only once the directory entry reaches disk; without this
/// a freshly created file can vanish after power loss even though the write
/// returned Ok. Best effort: not every filesystem accepts a directory fsync.
pub(crate) fn sync_parent_dir(path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = path.parent()
        && let Ok(f) = fs::File::open(dir)
    {
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Rename with fibonacci backoff to handle transient `PermissionDenied` from
/// virus scanners on Windows. 20 steps from 1ms sums to ~18 seconds, the same
/// pattern rustup and juliaup use.
///
/// On non-Windows platforms a `PermissionDenied` from rename is a real
/// permissions problem that retrying will not fix, so it is called once.
#[cfg(windows)]
fn retry_rename(src: &Path, dest: &Path) -> std::io::Result<()> {
    let mut a: u64 = 0;
    let mut b: u64 = 1;
    for _ in 0..RENAME_ATTEMPTS {
        match fs::rename(src, dest) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                thread::sleep(Duration::from_millis(b));
                let next = a.saturating_add(b);
                a = b;
                b = next;
            }
            Err(e) => return Err(e),
        }
    }
    fs::rename(src, dest)
}

#[cfg(not(windows))]
fn retry_rename(src: &Path, dest: &Path) -> std::io::Result<()> {
    fs::rename(src, dest)
}

pub fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) fn now_epoch_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Runs one blocking job, disk work or a terminal prompt, on the blocking
/// pool. Work that touches many files goes in as one job, so it costs one hop
/// instead of one per call.
pub async fn blocking<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> T {
    joined(spawn_blocking(job)).await
}

/// Awaits a spawned task. A panic in it is a bug, so it unwinds on in the
/// caller with its own payload rather than turning into an error. Only a
/// runtime shutdown or an abort cancels a task, and that panics too.
pub async fn joined<T>(task: JoinHandle<T>) -> T {
    task.await
        .unwrap_or_else(|error| panic::resume_unwind(error.try_into_panic().expect(CANCELLED_JOIN)))
}
