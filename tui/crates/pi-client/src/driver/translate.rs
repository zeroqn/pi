//! pi's event stream into [`pi_agent::AgentEvent`] — the client's own vocabulary.
//!
//! Ticket 03 fixed what this module may produce: the twelve variants with a 1:1 event, the six that need
//! translation, and `Error`, which pi never sends as an event and which is synthesised from three places.
//! Nothing here invents state the client does not render, and nothing maki's enum had that pi cannot feed
//! is defined at all.
//!
//! The shapes are the ones recorded in `.scratch/tui-maki/results/wire-tools-messages.md` and probed live on
//! pi 1.6.1 (`.scratch/tui-maki/results/_live-probe.jsonl`). The three that needed measurement rather than
//! reading:
//!
//! - **`message_update`** carries `{usage, assistantMessageEvent}`. The cumulative `message` and every
//!   `partial` are stripped by `modes/json-event.ts`, and `toolcall_start` gains `id`/`toolName` — which is
//!   why [`ToolPending`](AgentEvent::ToolPending) needs no lookup to name a call.
//! - **`tool_execution_end.result`** is `{content, details, structuredContent}`; only `edit`'s `details`
//!   carries structure worth a typed body (`{diff, patch, firstChangedLine}`).
//! - **`queue_update`** carries the host's pending `{steering, followUp}` arrays. One diff feeds
//!   `QueueItemConsumed` and `QueueDrained`, and `Steered` is not produced because the client drew its own
//!   steered message when it sent it (see `driver/mod.rs`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use pi_agent::{
    AgentEvent, DoneReason, RunTotals, TextOutput, ToolDoneEvent, ToolInput, ToolOutput, ToolStartEvent,
    TurnCompleteEvent,
};
use pi_providers::{ContentBlock, ImageSource, Message, TokenUsage};
use serde_json::Value;

/// What one call's arguments told the translator, kept until its result lands.
#[derive(Debug, Clone)]
struct Call {
    tool: Arc<str>,
    /// `args.path`: pi's `details` names no file, and the result is where the body needs it.
    path: Option<String>,
}

/// The translation state of one host stream.
///
/// It is stateful on purpose: the queue diff needs the previous arrays, the tool body needs the call's
/// arguments, and `Done` needs what the whole run spent.
pub(crate) struct Translator {
    calls: HashMap<String, Call>,
    steering: Vec<String>,
    follow_up: Vec<String>,
    totals: RunTotals,
    /// Tokens the next request would carry, from the last `usage` block the host sent.
    context_size: u32,
    /// `contextWindow` of the model the host is on, as `get_available_models`/`get_state` reported it.
    context_window: u32,
    /// Between `agent_start` and `agent_settled`: whether a death mid-run owes an `Error`.
    running: bool,
    /// Turns finished in this run, for `Done`.
    turns: u32,
    /// The last turn's stop reason, which is what `Done`'s reason is read from.
    stop: DoneReason,
    /// Whether a turn or a synthesised failure already ended the run with `Error`, so `agent_settled`
    /// must not follow it with `Done` and flip the status back to idle.
    errored: bool,
    /// Whether this run has seen a `QueueDrained`, so `agent_settled` can supply the one the notification
    /// path waits for when the host's queue was never non-empty.
    drained: bool,
    /// When the compaction started, for the row's duration: `compaction_end` carries no timing.
    compacting: Option<Instant>,
    /// The context size before a compaction, which `compaction_end` reports only as `tokensBefore`.
    context_before: u32,
}

impl Default for Translator {
    fn default() -> Self {
        Self::new()
    }
}

impl Translator {
    pub(crate) fn new() -> Self {
        Self {
            calls: HashMap::new(),
            steering: Vec::new(),
            follow_up: Vec::new(),
            totals: RunTotals::default(),
            context_size: 0,
            context_window: 0,
            running: false,
            turns: 0,
            stop: DoneReason::EndTurn,
            errored: false,
            drained: false,
            compacting: None,
            context_before: 0,
        }
    }

    /// The model catalogue's window, so `Done` and `TurnComplete` can report a percentage.
    pub(crate) fn set_context_window(&mut self, window: u32) {
        self.context_window = window;
    }

    pub(crate) fn totals(&self) -> RunTotals {
        self.totals
    }

    /// Whether a run is in flight, which decides what a host death means.
    pub(crate) fn running(&self) -> bool {
        self.running
    }

    /// The client withdrew the host's queue itself (`clear_queue`). The `queue_update` that follows is
    /// that withdrawal, not the host taking the messages, so nothing is reported as consumed: the texts
    /// are back in the composer, and a bubble for each would say they went out.
    pub(crate) fn forget_queue(&mut self) {
        self.steering.clear();
        self.follow_up.clear();
    }

