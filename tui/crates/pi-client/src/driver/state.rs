//! The host's session as the client reads it: the transcript, the state, the stats and the model catalogue.
//!
//! Three measured facts shape this module, all from `.scratch/tui-maki/results/wire-storage-models.md`:
//!
//! - **The wire's model object is not this crate's `Model`.** pi sends `contextWindow`, `maxTokens` and a
//!   `cost` object (`{input, output, cacheRead, cacheWrite}`); [`pi_providers::Model`] stores
//!   `context_window`, `max_tokens` and `pricing`. A direct `serde` read silently fails, so the mapping is
//!   written out here, once, and tested against a live payload.
//! - **`get_messages` is the only call that returns the conversation projected** (`AgentMessage[]`, after
//!   compaction and context edits). `get_entries` returns on-disk entries a client would have to project
//!   itself, and `get_tree` returns a tree; neither is the transcript.
//! - **`entry_appended` does not carry message entries.** It fires for entries appended off the agent-event
//!   path (`custom`, `session_info`, `compaction`, context edits), while messages are announced by
//!   `message_start`/`message_end`. Ticket 03's "then `entry_appended` per entry" therefore builds the
//!   transcript from `message_end` in practice; this module still accepts a `message` entry, because pi's
//!   own format allows one (`pi.appendEntry`) and the driver must not be surprised by it.
//!
//! What this is not: a second session store. The client's own file (`pi_storage`) keeps what the *client*
//! rendered; this is the host's answer, read at connect and kept current for the model picker, the title and
//! the context gauge.

use std::path::PathBuf;
use std::sync::Arc;

use pi_providers::{
    ContentBlock, Message, Model, ModelList, ModelPricing, Role, ThinkingConfig, TokenUsage,
};
use serde_json::Value;

/// How much of the context window a session is using, as `get_session_stats` reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContextUsage {
    /// `None` right after a compaction, before a post-compaction response gives a real count.
    pub tokens: Option<u64>,
    pub context_window: u32,
    pub percent: Option<f32>,
}

/// `get_session_stats`. The per-model rows a `/usage` screen wants are **not** on the wire: the host sends
/// one session's totals, so a client that wants a breakdown recomputes it from `get_entries`, which is
/// ticket 06's call to make.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionStats {
    pub user_messages: u64,
    pub assistant_messages: u64,
    pub tool_calls: u64,
    pub tool_results: u64,
    /// Message *entries*, including pre-compaction history: not `get_state.messageCount`.
    pub total_messages: u64,
    pub tokens: TokenUsage,
    pub cost: f64,
    pub context: Option<ContextUsage>,
}

/// The host's session, as everything the client reads off the wire.
#[derive(Debug, Clone, Default)]
pub struct HostSession {
    pub session_id: String,
    /// The path the host persists to. It can exist before the file does: pi assigns it at `newSession()`
    /// and creates the file when the session first holds a conversation.
    pub session_file: Option<PathBuf>,
    pub name: Option<String>,
    pub model: Option<Model>,
    pub thinking: ThinkingConfig,
    pub streaming: bool,
    pub compacting: bool,
    pub message_count: u64,
    pub pending_message_count: u64,
    /// The projected conversation, in order. Seeded from `get_messages`, extended by `message_end` and by
    /// a `message` entry, and taken back at a retry, which [`Self::omit_failed_attempt`] explains.
    pub messages: Vec<Message>,
    /// The `stopReason` of the newest assistant row, as its `message_end` reported it. pi omits an attempt
    /// that the overflow path recovers from only while it did not stop cleanly — `willRetry` there is
    /// `stopReason !== "stop"` — so a completed answer that merely overflowed stays a row.
    last_stop: Option<String>,
    /// Bumped whenever [`Self::messages`] changes. A tab mirrors this conversation into its own session,
    /// and this is what tells it there is something to take without comparing two lists every frame.
    pub transcript: u64,
    pub stats: Option<SessionStats>,
    pub models: ModelList,
}

