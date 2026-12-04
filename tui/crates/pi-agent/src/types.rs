//! The event vocabulary the client renders, and the payloads those events carry.
//!
//! Shaped by pi's wire, not by maki's agent: every variant here has a source in `pi --mode rpc`'s
//! `AgentSessionEvent` stream (or is synthesised from one, as `Error` and `StreamClosed` are). What maki's
//! enum also carried — background parts, live tool buffers, agent-rendered snapshots, plugin steering,
//! nudge/observation/plugin-allowance rows, auth-required — has no event on pi's wire, so it is not defined
//! here at all: the driver could not fill it, and a variant nothing can send is a lie the render side has to
//! keep matching.
//!
//! The mapping each variant has (ticket 03, `the-driver-boundary.md`):
//!
//! | variant | pi event |
//! |---|---|
//! | `TextDelta`, `ThinkingDelta` | `message_update`'s `text_delta` / `thinking_delta` |
//! | `ToolPending` | `message_update`'s `toolcall_start` |
//! | `ToolStart`, `ToolOutput`, `ToolDone` | `tool_execution_start` / `_update` / `_end` |
//! | `TurnComplete` | `turn_end` (`message` plus `usage`) |
//! | `ToolResultsSubmitted` | `turn_end`'s `toolResults` |
//! | `QueueItemConsumed`, `QueueDrained` | `queue_update` (`steering`/`followUp` arrays) |
//! | `Done` | `agent_end` + `agent_settled` (`usage`, `willRetry`, `aborted`) |
//! | `AutoCompacting`, `CompactionStarted`, `CompactionDone` | `compaction_start` / `compaction_end` |
//! | `Retry` | `auto_retry_start` (`attempt`, `delayMs`, `errorMessage`) |
//! | `SelectOptions` | `extension_ui_request`'s `select` |
//! | `Confirmation` | `extension_ui_request`'s `confirm` |
//! | `Notice` | `extension_ui_request`'s `notify`, or the client's own message |
//! | `Error` | synthesised: `message_update`'s `error` delta, `response{success:false}`, `auto_retry_end.finalError` |
//! | `StreamClosed` | the host's stdout reached EOF |

use std::sync::Arc;

use pi_providers::{AgentError, ContentBlock, ImageSource, Message, TokenUsage};
use serde::{Deserialize, Serialize};

/// The marker a cancelled run's hidden prompt carries, so a restore knows the turn was cut rather than
/// answered.
pub const USER_CANCEL_MARKER: &str = "[request interrupted by user]";

/// What one run spent, itself and everything it spawned. `Done` and `Error` both carry it, so a frontend
/// settles either ending alike.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct RunTotals {
    pub usage: TokenUsage,
    pub cost: Option<f64>,
    /// What the same turns would have cost at list price: `cost` on an ordinary metered run.
    pub list_cost: Option<f64>,
}

impl std::ops::AddAssign for RunTotals {
    fn add_assign(&mut self, rhs: Self) {
        self.usage += rhs.usage;
        pi_providers::add_cost(&mut self.cost, rhs.cost);
        pi_providers::add_cost(&mut self.list_cost, rhs.list_cost);
    }
}

/// Why a run ended.
///
/// maki's list had `MaxBudget` and `Dropped`; pi has no spend cap and no message-dropping layer, so a run
/// ends for one of pi's reasons: the model stopped, the token ceiling hit, the turn limit hit, the user
/// cancelled, or a `/compact` ended the run with no turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoneReason {
    EndTurn,
    MaxTokens,
    MaxTurns,
    Cancelled,
    /// A manual `/compact` ended the run, but no user turn ended with it.
    Compact,
}

impl Default for DoneReason {
    fn default() -> Self {
        Self::EndTurn
    }
}

/// A tool body the client renders: pi sends **text**, so this is text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TextOutput {
    pub text: String,
}

impl From<String> for TextOutput {
    fn from(text: String) -> Self {
        Self { text }
    }
}

impl From<&str> for TextOutput {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_owned(),
        }
    }
}

impl TextOutput {
    pub fn lines(&self) -> usize {
        self.text.lines().count()
    }
}

impl std::fmt::Display for TextOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// What to show in the code pane for a call, built from pi's raw `args`.
///
/// pi sends every tool call's arguments as JSON and nothing else, so a variant here says which shape the
/// client recognised: a body of code in a language it can highlight. There is no separate shape for a
/// script, because `args` gives one string either way and nothing on the wire tells a command from a
/// script. Anything else keeps [`raw_input`](ToolStartEvent::raw_input) only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToolInput {
    Code { language: String, code: String },
}

