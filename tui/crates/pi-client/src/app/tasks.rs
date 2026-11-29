//! A task is a subagent chat, addressed by its `tool_use_id`. The main chat
//! goes by [`MAIN_TASK_ID`] and carries no status, since its work is the
//! session's own and `maki.session.live()` already reports that.
//!
//! Both `maki.task.list()` and the `TaskStatusChanged` autocmd serialize the
//! types below, so the two can never spell a status differently.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pi_agent::SessionMailbox;
use pi_agent::tools::MAIN_TASK_ID;
use pi_storage::id::MakiId;
use serde::Serialize;
use strum::IntoStaticStr;

use crate::app::{App, MAIN_CHAT};
use crate::chat::{CANCELLED_TEXT, Chat, DONE_TEXT, ERROR_TEXT, LOST_TEXT};
use crate::components::{Action, BackgroundOutcome, DisplayRole};

/// Nothing can be moved off a turn any more: a move asked the plugin host
/// for a hook, and the plugin seam is gone.
pub(crate) const NOTHING_TO_MOVE_MSG: &str = "Nothing here can run in the background";
const UNKNOWN_TASK_ERR: &str = "unknown task: ";
const MAIN_DELETE_ERR: &str = "cannot delete the main chat";
const RUNNING_DELETE_ERR: &str = "task is still running: ";
const MAIN_STOP_ERR: &str = "cannot stop the main chat";
const NOT_RUNNING_ERR: &str = "task is not running: ";
const SESSION_CHANGED_ERR: &str = "task session is no longer focused: ";

/// How a chat ended, from the vaguest to the most specific. A close only
/// sees the transcript close, and the `ToolDone` carrying `is_error` lands
/// after it, so [`Self::Unknown`] holds the place until then.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TaskOutcome {
    /// Ended, and nobody said how. Reads as done unless a verdict follows.
    Unknown,
    Done,
    Error,
    /// Stopped by the user or the model. The work did not fail, so it must
    /// not read as an error in `/tasks`.
    Cancelled,
}

impl TaskOutcome {
    /// Only the placeholder gives way, so a late event cannot walk a finished
    /// task back to another ending.
    pub(crate) fn refines(self, previous: Self) -> bool {
        previous == Self::Unknown && self != Self::Unknown
    }

    /// The bubble that ends the transcript. Derived from the outcome rather
    /// than passed beside it, so a green marker cannot sit on a failed task.
    pub(crate) fn role(self) -> DisplayRole {
        match self {
            Self::Error | Self::Cancelled => DisplayRole::Error,
            Self::Unknown | Self::Done => DisplayRole::Done,
        }
    }

    /// What that bubble says when nothing more specific, like a loss, is
    /// known.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Unknown | Self::Done => DONE_TEXT,
            Self::Error => ERROR_TEXT,
            Self::Cancelled => CANCELLED_TEXT,
        }
    }
}

/// The call a task sits under in `/tasks`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TaskParent {
    /// A subagent the call started: its work, and its stop, are its own.
    Started(Arc<str>),
}

impl TaskParent {
    pub(crate) fn call(&self) -> &Arc<str> {
        match self {
            Self::Started(call) => call,
        }
    }
}

/// `Idle` is a plugin task alive but quiet between prompts: neither a spinner
/// nor "done" would be honest.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, IntoStaticStr)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub(crate) enum TaskStatus {
    Working,
    Idle,
    Done,
    Error,
    Cancelled,
}

impl TaskStatus {
    fn is_live(self) -> bool {
        matches!(self, Self::Working | Self::Idle)
    }
}

impl From<TaskOutcome> for TaskStatus {
    fn from(outcome: TaskOutcome) -> Self {
        match outcome {
            TaskOutcome::Error => Self::Error,
            TaskOutcome::Cancelled => Self::Cancelled,
            TaskOutcome::Unknown | TaskOutcome::Done => Self::Done,
        }
    }
}

/// When a task started, or moved to the background, and when it ended. The
/// session file keeps both as Unix seconds, so a reloaded task still says
/// how long it ran; one written before that was recorded has no clock.
pub(crate) struct TaskClock {
    started: SystemTime,
    ended: Option<SystemTime>,
}

impl TaskClock {
    pub(crate) fn start() -> Self {
        Self {
            started: SystemTime::now(),
            ended: None,
        }
    }

    pub(crate) fn from_unix(started_at: Option<u64>, ended_at: Option<u64>) -> Option<Self> {
        let at = |secs| UNIX_EPOCH + Duration::from_secs(secs);
        Some(Self {
            started: at(started_at?),
            ended: ended_at.map(at),
        })
    }