impl HostSession {
    /// `get_state`'s `data`.
    pub fn apply_state(&mut self, data: &Value) {
        if let Some(model) = data.get("model").and_then(model_from_wire) {
            self.model = Some(model);
        }
        if let Some(level) = data.get("thinkingLevel").and_then(Value::as_str) {
            self.thinking = ThinkingConfig::parse(level, ThinkingConfig::Off).unwrap_or_default();
        }
        self.streaming = data.get("isStreaming").and_then(Value::as_bool).unwrap_or(false);
        self.compacting = data.get("isCompacting").and_then(Value::as_bool).unwrap_or(false);
        self.session_file = data
            .get("sessionFile")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .or_else(|| self.session_file.take());
        if let Some(id) = data.get("sessionId").and_then(Value::as_str) {
            self.session_id = id.to_string();
        }
        self.name = data
            .get("sessionName")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| self.name.take());
        self.message_count = data.get("messageCount").and_then(Value::as_u64).unwrap_or(0);
        self.pending_message_count = data
            .get("pendingMessageCount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
    }

    /// `get_messages`'s `data`. Replaces the transcript: the host is the only authority on it, and the
    /// rows it answers carry no stop reason for [`Self::last_stop`] to keep.
    pub fn apply_messages(&mut self, data: &Value) {
        self.messages = data
            .get("messages")
            .and_then(Value::as_array)
            .map(|messages| messages.iter().filter_map(super::translate::message_from_wire).collect())
            .unwrap_or_default();
        self.last_stop = None;
        self.transcript += 1;
    }

    /// One conversation row the host announced. Every change to [`Self::messages`] arrives here, so the
    /// counter a mirroring tab reads cannot miss one.
    fn push_message(&mut self, message: Message) {
        self.messages.push(message);
        self.transcript += 1;
    }

    /// `get_available_models`'s `data`.
    pub fn apply_models(&mut self, data: &Value) -> ModelList {
        let models = data
            .get("models")
            .and_then(Value::as_array)
            .map(|models| models.iter().filter_map(model_from_wire).collect())
            .unwrap_or_default();
        self.models = ModelList { models };
        self.models.clone()
    }

    /// `get_session_stats`'s `data`.
    pub fn apply_stats(&mut self, data: &Value) {
        let tokens = data.get("tokens");
        let field = |name: &str| {
            tokens
                .and_then(|tokens| tokens.get(name))
                .and_then(Value::as_u64)
                .unwrap_or(0)
        };
        let context = data.get("contextUsage").map(|usage| ContextUsage {
            tokens: usage.get("tokens").and_then(Value::as_u64),
            context_window: usage
                .get("contextWindow")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            percent: usage.get("percent").and_then(Value::as_f64).map(|percent| percent as f32),
        });
        self.stats = Some(SessionStats {
            user_messages: data.get("userMessages").and_then(Value::as_u64).unwrap_or(0),
            assistant_messages: data.get("assistantMessages").and_then(Value::as_u64).unwrap_or(0),
            tool_calls: data.get("toolCalls").and_then(Value::as_u64).unwrap_or(0),
            tool_results: data.get("toolResults").and_then(Value::as_u64).unwrap_or(0),
            total_messages: data.get("totalMessages").and_then(Value::as_u64).unwrap_or(0),
            tokens: TokenUsage {
                input: field("input"),
                output: field("output"),
                cache_creation: field("cacheWrite"),
                cache_read: field("cacheRead"),
                cost: data.get("cost").and_then(Value::as_f64),
            },
            cost: data.get("cost").and_then(Value::as_f64).unwrap_or(0.0),
            context,
        });
    }

