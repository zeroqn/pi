use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use crate::app::tasks::{TaskClock, TaskOutcome};
use crate::components::session_rows::{Sources, epoch_now, merge_rows};
use crate::chat::{Chat, DONE_TEXT, history_to_display};
use crate::components::fork_picker::ForkEntry;
use crate::components::Action;
use crate::components::extension_widgets::ExtensionWidgets;
use pi_providers::{Model, RequestOptions, TokenUsage};
use pi_storage::id::MakiId;
use pi_storage::pi_sessions;
use pi_storage::sessions::{
    SESSIONS_DIR, SessionMeta, StoredSubagent, first_user_text_head, jsonl_path, scan_sessions,
    title_from,
};

use crate::{AppSession, OpenSession};

use super::session_state::SessionState;
use super::{App, MAIN_CHAT, Status};

/// The shortest gap between two writes that carry only UI state.
const SOFT_SAVE_DELAY: Duration = Duration::from_millis(1000);

pub(super) const FORK_TITLE_PREFIX: &str = "fork of ";
/// How much of a file `first_user_text_head` may read. The first prompt is the first record after the
/// header in every file this writer produces, so this is generous by an order of magnitude.
const FIRST_PROMPT_HEAD: usize = 64 * 1024;

/// What `App::checkpoint` last handed to the writer: which session, how far
/// along it was, and when. The id is part of it because a session swapped into
/// the tab starts its revisions back at zero and would otherwise look older
/// than the stamp left by the one it replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Sent {
    pub id: MakiId,
    pub revision: u64,
    pub content_revision: u64,
    pub at: Instant,
}

/// The one content check. `App::checkpoint` saves a session only when this
/// holds, and the shutdown report asks the same question, so the report and the
/// disk never disagree. A draft or a queue used to count too, and
/// every tab that had one showed up in the picker as another empty session.
pub(crate) fn session_has_content(session: &AppSession) -> bool {
    !session.messages().is_empty()
}

impl App {

    /// The event loop runs this once per frame per session. It syncs whatever
    /// the session mirrors from live state, then writes only if a mutator
    /// really changed something. No dirty flags and no per-event save calls,
    /// so there is nothing left to forget.
    pub(crate) fn checkpoint(&mut self) {
        self.checkpoint_with(SOFT_SAVE_DELAY);
    }

    /// A checkpoint for the paths that get no later frame, so a draft typed a
    /// keystroke ago still reaches disk: shutdown, and swapping the session out
    /// from under the tab.
    pub(crate) fn checkpoint_now(&mut self) {
        self.checkpoint_with(Duration::ZERO);
    }

    pub(super) fn checkpoint_with(&mut self, soft_delay: Duration) {
        self.sync_subagents();
        let meta = self.build_meta();
        let usage = self.state.token_usage;
        let session = self.state.session_mut();
        session.set_meta(meta);
        session.set_token_usage(usage);

        if !session_has_content(&self.state.session) {
            // A session with nothing in it is not written, and one that was
            // written before it emptied is removed: the picker offers files, and
            // an empty one is a row nobody can use.
            let id = self.state.session.id;
            if self.last_sent.take_if(|last| last.id == id).is_some() {
                self.storage_writer
                    .delete(id, Some(self.state.claim.clone()), |_| {});
            }
            return;
        }
        let session = &self.state.session;
        let sent = Sent {
            id: session.id,
            revision: session.revision(),
            content_revision: session.content_revision(),
            at: Instant::now(),
        };
        if let Some(last) = &self.last_sent
            && last.id == sent.id
        {
            if last.revision == sent.revision {
                return;
            }
            // Only UI state moved: a keystroke in the draft, the queue or a
            // session rule. Each one costs a meta record plus an fsync, so they
            // land at most once per `soft_delay`, which bounds what a crash
            // takes with it. Anything the agent produced skips the wait.
            if last.content_revision == sent.content_revision && last.at.elapsed() < soft_delay {
                return;
            }
        }

        self.storage_writer
            .send(Arc::clone(&self.state.session), self.state.claim.clone());
        self.last_sent = Some(sent);
    }

