//! The host connection the client makes *after* it is on screen.
//!
//! Measured 2026-11-30: a live `pi --mode rpc` answers `get_state` 13.3 s after it is spawned, and the
//! shell's AOT host 14.9 s — every extension in the host loads before it says anything. A client that
//! connects before it draws therefore shows a blank terminal for half a minute, and inside `nix develop`
//! (where the host boots a little slower again) for longer than a user waits before deciding it hung.
//!
//! So the connection is a *state of the running UI* rather than a step before it: the chrome paints from
//! what the client already knows, the driver is spawned in the background, and the answer is adopted onto
//! the focused tab through the same slots a resumed session fills (`App::adopt_host_history`, the model
//! catalogue the footer reads, the pump's command channel). Three things this module owns:
//!
//! 1. **What the footer's third row says while it waits** — [`PendingConnection::changed`], on the row
//!    extension statuses use, so it costs no new chrome and clears by the same path it was set.
//! 2. **The answer, handed over exactly once** ([`PendingConnection`] owns the receiver, and the event loop
//!    takes the whole value when it adopts).
//! 3. **What a failure says** ([`failure_notice`]), because a host that cannot start is a line in the
//!    transcript, not a process that exits after the alternate screen was entered.
//!
//! Why this cannot race the pump: the receiver is awaited from the event loop's own `select!` next to the
//! tabs' agent channels, and both ends of a connection are created by the task before it sends — the pump
//! is already running when the answer arrives, so adopting only moves channels that are already plumbed.
//! Nothing is read from the host by the event loop; it takes delivery of a value the driver finished with.

use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedReceiver;

use crate::driver::ConnectResult;

/// The status-bar key the connecting line sits under. Namespaced so an extension's own `setStatus` cannot
/// take the row away mid-connect, and cleared by name when the host answers.
pub(crate) const STATUS_KEY: &str = "pi-client:connecting";

/// The prefix `driver::connect_within` fails a spawn with, which is the one failure the `PI_TUI_HOST` hint
/// explains.
pub(crate) const SPAWN_FAILED: &str = "could not start the host";

/// A connection in flight, the row it owns and what the tab does with its answer.
pub struct PendingConnection {
    /// What to call the host in the status row: `pi`, or the program `PI_TUI_HOST` named.
    name: String,
    /// `PI_TUI_HOST`'s line when that is what the client is driving, for the failure's hint.
    host_env: Option<String>,
    /// Whether the answer seeds the focused tab's transcript. A client session resumed from its own file,
    /// or a `/reload` that carried its tabs, already has a transcript the host must not overwrite.
    seed: bool,
    started: Instant,
    /// The text the row is showing, so a tick writes only when the clock changed it.
    shown: Option<String>,
    rx: UnboundedReceiver<ConnectResult>,
}

impl PendingConnection {
    pub fn new(
        name: String,
        host_env: Option<String>,
        seed: bool,
        rx: UnboundedReceiver<ConnectResult>,
    ) -> Self {
        Self {
            name,
            host_env,
            seed,
            started: Instant::now(),
            shown: None,
            rx,
        }
    }

    /// Whether the host's conversation (and its name) seeds the tab.
    pub(crate) fn seeds(&self) -> bool {
        self.seed
    }

    /// `PI_TUI_HOST`'s line, when that is the host being driven.
    pub(crate) fn host_env(&self) -> Option<&str> {
        self.host_env.as_deref()
    }

    /// The row's text for a wait of {elapsed}: tenths, because the row is repainted by the frame clock
    /// anyway and a tenth is the finest a per-second counter can honestly claim.
    pub(crate) fn label_at(&self, elapsed: Duration) -> String {
        format!(
            "connecting to {}… {:.1} s",
            self.name,
            elapsed.as_secs_f64()
        )
    }

    /// The text to write now, or `None` when the row already says it. The first call always answers, so
    /// the row appears on the frame the loop starts rather than a tenth of a second later.
    pub(crate) fn changed(&mut self, now: Instant) -> Option<String> {
        let text = self.label_at(now.saturating_duration_since(self.started));
        if self.shown.as_deref() == Some(text.as_str()) {
            return None;
        }
        self.shown = Some(text.clone());
        Some(text)
    }
}

/// Wait for the answer, or forever when there is no connection pending. A closed channel is an answer: a
/// task that died before it sent one must not leave the row counting up to a host that will never come.
pub(crate) async fn next_answer(pending: &mut Option<PendingConnection>) -> ConnectResult {
    match pending {
        Some(pending) => pending.rx.recv().await.unwrap_or_else(|| {
            Err("the connection to the pi host stopped before it was made".to_string())
        }),
        None => std::future::pending().await,
    }
}