    /// One event that changes what this structure holds. Rows pi sends that the client renders from the
    /// event itself (`message_update`, tool lifecycle) are not applied twice: the transcript here is what
    /// the host says it has, and a delta is not a message yet.
    pub fn observe(&mut self, value: &Value) {
        match value.get("type").and_then(Value::as_str) {
            Some("message_end") => {
                if let Some(message) = value.get("message").and_then(super::translate::message_from_wire) {
                    if message.role == Role::Assistant {
                        self.last_stop = value
                            .get("message")
                            .and_then(|message| message.get("stopReason"))
                            .and_then(Value::as_str)
                            .map(str::to_string);
                    }
                    self.push_message(message);
                }
            }
            Some("entry_appended") => {
                let entry = &value["entry"];
                match entry.get("type").and_then(Value::as_str) {
                    Some("message") => {
                        if let Some(message) =
                            entry.get("message").and_then(super::translate::message_from_wire)
                        {
                            self.push_message(message);
                        }
                    }
                    Some("session_info") => {
                        self.name = entry.get("name").and_then(Value::as_str).map(str::to_string);
                    }
                    Some("thinking_level_change") => {
                        if let Some(level) = entry.get("thinkingLevel").and_then(Value::as_str) {
                            self.thinking =
                                ThinkingConfig::parse(level, ThinkingConfig::Off).unwrap_or_default();
                        }
                    }
                    Some("model_change") => {
                        let provider = entry.get("provider").and_then(Value::as_str);
                        let id = entry.get("modelId").and_then(Value::as_str);
                        if let (Some(provider), Some(id)) = (provider, id)
                            && let Some(model) = self.models.find(&format!("{provider}/{id}"))
                        {
                            self.model = Some(model.clone());
                        }
                    }
                    // A compaction, branch summary, custom or label entry is not a transcript row.
                    _ => {}
                }
            }
            Some("session_info_changed") => {
                self.name = value.get("name").and_then(Value::as_str).map(str::to_string);
            }
            Some("thinking_level_changed") => {
                if let Some(level) = value.get("level").and_then(Value::as_str) {
                    self.thinking = ThinkingConfig::parse(level, ThinkingConfig::Off).unwrap_or_default();
                }
            }
            Some("agent_start") => self.streaming = true,
            Some("agent_settled") => self.streaming = false,
            // pi retries a turn whose stream died, and the retry is what omits the failed attempt
            // from the projection. See [`Self::omit_failed_attempt`].
            Some("auto_retry_start") => self.omit_failed_attempt(),
            // pi's other omission: a response that overflowed or stopped short is dropped from the
            // projection before the recovery compaction, and one that stopped cleanly is kept.
            Some("compaction_start") => self.omit_overflowed_attempt(value),
            _ => {}
        }
    }