    pub(crate) fn started_at(&self) -> Option<u64> {
        unix_secs(self.started)
    }

    pub(crate) fn ended_at(&self) -> Option<u64> {
        self.ended.and_then(unix_secs)
    }

    pub(crate) fn stop(&mut self) {
        self.ended.get_or_insert_with(SystemTime::now);
    }

    pub(crate) fn resume(&mut self) {
        self.ended = None;
    }
}

fn unix_secs(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|since| since.as_secs())
}

/// How a task's tab ends, given how its row's badge did.
pub(super) fn tab_ending(outcome: BackgroundOutcome) -> (TaskOutcome, &'static str) {
    match outcome {
        BackgroundOutcome::Done => (TaskOutcome::Done, DONE_TEXT),
        BackgroundOutcome::Error => (TaskOutcome::Error, ERROR_TEXT),
        BackgroundOutcome::Cancelled => (TaskOutcome::Cancelled, CANCELLED_TEXT),
        BackgroundOutcome::Lost => (TaskOutcome::Error, LOST_TEXT),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TaskState<'a> {
    pub(crate) id: &'a Arc<str>,
    pub(crate) name: &'a str,
    pub(crate) status: TaskStatus,
    pub(crate) plugin: Option<&'a Arc<str>>,
}

/// The wire shape of `maki.task.list()`. The main chat leaves `status`, the
/// times and `cost` unset, a tool task `plugin`.
#[derive(Serialize)]
pub(crate) struct TaskInfo {
    id: Arc<str>,
    session: MakiId,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<TaskStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plugin: Option<Arc<str>>,
    /// The tool whose call the task runs: `task` for a subagent, moved or
    /// not, `bash` for a moved command. A session a plugin opened on its own
    /// has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    tool: Option<Arc<str>>,
    /// See [`Chat::parent`].
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<Arc<str>>,
    /// See [`App::is_wrapper`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    wrapper: bool,
    focused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ended_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost: Option<f64>,
}

/// {one} when {count} is 1, else {count} followed by {many_suffix}.
pub(crate) fn count_phrase(count: usize, one: &str, many_suffix: &str) -> String {
    if count == 1 {
        one.to_owned()
    } else {
        format!("{count}{many_suffix}")
    }
}

impl App {
    /// A subagent whose call moved on becomes a task of {plugin}. Off the
    /// turn's `chat_index`, neither the turn's end nor Esc in the main chat
    /// sweeps it, and it keeps working. A chat that has an owner keeps it, so
    /// the receipt and the subagent's first plugin event adopt in either
    /// order.
    ///
    /// A move racing Esc is adopted after the turn's sweep ended the chat and
    /// let go of it. Its own result waits for the adoption, see `deliver`, so
    /// an ending on a chat the turn no longer holds is the sweep's alone, and
    /// it is taken back.
    pub(super) fn adopt_subagent(&mut self, idx: usize, plugin: &Arc<str>) {
        let chat = &mut self.chats[idx];
        if idx == MAIN_CHAT || chat.plugin.is_some() {
            return;
        }
        chat.plugin = Some(Arc::clone(plugin));
        let on_turn = chat
            .task_id()
            .is_some_and(|id| self.chat_index.remove(&**id).is_some());
        if !on_turn {
            chat.reopen();
        }
    }

    /// The plugin a task answers to, for an event that came the run's way.
    /// A subagent still on the turn is in `chat_index`, which spares the walk.
    pub(super) fn task_plugin(&self, id: &str) -> Option<Arc<str>> {
        if self.chat_index.contains_key(id) {
            return None;
        }
        let idx = self.chat_of_task(id).ok()?;
        self.chats[idx].plugin.clone()
    }

    /// The tasks quitting, `/new` or a rewind would end, as opposed to the
    /// tool tasks a turn owns. Counted the way `/tasks` lists them.
    pub(crate) fn running_background_tasks(&self) -> impl Iterator<Item = &Chat> {
        self.chats.iter().filter(|chat| {
            chat.plugin.is_some()
                && chat.task_status() == TaskStatus::Working
                && !self.is_wrapper(chat)
        })
    }

    /// What the agent still waits on, counted the way `/tasks` lists it. Only
    /// receipts the model holds count, since a plugin's own sessions wake
    /// nobody. A moved batch is its running parts, and a receipt with no tab,
    /// like a moved `bash`, is still one.
    pub(crate) fn awaited_tasks(&self) -> usize {
        self.live_mailbox()
            .map(SessionMailbox::outstanding_receipts)
            .unwrap_or_default()
            .iter()
            .map(|receipt| {
                self.running_background_tasks()
                    .filter(|task| task.receipt().is_some_and(|call| **call == **receipt))
                    .count()
                    .max(1)
            })
            .sum()
    }

    /// One rule decides what `/tasks` lists and what every count counts, so
    /// they never disagree. A call that runs other tasks, like a moved batch,
    /// is shown through them, since each one reports to the model on its own.
    /// It counts as itself again when it still works but none of them does,
    /// like right before its final reply, so no count misses running work.
    fn is_wrapper(&self, chat: &Chat) -> bool {
        let Some(id) = chat.task_id() else {
            return false;
        };
        let working = |task: &Chat| task.task_status() == TaskStatus::Working;
        let mut children = self
            .chats
            .iter()
            .filter(|child| child.parent.as_ref().map(TaskParent::call) == Some(id))
            .peekable();
        children.peek().is_some() && (!working(chat) || children.any(working))
    }

    /// Subagent chats only, in chat order.
    pub(crate) fn task_states(&self) -> impl Iterator<Item = TaskState<'_>> {
        self.chats.iter().filter_map(|chat| {
            Some(TaskState {
                id: chat.task_id()?,
                name: &chat.name,
                status: chat.task_status(),
                plugin: chat.plugin.as_ref(),
            })
        })
    }

    /// The same walk widened to every chat, so the main chat at index 0 lands
    /// first on its own and no extra code path has to place it.
    pub(crate) fn tasks(&self) -> Vec<TaskInfo> {
        self.chats
            .iter()
            .enumerate()
            .map(|(idx, chat)| TaskInfo {
                id: chat.task_id_or_main(),
                session: self.state.session.id,
                name: chat.name.clone(),
                status: chat.task_id().map(|_| chat.task_status()),
                plugin: chat.plugin.clone(),
                tool: chat
                    .task_id()
                    .and_then(|id| self.chats[MAIN_CHAT].tool_name(id)),
                parent: chat.parent.as_ref().map(TaskParent::call).cloned(),
                wrapper: self.is_wrapper(chat),
                focused: idx == self.active_chat,
                started_at: chat.clock.as_ref().and_then(TaskClock::started_at),
                ended_at: chat.clock.as_ref().and_then(TaskClock::ended_at),
                cost: chat.task_id().and(chat.cost),
            })
            .collect()
    }

    /// The task whose transcript is on screen, in the ids `maki.task` uses.
    pub(crate) fn active_task_id(&self) -> Arc<str> {
        self.chats[self.active_chat].task_id_or_main()
    }

    pub(crate) fn focus_task(&mut self, id: &str) -> Result<(), String> {
        let idx = self.chat_of_task(id)?;
        self.set_active_chat(idx);
        Ok(())
    }

    /// A tool task can be stopped only while its turn still routes to it. A
    /// plugin task can be stopped any time it is alive, idle included.
    pub(crate) fn stop_task(&mut self, id: &str) -> Result<Action, String> {
        let idx = self.chat_of_task(id)?;
        if idx == 0 {
            return Err(MAIN_STOP_ERR.to_owned());
        }
        let chat = &mut self.chats[idx];
        let live = !chat.is_finished();
        let action = match &chat.plugin {
            Some(plugin) if live => Action::CancelPluginTask {
                id: id.to_owned(),
                plugin: Arc::clone(plugin),
            },
            None if live && self.chat_index.get(id) == Some(&idx) => Action::CancelSubagent {
                tool_use_id: id.to_owned(),
            },
            _ => return Err(format!("{NOT_RUNNING_ERR}{id}")),
        };
        self.end_task(id, BackgroundOutcome::Cancelled);
        Ok(action)
    }

    /// Ends task `id` before its final result, if one ever comes. The user or
    /// the model stopped it, or the host lost it (`UiAction::PluginTaskEnded`).
    /// The subagents it started go down with it, since their own end comes
    /// later and would read as a plain finish.
    pub(crate) fn end_task(&mut self, id: &str, outcome: BackgroundOutcome) {
        let (ending, text) = tab_ending(outcome);
        for chat in &mut self.chats {
            let Some(task) = chat.task_id() else {
                continue;
            };
            let started_by_it =
                matches!(&chat.parent, Some(TaskParent::Started(call)) if **call == *id);
            if (**task == *id || started_by_it) && !chat.is_finished() {
                self.permission_prompt.drop_subagent(task);
                chat.end_early(ending, text);
            }
        }
    }

    /// The picker sends the session its row came from. By the time the stop
    /// lands the user may have switched to another session, where the same
    /// task id can name a different task.
    pub(crate) fn stop_task_in_session(
        &mut self,
        id: &str,
        session: &str,
    ) -> Result<Action, String> {
        if self.state.session.id.to_string() != session {
            return Err(format!("{SESSION_CHANGED_ERR}{session}"));
        }
        self.stop_task(id)
    }

    /// Drops a finished subagent chat and its stored transcript, so a reload
    /// cannot bring it back. A running task is refused, since its agent would
    /// keep writing into a chat that is gone.
    pub(crate) fn remove_task(&mut self, id: &str) -> Result<(), String> {
        let pos = self.chat_of_task(id)?;
        if pos == 0 {
            return Err(MAIN_DELETE_ERR.to_owned());
        }
        if !self.chats[pos].is_finished() {
            return Err(format!("{RUNNING_DELETE_ERR}{id}"));
        }

        self.remove_chat_at(pos);
        self.state.session_mut().remove_subagent(id, |m| {
            m.tool_uses()
                .map(|(tool_id, _, _)| tool_id.to_owned())
                .collect()
        });
        self.deleted_tasks.insert(id.to_owned());
        Ok(())
    }

    /// Keeps the active chat and `chat_index` on the chats they pointed at.
    fn remove_chat_at(&mut self, pos: usize) {
        // Step off through `set_active_chat`, or the box keeps the removed
        // chat's draft and the draft of the chat we land on stays parked.
        if self.active_chat == pos {
            self.set_active_chat(pos - 1);
        }
        self.chats.remove(pos);
        if self.active_chat > pos {
            self.active_chat -= 1;
        }
        self.chat_index.retain(|_, idx| {
            let keep = *idx != pos;
            if *idx > pos {
                *idx -= 1;
            }
            keep
        });
    }

    /// Tasks are looked up by id, never by position and never through
    /// `chat_index`, a routing cache wiped at the end of every turn and left
    /// by an adopted subagent.
    pub(super) fn chat_of_task(&self, id: &str) -> Result<usize, String> {
        if id == MAIN_TASK_ID {
            return Ok(0);
        }
        self.chats
            .iter()
            .position(|chat| chat.task_id().is_some_and(|task_id| &**task_id == id))
            .ok_or_else(|| format!("{UNKNOWN_TASK_ERR}{id}"))
    }
}