    /// Everything the session mirrors from live state, built field by field so
    /// a new `SessionMeta` field forces a decision here. Every frame calls it,
    /// so it stays cheap: an idle UI has an empty draft, queue and rule list,
    /// and an empty `Vec` does not allocate.
    fn build_meta(&self) -> SessionMeta {
        let state = &self.state;
        let draft = self.main_draft();
        let has_draft = !draft.is_empty();
        SessionMeta {
            // pi owns the rules and enforces them; this client has no rule engine and no `--yolo`, so the
            // two stored fields keep their empty answers rather than describing a policy nobody applies.
            session_rules: Vec::new(),
            context_size: state.context_size,
            input_draft_writers: None,
            input_draft: has_draft.then_some(draft),
            queued_messages: if self.recoverable_queue.is_empty() {
                self.queue.text_messages()
            } else {
                self.recoverable_queue.clone()
            },
            thinking: Some(state.thinking_intent().into()),
            // The client has no fast mode: pi's `get_available_models` carries no fast pricing and no
            // request flag, so the stored bit is written as off rather than remembered as a wish. `yolo` is
            // absent for the same reason: pi owns the rules and its own permission flag.
            fast: false,
            workflow: state.workflow,
            yolo: None,
            pending_background: state.session.meta.pending_background.clone(),
            host_session: state.host_session.clone(),
        }
    }

    /// Mirrors every subagent tab into the session meta. Walks `chats`, not
    /// `chat_index`: that one is a per-turn routing cache, and a finished
    /// task dropped from it must still come back on reload. Called only
    /// where the meta is read, every checkpoint, so no
    /// transition has to remember it.
    fn sync_subagents(&mut self) {
        let subagents = self
            .chats
            .iter()
            .filter_map(|chat| {
                Some(StoredSubagent {
                    tool_use_id: chat.task_id()?.to_string(),
                    name: chat.name.clone(),
                    model: chat.model_id.clone(),
                    thinking: chat.opts.map(|o| o.thinking.into()),
                    // The client has no fast mode, so no subagent ran with it; the stored flag stays false.
                    fast: false,
                    plugin: chat.plugin.clone(),
                    cost: chat.cost,
                    started_at: chat.clock.as_ref().and_then(TaskClock::started_at),
                    ended_at: chat.clock.as_ref().and_then(TaskClock::ended_at),
                })
            })
            .collect();
        self.state.session_mut().set_subagents(subagents);
    }

    pub(super) fn save_input_history(&self) {
        if let Err(e) = self.input_box.history().save() {
            tracing::warn!(error = %e, "input history save failed");
        }
    }

    /// Call only once `state.session` is final: the chats it builds are
    /// stamped with that session for life. A plugin task of that same session
    /// stays if it is still running: ending it here would leave a task shown
    /// as done that keeps streaming and that Esc can no longer reach.
    pub(super) fn reset_ui_chrome(&mut self) {
        let session = self.state.session.id;
        self.reset_ui_chrome_keeping(|chat| chat.is_live_plugin_task_of(session));
    }

    /// Extension chrome comes down when the tab *asks* for another session, never when that session
    /// lands. pi resets the same three on a switch, and the new session's `session_start` sets them
    /// again — so a clear issued after the host answered wipes the statuses the new session had just
    /// published (measured: a resumed tab's status row stayed empty, `mc:`/`zg:` never came back).
    pub(crate) fn clear_extension_chrome(&mut self) {
        self.status_bar.clear_statuses();
        self.widgets = ExtensionWidgets::new();
        self.extension_title = None;
    }

    /// [`Self::reset_ui_chrome`] that keeps every task tab {keep} accepts, as
    /// it is. The main chat always goes.
    fn reset_ui_chrome_keeping(&mut self, keep: impl Fn(&Chat) -> bool) {
        // Brings the main draft back to the box before the chats holding it go.
        self.set_active_chat(MAIN_CHAT);
        self.chats
            .retain(|chat| chat.task_id().is_some() && keep(chat));
        let main = Chat::new(
            self.state.session.id,
            None,
            "Main".into(),
            self.ui_config.clone(),
        );
        self.chats.insert(MAIN_CHAT, main);
        self.active_chat = MAIN_CHAT;
        self.chat_index.clear();
        self.deleted_tasks.clear();
        self.status = Status::Idle;
        self.clear_exit_request();
        self.queue.clear();
        self.recoverable_queue.clear();
        self.close_all_overlays();
        self.status_bar.clear_flash();
        self.last_esc = None;
        self.last_quit = None;
        self.restoring = Arc::new(AtomicBool::new(false));
        self.repaint_owed = false;
    }