    /// pi's `_omitRecoveryAttempt`, done at the retry that asks for it.
    ///
    /// A retryable failure keeps its place in pi's raw history and is dropped from the projection by a
    /// `context_edit` whose replacement is null — the last assistant message and every result for its
    /// own calls, and nothing else. That entry names the target by entry id, which a `message_end`
    /// never carries, so the retry is the point the mirror can act on: it is emitted only from
    /// `_prepareRetry`, and the failed attempt is the host's last assistant message.
    ///
    /// Without this the mirror keeps the attempt the host no longer holds, and a failure that landed
    /// after the whole answer had arrived renders that answer twice: once for the attempt, once for the
    /// retry. A resume hides it, because `get_messages` answers the projection.
    fn omit_failed_attempt(&mut self) {
        let Some(index) = self
            .messages
            .iter()
            .rposition(|message| message.role == Role::Assistant)
        else {
            return;
        };
        let calls: Vec<String> = self.messages[index]
            .content
            .iter()
            .filter_map(|block| match block {
                ContentBlock::ToolUse { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect();
        let mut rest = self.messages.split_off(index).into_iter();
        // The first row out of the split is the attempt itself.
        rest.next();
        for message in rest {
            let answers_the_attempt = message.content.iter().any(|block| match block {
                ContentBlock::ToolResult { tool_use_id, .. } => {
                    calls.iter().any(|id| id == tool_use_id)
                }
                _ => false,
            });
            if !answers_the_attempt {
                self.messages.push(message);
            }
        }
        self.last_stop = None;
        self.transcript += 1;
    }

    /// [`Self::omit_failed_attempt`] for the recovery pi runs when a response overflowed the context or
    /// stopped short: `_checkCompaction` omits that attempt and then compacts, and it compacts without
    /// omitting one that stopped cleanly, because that one is an answer the model can continue from.
    fn omit_overflowed_attempt(&mut self, value: &Value) {
        if value.get("reason").and_then(Value::as_str) != Some("overflow") {
            return;
        }
        let Some(stop) = self.last_stop.as_deref() else {
            return;
        };
        if stop == "stop" {
            return;
        }
        self.omit_failed_attempt();
    }

    /// One line for a startup notice: which session the host is on and which model. `None` until
    /// `get_state` has answered.
    pub fn label(&self) -> Option<String> {
        let model = self.model.as_ref()?;
        Some(match &self.name {
            Some(name) => format!("{name} · {}", model.spec()),
            None => model.spec(),
        })
    }
}

/// One entry of the wire's model array as this crate's [`Model`].
///
/// Every field is read by name because the wire's spelling is not the crate's: `contextWindow`,
/// `maxTokens`, and a `cost` object whose keys are the price fields. Unknown keys (`baseUrl`,
/// `thinkingLevelMap`, `compat`) are provider plumbing the client has no use for and is not given.
pub(crate) fn model_from_wire(value: &Value) -> Option<Model> {
    let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_string);
    let cost = value.get("cost");
    let price = |name: &str, key: &str| {
        cost.and_then(|cost| cost.get(key))
            .and_then(Value::as_f64)
            .unwrap_or_else(|| {
                let _ = name;
                0.0
            })
    };
    Some(Model {
        provider: text("provider")?,
        id: text("id")?,
        name: text("name").unwrap_or_else(|| text("id").unwrap_or_default()),
        api: text("api"),
        context_window: value.get("contextWindow").and_then(Value::as_u64).unwrap_or(0) as u32,
        max_tokens: value.get("maxTokens").and_then(Value::as_u64).unwrap_or(0) as u32,
        pricing: ModelPricing {
            input: price("input", "input"),
            output: price("output", "output"),
            cache_read: price("cacheRead", "cacheRead"),
            cache_write: price("cacheWrite", "cacheWrite"),
        },
        input: value
            .get("input")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter_map(|name| match name {
                        "text" => Some(pi_providers::model::InputModality::Text),
                        "image" => Some(pi_providers::model::InputModality::Image),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        reasoning: value.get("reasoning").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// What the palette says about a command the host listed without a description. The source is the one
/// thing pi always sends, and a row with no words on it is a row the user cannot read.
fn source_label(source: &str) -> &'static str {
    match source {
        "extension" => "extension command",
        "prompt" => "prompt template",
        "skill" => "skill",
        // A source a future pi adds: the row falls back to the command's own name (`summary`).
        _ => "",
    }
}

/// `get_commands`'s `data` as the palette's custom commands.
///
/// pi's entry is `{name, description, source, sourceInfo}`. All three of its sources are commands the user
/// can type: `extension` (the extension's own handler), `prompt` (a template file) and `skill` (a skill,
/// listed with a `skill:` prefix in its name). The host expands any of them, so none of them needs a body
/// here — see [`pi_agent::command::CustomCommand::host_command`], which is the command line the client
/// sends instead.
pub(crate) fn commands_from_wire(data: &Value) -> Vec<pi_agent::command::CustomCommand> {
    data.get("commands")
        .and_then(Value::as_array)
        .map(|commands| {
            commands
                .iter()
                .filter_map(|command| {
                    let name = command.get("name").and_then(Value::as_str)?;
                    // The tree navigation is the client's own gesture, sent as a prompt for this
                    // repository's `tree-nav` extension: listing it here would offer a command a user
                    // cannot usefully type, so it is not a palette row.
                    if name == crate::driver::command::TREE_COMMAND {
                        return None;
                    }
                    let source = command
                        .get("source")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    // `description` is optional for an extension command, and a blank one draws a blank
                    // line in the palette, so the source stands in for it.
                    let description = command
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                        .unwrap_or_else(|| source_label(source));
                    Some(pi_agent::command::CustomCommand::host_command(
                        name,
                        description,
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The text a message carries, for a caller that wants one line (a title, a log).
#[cfg(test)]
pub(crate) fn message_text(message: &Message) -> String {
    message
        .content
        .iter()
        .filter_map(|block| match block {
            pi_providers::ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

/// A shared handle to the host's session, because the pump writes it and the UI reads it.
pub(crate) type SharedSession = Arc<arc_swap::ArcSwap<HostSession>>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The live `get_state` payload, trimmed to the fields a client reads (probed on pi 1.6.1).
    fn live_state() -> Value {
        json!({
            "model": {
                "id": "deepseek-flash",
                "name": "DeepSeek V4.1 Flash",
                "api": "openai-completions",
                "provider": "deepseek",
                "baseUrl": "http://10.16.2.9:8317/v1",
                "reasoning": true,
                "thinkingLevelMap": {"high": "high"},
                "input": ["text", "image"],
                "cost": {"input": 0.14, "output": 0.28, "cacheRead": 0.028, "cacheWrite": 0},
                "contextWindow": 1000000,
                "maxTokens": 384000,
                "compat": {"thinkingFormat": "deepseek"}
            },
            "thinkingLevel": "high",
            "isStreaming": false,
            "isCompacting": false,
            "steeringMode": "all",
            "followUpMode": "one-at-a-time",
            "sessionFile": "/tmp/s.jsonl",
            "sessionId": "01a226bd",
            "autoCompactionEnabled": true,
            "messageCount": 2,
            "pendingMessageCount": 0
        })
    }

    /// One retryable attempt's failure: the whole answer arrived, then the stream died, so the failed
    /// message carries the same text the retry will deliver again.
    fn failed_answer_end() -> Value {
        json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"the same answer"}],
            "model":"m","usage":{},"stopReason":"error","errorMessage":"partial response","timestamp":2}})
    }

    fn answer_end() -> Value {
        json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"the same answer"}],
            "model":"m","usage":{},"stopReason":"stop","timestamp":3}})
    }

    /// A failed attempt that asked for a call, the result for that call, and one from another call.
    fn failed_call_end() -> Value {
        json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"toolCall","id":"c1","name":"bash","arguments":{"command":"ls"}}],
            "model":"m","usage":{},"stopReason":"error","errorMessage":"partial response","timestamp":1}})
    }