/// What the last frame saw of a task: enough to announce its end once its
/// tab is gone.
struct SeenTask {
    id: Arc<str>,
    name: String,
    status: TaskStatus,
    plugin: Option<Arc<str>>,
}

/// The tasks of one session as the last frame saw them, keyed by id, because
/// a session reset reuses positions.
#[derive(Default)]
pub(crate) struct TaskWatch {
    session: Option<MakiId>,
    tasks: Vec<SeenTask>,
}

impl TaskWatch {
    /// Fires when a known task changes status, or when a new live task
    /// appears. A task first seen already finished is recorded quietly, so a
    /// restored session does not replay yesterday's tasks. A live task whose
    /// tab went in between, as a rewind's stop takes it, ends as cancelled:
    /// only a stop takes a live tab. A session swapped under the tab starts
    /// over quietly, since `SessionReset` already speaks for the old one.
    pub(crate) fn diff<'a>(
        &mut self,
        session: MakiId,
        current: impl Iterator<Item = TaskState<'a>>,
        mut emit: impl FnMut(TaskState<'_>),
    ) {
        if self.session.replace(session) != Some(session) {
            self.tasks.clear();
        }
        let mut next = Vec::with_capacity(self.tasks.len());
        for task in current {
            let seen = self
                .tasks
                .iter()
                .position(|seen| seen.id == *task.id)
                .map(|at| self.tasks.swap_remove(at));
            let announce = seen
                .as_ref()
                .map_or_else(|| task.status.is_live(), |seen| seen.status != task.status);
            if announce {
                emit(task);
            }
            let mut seen = seen.unwrap_or_else(|| SeenTask {
                id: Arc::clone(task.id),
                name: String::new(),
                status: task.status,
                plugin: None,
            });
            if seen.name != task.name {
                task.name.clone_into(&mut seen.name);
            }
            seen.status = task.status;
            seen.plugin = task.plugin.cloned();
            next.push(seen);
        }
        for gone in self.tasks.drain(..).filter(|seen| seen.status.is_live()) {
            emit(TaskState {
                id: &gone.id,
                name: &gone.name,
                status: TaskStatus::Cancelled,
                plugin: gone.plugin.as_ref(),
            });
        }
        self.tasks = next;
    }
}