    /// Translate one stdout line into the events it carries. An event pi sends that the client does not
    /// render produces nothing, which is most of them: a session event with no carried consumer is not an
    /// error, it is a line this client has no row for.
    pub(crate) fn translate(&mut self, value: &Value) -> Vec<AgentEvent> {
        let Some(kind) = value.get("type").and_then(Value::as_str) else {
            return Vec::new();
        };
        match kind {
            "message_update" => self.message_update(value),
            "turn_start" => {
                self.running = true;
                Vec::new()
            }
            "turn_end" => self.turn_end(value),
            "agent_start" => {
                self.running = true;
                self.errored = false;
                self.drained = false;
                self.turns = 0;
                self.totals = RunTotals::default();
                Vec::new()
            }
            "agent_settled" => self.agent_settled(value),
            "tool_execution_start" => self.tool_start(value),
            "tool_execution_update" => self.tool_update(value),
            "tool_execution_end" => self.tool_end(value),
            "queue_update" => self.queue_update(value),
            "compaction_start" => self.compaction_start(value),
            "compaction_end" => self.compaction_end(value),
            "auto_retry_start" => self.retry_start(value),
            "auto_retry_end" => self.retry_end(value),
            // A failed reply to a request the pump did not route: a command nobody is waiting for, or one
            // the host answered twice. Either way it is the only report of a failure, so it becomes one.
            "response" => match value.get("success").and_then(Value::as_bool) {
                Some(false) => vec![self.error(
                    value
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("the host rejected a command"),
                )],
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// pi's `extension_ui_request`, every method of the wire spec, each onto the surface the client
    /// already has: `select` onto an option dialog, `confirm` onto a yes/no one, `input`/`editor` onto one
    /// text prompt, `notify` onto a notice, and `setStatus`/`setWidget`/`setTitle`/`set_editor_text` onto
    /// the chrome they name. Only a method the spec does not list produces nothing.
    pub(crate) fn ui_request(&mut self, value: &Value) -> Vec<AgentEvent> {
        let method = value.get("method").and_then(Value::as_str).unwrap_or("");
        let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        match method {
            "notify" => vec![AgentEvent::Notice { text: text("message") }],
            // A list of options, in the host's order and nothing else: pi's wire has no permission
            // concept, so an option is a string the extension will look at again, not a verdict. The
            // answer is that string back, verbatim.
            "select" => vec![AgentEvent::SelectOptions {
                id: id.to_string(),
                title: text("title"),
                options: value
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|options| {
                        options.iter().filter_map(Value::as_str).map(str::to_string).collect()
                    })
                    .unwrap_or_default(),
            }],
            // Yes or no, and pi puts the explanation in `message` when it has one. The answer is
            // `confirmed`, never one of the options a permission card would have invented.
            "confirm" => vec![AgentEvent::Confirmation {
                id: id.to_string(),
                title: text("title"),
                message: optional_text(value, "message"),
            }],
            // The two text dialogs block an extension exactly as `select` does, so the client draws them
            // and answers through the same `UiAnswer` path. `input` is one line and carries a grey
            // placeholder; `editor` is many and calls its starting text `prefill` on the wire, which this
            // client also accepts as `value` because the doc words it that way.
            "input" | "editor" => vec![AgentEvent::TextPrompt {
                id: id.to_string(),
                title: text("title"),
                placeholder: optional_text(value, "placeholder"),
                prefill: optional_text(value, "prefill").or_else(|| optional_text(value, "value")),
                multiline: method == "editor",
            }],
            // `statusText: undefined` (an omitted key, on the wire) clears the entry for that key, which
            // is how an extension takes its own status down.
            "setStatus" => vec![AgentEvent::ExtensionStatus {
                key: text("statusKey"),
                text: optional_text(value, "statusText"),
            }],
            // Only string lines exist in RPC mode: a component factory cannot cross the wire, so
            // `widgetLines` is an array of strings or absent, and absent clears the key.
            "setWidget" => vec![AgentEvent::ExtensionWidget {
                key: text("widgetKey"),
                lines: value.get("widgetLines").and_then(Value::as_array).map(|lines| {
                    lines.iter().filter_map(Value::as_str).map(str::to_string).collect()
                }),
                below: text("widgetPlacement") == "belowEditor",
            }],
            "setTitle" => vec![AgentEvent::ExtensionTitle { title: text("title") }],
            // The generic channel: the extension's own `kind` and payload, passed through as they came. The
            // client draws the kinds it knows and cancels the rest, which is how an extension learns that
            // this client cannot render its surface and falls back to plain dialogs.
            "custom_request" => vec![AgentEvent::CustomRequest {
                id: id.to_owned(),
                kind: text("kind"),
                params: value.get("params").cloned().unwrap_or(Value::Null),
            }],
            // RPC mode's `pasteToEditor()` delegates here, so this is the whole paste path.
            "set_editor_text" => vec![AgentEvent::EditorText { text: text("text") }],
            // A method this client has no surface for. It needs no answer, so silence is the whole
            // handling; the driver reports nothing because nothing is broken.
            _ => Vec::new(),
        }
    }

    fn message_update(&mut self, value: &Value) -> Vec<AgentEvent> {
        // The prompt's own size comes with every update, so the gauge is exact even when a turn is cut
        // short and no `turn_end` lands.
        if let Some(usage) = value.get("usage") {
            self.context_size = context_tokens(usage);
        }
        let Some(delta) = value.get("assistantMessageEvent") else {
            return Vec::new();
        };
        match delta.get("type").and_then(Value::as_str) {
            Some("text_delta") => delta
                .get("delta")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(|text| vec![AgentEvent::TextDelta { text: text.to_string() }])
                .unwrap_or_default(),
            Some("thinking_delta") => delta
                .get("delta")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(|text| vec![AgentEvent::ThinkingDelta { text: text.to_string() }])
                .unwrap_or_default(),
            Some("toolcall_start") => {
                let id = delta.get("id").and_then(Value::as_str).unwrap_or_default();
                let name = delta.get("toolName").and_then(Value::as_str).unwrap_or_default();
                if id.is_empty() {
                    return Vec::new();
                }
                vec![AgentEvent::ToolPending {
                    id: id.to_string(),
                    name: name.to_string(),
                }]
            }
            Some("error") => {
                // `reason: "aborted"` is the user's own cancel arriving as a message: the screen already
                // shows it, so it is not an error row.
                if delta.get("reason").and_then(Value::as_str) == Some("aborted") {
                    return Vec::new();
                }
                let error = delta.get("error").cloned().unwrap_or(Value::Null);
                let message = error
                    .get("errorMessage")
                    .and_then(Value::as_str)
                    .or_else(|| error.get("message").and_then(Value::as_str))
                    .unwrap_or("the provider failed");
                vec![self.error(message)]
            }
            _ => Vec::new(),
        }
    }

    fn turn_end(&mut self, value: &Value) -> Vec<AgentEvent> {
        let mut events = Vec::new();
        if let Some(message) = value.get("message") {
            let usage = message.get("usage");
            let tokens = usage
                .and_then(|usage| {
                    Some(TokenUsage {
                        input: usage.get("input").and_then(Value::as_u64).unwrap_or(0),
                        output: usage.get("output").and_then(Value::as_u64).unwrap_or(0),
                        cache_creation: usage.get("cacheWrite").and_then(Value::as_u64).unwrap_or(0),
                        cache_read: usage.get("cacheRead").and_then(Value::as_u64).unwrap_or(0),
                        cost: usage
                            .get("cost")
                            .and_then(|cost| cost.get("total"))
                            .and_then(Value::as_f64),
                    })
                })
                .unwrap_or_default();
            self.totals.usage += tokens;
            pi_providers::add_cost(&mut self.totals.cost, tokens.cost);
            // The prompt the host just sent, which is what the next request carries; the output is the
            // answer's spend, not the context's size.
            self.context_size = (tokens.input + tokens.cache_creation + tokens.cache_read)
                .min(u64::from(u32::MAX)) as u32;
            self.turns += 1;
            self.stop = match message.get("stopReason").and_then(Value::as_str) {
                Some("length") => DoneReason::MaxTokens,
                Some("aborted") => DoneReason::Cancelled,
                _ => DoneReason::EndTurn,
            };
            // An assistant message whose stop reason is `error` carries its message in `errorMessage`, and
            // pi sends no separate error event for it.
            if message.get("stopReason").and_then(Value::as_str) == Some("error") {
                let message = message
                    .get("errorMessage")
                    .and_then(Value::as_str)
                    .unwrap_or("the provider returned an error");
                events.push(self.error(message));
            } else {
                events.push(AgentEvent::TurnComplete(Box::new(TurnCompleteEvent {
                    message: message_from_wire(message).unwrap_or_else(|| {
                        Message::assistant(vec![ContentBlock::Text { text: text_of(&message["content"]) }])
                    }),
                    usage: tokens,
                    model: message.get("model").and_then(Value::as_str).unwrap_or_default().to_string(),
                    cost: tokens.cost,
                    // pi prices a turn once; there is no second, list-price figure on the wire.
                    subsidised_list_cost: None,
                    context_size: Some(self.context_size),
                    context_window: self.context_window,
                })));
            }
        }
        if let Some(results) = value.get("toolResults").and_then(Value::as_array)
            && !results.is_empty()
        {
            let mut content = Vec::new();
            for result in results {
                let id = result.get("toolCallId").and_then(Value::as_str).unwrap_or_default();
                let is_error = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
                content.push(ContentBlock::tool_result(id, text_of(&result["content"]), is_error));
            }
            events.push(AgentEvent::ToolResultsSubmitted {
                message: Box::new(Message {
                    role: pi_providers::Role::User,
                    content,
                    ..Message::default()
                }),
            });
        }
        events
    }

    fn agent_settled(&mut self, value: &Value) -> Vec<AgentEvent> {
        let aborted = value.get("aborted").and_then(Value::as_bool).unwrap_or(false);
        self.running = false;
        let mut events = Vec::new();
        if !self.errored {
            let reason = if aborted { DoneReason::Cancelled } else { self.stop };
            events.push(AgentEvent::Done {
                usage: self.totals.usage,
                cost: self.totals.cost,
                list_cost: self.totals.list_cost,
                context_size: self.context_size,
                context_window: self.context_window,
                num_turns: self.turns,
                reason,
            });
        }
        // `Done`/`Error` arms the notification path, and `QueueDrained` is what completes it. pi only
        // sends `queue_update` when its queue changed, so a run that never queued anything would leave a
        // notification waiting forever — which also means `--exit-on-done` could never exit.
        if !self.drained {
            self.drained = true;
            events.push(AgentEvent::QueueDrained);
        }
        events
    }

    fn tool_start(&mut self, value: &Value) -> Vec<AgentEvent> {
        let id = value.get("toolCallId").and_then(Value::as_str).unwrap_or_default();
        if id.is_empty() {
            return Vec::new();
        }
        let tool = value.get("toolName").and_then(Value::as_str).unwrap_or("unknown");
        let args = value.get("args").cloned().unwrap_or(Value::Null);
        let path = args.get("path").and_then(Value::as_str).map(str::to_string);
        self.calls.insert(
            id.to_string(),
            Call {
                tool: Arc::from(tool),
                path: path.clone(),
            },
        );
        vec![AgentEvent::ToolStart(Box::new(ToolStartEvent {
            id: id.to_string(),
            tool: Arc::from(tool),
            summary: pi_agent::tools::summarize(tool, &args),
            annotation: pi_agent::tools::start_annotation(tool, &args),
            input: tool_input(tool, &args, path.as_deref()),
            raw_input: (!args.is_null()).then_some(args),
            output: None,
        }))]
    }

    fn tool_update(&mut self, value: &Value) -> Vec<AgentEvent> {
        let Some(id) = value.get("toolCallId").and_then(Value::as_str) else {
            return Vec::new();
        };
        // `partialResult` is a whole result, replaced each flush, so the body shown is the latest one.
        let content = text_of(&value["partialResult"]["content"]);
        vec![AgentEvent::ToolOutput {
            id: id.to_string(),
            content,
        }]
    }

    fn tool_end(&mut self, value: &Value) -> Vec<AgentEvent> {
        let Some(id) = value.get("toolCallId").and_then(Value::as_str) else {
            return Vec::new();
        };
        let call = self.calls.remove(id);
        let tool: Arc<str> = call
            .as_ref()
            .map(|call| Arc::clone(&call.tool))
            .unwrap_or_else(|| Arc::from(value.get("toolName").and_then(Value::as_str).unwrap_or("unknown")));
        let is_error = value.get("isError").and_then(Value::as_bool).unwrap_or(false);
        let result = &value["result"];
        let content = text_of(&result["content"]);
        let path = call.as_ref().and_then(|call| call.path.clone());
        let output = tool_output(tool.as_ref(), result, content, path.clone());
        vec![AgentEvent::ToolDone(Box::new(ToolDoneEvent {
            id: id.to_string(),
            tool,
            annotation: output.annotation(),
            output: Arc::new(output),
            is_error,
            written_path: path,
            duration_ms: value.get("durationMs").and_then(Value::as_u64).unwrap_or(0),
        }))]
    }

    fn queue_update(&mut self, value: &Value) -> Vec<AgentEvent> {
        let steering = strings(&value["steering"]);
        let follow_up = strings(&value["followUp"]);
        let mut events = Vec::new();
        // A message leaving either array is one the host has taken: the client's own queued entry leaves
        // the panel and the transcript draws it, which is exactly `QueueItemConsumed`.
        for text in self.steering.iter().filter(|text| !steering.contains(text)) {
            events.push(AgentEvent::QueueItemConsumed {
                text: text.clone(),
                images: Vec::new(),
            });
        }
        for text in self.follow_up.iter().filter(|text| !follow_up.contains(text)) {
            events.push(AgentEvent::QueueItemConsumed {
                text: text.clone(),
                images: Vec::new(),
            });
        }
        let had = !self.steering.is_empty() || !self.follow_up.is_empty();
        self.steering = steering;
        self.follow_up = follow_up;
        if had && self.steering.is_empty() && self.follow_up.is_empty() {
            self.drained = true;
            events.push(AgentEvent::QueueDrained);
        }
        events
    }

    fn compaction_start(&mut self, value: &Value) -> Vec<AgentEvent> {
        self.compacting = Some(Instant::now());
        self.context_before = self.context_size;
        let mut events = Vec::new();
        // A manual `/compact` is the user's own command; anything else is the context filling up.
        if value.get("reason").and_then(Value::as_str) != Some("manual") {
            events.push(AgentEvent::AutoCompacting {
                context_size: self.context_size,
                context_window: self.context_window,
            });
        }
        events.push(AgentEvent::CompactionStarted);
        events
    }

    fn compaction_end(&mut self, value: &Value) -> Vec<AgentEvent> {
        let result = &value["result"];
        let summary = result.get("summary").and_then(Value::as_str).unwrap_or_default();
        if value.get("aborted").and_then(Value::as_bool) == Some(true) {
            // Nothing was rewritten, so a "compacted" row would be a lie; the error path reports it.
            return value
                .get("errorMessage")
                .and_then(Value::as_str)
                .map(|message| vec![self.error(message)])
                .unwrap_or_default();
        }
        let before = result
            .get("tokensBefore")
            .and_then(Value::as_u64)
            .map(|tokens| tokens as u32)
            .unwrap_or(self.context_before);
        let after = result
            .get("estimatedTokensAfter")
            .and_then(Value::as_u64)
            .map(|tokens| tokens as u32)
            .unwrap_or(self.context_size);
        self.context_size = after;
        self.context_before = after;
        let duration_ms = self
            .compacting
            .take()
            .map(|started| started.elapsed().as_millis() as u64)
            .unwrap_or(0);
        vec![AgentEvent::CompactionDone {
            context_size_before: before,
            context_size_after: after,
            context_window: self.context_window,
            summary: summary.to_string(),
            duration_ms,
        }]
    }

    fn retry_start(&mut self, value: &Value) -> Vec<AgentEvent> {
        vec![AgentEvent::Retry {
            attempt: value.get("attempt").and_then(Value::as_u64).unwrap_or(1) as u32,
            message: value
                .get("errorMessage")
                .and_then(Value::as_str)
                .unwrap_or("the provider failed")
                .to_string(),
            delay_ms: value.get("delayMs").and_then(Value::as_u64).unwrap_or(0),
        }]
    }

    fn retry_end(&mut self, value: &Value) -> Vec<AgentEvent> {
        let success = value.get("success").and_then(Value::as_bool).unwrap_or(true);
        if success {
            return Vec::new();
        }
        let message = value
            .get("finalError")
            .and_then(Value::as_str)
            .unwrap_or("the provider failed and the host stopped retrying");
        vec![self.error(message)]
    }

    /// The one constructor of a synthesised failure. `auth` stays false: pi has no auth event and no auth
    /// command, so the footer's re-login affordance is not rebuilt (ticket 03's Q2).
    fn error(&mut self, message: &str) -> AgentEvent {
        self.errored = true;
        AgentEvent::Error {
            message: message.to_string(),
            auth: false,
            totals: self.totals,
        }
    }
}

/// A string field, or `None` when it is absent/null (pi sends `undefined` as an omitted key). An empty
/// string is a value on purpose: `setStatus`'s clear is the absent key, not the empty text.
fn optional_text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

/// A tool result's typed body, where pi's `details` is rich enough to have one.
///
/// Only `edit` is: `{diff, patch, firstChangedLine}` is the display diff the code view numbers from (the
/// same choice pi's own TUI makes) plus the unified patch kept for "copy as patch". Everything else renders
/// the text `content`, which is what the host sent.
fn tool_output(tool: &str, result: &Value, content: String, path: Option<String>) -> ToolOutput {
    let details = &result["details"];
    if tool == "edit"
        && let Some(diff) = details.get("diff").and_then(Value::as_str)
    {
        return ToolOutput::Diff {
            path: path.unwrap_or_default(),
            diff: diff.to_string(),
            patch: details.get("patch").and_then(Value::as_str).unwrap_or_default().to_string(),
            first_changed_line: details
                .get("firstChangedLine")
                .and_then(Value::as_u64)
                .map(|line| line as usize),
        };
    }
    if let Some(block) = result
        .get("content")
        .and_then(Value::as_array)
        .and_then(|blocks| blocks.iter().find(|block| block.get("type").and_then(Value::as_str) == Some("image")))
    {
        let source = block.get("mimeType").and_then(Value::as_str).and_then(pi_providers::ImageMediaType::from_mime);
        let data = block.get("data").and_then(Value::as_str).unwrap_or_default();
        if let Some(media_type) = source {
            return ToolOutput::Image {
                source: ImageSource::new(media_type, Arc::from(data)),
                text: content,
            };
        }
    }
    ToolOutput::Plain(TextOutput { text: content })
}

/// The code pane's body, when the arguments name a file whose contents it has: `write` is the only tool
/// that sends a whole file, so it is the only one with a highlighted body.
fn tool_input(tool: &str, args: &Value, path: Option<&str>) -> Option<ToolInput> {
    if tool != "write" {
        return None;
    }
    let code = args.get("content").and_then(Value::as_str)?;
    Some(ToolInput::Code {
        language: language_of(path.unwrap_or_default()).to_string(),
        code: code.to_string(),
    })
}

/// A file extension to a highlight key. Deliberately short: an unknown extension highlights as plain text,
/// which is the same thing a wrong guess would.
fn language_of(path: &str) -> &'static str {
    let extension = path.rsplit('.').next().unwrap_or_default();
    match extension {
        "rs" => "rust",
        "ts" | "tsx" | "mts" => "typescript",
        "js" | "jsx" | "mjs" => "javascript",
        "py" => "python",
        "go" => "go",
        "c" | "h" => "c",
        "cpp" | "hpp" | "cc" => "cpp",
        "json" => "json",
        "toml" => "toml",
        "md" => "markdown",
        "sh" | "bash" => "bash",
        "yml" | "yaml" => "yaml",
        "html" => "html",
        "css" => "css",
        "sql" => "sql",
        _ => "text",
    }
}

/// Every text block of a `content` array, joined. pi's tool results are text (or an image plus a note), and
/// the model sees the same text.
fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}