    fn answered_call_end() -> Value {
        json!({"type":"message_end","message":{
            "role":"toolResult","toolCallId":"c1","toolName":"bash",
            "content":[{"type":"text","text":"out"}],"isError":false,"timestamp":2}})
    }

    fn other_result_end() -> Value {
        json!({"type":"message_end","message":{
            "role":"toolResult","toolCallId":"c9","toolName":"bash",
            "content":[{"type":"text","text":"other"}],"isError":false,"timestamp":3}})
    }

    /// A retryable failure's `auto_retry_start`: the one event that omits an attempt from the host's
    /// projection, and so the one the mirror takes it back on.
    fn retry_started() -> Value {
        json!({"type":"auto_retry_start","attempt":1,"maxAttempts":3,"delayMs":1,"errorMessage":"partial response"})
    }

    #[test]
    fn the_wire_model_maps_onto_the_crates_model() {
        let model = model_from_wire(live_state().get("model").unwrap()).expect("a model");
        assert_eq!(model.spec(), "deepseek/deepseek-flash");
        assert_eq!(model.name, "DeepSeek V4.1 Flash");
        assert_eq!(model.context_window, 1_000_000);
        assert_eq!(model.max_tokens, 384_000);
        assert!(model.reasoning);
        assert!((model.pricing.input - 0.14).abs() < f64::EPSILON);
        assert!((model.pricing.cache_read - 0.028).abs() < f64::EPSILON);
        assert!(model.supports_images());
    }

