//! The client's own queue of messages typed while the host is busy.
//!
//! This is client state and nothing else. maki's queue was a shared object the in-process agent drained: it
//! carried an `AgentInput`, a run id and a batch key, and the loop merged a burst into one turn. pi's agent is
//! the host, so delivering a queued message is an RPC command (`prompt`, `steer`, `follow_up`) and belongs to
//! the driver ticket. Until that exists the queue holds what the user typed and shows it in the panel above
//! the input box; nothing drains it, so a message stays listed as pending rather than being drawn as if it
//! had been sent.

use std::borrow::Cow;
use std::collections::VecDeque;

use pi_providers::{ImageSource, ThinkingConfig};

use super::{Action, App, Status};
use crate::components::input::Submission;
use crate::components::queue_panel::QueueEntry;
use crate::theme;

pub(crate) const EMPTY_PROMPT_ERR: &str = "prompt is empty";
const NO_QUEUE_MSG: &str = "No queued messages to restore";

pub(crate) enum SubmitOutcome {
    Queued,
    Rejected(&'static str),
}

/// One message waiting for the host.
#[derive(Debug, Clone, Default)]
pub(crate) struct QueuedMessage {
    pub(crate) text: String,
    pub(crate) images: Vec<ImageSource>,
    /// Already written to the host as a `steer`/`follow_up`, and waiting there. It stays in the panel (it is
    /// pending on the host, which is true) until the host's `queue_update` reports it consumed — or until
    /// the client takes it back, which is the one case that also has to send `clear_queue`.
    pub(crate) delivered: bool,
    /// The thinking level the message is queued with. pi takes it per session rather than per prompt, so
    /// the driver applies it with `set_thinking_level` before it delivers.
    pub(crate) thinking: ThinkingConfig,
}

impl From<Submission> for QueuedMessage {
    fn from(sub: Submission) -> Self {
        Self {
            text: sub.text,
            images: sub.images,
            thinking: ThinkingConfig::default(),
            delivered: false,
        }
    }
}

impl QueuedMessage {
    fn as_entry(&self) -> QueueEntry<'static> {
        QueueEntry {
            text: Cow::Owned(self.text.clone()),
            color: theme::current().foreground,
        }
    }
}

/// The queue and which of its rows the keyboard is on.
#[derive(Default)]
pub(crate) struct MessageQueue {
    entries: VecDeque<QueuedMessage>,
    focus: Option<usize>,
}

impl MessageQueue {
    fn push(&mut self, msg: QueuedMessage) {
        self.entries.push_back(msg);
    }

    pub(crate) fn front(&self) -> Option<&QueuedMessage> {
        self.entries.front()
    }

    pub(crate) fn front_text(&self) -> Option<&str> {
        self.entries.front().map(|msg| msg.text.as_str())
    }

    fn mark_front_delivered(&mut self) {
        if let Some(front) = self.entries.front_mut() {
            front.delivered = true;
        }
    }

    pub(crate) fn pop_front(&mut self) -> Option<QueuedMessage> {
        let popped = self.entries.pop_front();
        self.clamp_focus();
        popped
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Removes the row at {index}, and answers whether the host still holds it: the delivery pass sends
    /// only the front and waits for it, so a delivered entry is always the front, and deleting that row
    /// without withdrawing it would send the message the user just deleted.
    pub(crate) fn remove(&mut self, index: usize) -> bool {
        let Some(removed) = self.entries.remove(index) else {
            return false;
        };
        self.clamp_focus();
        removed.delivered
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.focus = None;
    }

    /// Every message still waiting, front first, and the queue emptied. `<alt+up>` puts them back in the
    /// composer, so the caller is the one that decides what a taken message becomes.
    fn take_all(&mut self) -> Vec<QueuedMessage> {
        self.focus = None;
        self.entries.drain(..).collect()
    }

    pub(crate) fn focus(&self) -> Option<usize> {
        self.focus
    }

    pub(crate) fn set_focus(&mut self) {
        self.set_focus_at(0);
    }

    pub(crate) fn unfocus(&mut self) {
        self.focus = None;
    }

    pub(crate) fn move_focus_up(&mut self) {
        if let Some(sel) = self.focus
            && sel > 0
        {
            self.focus = Some(sel - 1);
        }
    }

    pub(crate) fn move_focus_down(&mut self) {
        if let Some(sel) = self.focus
            && sel + 1 < self.len()
        {
            self.focus = Some(sel + 1);
        }
    }

    pub(crate) fn remove_focused(&mut self) -> bool {
        match self.focus {
            Some(sel) => self.remove(sel),
            None => false,
        }
    }

    pub(crate) fn panel_len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn panel_entries(&self) -> Vec<QueueEntry<'static>> {
        self.entries.iter().map(QueuedMessage::as_entry).collect()
    }

    pub(crate) fn text_messages(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|msg| msg.text.clone())
            .collect()
    }

    fn set_focus_at(&mut self, index: usize) {
        if index < self.len() {
            self.focus = Some(index);
        }
    }

    fn clamp_focus(&mut self) {
        let len = self.len();
        self.focus = match self.focus {
            Some(_) if len == 0 => None,
            Some(sel) if sel >= len => Some(len - 1),
            other => other,
        };
    }
}