    pub(crate) fn restore_display(&mut self) {
        self.restoring = Arc::new(AtomicBool::new(true));

        let display_msgs = history_to_display(
            self.state.session.messages(),
            self.state.session.tool_outputs(),
            &self.ui_config.tool_output_lines,
        );
        self.main_chat().load_messages(display_msgs);
        let cost = self.state.cost;
        let context_size = self.state.context_size;
        let main = self.main_chat();
        main.cost = cost;
        main.context_size = context_size;
        let meta = &self.state.session.meta;
        if let Some(draft) = meta.input_draft.clone() {
            self.restore_input(&draft);
        }

        // Read, not taken: the live chats below are the source `sync_subagents`
        // mirrors back, so emptying the session here would only make the next
        // checkpoint write the same list again.
        for sa in self.state.session.subagents().to_vec() {
            // A subagent reaches disk when it spawns but its transcript only
            // when it ends, so one without an entry here never got to finish:
            // leftovers from a kill mid-turn. It has nothing to show, and
            // restoring it would park a task no agent backs at the top of the
            // picker, running forever. The next checkpoint drops it for good.
            let Some(messages) = self.state.session.subagent_messages().get(&sa.tool_use_id) else {
                continue;
            };
            if self.chat_of_task(&sa.tool_use_id).is_ok() {
                continue;
            }
            let display = history_to_display(
                messages,
                self.state.session.tool_outputs(),
                &self.ui_config.tool_output_lines,
            );
            // Plugin tasks are never routed through `chat_index`.
            if sa.plugin.is_none() {
                self.chat_index
                    .insert(sa.tool_use_id.clone(), self.chats.len());
            }
            let mut chat = Chat::new(
                self.state.session.id,
                Some(&sa.tool_use_id),
                sa.name,
                self.ui_config.clone(),
            );
            chat.plugin = sa.plugin;
            chat.cost = sa.cost;
            chat.model_id = sa.model;
            chat.opts = sa.thinking.map(|thinking| RequestOptions {
                thinking: thinking.into(),
            });
            chat.load_messages(display);
            // The session file keeps the transcript but never how it ended,
            // so a reload admits that instead of guessing.
            chat.mark_finished(TaskOutcome::Unknown, DONE_TEXT);
            // After mark_finished, which would stop a still-running clock at
            // the reload instead of the task's end.
            chat.clock = TaskClock::from_unix(sa.started_at, sa.ended_at);
            self.chats.push(chat);
        }

        self.restoring
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// Resume at process start, or a stored session loaded, forked or handed
    /// over by `/reload` into a new tab: the agent was already spawned with
    /// this history, so no respawn follows and the restored queue must be
    /// flushed here.
    pub(crate) fn restore_resumed_session(&mut self) {
        self.restore_display();
        self.flush_restored_queue();
    }

    /// `/new` swaps a fresh session under this tab, `Ctrl-N` spawns a new tab
    /// that rebuilds its whole state from this meta, so both gestures keep
    /// exactly what is listed here. Written out field by field so a new
    /// `SessionMeta` field has to pick a side: settings that say how the user
    /// works ride along, anything a finished turn produced stays behind, or the
    /// new session writes over work it never did.
    pub(crate) fn blank_session(&self) -> OpenSession {
        let mut open = OpenSession::fresh(
            &self.state.model.spec(),
            &self.state.session.cwd,
            &self.storage,
        );
        open.session.meta = SessionMeta {
            thinking: Some(self.state.thinking_intent().into()),
            fast: false,
            workflow: self.state.workflow,
            session_rules: Vec::new(),
            context_size: 0,
            input_draft: None,
            input_draft_writers: None,
            queued_messages: Vec::new(),
            yolo: None,
            pending_background: Vec::new(),
            // A new session is a new conversation on the host too, so the pointer waits for the host to
            // name its file (the event loop copies it back from the driver once it has).
            host_session: None,
        };
        open
    }

    /// The tab starts a fresh session. Nothing has to be restarted behind it: the driver that will serve the
    /// new session is spawned with it, and there is no in-process agent to respawn.
    pub(super) fn reset_session(&mut self) {
        self.checkpoint_now();
        self.state.token_usage = TokenUsage::default();
        self.state.cost = None;
        self.state.context_size = 0;
        // Swapping the claim is what gives the old session back: the snapshot
        // `checkpoint_now` just queued holds its own clone until it lands.
        let OpenSession { session, claim } = self.blank_session();
        self.state.session = Arc::new(session);
        self.state.claim = claim;
        self.state.host_session = None;
        self.reset_ui_chrome();
        self.clear_extension_chrome();
        pi_otel::emit::session_started(
            pi_otel::emit::START_FRESH,
            Some(&self.state.session.id.to_string()),
        );
    }

    /// The fork picker's fork, asked of pi. Which turns exist is pi's fact, so
    /// the branch is pi's own `fork`: it cuts the conversation before the chosen
    /// prompt into a session file of its own and leaves the original as it was,
    /// which is the "fork that left it alone" this gesture promises. The event
    /// loop sends it, and the tab adopts what the new session then holds.
    pub(super) fn fork_to(&mut self, entry: ForkEntry) -> Vec<Action> {
        vec![Action::ForkOnHost {
            from_end: entry.prompt_from_end,
            prompt: entry.prompt_text,
        }]
    }

    /// The tab is pi's fork now. The prompt the fork branched from goes back into
    /// the composer, and the branch is titled after the session it left so the
    /// picker tells the two apart.
    pub(crate) fn adopt_fork(&mut self, parent_title: &str, prompt: &str) {
        self.state
            .session_mut()
            .set_title(format!("{FORK_TITLE_PREFIX}{parent_title}"));
        self.restore_input(prompt);
    }

    /// `/fork` and `Esc Esc`: the prompts pi can branch at, newest first. A row
    /// names a turn and the pick forks there, so this opens a list and decides
    /// nothing.
    pub(super) fn open_fork_picker(&mut self) -> Vec<Action> {
        match self.fork_picker.open(self.state.session.messages()) {
            Ok(()) => vec![],
            Err(msg) => {
                self.status_bar.flash(msg);
                vec![]
            }
        }
    }

    /// The first prompt names the session, and the name is the one the picker draws: storage keeps the
    /// literal default until something says otherwise, and a list where every row says "New session" is a
    /// list of sessions the user cannot tell apart. Called from the two places the transcript gains the
    /// user's own row, so it runs once per session and never over a name a fork or a load already set.
    ///
    /// The write needs no call of its own: `set_title` bumps the session's content revision, and the next
    /// `checkpoint` appends it. The host is told through `EventLoop::sync_session_titles`, the same pass
    /// that offers a renamed session's name, so both stores keep agreeing.
    pub(super) fn name_session_from_first_prompt(&mut self, text: &str) {
        self.state.session_mut().update_title_if_default(Some(text));
    }

    /// pi's rule for the text a tree navigation gives back: the composer takes a user row's own text, and
    /// only when the composer is empty — anything the user typed meanwhile wins.
    pub(crate) fn fill_composer(&mut self, text: &str) {
        if !self.input_box.draft_text().trim().is_empty() {
            return;
        }
        self.restore_input(text);
    }

    /// Puts back a draft from disk, or the prompt a fork branched from. Where the caret lands is
    /// [`InputBox::set_input`]'s to decide: at the end of the text, where pi's `setText` puts it.
    fn restore_input(&mut self, text: &str) {
        self.input_box.set_input(text);
    }

    /// `/resume` and `Ctrl-P`: one row per session, newest first — the files this client wrote, and pi's
    /// own store for this directory, which is what `pi -r` draws.
    ///
    /// The list exists because pi has no session *list* on the wire: `switch_session` takes a path, so a
    /// client lists files it can read (`results/wire-storage-models.md` §5.6). A client row costs one file
    /// read — the header and the trailing meta record — and a pi row costs two bounded windows of one, so a
    /// list of a hundred sessions is not a hundred transcripts. Everything a row cannot answer from those
    /// windows — its message count, the text a search reaches into, and the sessions other projects hold
    /// — the picker asks a background scan for (`session_scan`), so the list is drawn first.
    ///
    /// `rename` is pi's own rule: the one `-r` opens has no rename (`cli/session-picker.ts:52`), the one
    /// `/resume` opens does (`interactive-mode.ts:5988`).
    pub(crate) fn open_session_picker(&mut self, rename: bool) {
        let dir = match self.storage.ensure_subdir(SESSIONS_DIR) {
            Ok(dir) => dir,
            Err(error) => {
                self.flash(format!("cannot open the session directory: {error}"));
                return;
            }
        };
        let mut summaries = match scan_sessions(&dir) {
            Ok(summaries) => summaries,
            Err(error) => {
                self.flash(format!("cannot list sessions: {error}"));
                return;
            }
        };
        for summary in &mut summaries {
            // A file written before anything named it still carries the default in its header, so a
            // picker of such files would read "New session" for every row. The prompt that would have
            // named it is the first record after the header, so one bounded head read recovers it.
            if summary.title == title_from(None) {
                let path = jsonl_path(&dir, summary.id);
                if let Some(text) = first_user_text_head(&path, FIRST_PROMPT_HEAD) {
                    summary.title = title_from(Some(&text));
                }
            }
        }
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from(&self.state.session.cwd));
        // pi's store for this working directory, read-only: a session a `pi` process wrote has no client
        // row, and it is exactly what `pi -r` would have offered. The other projects' rows are the
        // background scan's to find.
        let pi = pi_sessions::session_dir_for(&cwd)
            .and_then(|dir| pi_sessions::scan(&dir).ok())
            .unwrap_or_default();
        let sources = Sources {
            client_dir: dir,
            current: self.state.session.id,
            current_host: self.state.host_session.as_deref().map(PathBuf::from),
            cwd,
            now: epoch_now(),
        };
        let rows = merge_rows(summaries, pi, &sources);
        let root = pi_sessions::sessions_root().unwrap_or_default();
        self.session_picker.open(rows, sources, root, rename);
    }