    #[test]
    fn get_state_fills_the_session() {
        let mut session = HostSession::default();
        session.apply_state(&live_state());
        assert_eq!(session.session_id, "01a226bd");
        assert_eq!(session.session_file.as_deref(), Some(std::path::Path::new("/tmp/s.jsonl")));
        assert_eq!(session.thinking, ThinkingConfig::Effort(pi_providers::Effort::High));
        assert_eq!(session.message_count, 2);
        assert!(!session.streaming);
        assert_eq!(session.model.as_ref().map(Model::spec).as_deref(), Some("deepseek/deepseek-flash"));
    }

    #[test]
    fn a_missing_model_key_leaves_no_model() {
        // `get_state.model` is absent when no model is selected, and that is not an error.
        let mut session = HostSession::default();
        session.apply_state(&json!({"thinkingLevel": "off", "sessionId": "x"}));
        assert!(session.model.is_none());
        assert!(session.label().is_none());
    }

    #[test]
    fn the_transcript_is_the_hosts_projection() {
        let mut session = HostSession::default();
        session.apply_messages(&json!({"messages": [
            {"role":"user","content":[{"type":"text","text":"hi"}],"timestamp":1},
            {"role":"assistant","content":[{"type":"text","text":"hello"}],"model":"m","usage":{},"stopReason":"stop","timestamp":2},
            {"role":"toolResult","toolCallId":"c1","toolName":"bash","content":[{"type":"text","text":"out"}],"isError":false,"timestamp":3}
        ]}));
        assert_eq!(session.messages.len(), 3);
        assert_eq!(session.transcript, 1, "a projection is one change for a mirroring tab");
        assert_eq!(message_text(&session.messages[0]), "hi");
        assert_eq!(message_text(&session.messages[1]), "hello");
        assert!(matches!(
            &session.messages[2].content[0],
            pi_providers::ContentBlock::ToolResult { tool_use_id, .. } if tool_use_id == "c1"
        ));
    }

