//! pi's message model: the transcript the client renders and the client's own session files store.
//!
//! Shaped from pi's `AgentMessage` — `role` plus a `content` array of blocks tagged `type` — with the
//! client's own additions kept as fields that are absent on the wire and never sent to a provider:
//! [`MessageKind`] (a host notice rather than a turn), `receipts`/`answers` (a background receipt and its
//! settlement) and `display_text` (what the user typed where the model got something else).

use serde::{Deserialize, Serialize};

use super::ImageSource;

/// pi's message roles. A tool result is not a role on pi's wire: it is a `toolResult` content block inside
/// a user message, and every other provider dialect nests it the same way.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[default]
    User,
    Assistant,
}

/// One block of a message, tagged `type` the way pi's `content` array is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text {
        text: String,
    },
    /// pi's `thinking` block. `thinkingSignature` is the provider's opaque replay payload; `redacted`
    /// marks a block the provider's safety filter removed, whose payload is that signature.
    Thinking {
        thinking: String,
        #[serde(
            default,
            rename = "thinkingSignature",
            alias = "signature",
            skip_serializing_if = "Option::is_none"
        )]
        signature: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        redacted: bool,
    },
    /// pi's `toolCall` block: the model's call, as the model wrote it. `input` is the wire's
    /// `arguments`; `input_error` is its `argumentsError`, set when the model's argument text was not a
    /// JSON object.
    #[serde(rename = "toolCall", alias = "tool_call", alias = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        #[serde(alias = "arguments")]
        input: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thought_signature: Option<String>,
        #[serde(
            default,
            rename = "argumentsError",
            alias = "input_error",
            skip_serializing_if = "Option::is_none"
        )]
        input_error: Option<String>,
    },
    /// pi's `toolResult` block: the answer to one call.
    #[serde(rename = "toolResult", alias = "tool_result")]
    ToolResult {
        #[serde(rename = "toolCallId", alias = "tool_use_id")]
        tool_use_id: String,
        content: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        is_error: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        loaded_tools: Vec<String>,
    },
    Image {
        source: ImageSource,
    },
}

impl ContentBlock {
    pub fn is_thinking(&self) -> bool {
        matches!(self, Self::Thinking { .. })
    }

    /// A call block. Named `tool_use` at the carried call sites, `tool_call` on pi's wire: same block.
    pub fn tool_use(id: impl Into<String>, name: impl Into<String>, input: serde_json::Value) -> Self {
        Self::tool_call(id, name, input)
    }

    pub fn tool_call(id: impl Into<String>, name: impl Into<String>, input: serde_json::Value) -> Self {
        Self::ToolUse {
            id: id.into(),
            name: name.into(),
            input,
            thought_signature: None,
            input_error: None,
        }
    }

    pub fn tool_result(tool_use_id: impl Into<String>, content: impl Into<String>, is_error: bool) -> Self {
        Self::ToolResult {
            tool_use_id: tool_use_id.into(),
            content: content.into(),
            is_error,
            loaded_tools: Vec::new(),
        }
    }

    /// The text of a `text` block, or `None`.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text { text } => Some(text),
            _ => None,
        }
    }
}

/// Why a message is in the transcript. Only [`Self::Turn`] is a thing someone said; the other two are the
/// client's own rows, kept in history so a restore shows the same screen.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// Someone said this, the user or the model.
    #[default]
    Turn,
    /// The host noticed it and told the model. It stays in history for conversation order but is hidden
    /// from the user's view.
    Observation,
    /// The host told the model something the system prompt no longer says (the date, the model, the plan
    /// mode). Views hide it: it repeats what the user just did.
    ContextUpdate,
}

/// How a background task ended, as the notice that settled its receipt tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskEnd {
    Finished,
    Failed,
    /// Stopped by the user. Only the transcript line says so: the model reads `finished` or `failed`.
    Cancelled,
    Lost,
}

/// The receipt a background notice answers and how its task ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSettled {
    pub task: String,
    pub end: TaskEnd,
}