    /// The host's projected conversation, into the tab's own session.
    ///
    /// The host is the authority on the conversation, and this session is its mirror: the client's log
    /// keeps it so a resume paints in milliseconds instead of waiting for the handshake, and every later
    /// answer replaces what the mirror says. A copy the host's list continues is extended by an append —
    /// the live case, one row at a time — and anything else is replaced, which is what a switch under the
    /// tab, a compaction, or a log written by an older build looks like.
    ///
    /// Returns whether the session changed, so a caller that also redraws knows there is something to draw.
    pub(crate) fn mirror_host_transcript(&mut self, messages: &[pi_providers::Message]) -> bool {
        if messages.is_empty() {
            return false;
        }
        let (len, continued) = {
            let current = self.state.session.messages();
            (current.len(), messages.starts_with(current))
        };
        if continued {
            if len == messages.len() {
                return false;
            }
            for message in &messages[len..] {
                self.state.session_mut().push_message(message.clone());
            }
        } else {
            self.state.session_mut().replace_messages(messages.to_vec());
        }
        // The screen takes the mirror when the tab is idle, which a retry's own end is what makes it.
        self.repaint_owed = true;
        true
    }

    /// Whether the screen owes a repaint from the mirror, taken once it does: a transcript that moved
    /// while the tab was busy waits for idle.
    ///
    /// Rebuilding a streaming tab would take the bubble in progress with it, so that repaint used to be
    /// dropped instead of deferred — and a tab that went busy again before the next frame never caught
    /// up. A retry is the case that matters: the attempt that died is withheld from the mirror while the
    /// tab reads its error, and the retry's own end is the moment the transcript can be taken whole.
    pub(crate) fn take_owed_repaint(&mut self) -> bool {
        if !self.repaint_owed || self.status != Status::Idle {
            return false;
        }
        self.repaint_owed = false;
        self.repaint_transcript();
        true
    }