/// A call's result, as the client renders it.
///
/// pi's `tool_execution_end.result` is `{content, details, structuredContent}`; `content` is text (or an
/// image block) and only the edit tool's `details` carries structure worth a typed body — a diff. Everything
/// else renders as [`Self::Plain`] from `content`, which is what ticket 03 decided rather than re-parsing
/// text back into read/grep bodies. No wire flag marks a text result as markdown, so there is no variant
/// for one: `content` is text and a renderer that wants markdown brings its own decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToolOutput {
    Plain(TextOutput),
    /// pi's edit tool, whose `details` is `{diff, patch, firstChangedLine}`: a display diff (one line per
    /// shown line, `+`/`-`/space then a padded line number) and a real unified patch. The code view renders
    /// the patch, whose `@@` header numbers a change exactly, and the display form is what the row's own
    /// hints read.
    Diff {
        /// The file the call edited, taken from the call's arguments: pi's `details` names no path, but
        /// `tool_execution_start.args.path` does and the driver has it by the time the result lands.
        path: String,
        /// `details.diff`, as the host rendered it.
        diff: String,
        /// `details.patch`, a unified patch with file headers only.
        patch: String,
        /// `details.firstChangedLine`, 1-based in the new file. A line number, so it is a `usize` like
        /// every other count in this crate.
        first_changed_line: Option<usize>,
    },
    /// A tool result whose content is an image block, which is how pi's `read` returns a picture.
    Image { source: ImageSource, text: String },
}

impl ToolOutput {
    /// A short suffix for the header, e.g. `12 lines`.
    pub fn annotation(&self) -> Option<String> {
        match self {
            Self::Plain(text) => {
                let lines = text.lines();
                (lines > 0).then(|| counted(lines, "line", "lines"))
            }
            Self::Diff { diff, .. } => {
                let added = diff.lines().filter(|line| line.starts_with('+')).count();
                let removed = diff.lines().filter(|line| line.starts_with('-')).count();
                (added + removed > 0).then(|| format!("+{added} -{removed}"))
            }
            Self::Image { text, .. } => (!text.is_empty()).then(|| text.clone()),
        }
    }

    /// The text a tool result block carries.
    pub fn as_text(&self) -> String {
        match self {
            Self::Plain(text) => text.text.clone(),
            Self::Diff { patch, .. } => patch.clone(),
            Self::Image { text, .. } => text.clone(),
        }
    }

    pub fn written_path(&self) -> Option<&str> {
        match self {
            Self::Diff { path, .. } => Some(path),
            _ => None,
        }
    }
}

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A call that just started.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolStartEvent {
    pub id: String,
    pub tool: Arc<str>,
    /// Headline computed from the raw arguments: pi sends `args`, it does not send a summary.
    pub summary: String,
    pub annotation: Option<String>,
    pub input: Option<ToolInput>,
    pub raw_input: Option<serde_json::Value>,
    pub output: Option<ToolOutput>,
}

/// A call that finished.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolDoneEvent {
    pub id: String,
    pub tool: Arc<str>,
    pub output: Arc<ToolOutput>,
    pub is_error: bool,
    pub annotation: Option<String>,
    /// The file the call wrote, from its arguments (`args.path` on `write`/`edit`). pi's `details` does
    /// not carry it.
    pub written_path: Option<String>,
    /// Wall-clock length of the call, from `tool_execution_end`'s `durationMs`.
    pub duration_ms: u64,
}

impl ToolDoneEvent {
    pub fn new(id: String, tool: Arc<str>, output: ToolOutput, is_error: bool) -> Self {
        Self {
            id,
            tool,
            output: Arc::new(output),
            is_error,
            annotation: None,
            written_path: None,
            duration_ms: 0,
        }
    }

    pub fn error(id: String, message: impl Into<String>) -> Self {
        Self::new(
            id,
            Arc::from("unknown"),
            ToolOutput::Plain(message.into().into()),
            true,
        )
    }

    pub fn ran_for(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.duration_ms)
    }

    pub fn written_path(&self) -> Option<&str> {
        if self.is_error {
            return None;
        }
        self.written_path
            .as_deref()
            .or_else(|| self.output.written_path())
    }
}

/// One completed turn: the assistant message and what it spent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TurnCompleteEvent {
    pub message: Message,
    pub usage: TokenUsage,
    pub model: String,
    pub cost: Option<f64>,
    /// What the same turn would have cost at list price, `Some` only for a subsidised model.
    pub subsidised_list_cost: Option<f64>,
    /// Tokens the next request would carry, when the host reported a count.
    pub context_size: Option<u32>,
    pub context_window: u32,
}