impl App {
    /// The one queue-or-reject decision, shared by the keyboard and the slash-command paths so they cannot
    /// drift. Expects raw text: interpretation (slash commands, `exit`, `!`) is the caller's job, or skipped
    /// on purpose.
    pub(crate) fn submit_prompt(&mut self, mut msg: QueuedMessage) -> SubmitOutcome {
        if msg.text.trim().is_empty() && msg.images.is_empty() {
            return SubmitOutcome::Rejected(EMPTY_PROMPT_ERR);
        }
        // Stamped here rather than at every construction site, so a message queued through any path carries
        // the level the tab is on when the user sent it.
        msg.thinking = self.state.thinking;
        self.queue.push(msg);
        SubmitOutcome::Queued
    }

    /// Keyboard path: nobody is around to receive an `Err`, so a rejection flashes on screen instead.
    pub(super) fn submit_or_queue(&mut self, msg: QueuedMessage) -> Vec<Action> {
        match self.submit_prompt(msg) {
            SubmitOutcome::Queued => vec![],
            SubmitOutcome::Rejected(e) => {
                self.flash(e.into());
                vec![]
            }
        }
    }

    /// The panel above the input shows the queue of the chat in front. Only the main chat has one: a task tab
    /// restored from a stored session is a transcript, and pi's subagents report to their own tab.
    pub(super) fn active_queue_len(&self) -> usize {
        if self.is_main_chat() {
            self.queue.panel_len()
        } else {
            0
        }
    }

