//! Cooperative cancellation with parent-to-child propagation.
//!
//! `CancelTrigger` fires on Drop, so cleanup happens even if the trigger is
//! forgotten. `cancelled()` uses a double-check around the `Notified` future to
//! close the TOCTOU window between flag read and registration, which is what
//! makes it usable as a branch of a `tokio::select!`. A parent holds its
//! children weakly and fires them itself, so propagation needs no background
//! task and a dropped child leaves nothing behind.
//!
//! Carried from `maki-agent/src/cancel.rs` at maki `cdef2f59` (MIT,
//! (c) Tony Solomonik). This is the client's own esc: the run in flight holds a
//! token (the client's `agent::run_cancels` keeps one trigger per run) and
//! everything the run awaits selects on `cancelled()`, while [`CancelMap`] is
//! how one esc on a subagent tool call reaches every session that call opened,
//! even the ones opened after the cancel landed. What went with maki's agent
//! loop is the handle form of a registration (`CancelHandle`, which let a live
//! session own its trigger and be moved to the background) and `revive`, which
//! existed so a reloaded plugin's next task was not born cancelled; neither has
//! a counterpart once the trigger belongs to a run.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use tokio::sync::Notify;

#[derive(Default)]
struct Shared {
    cancelled: AtomicBool,
    event: Notify,
    children: Mutex<Vec<Weak<Shared>>>,
}

impl Shared {
    fn fire(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.event.notify_waiters();
        let children = std::mem::take(&mut *self.children());
        for child in children.iter().filter_map(Weak::upgrade) {
            child.fire();
        }
    }

    fn children(&self) -> MutexGuard<'_, Vec<Weak<Shared>>> {
        self.children.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Clone)]
pub struct CancelToken(Arc<Shared>);

pub struct CancelTrigger(Arc<Shared>);

impl CancelToken {
    pub fn new() -> (CancelTrigger, Self) {
        let shared = Arc::<Shared>::default();
        (CancelTrigger(Arc::clone(&shared)), Self(shared))
    }

    /// A token nothing fires until somebody [`adopt`](Self::adopt)s it, or
    /// until a caller fires the trigger it came from.
    pub fn none() -> Self {
        Self(Arc::default())
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }

    /// {future} to completion, or `Err("cancelled")` the moment this token
    /// fires. The check up front keeps a token that already fired from polling
    /// {future} once.
    pub async fn race<T>(&self, future: impl Future<Output = T>) -> Result<T, String> {
        if self.is_cancelled() {
            return Err("cancelled".into());
        }
        tokio::select! {
            output = future => Ok(output),
            () = self.cancelled() => Err("cancelled".into()),
        }
    }

    /// Resolves once this token, or any parent that adopted it, has fired.
    pub async fn cancelled(&self) {
        loop {
            if self.is_cancelled() {
                return;
            }
            let notified = self.0.event.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }

    pub fn child(&self) -> (CancelTrigger, Self) {
        let (child_trigger, child_token) = Self::new();
        self.adopt(&child_token);
        (child_trigger, child_token)
    }

    /// A child with no trigger of its own: only a parent fires it.
    pub fn follower(&self) -> Self {
        let token = Self::none();
        self.adopt(&token);
        token
    }

    /// Makes {child} fire with this token, as well as with whatever already
    /// fires it.
    ///
    /// The flag is checked under the children lock, and `fire` raises the
    /// flag before it takes that lock. So a child linked while the parent is
    /// firing is either in the list `fire` drains or sees the flag here.
    pub fn adopt(&self, child: &CancelToken) {
        let mut children = self.0.children();
        if self.is_cancelled() {
            child.0.fire();
        } else {
            children.retain(|child| child.strong_count() > 0);
            children.push(Arc::downgrade(&child.0));
        }
    }

    /// Removes this token from {parent}'s children, so {parent} firing no
    /// longer reaches it. Mirrors [`adopt`](Self::adopt): under a parent that
    /// already fired, this token is fired here, so it never escapes a cancel
    /// that `fire` has not drained yet.
    pub fn unlink(&self, parent: &CancelToken) {
        let mut children = parent.0.children();
        if parent.is_cancelled() {
            self.0.fire();
            return;
        }
        let own = Arc::as_ptr(&self.0);
        children.retain(|child| child.strong_count() > 0 && child.as_ptr() != own);
    }
}

impl CancelTrigger {
    pub fn cancel(self) {
        self.0.fire();
    }