/// Everything the render side reacts to.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    TextDelta {
        text: String,
    },
    ThinkingDelta {
        text: String,
    },
    /// A call the model has started writing, before its arguments are complete.
    ToolPending {
        id: String,
        name: String,
    },
    ToolStart(Box<ToolStartEvent>),
    /// The full accumulated output so far, not a delta: producers accumulate and send the whole body each
    /// flush, so a dropped event costs no bytes.
    ToolOutput {
        id: String,
        content: String,
    },
    ToolDone(Box<ToolDoneEvent>),
    TurnComplete(Box<TurnCompleteEvent>),
    /// The turn's tool results went back to the model as one message.
    ToolResultsSubmitted {
        message: Box<Message>,
    },
    /// A queued prompt started its run.
    QueueItemConsumed {
        text: String,
        images: Vec<ImageSource>,
    },
    QueueDrained,
    Done {
        usage: TokenUsage,
        cost: Option<f64>,
        list_cost: Option<f64>,
        context_size: u32,
        context_window: u32,
        num_turns: u32,
        reason: DoneReason,
    },
    /// An automatic compaction is about to start, because the context filled up.
    AutoCompacting {
        context_size: u32,
        context_window: u32,
    },
    CompactionStarted,
    CompactionDone {
        context_size_before: u32,
        context_size_after: u32,
        context_window: u32,
        summary: String,
        duration_ms: u64,
    },
    /// The provider failed and the host is retrying.
    Retry {
        attempt: u32,
        message: String,
        delay_ms: u64,
    },
    Error {
        message: String,
        /// The provider rejected the credentials, so a re-login is what fixes it.
        auth: bool,
        totals: RunTotals,
    },
    /// `extension_ui_request`'s `select`: a titled list of options, in the host's order. The client draws
    /// them and answers with the one the user picked, its string untouched — an extension parses it back
    /// (`ask-user-question`'s RPC fallback reads the index out of `"1. Alpha — a"`).
    SelectOptions {
        id: String,
        title: String,
        options: Vec<String>,
    },
    /// `extension_ui_request`'s `confirm`: yes or no, with the host's explanation when it sent one.
    Confirmation {
        id: String,
        title: String,
        message: Option<String>,
    },
    /// `extension_ui_request`'s `custom_request`: a surface a dialog primitive cannot express, named by the
    /// extension's own `kind`, with its payload passed through untouched. The client answers with one JSON
    /// value when it knows the kind, and cancels when it does not — the extension then falls back to its own
    /// dialogs, so an unknown kind costs nothing but the round trip.
    CustomRequest {
        id: String,
        kind: String,
        params: serde_json::Value,
    },
    /// A text dialog the host is blocking an extension's `await` on: `input` (one line) or
    /// `editor` (many). The client draws it and answers with the dialog id; pi names no value in
    /// `input`, and `editor` calls its prefill `prefill` on the wire while this client also accepts
    /// `value` for it.
    TextPrompt {
        id: String,
        title: String,
        /// `input`'s grey hint, never a value.
        placeholder: Option<String>,
        /// `editor`'s starting text, and `input`'s when a host volunteers one.
        prefill: Option<String>,
        /// `editor`: a newline key types a newline instead of submitting.
        multiline: bool,
    },
    /// One extension status entry, by key. `None` is the clear pi sends as an absent `statusText`.
    ExtensionStatus {
        key: String,
        text: Option<String>,
    },
    /// One extension widget, a block of plain lines. `None` clears that key, wherever it was.
    ExtensionWidget {
        key: String,
        lines: Option<Vec<String>>,
        /// `widgetPlacement == "belowEditor"`; pi's default is above.
        below: bool,
    },
    /// The window title an extension asked for (`setTitle`), which is OSC 2 and the program status'
    /// own title.
    ExtensionTitle {
        title: String,
    },
    /// Text an extension put in the composer (`set_editor_text`), which is what `pasteToEditor()`
    /// delegates to in RPC mode.
    EditorText {
        text: String,
    },
    /// One line for the user about something the host did that the transcript will not show.
    Notice {
        text: String,
    },
    /// End of this session's event stream: the host's stdout closed. Emitted only by the driver, and a
    /// consumer that reads it stops.
    StreamClosed,
}

impl AgentEvent {
    pub fn error(error: &AgentError, totals: RunTotals) -> Self {
        Self::Error {
            message: error.user_message(),
            auth: false,
            totals,
        }
    }
}

/// One event on a session's stream, stamped with the run it belongs to so a receiving tab can drop events
/// from a run it has already replaced.
#[derive(Debug, Clone, Serialize)]
pub struct Envelope {
    #[serde(flatten)]
    pub event: AgentEvent,
    pub run_id: u64,
}