    pub(super) fn active_queue_entries(&self) -> Vec<QueueEntry<'static>> {
        if self.is_main_chat() {
            self.queue.panel_entries()
        } else {
            Vec::new()
        }
    }

    /// Ctrl+Q: the front of the panel leaves, and the `bool` says the host still holds it, see
    /// [`MessageQueue::remove`].
    pub(super) fn pop_active_queue(&mut self) -> bool {
        if self.is_main_chat() {
            self.queue.remove(0)
        } else {
            false
        }
    }

    /// The host took the front of its queue: time to draw the bubble. `QueueItemConsumed` is that
    /// acknowledgement, so the entry leaves here and the transcript takes over. A restored queue item starts
    /// a run without the client drawing anything, and this is where the app learns the host is busy.
    pub(super) fn on_queue_item_consumed(&mut self, text: String, images: Vec<ImageSource>) {
        self.status = Status::Streaming;
        // The host reports the message it took. A front that is not it was queued by someone else (an
        // extension's `prompt`), so it is drawn without taking the user's own pending entry with it.
        if self.queue.front_text() == Some(text.as_str()) {
            self.queue.pop_front();
        }
        // The transcript gains its first user row here, so this is where a session gets its name.
        self.name_session_from_first_prompt(&text);
        self.main_chat().show_user_message(text, images);
    }

    /// `<alt+up>`, pi's `app.message.dequeue`: every message still waiting goes back into the composer,
    /// in the order it would have been delivered, in front of what is already typed there.
    ///
    /// A message the host already holds (it was delivered as a queued `steer`) is withdrawn with
    /// `clear_queue`, or the same text would arrive twice: once from the host's queue, once from the
    /// composer. The client's own copies are the only ones with the images, so they go back too.
    pub(crate) fn restore_queue_to_editor(&mut self) -> Vec<Action> {
        let waiting = self.queue.take_all();
        if waiting.is_empty() {
            self.flash(NO_QUEUE_MSG.into());
            return Vec::new();
        }
        let count = waiting.len();
        let delivered = waiting.iter().any(|msg| msg.delivered);
        let queued = waiting
            .iter()
            .map(|msg| msg.text.as_str())
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let typed = self.input_box.draft_text();
        let combined = [queued, typed]
            .into_iter()
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        self.input_box.set_input(&combined);
        self.input_box.buffer.move_to_end();
        for msg in waiting {
            for image in msg.images {
                self.input_box.attach_image(image);
            }
        }
        let plural = if count == 1 { "" } else { "s" };
        self.flash(format!("Restored {count} queued message{plural} to editor"));
        if delivered {
            vec![Action::ClearQueue]
        } else {
            Vec::new()
        }
    }

    /// The front of the client's queue, for the driver's delivery pass.
    pub(crate) fn queued_prompt(&self) -> Option<&QueuedMessage> {
        self.queue.front()
    }

    /// The host already holds this message (it queued a `steer`), so the panel keeps showing it as pending
    /// and the next pass must not send it twice.
    pub(crate) fn mark_queued_prompt_delivered(&mut self) {
        self.queue.mark_front_delivered();
    }

    /// The host started a run from the front of the queue: pi takes a `prompt` straight into a turn, so no
    /// `queue_update` ever announces it. The row leaves the panel and the transcript takes over, exactly as
    /// [`Self::on_queue_item_consumed`] does for a queued message.
    pub(crate) fn on_queued_prompt_started(&mut self) -> Option<QueuedMessage> {
        let msg = self.queue.pop_front()?;
        self.status = Status::Streaming;
        // The other path that draws the user's own row, so the other place a session can be named.
        self.name_session_from_first_prompt(&msg.text);
        self.main_chat()
            .show_user_message(msg.text.clone(), msg.images.clone());
        Some(msg)
    }

    /// A message the client itself produces for the host: the digest of a `!` command's output, which the
    /// model answers for on the next turn. It takes the path a typed message takes, so a client with no
    /// driver yet keeps it visible as pending instead of claiming it was sent.
    pub(crate) fn queue_host_message(&mut self, text: String) {
        let thinking = self.state.thinking;
        self.queue.push(QueuedMessage {
            text,
            thinking,
            ..QueuedMessage::default()
        });
    }

    /// Push restored queue items on load. The queue is the only place a pending message lives now, so a
    /// restored one has to land here or the user's unsent text disappears with the session swap.
    pub(crate) fn flush_restored_queue(&mut self) {
        // The live queue owns the text from here on, so the recovery snapshot must stop overriding it on save.
        self.recoverable_queue.clear();
        let thinking = self.state.thinking;
        for text in self.state.session.meta.queued_messages.clone() {
            self.queue.push(QueuedMessage {
                text,
                images: Vec::new(),
                thinking,
                delivered: false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench_support::app;
    use pi_storage::StateDir;
    use pi_storage::sessions::title_from;

    const PROMPT: &str = "wire the picker rows";
    const LATER: &str = "and then say what it is called";

    fn app_in(dir: &tempfile::TempDir) -> App {
        app(StateDir::from_path(dir.path().to_path_buf()))
    }

    /// The row the transcript draws the user's message in is the one that names the session, and nothing
    /// renames it afterwards: this is what makes the picker's rows distinguishable at all.
    #[tokio::test]
    async fn the_first_prompt_names_the_session_and_a_second_leaves_it_alone() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app_in(&dir);
        assert_eq!(app.state.session.title, title_from(None), "a fresh session is unnamed");

        app.submit_prompt(QueuedMessage {
            text: PROMPT.into(),
            ..QueuedMessage::default()
        });
        let started = app.on_queued_prompt_started().expect("the queued prompt");
        assert_eq!(started.text, PROMPT);
        assert_eq!(app.state.session.title, PROMPT);

        app.on_queue_item_consumed(LATER.into(), Vec::new());
        assert_eq!(app.state.session.title, PROMPT, "a later message keeps the name");
    }

    /// A message the *host* reports (an extension's own `prompt`) takes the same path, so a session whose
    /// first turn was an extension's is named by it rather than left at the default.
    #[tokio::test]
    async fn a_taken_message_names_the_session_too() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app_in(&dir);

        app.on_queue_item_consumed(PROMPT.into(), Vec::new());

        assert_eq!(app.state.session.title, PROMPT);
    }

    /// `<alt+up>` is a withdraw, not a second send: the waiting text comes back to the composer, in
    /// delivery order and in front of what the user had typed, and the message the host already holds is
    /// dropped with `clear_queue` so the same text cannot reach the model twice.
    #[tokio::test]
    async fn restoring_the_queue_moves_it_to_the_composer_and_withdraws_a_delivered_steer() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app_in(&dir);

        app.submit_prompt(QueuedMessage {
            text: PROMPT.into(),
            ..QueuedMessage::default()
        });
        app.mark_queued_prompt_delivered();
        app.submit_prompt(QueuedMessage {
            text: LATER.into(),
            ..QueuedMessage::default()
        });
        app.input_box.set_input(LATER);

        let actions = app.restore_queue_to_editor();

        assert_eq!(
            app.input_box.buffer.value(),
            format!("{PROMPT}\n\n{LATER}\n\n{LATER}"),
            "the queue, then the draft it was typed over"
        );
        assert!(app.queue.is_empty(), "the panel must not keep the original too");
        assert!(
            matches!(actions.as_slice(), [Action::ClearQueue]),
            "the host holds the steer, so it is told to drop it"
        );
        assert_eq!(
            app.status_bar.flash_text(),
            Some("Restored 2 queued messages to editor")
        );
    }

    /// An idle tab's queue is the client's alone, so nothing has to be withdrawn on the host.
    #[tokio::test]
    async fn restoring_an_undelivered_queue_asks_the_host_for_nothing() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app_in(&dir);

        app.submit_prompt(QueuedMessage {
            text: PROMPT.into(),
            ..QueuedMessage::default()
        });

        let actions = app.restore_queue_to_editor();

        assert_eq!(app.input_box.buffer.value(), PROMPT);
        assert!(app.queue.is_empty());
        assert!(actions.is_empty(), "the host never held it");
    }

    /// pi's own answer to the gesture, and the one thing it must not do: write the typed draft away.
    #[tokio::test]
    async fn restoring_nothing_leaves_the_composer_and_says_so() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app_in(&dir);
        app.input_box.set_input(LATER);

        let actions = app.restore_queue_to_editor();

        assert_eq!(app.input_box.buffer.value(), LATER, "the draft is untouched");
        assert!(actions.is_empty());
    }
}
