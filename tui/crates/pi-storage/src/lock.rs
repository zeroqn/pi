//! Advisory locks between pi client processes.
//!
//! Two clients can be started over the same state directory — a tab left open
//! in another terminal, a resumed session in a script — and the only way one
//! knows the other is there is the kernel. `flock(2)` on unix and `LockFileEx`
//! on windows both belong to the *open file*, not the process, so claiming the
//! same session twice in one process conflicts exactly like two processes do.
//! That is why [`crate::sessions::SessionClaim`] clones instead of re-claiming,
//! and why the tests need no second process.
//!
//! `std::fs::File`'s own lock methods do this since Rust 1.89, so there is no
//! dependency here and no platform `#[cfg]` in the interesting part.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

/// How hard [`Lock::acquire_retrying`] retries before reporting a legitimately
/// held lock. A close-then-reacquire can transiently report as held when a
/// concurrent fork/exec duplicated the lock fd: flock lives on the open file
/// description, so a child that inherited the fd keeps the lock until it hits
/// exec, and the client spawns pi. A real concurrent holder outlives the
/// deadline, so a ~250ms retry absorbs the inheritance window without ever
/// appearing to wait on a genuine lock.
const LOCK_RETRY_DEADLINE: Duration = Duration::from_millis(250);
const LOCK_RETRY_SLEEP: Duration = Duration::from_millis(5);

/// Held for as long as the operation runs. Dropping it releases the lock.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

#[derive(Debug)]
pub enum LockError {
    Held {
        path: PathBuf,
    },
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Held { path } => {
                write!(
                    f,
                    "{} is locked by another pi client process",
                    path.display()
                )
            }
            Self::Io { path, source } => {
                write!(f, "cannot lock {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for LockError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Held { .. } => None,
            Self::Io { source, .. } => Some(source),
        }
    }
}

impl Lock {
    /// Takes the lock without waiting, so a caller that cannot proceed can name
    /// who is in the way instead of hanging on a lock nobody is watching.
    /// Callers that treat `Held` as ordinary control flow want this one.
    pub fn acquire(path: &Path) -> Result<Self, LockError> {
        Self::open_and_lock(path, File::try_lock)
    }

    pub fn acquire_shared(path: &Path) -> Result<Self, LockError> {
        Self::open_and_lock(path, File::try_lock_shared)
    }

    /// For the paths where `Held` is a failure rather than a skip and that run
    /// alongside spawning pi: a bounded retry (see [`LOCK_RETRY_DEADLINE`])
    /// absorbs the transient fd-inheritance hold without waiting on a genuine
    /// lock.
    pub fn acquire_retrying(path: &Path) -> Result<Self, LockError> {
        let deadline = Instant::now() + LOCK_RETRY_DEADLINE;
        loop {
            match Self::acquire(path) {
                Err(LockError::Held { .. }) if Instant::now() < deadline => {
                    thread::sleep(LOCK_RETRY_SLEEP);
                }
                result => return result,
            }
        }
    }

    /// [`Self::acquire_retrying`] with the retry on the tokio timer instead of
    /// a sleeping thread, because the caller is an `await` point in the UI's
    /// opening path and a blocked runtime thread there is a frozen frame.
    pub async fn acquire_retrying_async(path: PathBuf) -> Result<Self, LockError> {
        Self::acquire_within(&path, LOCK_RETRY_DEADLINE, LOCK_RETRY_SLEEP).await
    }

    /// Takes the lock, retrying a held one every `poll` on the timer until
    /// `wait` runs out.
    pub async fn acquire_within(
        path: &Path,
        wait: Duration,
        poll: Duration,
    ) -> Result<Self, LockError> {
        let io_error = |source| LockError::Io {
            path: path.to_path_buf(),
            source,
        };
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(io_error)?;
        }
        let file = tokio::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .await
            .map_err(io_error)?
            .into_std()
            .await;
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            match lock_held(path, &file, File::try_lock) {
                Err(LockError::Held { .. }) if tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(poll).await;
                }
                result => return result.map(|()| Self { _file: file }),
            }
        }
    }

    fn open_and_lock(
        path: &Path,
        lock: fn(&File) -> Result<(), TryLockError>,
    ) -> Result<Self, LockError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| LockError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|source| LockError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        lock_held(path, &file, lock).map(|()| Self { _file: file })
    }
}

fn lock_held(
    path: &Path,
    file: &File,
    lock: fn(&File) -> Result<(), TryLockError>,
) -> Result<(), LockError> {
    lock(file).map_err(|e| match e {
        TryLockError::WouldBlock => LockError::Held {
            path: path.to_path_buf(),
        },
        TryLockError::Error(source) => LockError::Io {
            path: path.to_path_buf(),
            source,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pi-storage-lock-{}-{}",
            std::process::id(),
            crate::random_token()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_second_acquire_reports_the_holder_instead_of_waiting() {
        let path = temp_dir().join("state.lock");
        let _held = Lock::acquire(&path).unwrap();
        let error = Lock::acquire(&path).expect_err("a held lock must not be taken twice");
        assert!(matches!(error, LockError::Held { .. }), "got: {error}");
    }

    #[test]
    fn releasing_lets_the_next_caller_take_it() {
        let path = temp_dir().join("state.lock");
        drop(Lock::acquire(&path).unwrap());
        Lock::acquire(&path).expect("a released lock should be free");
        assert!(path.exists());
    }

    #[test]
    fn a_genuine_holder_outlasts_the_retry() {
        let path = temp_dir().join("state.lock");
        let _held = Lock::acquire(&path).unwrap();
        let retried = Lock::acquire_retrying(&path);
        assert!(matches!(retried, Err(LockError::Held { .. })));
    }

    #[test]
    fn shared_holders_block_exclusive_cleanup() {
        let path = temp_dir().join("state.lock");
        let _first = Lock::acquire_shared(&path).unwrap();
        let _second = Lock::acquire_shared(&path).unwrap();
        assert!(matches!(Lock::acquire(&path), Err(LockError::Held { .. })));
    }

    #[test]
    fn an_existing_unlocked_file_can_be_locked() {
        let path = temp_dir().join("state.lock");
        fs::write(&path, "left by an earlier process").unwrap();
        Lock::acquire(&path).expect("file existence does not mean the lock is held");
    }
}
