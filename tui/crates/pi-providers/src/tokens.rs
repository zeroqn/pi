//! Token and money accounting the client does itself.
//!
//! pi sends a `usage` block per assistant message and one session total through `get_session_stats`; the
//! client shows per-tab and per-model numbers, so it adds charge as it goes. Nothing here computes a price
//! table: [`model_cost`] reads the numbers `get_available_models` gave.

use std::ops::AddAssign;

use serde::{Deserialize, Serialize};

use super::model::Model;
use super::{ContentBlock, Message};

/// What one assistant message or one session spent, from the wire's `usage` block.
///
/// pi names cache tokens `cacheRead`/`cacheWrite`; the client counts a cache write as a cache *creation*,
/// the same quantity under the name maki's stored sessions already use.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TokenUsage {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default, rename = "cacheWrite", alias = "cache_creation")]
    pub cache_creation: u64,
    #[serde(default, rename = "cacheRead", alias = "cache_read")]
    pub cache_read: u64,
    /// What the host said this cost, when it priced it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
}

impl TokenUsage {
    /// Everything the request carried: input, both cache buckets and the output.
    pub fn context_tokens(&self) -> u64 {
        self.input + self.cache_creation + self.cache_read + self.output
    }

    /// The footer's per-turn summary: `12.3k in · 4.5k out · $0.0123`.
    pub fn format(&self, cost: Option<f64>) -> String {
        let mut out = format!(
            "{} in · {} out",
            super::format_tokens(self.input + self.cache_creation + self.cache_read),
            super::format_tokens(self.output)
        );
        if let Some(cost) = cost {
            out.push_str(&format!(" · {}", format_cost(cost)));
        }
        out
    }

    /// The same line with a running total beside it, for a chat that has spent before this turn.
    pub fn format_sum_cost(&self, total: Option<f64>) -> String {
        let mut out = self.format(self.cost);
        if let Some(total) = total {
            out.push_str(&format!(" · {} total", format_cost(total)));
        }
        out
    }
}

/// `$0.0123`, or `$0` for a subsidised turn: never `$0.0000`.
pub fn format_cost(cost: f64) -> String {
    if cost == 0.0 {
        "$0".to_string()
    } else if cost < 0.01 {
        format!("${cost:.4}")
    } else {
        format!("${cost:.2}")
    }
}

impl AddAssign for TokenUsage {
    fn add_assign(&mut self, rhs: Self) {
        self.input = self.input.saturating_add(rhs.input);
        self.output = self.output.saturating_add(rhs.output);
        self.cache_creation = self.cache_creation.saturating_add(rhs.cache_creation);
        self.cache_read = self.cache_read.saturating_add(rhs.cache_read);
        add_cost(&mut self.cost, rhs.cost);
    }
}

/// Add one charge to a running total, keeping `None` as "nothing was ever priced".
pub fn add_cost(total: &mut Option<f64>, cost: Option<f64>) {
    if let Some(cost) = cost {
        *total = Some(total.unwrap_or_default() + cost);
    }
}

/// What `model` charges for `usage`, or `None` when the model is unpriced.
pub fn model_cost(model: &Model, usage: &TokenUsage) -> Option<f64> {
    model.price_of(usage)
}

/// Rough token count for a transcript, for the context gauge before the host reports a real one: four
/// characters per token, and a fixed overhead per message for the framing.
pub fn estimate_message_tokens(messages: &[Message]) -> u64 {
    let mut total = 0u64;
    for message in messages {
        total += 4;
        for block in &message.content {
            total += match block {
                ContentBlock::Text { text } => text.chars().count() as u64 / 4 + 1,
                ContentBlock::Thinking { thinking, .. } => thinking.chars().count() as u64 / 4 + 1,
                ContentBlock::ToolUse { name, input, .. } => {
                    name.len() as u64 / 4 + input.to_string().len() as u64 / 4
                }
                ContentBlock::ToolResult { content, .. } => content.chars().count() as u64 / 4,
                ContentBlock::Image { .. } => 1_500,
            };
        }
    }
    total
}

/// Settle a session's reported usage against a fresh estimate: the host's number wins when it has one,
/// because it knows the model's tokenizer and the client does not.
pub fn settle_session(reported: Option<u64>, messages: &[Message]) -> u64 {
    reported.unwrap_or_else(|| estimate_message_tokens(messages))
}

/// `1.2k`, `34.5k`, `1.2M`: how the client prints token counts anywhere it has little room.
pub fn format_tokens(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1_000..=999_999 => {
            let thousands = count as f64 / 1_000.0;
            if thousands < 10.0 {
                format!("{thousands:.1}k")
            } else {
                format!("{}k", thousands.round() as u64)
            }
        }
        _ => {
            let millions = count as f64 / 1_000_000.0;
            if millions < 10.0 {
                format!("{millions:.1}M")
            } else {
                format!("{}M", millions.round() as u64)
            }
        }
    }
}