/// The tokens a request carried: input plus both cache buckets. The output is what the answer spent, not
/// what the next request will have to carry.
fn context_tokens(usage: &Value) -> u32 {
    let field = |name: &str| usage.get(name).and_then(Value::as_u64).unwrap_or(0);
    (field("input") + field("cacheRead") + field("cacheWrite")).min(u64::from(u32::MAX)) as u32
}

/// pi's `AgentMessage` as the client's [`Message`].
///
/// The four roles pi's `Message` union has, plus the coding agent's `toolResult` role, are the ones a
/// transcript shows. `system`, `compactionSummary`, `branchSummary`, `custom` and `bashExecution` return
/// `None`: they are context the model reads, not rows the carried renderer has a shape for.
pub(crate) fn message_from_wire(value: &Value) -> Option<Message> {
    let role = value.get("role").and_then(Value::as_str)?;
    match role {
        "user" | "assistant" => match serde_json::from_value::<Message>(value.clone()) {
            Ok(message) => Some(message),
            // One block this crate cannot parse (a provider's new content type) must not lose the
            // message: the text survives as one block.
            Err(_) => {
                let text = text_of(&value["content"]);
                Some(match role {
                    "user" => Message::user(text),
                    _ => Message::assistant(vec![ContentBlock::Text { text }]),
                })
            }
        },
        "toolResult" => {
            let id = value.get("toolCallId").and_then(Value::as_str).unwrap_or_default();
            let is_error = value.get("isError").and_then(Value::as_bool).unwrap_or(false);
            let content = text_of(&value["content"]);
            Some(Message {
                role: pi_providers::Role::User,
                content: vec![ContentBlock::tool_result(id, content, is_error)],
                ..Message::default()
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn translator() -> Translator {
        let mut translator = Translator::new();
        translator.set_context_window(200_000);
        translator
    }

    fn events_of(lines: &[Value]) -> Vec<AgentEvent> {
        let mut translator = translator();
        let mut events = Vec::new();
        for line in lines {
            events.extend(translator.translate(line));
        }
        events
    }

    #[test]
    fn a_text_delta_is_a_text_delta() {
        let events = events_of(&[json!({
            "type": "message_update",
            "usage": {"input": 10, "output": 2, "cacheRead": 5, "cacheWrite": 0},
            "assistantMessageEvent": {"type": "text_delta", "contentIndex": 0, "delta": "hello"}
        })]);
        assert!(matches!(&events[0], AgentEvent::TextDelta { text } if text == "hello"));
    }

    #[test]
    fn a_thinking_delta_is_a_thinking_delta() {
        let events = events_of(&[json!({
            "type": "message_update",
            "usage": {},
            "assistantMessageEvent": {"type": "thinking_delta", "contentIndex": 0, "delta": "hmm"}
        })]);
        assert!(matches!(&events[0], AgentEvent::ThinkingDelta { text } if text == "hmm"));
    }

    #[test]
    fn a_toolcall_start_names_the_call_from_the_wire() {
        // `modes/json-event.ts` adds `id` and `toolName` to this delta precisely so a client needs no
        // lookup; the corpus pins it.
        let events = events_of(&[json!({
            "type": "message_update",
            "usage": {},
            "assistantMessageEvent": {"type": "toolcall_start", "contentIndex": 1, "id": "call_1", "toolName": "bash"}
        })]);
        assert!(matches!(&events[0], AgentEvent::ToolPending { id, name } if id == "call_1" && name == "bash"));
    }

    #[test]
    fn a_tool_call_becomes_a_row_and_a_text_body() {
        let events = events_of(&[
            json!({"type":"tool_execution_start","toolCallId":"c1","toolName":"bash","args":{"command":"ls -la"}}),
            json!({"type":"tool_execution_update","toolCallId":"c1","toolName":"bash","args":{},"partialResult":{"content":[{"type":"text","text":"partial"}],"details":{}}}),
            json!({"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","isError":false,"durationMs":12,"result":{"content":[{"type":"text","text":"total 0"}],"details":{}}}),
        ]);
        let AgentEvent::ToolStart(start) = &events[0] else { panic!("expected a start, got {events:?}") };
        assert_eq!(start.summary, "ls -la");
        assert_eq!(start.id, "c1");
        assert!(matches!(&events[1], AgentEvent::ToolOutput { id, content } if id == "c1" && content == "partial"));
        let AgentEvent::ToolDone(done) = &events[2] else { panic!("expected a done, got {events:?}") };
        assert_eq!(done.output.as_text(), "total 0");
        assert_eq!(done.annotation.as_deref(), Some("1 line"));
        assert_eq!(done.duration_ms, 12);
        assert!(!done.is_error);
    }

    #[test]
    fn an_edit_result_becomes_the_display_diff_and_the_patch() {
        let events = events_of(&[
            json!({"type":"tool_execution_start","toolCallId":"e1","toolName":"edit","args":{"path":"src/e.txt"}}),
            json!({
                "type": "tool_execution_end",
                "toolCallId": "e1",
                "toolName": "edit",
                "isError": false,
                "result": {
                    "content": [{"type":"text","text":"Successfully replaced 1 block(s) in src/e.txt."}],
                    "details": {
                        "diff": " 1 alpha\n-2 beta\n+2 BETA\n 3 gamma",
                        "patch": "--- src/e.txt\n+++ src/e.txt\n@@ -1,3 +1,3 @@\n alpha\n-beta\n+BETA\n gamma\n",
                        "firstChangedLine": 2
                    }
                }
            }),
        ]);
        let AgentEvent::ToolDone(done) = &events[1] else { panic!("expected a done, got {events:?}") };
        let ToolOutput::Diff { path, diff, patch, first_changed_line } = done.output.as_ref() else {
            panic!("expected a diff body, got {:?}", done.output)
        };
        assert_eq!(path, "src/e.txt");
        assert!(diff.starts_with(" 1 alpha"));
        assert!(patch.starts_with("--- src/e.txt"));
        assert_eq!(*first_changed_line, Some(2));
        assert_eq!(done.annotation.as_deref(), Some("+1 -1"));
        assert_eq!(done.written_path.as_deref(), Some("src/e.txt"));
    }

    #[test]
    fn a_write_carries_a_highlightable_body() {
        let events = events_of(&[json!({
            "type": "tool_execution_start",
            "toolCallId": "w1",
            "toolName": "write",
            "args": {"path": "src/main.rs", "content": "fn main() {}"}
        })]);
        let AgentEvent::ToolStart(start) = &events[0] else { panic!("expected a start") };
        assert!(matches!(&start.input, Some(ToolInput::Code { language, code }) if language == "rust" && code == "fn main() {}"));
    }

    #[test]
    fn a_turn_end_completes_the_turn_with_pis_usage() {
        let events = events_of(&[json!({
            "type": "turn_end",
            "message": {
                "role": "assistant",
                "content": [{"type":"text","text":"hello driver"}],
                "api": "openai-completions",
                "provider": "deepseek",
                "model": "deepseek-flash",
                "usage": {"input": 15981, "output": 3, "cacheRead": 5504, "cacheWrite": 0,
                          "cost": {"total": 0.002392292}},
                "stopReason": "stop",
                "timestamp": 1
            },
            "toolResults": []
        })]);
        let AgentEvent::TurnComplete(turn) = &events[0] else { panic!("expected a turn, got {events:?}") };
        assert_eq!(turn.usage.input, 15_981);
        assert_eq!(turn.usage.cache_read, 5_504);
        assert_eq!(turn.cost, Some(0.002392292));
        assert_eq!(turn.model, "deepseek-flash");
        assert_eq!(turn.context_size, Some(15_981 + 5_504));
        assert_eq!(turn.context_window, 200_000);
        assert_eq!(turn.message.text(), "hello driver");
    }

    #[test]
    fn tool_results_are_submitted_as_one_message() {
        let events = events_of(&[json!({
            "type": "turn_end",
            "message": {"role":"assistant","content":[],"model":"m","usage":{},"stopReason":"toolUse"},
            "toolResults": [
                {"role":"toolResult","toolCallId":"c1","toolName":"bash","content":[{"type":"text","text":"out"}],"isError":false},
                {"role":"toolResult","toolCallId":"c2","toolName":"bash","content":[{"type":"text","text":"bad"}],"isError":true}
            ]
        })]);
        let submitted = events
            .iter()
            .find_map(|event| match event {
                AgentEvent::ToolResultsSubmitted { message } => Some(message),
                _ => None,
            })
            .expect("a submitted message");
        let blocks: Vec<&str> = submitted
            .content
            .iter()
            .filter_map(|block| match block {
                ContentBlock::ToolResult { tool_use_id, content, is_error, .. } => {
                    assert!(tool_use_id == "c1" || tool_use_id == "c2");
                    assert_eq!(is_error, &(tool_use_id == "c2"));
                    Some(content.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(blocks, vec!["out", "bad"]);
    }

    #[test]
    fn an_error_delta_synthesises_one_error_row() {
        let events = events_of(&[json!({
            "type": "message_update",
            "usage": {},
            "assistantMessageEvent": {
                "type": "error",
                "reason": "error",
                "error": {"role":"assistant","content":[],"errorMessage":"provider exploded","stopReason":"error"}
            }
        })]);
        assert!(matches!(&events[0], AgentEvent::Error { message, auth, .. } if message == "provider exploded" && !auth));
    }

    #[test]
    fn an_aborted_turn_is_not_an_error_row() {
        let events = events_of(&[json!({
            "type": "message_update",
            "usage": {},
            "assistantMessageEvent": {"type":"error","reason":"aborted","error":{"errorMessage":"aborted"}}
        })]);
        assert!(events.is_empty(), "{events:?}");
    }

    #[test]
    fn a_failed_response_nobody_waits_for_is_an_error() {
        let events = events_of(&[json!({"type":"response","command":"set_model","success":false,"error":"no such model"})]);
        assert!(matches!(&events[0], AgentEvent::Error { message, .. } if message == "no such model"));
    }

    #[test]
    fn a_retry_reports_its_attempt_and_delay() {
        let events = events_of(&[json!({
            "type":"auto_retry_start","attempt":2,"maxAttempts":5,"delayMs":1500,"errorMessage":"overloaded"
        })]);
        assert!(matches!(&events[0], AgentEvent::Retry { attempt, message, delay_ms }
            if *attempt == 2 && message == "overloaded" && *delay_ms == 1500));
    }

    #[test]
    fn a_final_retry_failure_is_an_error() {
        let events = events_of(&[json!({
            "type":"auto_retry_end","success":false,"attempt":5,"finalError":"still overloaded"
        })]);
        assert!(matches!(&events[0], AgentEvent::Error { message, .. } if message == "still overloaded"));
    }

    #[test]
    fn the_queue_diff_feeds_consumption_and_drain() {
        let mut translator = translator();
        // The host announces the message it queued under steering.
        assert!(translator.translate(&json!({"type":"queue_update","steering":["do X"],"followUp":[]})).is_empty());
        // And then takes it: one consumption.
        let taken = translator.translate(&json!({"type":"queue_update","steering":[],"followUp":[]}));
        assert!(matches!(&taken[0], AgentEvent::QueueItemConsumed { text, .. } if text == "do X"));
        assert!(matches!(&taken[1], AgentEvent::QueueDrained));
    }

    /// `<alt+up>` sends `clear_queue`, and the host answers it with the `queue_update` that empties its
    /// arrays. That is the client's own withdrawal: the text is in the composer, so no bubble may claim
    /// the host took it.
    #[test]
    fn a_client_side_withdrawal_is_not_a_consumption() {
        let mut translator = translator();
        let queued = translator.translate(&json!({
            "type": "queue_update", "steering": ["do X"], "followUp": []
        }));
        assert!(queued.is_empty(), "an arrival draws nothing: {queued:?}");

        translator.forget_queue();
        let cleared = translator.translate(&json!({
            "type": "queue_update", "steering": [], "followUp": []
        }));
        assert!(cleared.is_empty(), "a withdrawal is not a send: {cleared:?}");
    }

    #[test]
    fn a_drained_queue_fires_once_so_a_notification_can_complete() {
        let events = events_of(&[
            json!({"type": "agent_start"}),
            json!({"type": "agent_settled", "aborted": false}),
        ]);
        // One `Done` and one `QueueDrained`, in that order: the notification arms on the first and
        // completes on the second.
        assert!(matches!(&events[0], AgentEvent::Done { .. }), "{events:?}");
        assert!(matches!(&events[1], AgentEvent::QueueDrained), "{events:?}");
    }

    #[test]
    fn agent_settled_does_not_follow_an_error_with_done() {
        // An error already ended the run. A `Done` after it would flip the tab's status back to idle and
        // overwrite the error state with a notification that the turn completed.
        let events = events_of(&[
            json!({"type": "agent_start"}),
            json!({"type":"response","command":"prompt","success":false,"error":"no model"}),
            json!({"type": "agent_settled", "aborted": false}),
        ]);
        assert!(matches!(&events[0], AgentEvent::Error { .. }), "{events:?}");
        assert!(!events.iter().any(|event| matches!(event, AgentEvent::Done { .. })), "{events:?}");
    }

    #[test]
    fn a_compaction_reports_its_sizes() {
        let mut translator = translator();
        let started = translator.translate(&json!({"type":"compaction_start","reason":"threshold"}));
        assert!(matches!(&started[0], AgentEvent::AutoCompacting { context_window: 200_000, .. }));
        assert!(matches!(&started[1], AgentEvent::CompactionStarted));
        let done = translator.translate(&json!({
            "type":"compaction_end","reason":"threshold","aborted":false,
            "result":{"summary":"sum","tokensBefore":150000,"estimatedTokensAfter":32000}
        }));
        let AgentEvent::CompactionDone { context_size_before, context_size_after, summary, .. } = &done[0] else {
            panic!("expected a compaction, got {done:?}")
        };
        assert_eq!((*context_size_before, *context_size_after), (150_000, 32_000));
        assert_eq!(summary, "sum");
    }

    #[test]
    fn a_manual_compaction_is_not_announced_as_automatic() {
        let events = events_of(&[json!({"type":"compaction_start","reason":"manual"})]);
        assert!(matches!(&events[0], AgentEvent::CompactionStarted));
        assert_eq!(events.len(), 1);
    }

    /// A `select` is an option list, not a permission ask: the title is the frame's, the options keep the
    /// host's order, and nothing here decides what the answer means. The strings are the ones the live
    /// `ask_user_question` run put on the wire.
    #[test]
    fn a_select_dialog_carries_its_options_in_order() {
        let mut translator = translator();
        let events = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"d1","method":"select","title":"[H] Pick one",
            "options":["1. Alpha — a","2. Beta — b","3. Type something."]
        }));
        assert_eq!(events.len(), 1, "one dialog and no answer from here: {events:?}");
        let AgentEvent::SelectOptions { id, title, options } = &events[0] else {
            panic!("expected an option dialog, got {:?}", events)
        };
        assert_eq!(id, "d1");
        assert_eq!(title, "[H] Pick one");
        assert_eq!(
            options,
            &vec![
                "1. Alpha — a".to_string(),
                "2. Beta — b".to_string(),
                "3. Type something.".to_string()
            ]
        );
    }

    /// A `select` with no `options` key opens an empty dialog rather than inventing a row: `options` is
    /// the only thing the answer may name.
    #[test]
    fn a_select_without_options_is_an_empty_list() {
        let mut translator = translator();
        let events = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"d2","method":"select","title":"Nothing"
        }));
        assert!(matches!(&events[0], AgentEvent::SelectOptions { options, .. } if options.is_empty()));
    }

    /// `confirm` carries its `message`, and a host that sends none leaves it absent rather than blank.
    #[test]
    fn a_confirm_dialog_carries_its_message_when_it_has_one() {
        let mut translator = translator();
        let events = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"d3","method":"confirm",
            "title":"Clear session?","message":"All messages will be lost."
        }));
        let AgentEvent::Confirmation { id, title, message } = &events[0] else {
            panic!("expected a confirm dialog, got {:?}", events)
        };
        assert_eq!(id, "d3");
        assert_eq!(title, "Clear session?");
        assert_eq!(message.as_deref(), Some("All messages will be lost."));

        // The generic channel: the extension's kind and payload pass through untouched, because only the
        // extension knows what its own kind means.
        let request = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"d10","method":"custom_request",
            "kind":"questionnaire","params":{"questions":[{"question":"Which engine?","header":"Store",
            "options":[{"label":"SQLite","description":"One file."}]}]}
        }));
        let AgentEvent::CustomRequest { id, kind, params } = &request[0] else {
            panic!("expected a custom request, got {:?}", request)
        };
        assert_eq!(id, "d10");
        assert_eq!(kind, "questionnaire");
        assert_eq!(params["questions"][0]["header"], json!("Store"));
        // A payload the wire omitted is `null`, so the client refuses the kind instead of drawing a window
        // out of nothing.
        let bare_request = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"d11","method":"custom_request","kind":"other"
        }));
        assert!(matches!(&bare_request[0], AgentEvent::CustomRequest { params, .. } if params.is_null()));

        let bare = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"d4","method":"confirm","title":"Continue?"
        }));
        assert!(matches!(&bare[0], AgentEvent::Confirmation { message: None, .. }));
    }

    /// The wire spec's own `input` example: one line, a grey placeholder, no value, and the dialog is
    /// answered by the client rather than refused here.
    #[test]
    fn an_input_dialog_opens_a_one_line_prompt() {
        let mut translator = translator();
        let events = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-3","method":"input",
            "title":"Enter a value","placeholder":"type something..."
        }));
        assert_eq!(events.len(), 1, "the dialog is the client's to answer: {events:?}");
        let AgentEvent::TextPrompt { id, title, placeholder, prefill, multiline } = &events[0] else {
            panic!("expected a text prompt, got {:?}", events)
        };
        assert_eq!(id, "uuid-3");
        assert_eq!(title, "Enter a value");
        assert_eq!(placeholder.as_deref(), Some("type something..."));
        assert_eq!(prefill, &None);
        assert!(!multiline);
    }

    /// `editor` words its starting text `prefill`, and a host that says `value` instead is understood
    /// rather than dropped: the rest of the wire calls a dialog's text `value`.
    #[test]
    fn an_editor_dialog_takes_its_prefill_from_either_spelling() {
        let mut translator = translator();
        let events = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-4","method":"editor",
            "title":"Edit some text","prefill":"Line 1\nLine 2\nLine 3"
        }));
        let AgentEvent::TextPrompt { prefill, multiline, placeholder, .. } = &events[0] else {
            panic!("expected a text prompt, got {:?}", events)
        };
        assert_eq!(prefill.as_deref(), Some("Line 1\nLine 2\nLine 3"));
        assert!(multiline);
        assert_eq!(placeholder, &None);

        let valued = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-4b","method":"editor","title":"t","value":"typed"
        }));
        assert!(matches!(&valued[0], AgentEvent::TextPrompt { prefill: Some(text), .. } if text == "typed"));
    }

    #[test]
    fn set_status_sets_a_key_and_an_absent_text_clears_it() {
        let mut translator = translator();
        let set = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-6","method":"setStatus",
            "statusKey":"my-ext","statusText":"Turn 3 running..."
        }));
        assert!(matches!(&set[0], AgentEvent::ExtensionStatus { key, text: Some(text) }
            if key == "my-ext" && text == "Turn 3 running..."));

        // `statusText: undefined` is the clear, and JSON drops the key for it.
        let clear = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-6b","method":"setStatus","statusKey":"my-ext"
        }));
        assert!(matches!(&clear[0], AgentEvent::ExtensionStatus { key, text: None } if key == "my-ext"));
    }

    #[test]
    fn set_widget_carries_lines_and_an_absent_array_clears_it() {
        let mut translator = translator();
        let set = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-7","method":"setWidget","widgetKey":"my-ext",
            "widgetLines":["--- My Widget ---","Line 1","Line 2"],"widgetPlacement":"aboveEditor"
        }));
        let AgentEvent::ExtensionWidget { key, lines, below } = &set[0] else {
            panic!("expected a widget, got {:?}", set)
        };
        assert_eq!(key, "my-ext");
        assert_eq!(lines.as_ref().map(Vec::len), Some(3));
        assert!(!below);

        let below_it = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-7b","method":"setWidget","widgetKey":"w",
            "widgetLines":["x"],"widgetPlacement":"belowEditor"
        }));
        assert!(matches!(&below_it[0], AgentEvent::ExtensionWidget { below: true, .. }));

        let clear = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-7c","method":"setWidget","widgetKey":"my-ext"
        }));
        assert!(matches!(&clear[0], AgentEvent::ExtensionWidget { key, lines: None, .. } if key == "my-ext"));
    }

    #[test]
    fn set_title_and_set_editor_text_are_two_fire_and_forget_events() {
        let mut translator = translator();
        let title = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-8","method":"setTitle","title":"pi - my project"
        }));
        assert!(matches!(&title[0], AgentEvent::ExtensionTitle { title } if title == "pi - my project"));
        let text = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"uuid-9","method":"set_editor_text",
            "text":"prefilled text for the user"
        }));
        assert!(matches!(&text[0], AgentEvent::EditorText { text } if text == "prefilled text for the user"));
    }

    #[test]
    fn a_notification_is_a_notice_and_needs_no_answer() {
        let mut translator = translator();
        let events = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"d3","method":"notify","message":"done"
        }));
        assert!(matches!(&events[0], AgentEvent::Notice { text } if text == "done"));
    }

    /// A method pi adds later, or one RPC mode degrades to a no-op, must not cost a row or an answer:
    /// `custom` and the editor-shape setters are refused on pi's own side, so nothing arrives for them.
    #[test]
    fn an_unknown_fire_and_forget_method_produces_no_row() {
        let mut translator = translator();
        let events = translator.ui_request(&json!({
            "type":"extension_ui_request","id":"d","method":"setFooter"
        }));
        assert!(events.is_empty(), "{:?}", events);
    }

    #[test]
    fn tool_result_images_keep_their_payload_out_of_the_text() {
        let events = events_of(&[
            json!({"type":"tool_execution_start","toolCallId":"r1","toolName":"read","args":{"path":"a.png"}}),
            json!({"type":"tool_execution_end","toolCallId":"r1","toolName":"read","isError":false,
                   "result":{"content":[
                       {"type":"text","text":"Read image file a.png"},
                       {"type":"image","data":"AAAA","mimeType":"image/png"}
                   ],"details":{}}}),
        ]);
        let AgentEvent::ToolDone(done) = &events[1] else { panic!("expected a done") };
        let ToolOutput::Image { source, text } = done.output.as_ref() else {
            panic!("expected an image body, got {:?}", done.output)
        };
        assert_eq!(source.media_type, pi_providers::ImageMediaType::Png);
        assert_eq!(source.data.as_ref(), "AAAA");
        assert_eq!(text, "Read image file a.png");
    }

    #[test]
    fn a_user_message_round_trips_through_the_wire_shape() {
        let message = message_from_wire(&json!({
            "role":"user","content":[{"type":"text","text":"hi"}],"timestamp":1
        }))
        .expect("a user message");
        assert_eq!(message.role, pi_providers::Role::User);
        assert_eq!(message.text(), "hi");
    }

    #[test]
    fn the_corpus_fixture_translates_without_panicking() {
        // The recorded corpus is the drift detector; translating it is the driver's own smoke test.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.scratch/tui-rust/fixtures/text.jsonl");
        let Ok(text) = std::fs::read_to_string(path) else {
            eprintln!("no fixture at {path}");
            return;
        };
        let mut translator = translator();
        let mut count = 0;
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let Ok(value) = serde_json::from_str::<Value>(line) else { continue };
            if value.get("type").and_then(Value::as_str) == Some("extension_ui_request") {
                let _ = translator.ui_request(&value);
            } else {
                let _ = translator.translate(&value);
            }
            count += 1;
        }
        assert!(count > 100, "only {count} lines translated");
    }

    #[test]
    fn unrendered_session_events_produce_nothing() {
        for line in [
            json!({"type":"message_start","message":{"role":"assistant","content":[]}}),
            json!({"type":"message_end","message":{"role":"assistant","content":[]}}),
            json!({"type":"entry_appended","entry":{"type":"custom","customType":"x"}}),
            json!({"type":"session_info_changed","name":"n"}),
            json!({"type":"thinking_level_changed","level":"high"}),
            json!({"type":"summarization_retry_finished"}),
            json!({"type":"bash_execution_update","id":"b","delta":"x"}),
            json!({"type":"agent_end","messages":[]}),
        ] {
            let events = events_of(&[line.clone()]);
            assert!(events.is_empty(), "{line} produced {events:?}");
        }
    }
}