    /// Whether dropping this trigger is what fires {token}. A registry keeps
    /// the triggers and hands out the tokens, so this is how an owner finds its
    /// own row again without an id that somebody else could reuse.
    pub fn fires(&self, token: &CancelToken) -> bool {
        Arc::ptr_eq(&self.0, &token.0)
    }

    /// True once this trigger or a parent of its token fired.
    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }

    pub fn token(&self) -> CancelToken {
        CancelToken(Arc::clone(&self.0))
    }
}

impl Drop for CancelTrigger {
    fn drop(&mut self) {
        self.0.fire();
    }
}

/// Names one registration inside a key's list so its owner can retire it
/// without disturbing the others registered under the same key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CancelSlot(u64);

#[derive(Default)]
struct Entry {
    registrations: Vec<(CancelSlot, CancelTrigger)>,
    cancelled: bool,
}

/// Triggers grouped under an id a user can name and stop from the outside. One
/// subagent tool call can open several sessions under a single `tool_use_id`,
/// and cancelling that id has to reach all of them, even the ones opened after
/// the cancel.
///
/// So the mark lives on the id until [`cancel_all`](Self::cancel_all) drains
/// the whole map. Clearing it when the last sibling retires would lose the
/// cancels that land while the id sits empty, which it does before the first
/// session registers and again between two sessions one tool call opens back to
/// back.
pub struct CancelMap<K> {
    entries: Mutex<HashMap<K, Entry>>,
    next_slot: AtomicU64,
}