    #[test]
    fn a_message_ends_up_in_the_transcript_but_a_delta_does_not() {
        let mut session = HostSession::default();
        session.observe(&json!({"type":"message_update","usage":{},"assistantMessageEvent":{"type":"text_delta","delta":"x"}}));
        assert!(session.messages.is_empty(), "a delta is not a message");
        assert_eq!(session.transcript, 0, "a delta is nothing for a mirror to take");
        session.observe(&json!({"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"done"}],"model":"m","usage":{},"stopReason":"stop"}}));
        assert_eq!(session.messages.len(), 1);
        assert_eq!(session.transcript, 1);
        assert_eq!(message_text(&session.messages[0]), "done");
    }

    #[test]
    fn a_session_info_entry_names_the_session() {
        let mut session = HostSession::default();
        session.observe(&json!({"type":"entry_appended","entry":{"type":"session_info","name":"tidy-name"}}));
        assert_eq!(session.name.as_deref(), Some("tidy-name"));
        session.observe(&json!({"type":"session_info_changed","name":"renamed"}));
        assert_eq!(session.name.as_deref(), Some("renamed"));
    }

    #[test]
    fn an_unknown_entry_changes_nothing() {
        let mut session = HostSession::default();
        session.observe(&json!({"type":"entry_appended","entry":{"type":"custom","customType":"rlm-tools"}}));
        assert!(session.messages.is_empty());
        assert!(session.name.is_none());
    }

    #[test]
    fn stats_carry_what_the_usage_screen_needs() {
        let mut session = HostSession::default();
        session.apply_stats(&json!({
            "sessionFile": "/tmp/s.jsonl", "sessionId": "x",
            "userMessages": 5, "assistantMessages": 5, "toolCalls": 12, "toolResults": 12,
            "totalMessages": 22,
            "tokens": {"input": 50000, "output": 10000, "cacheRead": 40000, "cacheWrite": 5000, "total": 105000},
            "cost": 0.45,
            "contextUsage": {"tokens": 60000, "contextWindow": 200000, "percent": 30}
        }));
        let stats = session.stats.as_ref().expect("stats");
        assert_eq!(stats.total_messages, 22);
        assert_eq!(stats.tokens.cache_read, 40_000);
        assert!((stats.cost - 0.45).abs() < f64::EPSILON);
        let context = stats.context.expect("context usage");
        assert_eq!(context.tokens, Some(60_000));
        assert_eq!(context.percent, Some(30.0));
    }

    /// A live `get_commands` answer: one of each source, and the extension row carries no description
    /// because an extension command's is optional (`@narumitw/pi-btw`'s `/btw` is the one that exposed it).
    fn commands_payload() -> Value {
        json!({"commands": [
            {"name": "btw", "source": "extension", "sourceInfo": {"source": "package"}},
            {"name": "fix-tests", "description": "Fix failing tests", "source": "prompt"},
            {"name": "skill:pdf", "description": "Read a PDF", "source": "skill"},
        ]})
    }

    #[test]
    fn every_wire_command_sends_its_command_line_not_an_empty_body() {
        let commands = commands_from_wire(&commands_payload());
        assert_eq!(commands.len(), 3, "all three sources are commands the user can type");
        let btw = commands.iter().find(|c| c.name == "btw").expect("/btw");
        assert_eq!(btw.render(""), "/btw", "no arguments is the bare command line");
        assert_eq!(btw.render("why is it dark"), "/btw why is it dark");
        // A description the host sent survives; the skill's name keeps pi's own prefix, which is what
        // the host expands.
        assert_eq!(
            commands
                .iter()
                .find(|c| c.name == "fix-tests")
                .map(|c| c.description.as_str()),
            Some("Fix failing tests")
        );
        assert!(
            commands.iter().any(|c| c.name == "skill:pdf"
                && c.render("single page") == "/skill:pdf single page")
        );
    }

    #[test]
    fn a_wire_command_with_no_description_falls_back_to_its_source() {
        let commands = commands_from_wire(&json!({"commands": [
            {"name": "btw", "source": "extension"},
            {"name": "empty", "description": "  ", "source": "prompt"},
            {"name": "skill:pdf", "source": "skill"},
            {"name": "mystery", "source": "something-new"},
        ]}));
        let described = |name: &str| {
            commands
                .iter()
                .find(|c| c.name == name)
                .map(|c| c.description.clone())
                .unwrap_or_default()
        };
        assert_eq!(described("btw"), "extension command");
        assert_eq!(described("empty"), "prompt template");
        assert_eq!(described("skill:pdf"), "skill");
        // Nothing to say about a source this build does not know, so the palette falls back to the name
        // (`CustomCommand::summary`) rather than drawing a blank line.
        assert_eq!(described("mystery"), "");
    }

    #[test]
    fn a_compacted_context_reports_no_token_count() {
        let mut session = HostSession::default();
        session.apply_stats(&json!({"contextUsage": {"tokens": null, "contextWindow": 1000, "percent": null}}));
        let context = session.stats.as_ref().and_then(|stats| stats.context).expect("context");
        assert_eq!(context.tokens, None);
        assert_eq!(context.percent, None);
        assert_eq!(context.context_window, 1000);
    }

    /// The wire after a stream died and pi retried: `message_end` for the failed attempt, then
    /// `auto_retry_start`, then the retry's own rows. The failed attempt reached the client with the
    /// whole answer in it, so a mirror that keeps it shows that answer twice.
    #[test]
    fn a_retry_drops_the_attempt_the_host_omits() {
        let mut session = HostSession::default();
        session.apply_messages(&json!({"messages": [
            {"role":"user","content":[{"type":"text","text":"go"}],"timestamp":1}
        ]}));
        session.observe(&failed_answer_end());
        assert_eq!(session.messages.len(), 2);

        session.observe(&retry_started());
        assert_eq!(session.messages.len(), 1, "the attempt goes with the retry");
        // One for the projection, one for the failed row, one for the take-back.
        assert_eq!(session.transcript, 3, "a mirror has a take-back to make");

        session.observe(&answer_end());
        let shown: Vec<String> = crate::chat::history_to_display(
            &session.messages,
            &Default::default(),
            &pi_config::ToolOutputLines::default(),
        )
        .into_iter()
        .map(|message| message.text)
        .collect();
        assert_eq!(shown, ["go", "the same answer"], "one answer, not two");
    }

    /// A result the failed attempt's own calls ask for goes with it, and a row from anything else stays.
    #[test]
    fn a_failed_attempts_results_go_with_it_and_nothing_else_does() {
        let mut session = HostSession::default();
        session.observe(&failed_call_end());
        session.observe(&answered_call_end());
        session.observe(&other_result_end());
        assert_eq!(session.messages.len(), 3);

        session.observe(&retry_started());

        assert_eq!(
            session.messages.len(),
            1,
            "the call and its result went together"
        );
        assert!(matches!(
            &session.messages[0].content[0],
            pi_providers::ContentBlock::ToolResult { tool_use_id, .. } if tool_use_id == "c9"
        ));
    }

    /// A failure pi does not retry is a row the host still holds, so the mirror keeps it.
    #[test]
    fn a_failure_without_a_retry_stays_in_the_transcript() {
        let mut session = HostSession::default();
        session.observe(&failed_answer_end());
        session.observe(&json!({"type":"agent_settled","aborted":false}));
        assert_eq!(session.messages.len(), 1);
        assert_eq!(session.transcript, 1, "no take-back without a retry");
    }

    #[test]
    fn a_retry_with_no_attempt_behind_it_changes_nothing() {
        let mut session = HostSession::default();
        session.observe(&retry_started());
        assert!(session.messages.is_empty());
        assert_eq!(session.transcript, 0);
    }

    /// pi's overflow recovery omits the attempt that overflowed or stopped short, and then compacts. The
    /// compaction is what names that omission on the wire, so the mirror drops the row there too.
    #[test]
    fn an_overflow_the_host_recovers_from_drops_the_attempt() {
        let mut session = HostSession::default();
        session.apply_messages(&json!({"messages": [
            {"role":"user","content":[{"type":"text","text":"go"}],"timestamp":1}
        ]}));
        session.observe(&json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"a truncated answer"}],
            "model":"m","usage":{},"stopReason":"length","timestamp":2}}));
        session.observe(&json!({"type":"compaction_start","reason":"overflow"}));

        assert_eq!(
            session.messages.len(),
            1,
            "the attempt goes before the compaction"
        );
        assert_eq!(session.transcript, 3, "a mirror has a take-back to make");
    }

    /// The other overflow case: the response stopped cleanly, overflow or not. pi compacts and keeps it,
    /// because `agent.continue()` has nowhere to go from a completed answer, so the mirror keeps it too.
    #[test]
    fn a_completed_answer_that_overflowed_stays_a_row() {
        let mut session = HostSession::default();
        session.observe(&json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"the whole answer"}],
            "model":"m","usage":{},"stopReason":"stop","timestamp":1}}));
        session.observe(&json!({"type":"compaction_start","reason":"overflow"}));
        assert_eq!(session.messages.len(), 1);
        assert_eq!(session.transcript, 1, "nothing to take back");
    }

    /// A threshold compaction summarizes older turns and omits nothing, so the newest answer stays.
    #[test]
    fn a_threshold_compaction_never_drops_the_newest_answer() {
        let mut session = HostSession::default();
        session.observe(&json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"an attempt"}],
            "model":"m","usage":{},"stopReason":"error","errorMessage":"overloaded","timestamp":1}}));
        session.observe(&json!({"type":"compaction_start","reason":"threshold"}));
        assert_eq!(session.messages.len(), 1);
    }

    /// The compaction that names the omission comes after the attempt's own row, and the recovery's
    /// compaction answers `get_messages` later: the record it read is gone with the row either way.
    #[test]
    fn a_projection_forgets_the_stop_its_rows_do_not_carry() {
        let mut session = HostSession::default();
        session.observe(&json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"an attempt"}],
            "model":"m","usage":{},"stopReason":"error","errorMessage":"overloaded","timestamp":1}}));
        session.apply_messages(&json!({"messages": []}));
        session.observe(&json!({"type":"compaction_start","reason":"overflow"}));
        assert!(session.messages.is_empty());
    }
}
