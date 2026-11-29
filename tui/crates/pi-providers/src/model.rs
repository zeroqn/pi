//! One entry of `get_available_models`, plus the client's own model-role vocabulary.
//!
//! pi's RPC is the only source: `get_available_models` returns every model the configured providers
//! expose, `get_state` names the current one, and `set_model` takes a spec. Nothing here builds a
//! request — pi owns the provider, the retries, the price table and the wire dialect.

use serde::{Deserialize, Serialize};

use super::thinking::{ThinkingConfig, ThinkingSupport};

/// A model as `get_available_models` reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// The provider's id, e.g. `anthropic`.
    pub provider: String,
    /// The provider's model id, e.g. `claude-sonnet-4-5`.
    pub id: String,
    /// The display name the host uses in its own pickers.
    pub name: String,
    /// The wire `api` field (`anthropic-messages`, `openai-completions`, ...). Kept because two models of
    /// one provider can differ and a user reading the picker asks.
    #[serde(default)]
    pub api: Option<String>,
    /// Tokens the model can hold, `contextWindow` on the wire.
    pub context_window: u32,
    /// Tokens one request may emit, `maxTokens` on the wire.
    pub max_tokens: u32,
    /// Dollars per million tokens, `cost` on the wire.
    #[serde(default)]
    pub pricing: ModelPricing,
    /// What the model accepts as input: `text` and/or `image`. pi's `input` array.
    #[serde(default)]
    pub input: Vec<InputModality>,
    /// Whether the model reasons, from the wire's `reasoning` flag.
    #[serde(default)]
    pub reasoning: bool,
    /// The client's own role for this model in its model policy, saved in the client's config. pi's wire
    /// carries no tiers; the client maps a role to a spec and calls `set_model`.
    #[serde(default)]
    pub tier: ModelTier,
}

impl Model {
    /// The `provider/id` spec every command and every stored setting uses.
    pub fn spec(&self) -> String {
        format!("{}/{}", self.provider, self.id)
    }

    /// Split a `provider/id` spec without a catalogue: what a stored setting or a typed `/model` gives.
    pub fn split_spec(spec: &str) -> Option<(&str, &str)> {
        spec.split_once('/')
    }

    pub fn supports_thinking(&self) -> bool {
        self.reasoning
    }

    /// The same answer as [`Self::supports_thinking`], in the vocabulary the thinking UI speaks.
    pub fn thinking_support(&self) -> ThinkingSupport {
        if self.reasoning {
            ThinkingSupport::Yes
        } else {
            ThinkingSupport::No
        }
    }

    /// Whether an image may be sent to this model at all: pi's `input` array names `image`.
    pub fn supports_images(&self) -> bool {
        self.input.contains(&InputModality::Image)
    }

    pub fn supports_fast(&self) -> bool {
        false
    }

    pub fn is_free(&self) -> bool {
        self.pricing.is_zero()
    }

    /// What one million input and output tokens cost, in dollars.
    pub fn price_of(&self, usage: &super::TokenUsage) -> Option<f64> {
        (!self.pricing.is_zero()).then(|| {
            (usage.input as f64 * self.pricing.input
                + usage.output as f64 * self.pricing.output
                + usage.cache_read as f64 * self.pricing.cache_read
                + usage.cache_creation as f64 * self.pricing.cache_write)
                / 1_000_000.0
        })
    }

    /// What the model would cost a subscriber: nothing, since pi bills the subscription. `None` for a
    /// metered model, so a `$0` bill and an unpriced one stay distinguishable.
    pub fn subsidised_list_cost(&self) -> Option<f64> {
        None
    }

    pub fn provider_display_name(&self) -> String {
        self.provider.clone()
    }

    pub fn subsidy_source(&self) -> Option<String> {
        None
    }
}

/// One entry of a model's `input` array: what a request to it may carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputModality {
    Text,
    Image,
}

/// Dollars per million tokens, the units pi's `cost` object uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelPricing {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
    #[serde(default, rename = "cacheRead")]
    pub cache_read: f64,
    #[serde(default, rename = "cacheWrite")]
    pub cache_write: f64,
}

impl ModelPricing {
    pub fn is_zero(&self) -> bool {
        self.input == 0.0 && self.output == 0.0 && self.cache_read == 0.0 && self.cache_write == 0.0
    }
}

/// The client's own roles in its model policy, saved in the client's config and applied with `set_model`.
///
/// pi's RPC has no tier list and no role assignment, so this is the client's vocabulary, not the host's:
/// `/model` writes one, and the policy it feeds lives in `pi-config`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelTier {
    Strong,
    #[default]
    Medium,
    Weak,
    /// The model a compaction summary is written with.
    Compaction,
}

impl ModelTier {
    pub const ALL: [Self; 4] = [Self::Strong, Self::Medium, Self::Weak, Self::Compaction];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Strong => "strong",
            Self::Medium => "medium",
            Self::Weak => "weak",
            Self::Compaction => "compaction",
        }
    }
}

impl std::fmt::Display for ModelTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a chat runs with: its thinking level, reconciled against the model's support.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestOptions {
    #[serde(default)]
    pub thinking: ThinkingConfig,
}

impl RequestOptions {
    /// Reconciles options with the model's capabilities, once before every request, so UI state, restored
    /// sessions and everything else go through the same gate.
    pub fn clamped(self, model: &Model) -> Self {
        Self {
            thinking: self.thinking.clamped(model),
        }
    }
}

/// Every model `get_available_models` returned, in the order the host listed them.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelList {
    #[serde(default)]
    pub models: Vec<Model>,
}

impl ModelList {
    pub fn find(&self, spec: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.spec() == spec)
    }

    pub fn get(&self, spec: &str) -> Option<&Model> {
        self.find(spec)
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }

    pub fn len(&self) -> usize {
        self.models.len()
    }
}