/// The transcript line a failed connection leaves: the reason, and — when `PI_TUI_HOST` is what was being
/// driven and the host never started — the variable to unset. A hint only where it is true: a spawn
/// failure is the only one that is about the executable.
pub(crate) fn failure_notice(reason: &str, host_env: Option<&str>) -> String {
    match host_env.filter(|_| reason.contains(SPAWN_FAILED)) {
        Some(line) => format!(
            "{reason}\nPI_TUI_HOST={line} is not executable; unset it to use pi on PATH"
        ),
        None => reason.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    fn pending() -> (PendingConnection, tokio::sync::mpsc::UnboundedSender<ConnectResult>) {
        let (tx, rx) = unbounded_channel();
        (
            PendingConnection::new("pi".to_string(), None, true, rx),
            tx,
        )
    }

    /// The row says what it is doing, names the host and counts. Tenths, not whole seconds: a client that
    /// waits 3 s for the first frame needs to see it move before that.
    #[test]
    fn the_row_counts_tenths_and_names_the_host() {
        let (pending, _tx) = pending();
        assert_eq!(pending.label_at(Duration::ZERO), "connecting to pi… 0.0 s");
        assert_eq!(
            pending.label_at(Duration::from_millis(3_400)),
            "connecting to pi… 3.4 s"
        );
        assert_eq!(
            pending.label_at(Duration::from_secs(90)),
            "connecting to pi… 90.0 s"
        );
    }

    /// A tick owes a write the first time, and then only when the clock has moved the text: the loop ticks
    /// every hundred milliseconds and a full repaint each time would be paid for nothing.
    #[test]
    fn a_tick_owes_a_write_only_when_the_text_changes() {
        let (mut pending, _tx) = pending();
        let start = pending.started;
        assert_eq!(
            pending.changed(start),
            Some("connecting to pi… 0.0 s".to_string()),
            "the row has to appear on the first frame"
        );
        assert_eq!(pending.changed(start), None, "nothing moved, nothing to draw");
        assert_eq!(
            pending.changed(start + Duration::from_millis(40)),
            None,
            "less than half a tenth is still the same text"
        );
        assert_eq!(
            pending.changed(start + Duration::from_millis(120)),
            Some("connecting to pi… 0.1 s".to_string())
        );
    }

    /// The answer is handed over once and only once: the event loop takes the whole `PendingConnection`
    /// when it adopts, so a host cannot answer its own connect twice and land on a tab that has one.
    #[tokio::test]
    async fn an_answer_is_handed_over_once() {
        let (pending, tx) = pending();
        let mut pending = Some(pending);
        tx.send(Err("boom".to_string())).expect("the receiver is alive");
        let answer = next_answer(&mut pending).await;
        assert_eq!(answer.err().as_deref(), Some("boom"));
        let second = tokio::time::timeout(Duration::from_millis(20), next_answer(&mut pending)).await;
        assert!(second.is_err(), "an answer is not a stream");
    }

    /// A task that dies before it answers must not leave the row counting: the wait ends with a failure
    /// the tab can show.
    #[tokio::test]
    async fn a_connection_that_stops_says_so() {
        let (pending, tx) = pending();
        let mut pending = Some(pending);
        drop(tx);
        let answer = next_answer(&mut pending).await;
        assert!(answer.is_err(), "a dropped sender is a failed connection");
    }

    /// No connection pending is not a wake at all: the loop must sleep on its other sources.
    #[tokio::test]
    async fn no_pending_connection_never_wakes_the_loop() {
        let mut none: Option<PendingConnection> = None;
        let wait = tokio::time::timeout(Duration::from_millis(20), next_answer(&mut none)).await;
        assert!(wait.is_err(), "an absent connection is a pending future, not an answer");
    }

    /// The hint is about the executable, so it is only attached when the host never started — a handshake
    /// problem is not something unsetting the variable fixes.
    #[test]
    fn a_spawn_failure_names_the_variable_and_anything_else_does_not() {
        let reason = "could not start the host (/nowhere/pi): No such file or directory (os error 2)";
        assert_eq!(
            failure_notice(reason, Some("/nowhere/pi")),
            "could not start the host (/nowhere/pi): No such file or directory (os error 2)\n\
             PI_TUI_HOST=/nowhere/pi is not executable; unset it to use pi on PATH"
        );
        assert_eq!(failure_notice(reason, None), reason, "no variable, no hint");
        let rejected = "the host rejected get_state";
        assert_eq!(
            failure_notice(rejected, Some("/nowhere/pi")),
            rejected,
            "a handshake failure is not about the executable"
        );
    }
}