    /// The main chat redrawn from the tab's transcript, in the order and shape a load draws it.
    pub(crate) fn repaint_transcript(&mut self) {
        let display = history_to_display(
            self.state.session.messages(),
            self.state.session.tool_outputs(),
            &self.ui_config.tool_output_lines,
        );
        self.main_chat().load_messages(display);
    }

    /// The host's conversation onto a tab that was already on screen: a connect's `get_messages`, and the
    /// picker's pi row. Deliberately *not* `restore_display`, which also restores a stored draft over the
    /// composer — the user may have typed while the host booted, and losing that to a connect would be
    /// worse than the wait it was typed in.
    pub(crate) fn adopt_host_history(&mut self, messages: &[pi_providers::Message]) {
        if self.mirror_host_transcript(messages) {
            // A connect takes the topic whole whichever the status says: it is the tab's transcript.
            self.repaint_transcript();
            self.repaint_owed = false;
        }
    }

    /// The session the tab shows is swapped for {open}; the stored spec decides the model unless the
    /// catalogue names it, so `model` is only a fallback for a spec nothing lists yet.
    /// The picker's Ctrl+R on the session this tab holds: the title is part of the session, and the frame's
    /// own sync writes it because `set_title` touches the revision.
    pub(crate) fn rename(&mut self, name: &str) {
        self.state.session_mut().set_title(name.to_string());
    }

