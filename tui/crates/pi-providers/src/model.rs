//! One entry of `get_available_models`, plus the client's own model-role vocabulary.
//!
//! pi's RPC is the only source: `get_available_models` returns every model the configured providers
//! expose, `get_state` names the current one, and `set_model` takes a spec. Nothing here builds a
//! request — pi owns the provider, the retries, the price table and the wire dialect.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::thinking::{Effort, ThinkingConfig, ThinkingSupport};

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
    /// `thinkingLevelMap` on the wire: the provider's own value for a level, and `null` for a level the
    /// model does not have. A key that is missing means the provider's default, which is why this is a
    /// map of options rather than a list of the levels.
    #[serde(default)]
    pub thinking_level_map: BTreeMap<String, Option<String>>,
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

    /// The levels this model honours, in pi's order: pi's own `getSupportedThinkingLevels`. `off` is a
    /// level like any other, `xhigh` and `max` are listed only when the map names them (pi asks for them
    /// explicitly), any other level is dropped only when the map nulls it, and a model that does not
    /// reason has `off` alone.
    pub fn thinking_levels(&self) -> Vec<ThinkingConfig> {
        if !self.reasoning {
            return vec![ThinkingConfig::Off];
        }
        ThinkingConfig::LADDER
            .into_iter()
            .filter(|level| {
                // `Adaptive` is the client's own level, so it has no word in the map to read.
                let Some(name) = level.wire_name() else {
                    return false;
                };
                match self.thinking_level_map.get(name) {
                    Some(None) => false,
                    Some(Some(_)) => true,
                    // pi keeps the middle rungs a map omits, and drops the two top ones.
                    None => !matches!(level, ThinkingConfig::Effort(Effort::XHigh | Effort::Max)),
                }
            })
            .collect()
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

    pub fn provider_display_name(&self) -> String {
        self.provider.clone()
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

/// The client's own roles in its model policy, applied with `set_model`.
///
/// pi's RPC has no tier list and no role assignment, so this is the client's vocabulary, not the host's:
/// `get_available_models` reports no roles, and a role is assigned in the picker and kept by the client's
/// own state, never on the model DTO the host sent.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn model(reasoning: bool, map: &[(&str, Option<&str>)]) -> Model {
        Model {
            provider: "p".into(),
            id: "m".into(),
            name: "M".into(),
            api: None,
            context_window: 0,
            max_tokens: 0,
            pricing: ModelPricing::default(),
            input: Vec::new(),
            reasoning,
            thinking_level_map: map
                .iter()
                .map(|(level, mapped)| (level.to_string(), mapped.map(str::to_string)))
                .collect(),
        }
    }

    fn names(levels: &[ThinkingConfig]) -> Vec<String> {
        levels.iter().map(ToString::to_string).collect()
    }

    /// pi's own rule (`getSupportedThinkingLevels`): a missing key keeps the middle rungs, the two top
    /// rungs only exist when the map names them, and a null drops its rung.
    #[test]
    fn a_map_narrows_the_ladder_the_way_pi_narrows_it() {
        assert_eq!(
            names(&model(true, &[]).thinking_levels()),
            ["off", "minimal", "low", "medium", "high"],
            "no map: pi's five middle rungs, never xhigh or max"
        );
        assert_eq!(
            names(&model(true, &[("xhigh", Some("xhigh")), ("max", Some("max"))]).thinking_levels()),
            ["off", "minimal", "low", "medium", "high", "xhigh", "max"]
        );
        assert_eq!(
            names(&model(true, &[("high", None), ("xhigh", None)]).thinking_levels()),
            ["off", "minimal", "low", "medium"]
        );
        assert_eq!(
            names(&model(true, &[("off", None)]).thinking_levels()),
            ["minimal", "low", "medium", "high"],
            "a level is dropped even off, exactly as pi drops it"
        );
    }

    /// A model that does not reason has nowhere to go but off.
    #[test]
    fn a_model_that_does_not_reason_offers_off_alone() {
        assert_eq!(
            names(&model(false, &[("max", Some("max"))]).thinking_levels()),
            ["off"]
        );
    }
}
