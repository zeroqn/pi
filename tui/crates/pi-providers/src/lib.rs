//! Wire-shaped provider vocabulary: messages, models, thinking levels and token accounting.
//!
//! Everything here is shaped from what `pi --mode rpc` actually carries, not from a provider runtime:
//!
//! - [`message`] models pi's `AgentMessage` (`user`/`assistant` plus content blocks of `text`,
//!   `thinking`, `toolCall`, `toolResult` and `image`) — the transcript the client renders and the client's
//!   own session files store.
//! - [`model`] models one entry of `get_available_models` (`{provider, id, name, contextWindow,
//!   maxTokens, cost:{input,output,cacheRead,cacheWrite}, reasoning}`), which is all the client ever knows
//!   about a model. There is no client-side provider: pi owns the request, the retries and the price table.
//! - [`thinking`] models `get_state`'s `thinkingLevel` and `set_thinking_level`'s argument.
//! - [`tokens`] is accounting the client does itself over the `usage` blocks pi sends, because
//!   `get_session_stats` reports one session's totals and the client shows a tab's.
//!
//! What is deliberately absent: `Provider`, request/stream plumbing, retry policy, model catalogues,
//! pricing tables, quota fetches and provider dialects. None of them has a value from pi's wire; the
//! client asks the host instead (`get_available_models`, `get_session_stats`, `set_model`).

pub mod message;
pub mod model;
pub mod thinking;
pub mod tokens;

pub use message::{ContentBlock, Message, MessageKind, Role, TaskAnswer, TaskEnd, TaskSettled};
pub use model::{Model, ModelList, ModelPricing, ModelTier, RequestOptions};
pub use thinking::ThinkingSupport;
pub use thinking::{Effort, ThinkingConfig};
pub use tokens::{TokenUsage, add_cost, estimate_message_tokens, format_cost, format_tokens, model_cost, settle_session};

use std::sync::Arc;

/// Placeholder text a model without image input gets in place of an image, so the transcript still says
/// something was there.
pub const IMAGE_PLACEHOLDER: &str = "[image]";

/// What pi accepts as an image: a base64 payload and its media type, exactly as `prompt`'s
/// `images: ImageContent[]` and a tool result's image block carry them.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ImageSource {
    pub media_type: ImageMediaType,
    pub data: Arc<str>,
}

impl ImageSource {
    pub fn new(media_type: ImageMediaType, data: Arc<str>) -> Self {
        Self { media_type, data }
    }

    pub fn to_data_url(&self) -> String {
        format!("data:{};base64,{}", self.media_type.mime(), self.data)
    }
}

impl std::fmt::Debug for ImageSource {
    /// Never prints the payload: a data URL of a screenshot would swamp any log line it landed in.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageSource")
            .field("media_type", &self.media_type)
            .field("bytes", &self.data.len())
            .finish()
    }
}

impl PartialEq for ImageSource {
    fn eq(&self, other: &Self) -> bool {
        self.media_type == other.media_type && self.data == other.data
    }
}

/// The media types pi's image blocks carry (`mediaType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageMediaType {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl ImageMediaType {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }

    pub fn from_mime(mime: &str) -> Option<Self> {
        match mime {
            "image/png" => Some(Self::Png),
            "image/jpeg" | "image/jpg" => Some(Self::Jpeg),
            "image/gif" => Some(Self::Gif),
            "image/webp" => Some(Self::Webp),
            _ => None,
        }
    }
}

/// The client's own error type: what the UI draws in an error bubble.
///
/// pi never sends this: an error reaches the client as a `message_update` error delta, a
/// `response{success:false}` or `auto_retry_end.finalError`, and the driver turns that into one of these.
/// So the variants name the client's own outcomes, not a provider's failure taxonomy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentError {
    /// The event channel is gone: the driver task ended.
    Channel,
    /// The run was stopped, by the user's Esc or by the host's `abort`.
    Cancelled,
    /// Everything else, already worded for the user.
    Message(String),
}

impl AgentError {
    pub fn user_message(&self) -> String {
        match self {
            Self::Channel => "the client lost its connection to pi".to_string(),
            Self::Cancelled => "Cancelled".to_string(),
            Self::Message(text) => text.clone(),
        }
    }
}

impl std::fmt::Display for AgentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.user_message())
    }
}

impl std::error::Error for AgentError {}

#[doc(hidden)]
pub mod test_support {
    use std::path::PathBuf;

    /// A `HOME` no other test writes to, for the config/state readers.
    pub fn isolated_home() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pi-client-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        // SAFETY: only test code calls this, and it is called before any reader caches a path.
        unsafe { std::env::set_var("HOME", &dir) };
        dir
    }
}