/// The sending half of a session's event stream.
///
/// A cheap `Clone` per run id: the driver stamps each event with the run it came from, and a tab that
/// respawned simply ignores the old id.
#[derive(Debug, Clone)]
pub struct EventSender {
    tx: tokio::sync::mpsc::UnboundedSender<Envelope>,
    run_id: u64,
}

impl EventSender {
    pub fn new(tx: tokio::sync::mpsc::UnboundedSender<Envelope>, run_id: u64) -> Self {
        Self { tx, run_id }
    }

    pub fn send(&self, event: impl Into<AgentEvent>) -> Result<(), AgentError> {
        self.tx
            .send(Envelope {
                event: event.into(),
                run_id: self.run_id,
            })
            .map_err(|_| AgentError::Channel)
    }

    pub fn try_send(&self, event: impl Into<AgentEvent>) {
        let _ = self.tx.send(Envelope {
            event: event.into(),
            run_id: self.run_id,
        });
    }

    pub fn run_id(&self) -> u64 {
        self.run_id
    }

    pub fn with_run_id(&self, run_id: u64) -> Self {
        Self {
            tx: self.tx.clone(),
            run_id,
        }
    }
}

impl From<ToolStartEvent> for AgentEvent {
    fn from(event: ToolStartEvent) -> Self {
        Self::ToolStart(Box::new(event))
    }
}

impl From<ToolDoneEvent> for AgentEvent {
    fn from(event: ToolDoneEvent) -> Self {
        Self::ToolDone(Box::new(event))
    }
}

impl From<TurnCompleteEvent> for AgentEvent {
    fn from(event: TurnCompleteEvent) -> Self {
        Self::TurnComplete(Box::new(event))
    }
}

/// Wakes the UI loop so a change made on another thread is painted now, not on the loop's next timed poll.
/// Wakes pile up into one until the loop looks, so a writer in a tight loop costs one frame.
#[derive(Clone, Default)]
pub struct UiWaker(Arc<tokio::sync::Notify>);

impl UiWaker {
    pub fn wake(&self) {
        self.0.notify_one();
    }

    pub async fn woken(&self) {
        self.0.notified().await;
    }

    pub fn take_wake(&self) -> bool {
        use futures::FutureExt;
        self.0.notified().now_or_never().is_some()
    }
}

/// One step of a session, in the order a reader first saw it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DisplayItem<'a> {
    Message(&'a Message),
    /// The line of the observation at `index` in history, such as a background result.
    ObservationLine { index: usize, text: &'a str },
}

/// The line a reader sees for an accepted observation. The model reads only the body, so an observation
/// without a line stays hidden.
pub fn observation_line(message: &Message) -> Option<&str> {
    message
        .display_text
        .as_deref()
        .filter(|text| message.is_observation() && !text.is_empty())
}

/// What an observation's line unfolds to: its own text, with the head that names the task stripped when the
/// line already names it.
pub fn observation_detail(message: &Message) -> Option<&str> {
    let text = message.first_text_content()?;
    let detail = if message.answers.is_some() {
        notice_body(text)
    } else {
        text
    };
    (!detail.is_empty()).then_some(detail)
}

/// The body of a notice: what follows the head that named the task.
pub fn notice_body(text: &str) -> &str {
    const NOTICE_HEAD: &str = "Background";
    const NOTICE_BODY_SEP: &str = ":\n\n";
    text.strip_prefix(NOTICE_HEAD)
        .and_then(|rest| rest.split_once(NOTICE_BODY_SEP))
        .filter(|(head, _)| !head.contains('\n'))
        .map_or(text, |(_, body)| body)
}

/// History keeps an observation ahead of the prompts it landed with, but frontends drew those prompts
/// first, so its line waits for them. A reply or a cancelled run's hidden marker closes those prompts.
pub fn display_order(messages: &[Message]) -> Vec<DisplayItem<'_>> {
    let mut items = Vec::with_capacity(messages.len());
    let mut lines = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        if matches!(message.role, pi_providers::Role::Assistant)
            || message.display_text.as_deref() == Some("")
        {
            items.append(&mut lines);
        }
        if let Some(text) = observation_line(message) {
            lines.push(DisplayItem::ObservationLine { index, text });
        }
        items.push(DisplayItem::Message(message));
    }
    items.append(&mut lines);
    items
}

/// The text a `ToolResultsSubmitted` message carries, so a frontend can show what went back.
pub fn submitted_text(message: &Message) -> String {
    message
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::ToolResult { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}
