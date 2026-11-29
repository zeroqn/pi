//! A spawned child that is killed when the guard drops, so a cancelled, failed
//! or abandoned call leaves no process running behind it.
//!
//! Carried from `maki-agent/src/child_guard.rs` at maki `cdef2f59` (MIT,
//! (c) Tony Solomonik). The kill-then-reap order, the process-group signal and
//! leaving the reaping to tokio are maki's, and so is the drop side: a shell
//! line the user cancelled must take its whole pipeline with it. Two things
//! went. The shell-command display that also wrapped a child is the client's
//! own concern, and `rustix` is not a dependency of this crate, so
//! [`sigkill_process_group`] binds `kill(2)` directly.

use std::io;
use std::process::ExitStatus;
use std::time::Duration;

#[cfg(unix)]
use std::ffi::c_int;
use tokio::process::Child;
use tokio::time::timeout;

/// How long [`ChildGuard::kill_and_reap`] waits for the wait to land. The
/// signal is already sent, so a child that outlives this is still dead; it is
/// only the reaping that gives up, and tokio's orphan reaper collects it.
const REAP_TIMEOUT: Duration = Duration::from_secs(5);

/// A child held with the right to kill it, and its process group, on drop.
pub struct ChildGuard {
    pid: u32,
    child: Option<Child>,
}

impl ChildGuard {
    pub fn new(child: Child) -> Self {
        Self {
            pid: child
                .id()
                .expect("a child that was not waited on has a pid"),
            child: Some(child),
        }
    }

    pub fn id(&self) -> u32 {
        self.pid
    }

    /// Waits for the child and forgets it once it is reaped, so a guard that
    /// already saw the status kills nothing when it drops.
    pub async fn status(&mut self) -> io::Result<ExitStatus> {
        match self.child.as_mut() {
            Some(child) => {
                let result = child.wait().await;
                if result.is_ok() {
                    self.child = None;
                }
                result
            }
            None => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "child already reaped",
            )),
        }
    }

    /// Kills and waits, bounded by [`REAP_TIMEOUT`]. Callers that are about to
    /// return an error use this instead of letting the drop signal a child
    /// nobody will wait for.
    pub async fn kill_and_reap(&mut self) {
        self.signal_kill();
        if let Some(mut child) = self.child.take() {
            let _ = timeout(REAP_TIMEOUT, child.wait()).await;
        }
    }

    #[cfg(unix)]
    fn signal_kill(&self) {
        if self.child.is_some() {
            sigkill_process_group(self.pid);
        }
    }

    #[cfg(not(unix))]
    fn signal_kill(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.start_kill();
        }
    }
}

#[cfg(unix)]
const SIGKILL: c_int = 9;
/// `ESRCH` is 3 on Linux and on the BSDs and macOS alike: the only errno worth
/// staying quiet about, since it means the group is already gone.
#[cfg(unix)]
const ESRCH: i32 = 3;

#[cfg(unix)]
unsafe extern "C" {
    /// `kill(2)`, declared here because this crate does not depend on `rustix`
    /// or `libc`. One pid and one signal number is all the guard needs.
    fn kill(pid: c_int, sig: c_int) -> c_int;
}

/// Kills the whole process group led by {pid}, so a shell line the user
/// cancelled takes the children it spawned with it.
#[cfg(unix)]
pub fn sigkill_process_group(pid: u32) {
    let Some(group) = unix_pid(pid) else {
        return;
    };
    // SAFETY: `kill(2)` reads its two integer arguments and no memory.
    let signalled = unsafe { kill(group, SIGKILL) };
    if signalled == -1 {
        let err = io::Error::last_os_error();
        if err.raw_os_error() != Some(ESRCH) {
            tracing::warn!(pid, %err, "failed to kill process group");
        }
    }
}

#[cfg(unix)]
fn unix_pid(pid: u32) -> Option<c_int> {
    i32::try_from(pid).ok()
}

/// Reaping stays with tokio: dropping the `Child` queues it on tokio's orphan
/// reaper, and a `waitpid` here could reap first and leave tokio waiting on a
/// pid it no longer owns.
impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.signal_kill();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::process::CommandExt;

    use tokio::process::{Child, Command};
    use tokio::task::yield_now;
    use tokio::time::timeout;

    use super::{ChildGuard, REAP_TIMEOUT, kill, unix_pid};

    /// `#[tokio::test]` would ask for tokio's `macros` feature, which this
    /// crate does not enable; a current-thread runtime runs one future just as
    /// well and keeps the test set inside the declared dependencies.
    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    unsafe extern "C" {
        /// `setsid(2)`, so the child under test leads its own group the way a
        /// spawned shell line does.
        fn setsid() -> i32;
    }

    fn spawn_sleep() -> Child {
        let mut std_cmd = std::process::Command::new("sleep");
        std_cmd.arg("60");
        unsafe {
            std_cmd.pre_exec(|| {
                // SAFETY: `setsid(2)` takes no arguments and touches no memory.
                setsid();
                Ok(())
            });
        }
        Command::from(std_cmd)
            .spawn()
            .expect("failed to spawn sleep")
    }

    fn is_alive(pid: u32) -> bool {
        let Some(pid) = unix_pid(pid) else {
            return false;
        };
        // SAFETY: signal 0 sends nothing; it only asks whether the pid exists.
        let signalled = unsafe { kill(pid, 0) };
        signalled == 0
    }

    /// Yields between polls so the runtime gets to reap the child: `kill(pid, 0)`
    /// still succeeds on a zombie and only reports `ESRCH` once it is reaped.
    async fn wait_for_reap(pid: u32) {
        let reaped = async {
            while is_alive(pid) {
                yield_now().await;
            }
        };
        timeout(REAP_TIMEOUT, reaped)
            .await
            .expect("child reaped within the timeout");
    }

    #[test]
    fn dropped_guard_leaves_no_zombie() {
        block_on(async {
            let child = spawn_sleep();
            let pid = child.id().unwrap();
            assert!(is_alive(pid));
            drop(ChildGuard::new(child));
            wait_for_reap(pid).await;
        });
    }

    #[test]
    fn kill_and_reap_kills_process() {
        block_on(async {
            let child = spawn_sleep();
            let pid = child.id().unwrap();
            assert!(is_alive(pid));
            let mut guard = ChildGuard::new(child);
            guard.kill_and_reap().await;
            wait_for_reap(pid).await;
        });
    }

    #[test]
    fn status_after_reap_returns_error() {
        block_on(async {
            let child = spawn_sleep();
            let mut guard = ChildGuard::new(child);
            guard.kill_and_reap().await;
            assert!(guard.status().await.is_err());
        });
    }
}