/// What a background notice answers: the work behind the receipt is done, or one piece of it ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskAnswer {
    /// The work behind the receipt is done, and the receipt closes.
    #[serde(rename = "settles")]
    Settles(TaskSettled),
    /// One piece of the work ended early, like one call of a moved batch. The receipt stays open.
    #[serde(rename = "partial")]
    Part(TaskSettled),
}

/// One message of the transcript.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
    /// What the user typed, when the model got something else (a `!shell` line, an expanded command).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,
    #[serde(default, skip_serializing_if = "is_turn")]
    pub kind: MessageKind,
    /// Calls whose results here are background receipts: each moved away, and a later notice settles it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub receipts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<TaskAnswer>,
    /// The text is markdown, like a `task` reply. Shell output is not, and a markdown renderer would eat
    /// its `#`, `*` and `-`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub markdown: bool,
    /// Wall clock (epoch ms) when the message was appended. `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<u64>,
}

fn is_turn(kind: &MessageKind) -> bool {
    *kind == MessageKind::Turn
}

impl Message {
    pub fn user(text: String) -> Self {
        Self {
            content: vec![ContentBlock::Text { text }],
            ..Self::default()
        }
    }

    /// What the user typed where the model got something else: `display_text` is the screen's, `content`
    /// is what was sent.
    pub fn user_display(ai_text: String, display: String) -> Self {
        Self {
            display_text: Some(display),
            ..Self::user(ai_text)
        }
    }

    pub fn user_with_images(text: String, images: Vec<ImageSource>) -> Self {
        let mut content = vec![ContentBlock::Text { text }];
        content.extend(images.into_iter().map(|source| ContentBlock::Image { source }));
        Self {
            content,
            ..Self::default()
        }
    }

    /// A host observation: sent to the model, hidden from the user's view.
    pub fn observation(text: String) -> Self {
        Self {
            kind: MessageKind::Observation,
            ..Self::user(text)
        }
    }

    /// A row the model never saw: the client's own note in the transcript.
    pub fn synthetic(text: String) -> Self {
        Self {
            kind: MessageKind::ContextUpdate,
            ..Self::assistant(vec![ContentBlock::Text { text }])
        }
    }

    pub fn assistant(content: Vec<ContentBlock>) -> Self {
        Self {
            role: Role::Assistant,
            content,
            ..Self::default()
        }
    }

    pub fn with_content(&self, content: Vec<ContentBlock>) -> Self {
        Self {
            content,
            ..self.clone()
        }
    }

    pub fn settles(&self) -> Option<&TaskSettled> {
        match &self.answers {
            Some(TaskAnswer::Settles(settled)) => Some(settled),
            _ => None,
        }
    }

    pub fn answered(&self) -> Option<&TaskSettled> {
        match &self.answers {
            Some(TaskAnswer::Settles(settled) | TaskAnswer::Part(settled)) => Some(settled),
            None => None,
        }
    }

    pub fn is_observation(&self) -> bool {
        self.kind == MessageKind::Observation
    }

    pub fn is_context_update(&self) -> bool {
        self.kind == MessageKind::ContextUpdate
    }

    /// The first `text` block, the way a title or a rewind row reads a prompt.
    pub fn user_text(&self) -> Option<&str> {
        self.first_text_content()
    }

    pub fn first_text_content(&self) -> Option<&str> {
        self.content.iter().find_map(ContentBlock::as_text)
    }

    /// Every call this message asked for: its id, tool name and raw arguments.
    pub fn tool_uses(&self) -> impl Iterator<Item = (&str, &str, &serde_json::Value)> {
        self.content.iter().filter_map(|block| match block {
            ContentBlock::ToolUse { id, name, input, .. } => Some((id.as_str(), name.as_str(), input)),
            _ => None,
        })
    }

    pub fn has_tool_calls(&self) -> bool {
        self.content.iter().any(|block| matches!(block, ContentBlock::ToolUse { .. }))
    }

    /// Concatenated text of every `text` block.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for block in &self.content {
            if let ContentBlock::Text { text } = block {
                out.push_str(text);
            }
        }
        out
    }

}