impl<K: Eq + std::hash::Hash> Default for CancelMap<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Eq + std::hash::Hash> CancelMap<K> {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            next_slot: AtomicU64::new(0),
        }
    }

    /// Registers {trigger} under {id}, alongside any already there, and
    /// returns the slot to hand back to [`retire`](Self::retire).
    pub fn insert(&self, id: K, trigger: CancelTrigger) -> CancelSlot {
        let mut map = self.lock();
        let slot = CancelSlot(self.next_slot.fetch_add(1, Ordering::Relaxed));
        let entry = map.entry(id).or_default();
        if entry.cancelled {
            trigger.cancel();
        } else {
            entry.registrations.push((slot, trigger));
        }
        slot
    }

    /// Retires one registration. Dropping its trigger fires it, which is what
    /// retiring means here; the siblings and the id's cancelled mark stay.
    pub fn retire(&self, id: &K, slot: CancelSlot) {
        let mut map = self.lock();
        let Some(entry) = map.get_mut(id) else {
            return;
        };
        entry
            .registrations
            .retain(|&(registered, _)| registered != slot);
    }

    /// Cancels every registration under {id} and marks the id, so a session
    /// registering under it later is born cancelled too.
    pub fn cancel(&self, id: K) {
        let mut map = self.lock();
        let entry = map.entry(id).or_default();
        entry.cancelled = true;
        for (_, trigger) in entry.registrations.drain(..) {
            trigger.cancel();
        }
    }

    /// The run that owned these is over: stop every trigger and drop the marks,
    /// so no cancel of this run leaks into the next one.
    pub fn cancel_all(&self) {
        self.lock().clear();
    }

    #[cfg(test)]
    fn has_key(&self, id: &K) -> bool {
        self.lock().contains_key(id)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<K, Entry>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn trigger_wakes_token() {
        block_on(async {
            let (trigger, token) = CancelToken::new();
            assert!(!token.is_cancelled());
            trigger.cancel();
            token.cancelled().await;
            assert!(token.is_cancelled());
        });
    }

    #[test]
    fn child_cancelled_by_parent() {
        block_on(async {
            let (parent_trigger, parent_token) = CancelToken::new();
            let (_child_trigger, child_token) = parent_token.child();
            parent_trigger.cancel();
            child_token.cancelled().await;
            assert!(child_token.is_cancelled());
        });
    }

    #[test]
    fn child_cancelled_by_own_trigger() {
        block_on(async {
            let (_parent_trigger, parent_token) = CancelToken::new();
            let (child_trigger, child_token) = parent_token.child();
            child_trigger.cancel();
            child_token.cancelled().await;
            assert!(child_token.is_cancelled());
            assert!(!parent_token.is_cancelled());
        });
    }

    #[test]
    fn child_of_cancelled_parent_is_born_cancelled() {
        let (trigger, parent) = CancelToken::new();
        trigger.cancel();
        let (_child_trigger, child) = parent.child();
        assert!(child.is_cancelled());
    }

    #[test]
    fn a_follower_moved_to_another_parent_fires_only_with_it() {
        let (first_trigger, first) = CancelToken::new();
        let (second_trigger, second) = CancelToken::new();
        let follower = first.follower();
        second.adopt(&follower);
        follower.unlink(&first);

        first_trigger.cancel();
        assert!(!follower.is_cancelled());
        second_trigger.cancel();
        assert!(follower.is_cancelled());
    }

    #[test]
    fn dropped_child_leaves_nothing_behind() {
        let parent = CancelToken::none();
        let (trigger, child) = parent.child();
        let child_state = Arc::downgrade(&child.0);
        drop((trigger, child));
        assert_eq!(child_state.strong_count(), 0);

        let _live = parent.child();
        assert_eq!(parent.0.children().len(), 1);
        assert!(!parent.is_cancelled());
    }

    #[test]
    fn grandchild_cancelled_by_root() {
        block_on(async {
            let (root_trigger, root) = CancelToken::new();
            let (_child_trigger, child) = root.child();
            let (_grandchild_trigger, grandchild) = child.child();
            root_trigger.cancel();
            grandchild.cancelled().await;
            assert!(child.is_cancelled());
        });
    }

    #[test]
    fn drop_trigger_also_cancels() {
        block_on(async {
            let (trigger, token) = CancelToken::new();
            drop(trigger);
            token.cancelled().await;
            assert!(token.is_cancelled());
        });
    }

    #[test]
    fn race_returns_value_when_not_cancelled() {
        block_on(async {
            let (_trigger, token) = CancelToken::new();
            let result = token.race(async { 42 }).await;
            assert_eq!(result.unwrap(), 42);
        });
    }

    #[test]
    fn race_returns_error_when_already_cancelled() {
        block_on(async {
            let (trigger, token) = CancelToken::new();
            trigger.cancel();
            let result = token.race(std::future::pending::<()>()).await;
            assert!(result.unwrap_err().contains("cancelled"));
        });
    }

    #[test]
    fn race_interrupted_by_concurrent_cancel() {
        block_on(async {
            let (trigger, token) = CancelToken::new();
            tokio::spawn(async move { trigger.cancel() });
            let result = token.race(std::future::pending::<()>()).await;
            assert!(result.is_err());
        });
    }

    #[test]
    fn trigger_identity_tells_registrations_apart() {
        let (trigger, token) = CancelToken::new();
        let (_other_trigger, other_token) = CancelToken::new();
        assert!(trigger.fires(&token));
        assert!(!trigger.fires(&other_token));
    }

    #[test]
    fn unlink_stops_propagation_and_leaves_siblings_alone() {
        let (parent_trigger, parent) = CancelToken::new();
        let (_unlinked_trigger, unlinked) = parent.child();
        let (_grandchild_trigger, grandchild) = unlinked.child();
        let (_sibling_trigger, sibling) = parent.child();

        unlinked.unlink(&parent);
        assert_eq!(parent.0.children().len(), 1, "only the sibling is left");

        parent_trigger.cancel();
        assert!(sibling.is_cancelled());
        assert!(!unlinked.is_cancelled());
        assert!(!grandchild.is_cancelled());
    }

    /// `drained = true` is an unlink after `fire` ran; `false` is the window
    /// inside `fire` between raising the flag and draining the children, where
    /// the unlink must not slip the child out.
    fn unlink_under_a_cancelled_parent(drained: bool) {
        let (parent_trigger, parent) = CancelToken::new();
        let (_child_trigger, child) = parent.child();
        if drained {
            parent_trigger.cancel();
        } else {
            parent.0.cancelled.store(true, Ordering::Release);
        }

        child.unlink(&parent);
        assert!(child.is_cancelled());
    }

    #[test]
    fn unlink_after_the_parent_fired_cancels_the_child() {
        unlink_under_a_cancelled_parent(true);
    }

    #[test]
    fn unlink_while_the_parent_fires_cancels_the_child() {
        unlink_under_a_cancelled_parent(false);
    }

    const KEY: &str = "x";
    const OTHER_KEY: &str = "y";
    const LOST_CANCEL: &str = "the cancel left no mark for the session after it";

    fn key() -> String {
        KEY.to_owned()
    }

    /// What the id looks like when the cancel lands.
    enum Shape {
        /// Nothing registered yet, so the cancel and the first session race.
        Empty,
        Occupied,
        /// One session retired and the next has yet to register, the gap a tool
        /// call leaves between two it opens back to back.
        Hole,
    }

    /// Whatever shape the id is in, the cancel has to reach the sessions the
    /// tool call has not opened yet. Losing it left the next session running
    /// with its pane already marked cancelled.
    fn cancel_catches_the_session_that_registers_after_it(shape: Shape) {
        let map: CancelMap<String> = CancelMap::new();
        let (earlier, _token) = CancelToken::new();
        match shape {
            Shape::Empty => {}
            Shape::Occupied => {
                map.insert(key(), earlier);
            }
            Shape::Hole => {
                let slot = map.insert(key(), earlier);
                map.retire(&key(), slot);
            }
        }

        map.cancel(key());

        let (trigger, token) = CancelToken::new();
        map.insert(key(), trigger);
        assert!(token.is_cancelled(), "{LOST_CANCEL}");
    }

    #[test]
    fn cancel_beats_the_first_session() {
        cancel_catches_the_session_that_registers_after_it(Shape::Empty);
    }

    #[test]
    fn cancel_reaches_a_sibling_still_running() {
        cancel_catches_the_session_that_registers_after_it(Shape::Occupied);
    }

    #[test]
    fn cancel_survives_the_gap_between_two_sessions_of_one_tool_call() {
        cancel_catches_the_session_that_registers_after_it(Shape::Hole);
    }

    #[test]
    fn cancel_map_cancel_all_stops_everything_and_forgets_the_marks() {
        let map = CancelMap::new();
        let (t1, tok1) = CancelToken::new();
        let (t2, tok2) = CancelToken::new();
        map.insert(key(), t1);
        map.insert(OTHER_KEY.to_owned(), t2);
        map.cancel(key());

        map.cancel_all();
        assert!(tok1.is_cancelled());
        assert!(tok2.is_cancelled());
        assert!(!map.has_key(&key()));

        let (trigger, token) = CancelToken::new();
        map.insert(key(), trigger);
        assert!(!token.is_cancelled());
    }

    /// One tool call can open several subagents. They used to evict each
    /// other, so the first died the moment the second registered.
    #[test]
    fn cancel_map_keeps_siblings_under_one_key() {
        let map = CancelMap::new();
        let (t1, tok1) = CancelToken::new();
        let (t2, tok2) = CancelToken::new();
        map.insert(key(), t1);
        map.insert(key(), t2);
        assert!(!tok1.is_cancelled(), "a sibling must not evict the first");
        assert!(!tok2.is_cancelled());

        map.cancel(key());
        assert!(tok1.is_cancelled(), "cancelling the key stops them all");
        assert!(tok2.is_cancelled());
    }

    #[test]
    fn cancel_map_retire_leaves_siblings_running() {
        let map = CancelMap::new();
        let (t1, tok1) = CancelToken::new();
        let (t2, tok2) = CancelToken::new();
        let slot1 = map.insert(key(), t1);
        map.insert(key(), t2);

        map.retire(&key(), slot1);
        assert!(tok1.is_cancelled(), "retiring drops that trigger");
        assert!(!tok2.is_cancelled(), "the sibling keeps running");

        map.cancel(key());
        assert!(tok2.is_cancelled());
    }

    #[test]
    fn dropping_the_map_fires_what_it_owned() {
        let map: CancelMap<String> = CancelMap::new();
        let (trigger, token) = CancelToken::new();
        map.insert(key(), trigger);
        drop(map);
        assert!(token.is_cancelled(), "the map owned the only trigger");
    }
}
