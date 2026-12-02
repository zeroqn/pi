//! A task is a subagent chat, addressed by its `tool_use_id`. The main chat
//! goes by [`MAIN_TASK_ID`] and carries no status, since its work is the
//! session's own.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pi_agent::tools::MAIN_TASK_ID;
use serde::Serialize;
use strum::IntoStaticStr;

use crate::app::App;
use crate::chat::{CANCELLED_TEXT, Chat, DONE_TEXT, ERROR_TEXT, LOST_TEXT};
use crate::components::{BackgroundOutcome, DisplayRole};

/// Nothing can be moved off a turn any more: a move asked the plugin host
/// for a hook, and the plugin seam is gone.
pub(crate) const NOTHING_TO_MOVE_MSG: &str = "Nothing here can run in the background";
const UNKNOWN_TASK_ERR: &str = "unknown task: ";
const MAIN_STOP_ERR: &str = "cannot stop the main chat";
const NOT_RUNNING_ERR: &str = "task is not running: ";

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

/// {one} when {count} is 1, else {count} followed by {many_suffix}.
pub(crate) fn count_phrase(count: usize, one: &str, many_suffix: &str) -> String {
    if count == 1 {
        one.to_owned()
    } else {
        format!("{count}{many_suffix}")
    }
}

impl App {
    /// The tasks quitting, `/new` or a rewind would end, as opposed to the
    /// tool tasks a turn owns. Counted the way `/tasks` lists them.
    pub(crate) fn running_background_tasks(&self) -> impl Iterator<Item = &Chat> {
        self.chats
            .iter()
            .filter(|chat| chat.plugin.is_some() && chat.task_status() == TaskStatus::Working)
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

    /// Stops a task's tab: the transcript is marked cancelled and nothing is left waiting on it. A live
    /// run of the task belongs to its own pi session, so the abort that stops it there is the driver's
    /// command; this side only stops drawing it as working.
    pub(crate) fn stop_task(&mut self, id: &str) -> Result<(), String> {
        let idx = self.chat_of_task(id)?;
        if idx == 0 {
            return Err(MAIN_STOP_ERR.to_owned());
        }
        if self.chats[idx].is_finished() {
            return Err(format!("{NOT_RUNNING_ERR}{id}"));
        }
        self.end_task(id, BackgroundOutcome::Cancelled);
        Ok(())
    }

    /// Ends task `id` before its final result, if one ever comes. The user or
    /// the model stopped it, or the host lost it (`UiAction::PluginTaskEnded`).
    pub(crate) fn end_task(&mut self, id: &str, outcome: BackgroundOutcome) {
        let (ending, text) = tab_ending(outcome);
        for chat in &mut self.chats {
            let Some(task) = chat.task_id() else {
                continue;
            };
            if **task == *id && !chat.is_finished() {
                chat.end_early(ending, text);
            }
        }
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
