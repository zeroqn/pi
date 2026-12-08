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
    /// The level pi says the next call reasons with: what `get_state` reported, and every
    /// `thinking_level_change` entry and `thinking_level_changed` event since.
    pub thinking: ThinkingConfig,
    /// Bumped whenever [`Self::thinking`] changes. A tab keeps its own copy of the level (the frame,
    /// the footer and the session file read it), and this is what tells that copy it is behind — the
    /// same fact [`Self::transcript`] keeps for the conversation.
    pub thinking_rev: u64,
    pub streaming: bool,
    pub compacting: bool,
    pub message_count: u64,
    pub pending_message_count: u64,
    /// The projected conversation, in order. Seeded from `get_messages`, extended by `message_end` and by
    /// a `message` entry, and taken back at a retry, which [`Self::omit_failed_attempt`] explains.
    pub messages: Vec<Message>,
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
            self.set_thinking(ThinkingConfig::parse(level, ThinkingConfig::Off).unwrap_or_default());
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

    /// pi's level, from any of the three places that report it. A repeat is not a change: a tab that
    /// just set the level has pi's own answer arrive for the same value, and a mirror must not undo it.
    fn set_thinking(&mut self, level: ThinkingConfig) {
        if self.thinking != level {
            self.thinking = level;
            self.thinking_rev += 1;
        }
    }

    /// `get_messages`'s `data`. Replaces the transcript: the host is the only authority on it.
    pub fn apply_messages(&mut self, data: &Value) {
        self.messages = data
            .get("messages")
            .and_then(Value::as_array)
            .map(|messages| messages.iter().filter_map(super::translate::message_from_wire).collect())
            .unwrap_or_default();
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
    ///
    /// Returns whether the projection changed in a way this mirror cannot follow. `get_messages` is the
    /// only authority on the projection, so a caller that gets `true` has to ask for it again: an edit an
    /// extension makes of an older message, or one whose shape is not the attempt pi omits, is not
    /// something the event stream lets a mirror reconstruct.
    pub fn observe(&mut self, value: &Value) -> bool {
        match value.get("type").and_then(Value::as_str) {
            Some("message_end") => {
                if let Some(message) = value.get("message").and_then(super::translate::message_from_wire) {
                    self.push_message(message);
                }
                false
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
                        false
                    }
                    Some("session_info") => {
                        self.name = entry.get("name").and_then(Value::as_str).map(str::to_string);
                        false
                    }
                    Some("thinking_level_change") => {
                        if let Some(level) = entry.get("thinkingLevel").and_then(Value::as_str) {
                            self.set_thinking(
                                ThinkingConfig::parse(level, ThinkingConfig::Off).unwrap_or_default(),
                            );
                        }
                        false
                    }
                    Some("model_change") => {
                        let provider = entry.get("provider").and_then(Value::as_str);
                        let id = entry.get("modelId").and_then(Value::as_str);
                        if let (Some(provider), Some(id)) = (provider, id)
                            && let Some(model) = self.models.find(&format!("{provider}/{id}"))
                        {
                            self.model = Some(model.clone());
                        }
                        false
                    }
                    // pi's durable statement of an omission: a `context_edit` whose replacement is null
                    // and which sits on the entry it edits, so what it removes is the newest row. The
                    // retry and the overflow recovery both end with one, and the recovery sends nothing
                    // else when there is no conversation to compact.
                    Some("context_edit") => {
                        let null = entry.get("replacement").is_some_and(Value::is_null);
                        let on_the_tail = entry.get("targetId") == entry.get("parentId");
                        let applied = null && on_the_tail && self.omit_failed_attempt();
                        !applied
                    }
                    // A compaction, branch summary, custom or label entry is not a transcript row.
                    _ => false,
                }
            }
            Some("session_info_changed") => {
                self.name = value.get("name").and_then(Value::as_str).map(str::to_string);
                false
            }
            Some("thinking_level_changed") => {
                if let Some(level) = value.get("level").and_then(Value::as_str) {
                    self.set_thinking(ThinkingConfig::parse(level, ThinkingConfig::Off).unwrap_or_default());
                }
                false
            }
            Some("agent_start") => {
                self.streaming = true;
                false
            }
            Some("agent_settled") => {
                self.streaming = false;
                false
            }
            // A compaction, branch summary, custom or label entry is not a transcript row, and an
            // `agent_settled` says nothing the mirror holds.
            _ => false,
        }
    }

    /// pi's `_omitRecoveryAttempt`, done at the event that asks for it.
    ///
    /// A retryable failure, and the response pi's overflow recovery runs from, both keep their place in
    /// pi's raw history and are dropped from the projection by a `context_edit` whose replacement is
    /// null — the assistant message and every result for its own calls, and nothing else. That entry is
    /// pi's only durable statement of the omission, and the recovery sends nothing else when there is no
    /// conversation to compact, so the edit is what this listens to.
    ///
    /// Without it the mirror keeps the attempt the host no longer holds, and a failure that landed after
    /// the whole answer had arrived renders that answer twice: once for the attempt, once for the retry.
    /// A resume hid it, because `get_messages` answers the projection.
    fn omit_failed_attempt(&mut self) -> bool {
        let Some(index) = self
            .messages
            .iter()
            .rposition(|message| message.role == Role::Assistant)
        else {
            return false;
        };
        let calls: Vec<String> = self.messages[index]
            .content
            .iter()
            .filter_map(|block| match block {
                ContentBlock::ToolUse { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect();
        // Only the shape pi omits: the attempt with the results for its own calls behind it, and
        // nothing else. A row after it that answers some other call means this is not that attempt,
        // and nothing here reaches back past it for an older answer.
        let tail_is_the_attempts = self.messages[index + 1..].iter().all(|message| {
            message.content.iter().any(|block| match block {
                ContentBlock::ToolResult { tool_use_id, .. } => {
                    calls.iter().any(|id| id == tool_use_id)
                }
                _ => false,
            })
        });
        if !tail_is_the_attempts {
            return false;
        }
        self.messages.truncate(index);
        self.transcript += 1;
        true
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
/// `maxTokens`, a `cost` object whose keys are the price fields, and `thinkingLevelMap`, whose nulls are
/// the levels this model has not. Unknown keys (`baseUrl`, `compat`) are provider plumbing the client has
/// no use for and is not given.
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
        thinking_level_map: value
            .get("thinkingLevelMap")
            .and_then(Value::as_object)
            .map(|map| {
                map.iter()
                    .map(|(level, mapped)| (level.clone(), mapped.as_str().map(str::to_string)))
                    .collect()
            })
            .unwrap_or_default(),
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

    /// A retryable failure's `auto_retry_start`, and the edit pi appends to omit the attempt. Observed on
    /// the wire at 2026-12-04: `parentId` is the attempt's own entry id, so the edit sits on the row it
    /// removes.
    fn retry_started() -> Value {
        json!({"type":"auto_retry_start","attempt":1,"maxAttempts":3,"delayMs":1,"errorMessage":"partial response"})
    }

    fn attempt_omitted() -> Value {
        json!({"type":"entry_appended","entry":{"type":"context_edit","id":"ce1",
            "parentId":"a1","targetId":"a1","replacement":null,"timestamp":3}})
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
        // The map's nulls are the levels the model has not; `high` is the one it names, and `xhigh`/`max`
        // are absent, which pi reads as unsupported.
        assert_eq!(
            model.thinking_levels(),
            [
                ThinkingConfig::Off,
                ThinkingConfig::Effort(pi_providers::Effort::Minimal),
                ThinkingConfig::Effort(pi_providers::Effort::Low),
                ThinkingConfig::Effort(pi_providers::Effort::Medium),
                ThinkingConfig::Effort(pi_providers::Effort::High),
            ]
        );
    }

    #[test]
    fn get_state_fills_the_session() {
        let mut session = HostSession::default();
        session.apply_state(&live_state());
        assert_eq!(session.session_id, "01a226bd");
        assert_eq!(session.session_file.as_deref(), Some(std::path::Path::new("/tmp/s.jsonl")));
        assert_eq!(session.thinking, ThinkingConfig::Effort(pi_providers::Effort::High));
        assert_eq!(session.thinking_rev, 1, "the level is one change for a mirroring tab");
        assert_eq!(session.message_count, 2);
        assert!(!session.streaming);
        assert_eq!(session.model.as_ref().map(Model::spec).as_deref(), Some("deepseek/deepseek-flash"));
    }

    /// The level is pi's, and a mirror is told about it once per change: a `get_state` that repeats the
    /// level, and a second entry or event saying the same thing, are not changes.
    #[test]
    fn every_path_that_reports_the_level_bumps_one_revision() {
        let mut session = HostSession::default();
        session.apply_state(&live_state());
        session.apply_state(&live_state());
        assert_eq!(session.thinking_rev, 1, "a repeated answer is not a change");

        session.observe(&json!({"type":"thinking_level_changed","level":"max"}));
        assert_eq!(session.thinking, ThinkingConfig::Effort(pi_providers::Effort::Max));
        assert_eq!(session.thinking_rev, 2, "the live event is the change");

        session.observe(&json!({"type":"entry_appended","entry":{"type":"thinking_level_change",
            "thinkingLevel":"low"}}));
        assert_eq!(session.thinking, ThinkingConfig::Effort(pi_providers::Effort::Low));
        assert_eq!(session.thinking_rev, 3, "and so is the session entry");

        session.observe(&json!({"type":"thinking_level_changed","level":"low"}));
        assert_eq!(session.thinking_rev, 3, "the same level again is not");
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
    /// `auto_retry_start`, then the edit that omits it, then the retry's own row. The failed attempt
    /// reached the client with the whole answer in it, so a mirror that keeps it shows that answer twice.
    #[test]
    fn a_retry_drops_the_attempt_the_host_omits() {
        let mut session = HostSession::default();
        session.apply_messages(&json!({"messages": [
            {"role":"user","content":[{"type":"text","text":"go"}],"timestamp":1}
        ]}));
        session.observe(&failed_answer_end());
        assert_eq!(session.messages.len(), 2);

        session.observe(&retry_started());
        session.observe(&attempt_omitted());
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

    /// The attempt and the results its own calls got go together, which is pi's pair.
    #[test]
    fn a_failed_attempts_results_go_with_it() {
        let mut session = HostSession::default();
        session.observe(&failed_call_end());
        session.observe(&answered_call_end());
        assert_eq!(session.messages.len(), 2);

        session.observe(&attempt_omitted());

        assert!(session.messages.is_empty());
        assert_eq!(session.transcript, 3, "the pair is one take-back");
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

    /// The overflow recovery on a session with nothing to compact: pi omits the truncated attempt and
    /// sends no compaction event at all, so the edit is the only thing that names it.
    #[test]
    fn a_truncated_attempt_is_dropped_without_a_compaction() {
        let mut session = HostSession::default();
        session.apply_messages(&json!({"messages": [
            {"role":"user","content":[{"type":"text","text":"go"}],"timestamp":1}
        ]}));
        session.observe(&json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"a truncated answer"}],
            "model":"m","usage":{},"stopReason":"length","timestamp":2}}));
        session.observe(&attempt_omitted());

        assert_eq!(session.messages.len(), 1, "the truncated attempt is gone");
        assert_eq!(session.transcript, 3, "a mirror has a take-back to make");
    }

    /// A response that stopped cleanly is kept, overflow or not: pi compacts without omitting what the
    /// model can continue from, and it appends no edit, so its events alone drop nothing.
    #[test]
    fn a_compaction_without_an_edit_drops_nothing() {
        let mut session = HostSession::default();
        session.observe(&json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"the whole answer"}],
            "model":"m","usage":{},"stopReason":"stop","timestamp":1}}));
        session.observe(&json!({"type":"compaction_start","reason":"overflow"}));
        session.observe(&json!({"type":"compaction_end","reason":"overflow","aborted":false}));
        assert_eq!(session.messages.len(), 1);
        assert_eq!(session.transcript, 1, "nothing to take back");
    }

    /// An edit on an entry that is not the tail edits an older message, which is not an omission of the
    /// attempt: `targetId` and `parentId` differ there, and the mirror drops nothing.
    #[test]
    fn an_edit_of_an_older_entry_drops_nothing() {
        let mut session = HostSession::default();
        session.observe(&failed_answer_end());
        session.observe(
            &json!({"type":"entry_appended","entry":{"type":"context_edit","id":"ce1",
            "parentId":"a2","targetId":"a1","replacement":null,"timestamp":3}}),
        );

        assert_eq!(session.messages.len(), 1);
        assert_eq!(session.transcript, 1);
    }

    /// The safety: a row after the newest answer that answers some other call means this is not the
    /// attempt pi omits, and nothing reaches back past it for an older answer.
    #[test]
    fn an_omission_never_reaches_past_a_foreign_row() {
        let mut session = HostSession::default();
        session.observe(&failed_call_end());
        session.observe(&other_result_end());
        assert_eq!(session.messages.len(), 2);

        session.observe(&attempt_omitted());

        assert_eq!(session.messages.len(), 2, "nothing was dropped");
        assert_eq!(
            session.transcript, 2,
            "and there is nothing for a mirror to take"
        );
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

    /// The flag that makes a caller ask the host for the projection. An omission this mirror applies needs
    /// no such answer; anything else pi edits does, because a mirror cannot reconstruct a replacement.
    #[test]
    fn only_an_unapplied_edit_asks_the_host_for_the_projection() {
        let mut session = HostSession::default();
        session.observe(&json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"an answer"}],
            "model":"m","usage":{},"stopReason":"stop","timestamp":1}}));

        assert!(
            !session.observe(&json!({"type":"agent_start"})),
            "a delta of state asks nothing"
        );
        assert!(
            !session.observe(&attempt_omitted()),
            "the omission this mirror applies asks nothing"
        );
        assert!(session.messages.is_empty());

        session.observe(&json!({"type":"message_end","message":{
            "role":"assistant","content":[{"type":"text","text":"another answer"}],
            "model":"m","usage":{},"stopReason":"stop","timestamp":2}}));
        assert!(session.observe(&json!({"type":"entry_appended","entry":{"type":"context_edit",
            "id":"ce2","parentId":"a2","targetId":"a1","replacement":null,"timestamp":3}})),
            "an edit of an older message asks for the projection");
        assert!(session.observe(&json!({"type":"entry_appended","entry":{"type":"context_edit",
            "id":"ce3","parentId":"a3","targetId":"a3","replacement":{"content":"rewritten"},"timestamp":4}})),
            "a replaced message asks for it too");
    }
}