    pub(crate) fn apply_loaded_session(&mut self, open: OpenSession, model: &Model) {
        self.checkpoint_now();
        self.state = SessionState::from_session(open, model);
        self.reset_ui_chrome();
        self.restore_display();
    }
}

#[cfg(test)]
mod tests {
    use pi_providers::{ContentBlock, Message};
    use pi_storage::StateDir;

    use super::*;
    use crate::bench_support::app;

    /// A title no fixture session starts with, so a rename that did nothing fails.
    const NEW_NAME: &str = "a renamed session";

    fn said(text: &str) -> Message {
        Message::user(text.into())
    }

    fn answered(text: &str) -> Message {
        Message::assistant(vec![ContentBlock::Text { text: text.into() }])
    }

    fn mirror(app: &App) -> &[Message] {
        app.state.session.messages()
    }

    /// The host's projection is the conversation and the tab's session is its mirror: a projection the
    /// mirror continues is appended (which keeps the client's log a log, one row per message), and anything
    /// else is taken whole, so a resume, a switch or a compaction cannot leave the tab on a transcript the
    /// host does not have.
    #[tokio::test]
    async fn a_host_transcript_extends_the_mirror_and_replaces_a_diverged_one() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));

        assert!(
            app.mirror_host_transcript(&[said("one")]),
            "an empty tab takes the projection"
        );
        assert_eq!(mirror(&app), [said("one")]);
        assert!(
            !app.mirror_host_transcript(&[said("one")]),
            "the same projection is no change at all"
        );

        let grown = [said("one"), answered("two")];
        assert!(app.mirror_host_transcript(&grown), "a continued transcript appends");
        assert_eq!(mirror(&app), grown);

        let rewritten = [said("zero"), answered("one")];
        assert!(
            app.mirror_host_transcript(&rewritten),
            "a transcript the mirror does not continue replaces it"
        );
        assert_eq!(mirror(&app), rewritten);

        assert!(
            !app.mirror_host_transcript(&[]),
            "a host with no conversation leaves the tab's transcript alone"
        );
        assert_eq!(mirror(&app), rewritten);
    }

    /// The host's `session_start` for a resumed session publishes the extension chrome, and it does so
    /// before the tab takes that session. So the chrome may only come down at the *request*, never when
    /// the session lands: clearing in this path wiped `mc:`/`zg:` the moment they were set, and a resumed
    /// tab drew an empty status row.
    #[tokio::test]
    async fn a_session_that_lands_keeps_the_extension_chrome_the_host_published() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.status_bar.set_status("magic-context", Some("mc: 0 (0%)"));
        app.status_bar.set_status("readonly-mode", Some("read-only"));

        let model = app.state.model.clone();
        let open =
            OpenSession::fresh(&model.spec(), "/tmp", &StateDir::from_path(dir.path().to_path_buf()));
        app.apply_loaded_session(open, &model);

        assert!(
            app.status_bar.has_status("magic-context"),
            "the resume republished mc:, so it must survive the tab taking the session"
        );
        assert!(app.status_bar.has_status("readonly-mode"));

        // The request is what clears: `/resume`'s pick, a pi row, a fork, and `/new` each call this
        // before the host is asked, so the old session's chrome cannot outlive the answer either.
        app.clear_extension_chrome();
        assert!(!app.status_bar.has_status("magic-context"));
        assert!(!app.status_bar.has_status("readonly-mode"));
    }

    /// Ctrl+R on the session a tab holds: the title is the session's own field, so the frame's sync writes
    /// it and no second claim is taken on a file the tab already locks.
    #[tokio::test]
    async fn a_held_session_takes_the_name_it_is_given() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        assert_ne!(
            app.state.session.title, NEW_NAME,
            "the fixture starts elsewhere"
        );
        app.rename(NEW_NAME);
        assert_eq!(app.state.session.title, NEW_NAME);
    }

    /// The picker's fork names the branch by counting prompts back from the newest, because that is the
    /// index pi's own fork list is addressed by; the wire request is the event loop's to send.
    #[tokio::test]
    async fn the_pickers_fork_names_the_turn_by_its_distance_from_the_newest() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.state.session_mut().push_message(said("first"));
        app.state.session_mut().push_message(answered("one"));
        app.state.session_mut().push_message(said("second"));

        let actions = app.fork_to(ForkEntry {
            prompt_preview: "1: first".into(),
            prompt_text: "first".into(),
            prompt_from_end: 1,
        });

        assert!(
            matches!(
                actions.as_slice(),
                [Action::ForkOnHost { from_end: 1, prompt }] if prompt == "first"
            ),
            "the fork is pi's to make, at the row the picker named"
        );
    }

    /// The tab is pi's branch now: the prompt it was cut at goes back into the composer, and the copy says
    /// which session it came from so the picker can list both.
    #[tokio::test]
    async fn a_fork_adopts_its_parents_name_and_the_prompt_it_branched_from() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));

        app.adopt_fork("first", "the prompt");

        assert_eq!(app.state.session.title, format!("{FORK_TITLE_PREFIX}first"));
        assert_eq!(app.input_box.draft_text(), "the prompt");
    }

    /// A transcript taken while the tab is busy is owed to the screen, not dropped: the retry's own end
    /// is what makes the tab idle, so that is where the mirror it agrees with reaches the transcript.
    #[tokio::test]
    async fn a_transcript_taken_while_busy_is_painted_once_the_tab_is_idle() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let mut app = app(StateDir::from_path(dir.path().to_path_buf()));
        app.mirror_host_transcript(&[said("one")]);
        assert!(app.take_owed_repaint(), "an idle tab takes it at once");

        // The attempt that died arrives while the tab reads its error, then the retry withholds it and
        // sends the answer again. None of that reaches the screen yet.
        app.status = Status::error("partial response".into());
        app.mirror_host_transcript(&[said("one"), answered("the same answer")]);
        app.mirror_host_transcript(&[said("one")]);
        app.mirror_host_transcript(&[said("one"), answered("the same answer")]);
        assert!(
            !app.take_owed_repaint(),
            "a busy tab leaves the mirror to the screen it will have"
        );

        app.status = Status::Idle;
        assert!(app.take_owed_repaint(), "idle is where the debt is paid");
        assert!(
            !app.take_owed_repaint(),
            "and it is paid once, not every frame after"
        );
        assert_eq!(
            app.main_chat().message_count(),
            2,
            "one answer, not the attempt and the retry"
        );
        assert_eq!(app.main_chat().last_message_text(), "the same answer");
    }
}
