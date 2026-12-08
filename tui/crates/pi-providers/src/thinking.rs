//! Thinking levels: `get_state`'s `thinkingLevel`, `set_thinking_level`'s argument and `cycle_thinking_level`.
//!
//! pi's levels are `off`, `minimal`, `low`, `medium`, `high`, `xhigh` and `max` (`THINKING_LEVELS` in
//! pi's model schema); which of them a model honours is its `thinkingLevelMap`, so the client offers the
//! full ladder and lets `set_thinking_level` refuse. maki had a provider-dialect layer here (budgets, reasoning effort spellings per API); none of
//! that has a value on pi's wire, so it is gone and what remains is the level itself.

use serde::{Deserialize, Serialize};

use super::model::Model;

/// One thinking level, the vocabulary `set_thinking_level` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl Effort {
    pub const ALL: [Self; 6] = [
        Self::Minimal,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::XHigh,
        Self::Max,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "minimal" => Some(Self::Minimal),
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "xhigh" => Some(Self::XHigh),
            "max" => Some(Self::Max),
            _ => None,
        }
    }
}

impl std::fmt::Display for Effort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether a model reasons at all, from `get_available_models`' `reasoning` flag.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingSupport {
    #[default]
    No,
    Yes,
}

/// The client's thinking setting for a chat: what `set_thinking_level` is told.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingConfig {
    #[default]
    Off,
    /// Let the host decide from the model's own default (`high` for a reasoning model).
    Adaptive,
    Effort(Effort),
}

impl ThinkingConfig {
    /// pi's whole ladder, in pi's own order (`MODEL_THINKING_LEVELS`): what the level picker starts from,
    /// and the vocabulary `/thinking` takes. `Adaptive` is not a rung — pi's wire has no such level.
    pub const LADDER: [Self; 7] = [
        Self::Off,
        Self::Effort(Effort::Minimal),
        Self::Effort(Effort::Low),
        Self::Effort(Effort::Medium),
        Self::Effort(Effort::High),
        Self::Effort(Effort::XHigh),
        Self::Effort(Effort::Max),
    ];

    /// The word pi's wire has for this level, or `None` for the one it has no word for: `Adaptive` is the
    /// client's own, and a request carrying it would name a level the host does not have.
    pub fn wire_name(self) -> Option<&'static str> {
        match self {
            Self::Off => Some("off"),
            Self::Effort(effort) => Some(effort.as_str()),
            Self::Adaptive => None,
        }
    }

    /// One rung by pi's own name, or `None` for a word pi has no level for. It takes no current value and
    /// has no `auto`: `/thinking` names a level, and [`Self::parse`] stays the lenient reading used for a
    /// stored setting.
    pub fn parse_level(text: &str) -> Option<Self> {
        let text = text.trim();
        Self::LADDER
            .into_iter()
            .find(|level| level.wire_name().is_some_and(|name| name.eq_ignore_ascii_case(text)))
    }

    pub fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// `off` on a model that cannot reason: there is no level to ask for.
    pub fn clamped(self, model: &Model) -> Self {
        if model.supports_thinking() {
            self
        } else {
            Self::Off
        }
    }

    /// What the transcript header prints: `off` stays `off`, an effort level prints itself.
    pub fn shown(self, model: &Model) -> Self {
        self.clamped(model)
    }

    pub fn level(self) -> Option<Effort> {
        match self {
            Self::Effort(effort) => Some(effort),
            _ => None,
        }
    }

    /// The rung this setting sits on [`Self::LADDER`], or `None` for `Adaptive`, which is the client's own
    /// word rather than a rung pi's wire carries: a caller ordering something by the ladder (the composer
    /// frame's colour) gets no rung to place it on.
    pub fn ladder_index(self) -> Option<usize> {
        Self::LADDER.iter().position(|&level| level == self)
    }

    /// The word the footer shows, `None` when thinking is off.
    pub fn status_label(self) -> Option<String> {
        match self {
            Self::Off => None,
            Self::Adaptive => Some("auto".to_string()),
            Self::Effort(effort) => Some(effort.to_string()),
        }
    }

    /// Parse a `/thinking` argument against what is current: `on` lifts an off setting to the model's
    /// default effort, `off` silences it, and a level names itself.
    pub fn parse(input: &str, current: Self) -> Result<Self, &'static str> {
        match input.trim().to_ascii_lowercase().as_str() {
            "" | "toggle" => Ok(match current {
                Self::Off => Self::Adaptive,
                _ => Self::Off,
            }),
            "off" | "none" => Ok(Self::Off),
            "on" => Ok(Self::Adaptive),
            "auto" | "adaptive" => Ok(Self::Adaptive),
            other => Effort::parse(other)
                .map(Self::Effort)
                .ok_or("thinking must be off, auto, minimal, low, medium or high"),
        }
    }
}

impl std::fmt::Display for ThinkingConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Off => f.write_str("off"),
            Self::Adaptive => f.write_str("auto"),
            Self::Effort(effort) => write!(f, "{effort}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command takes pi's own words, in any case, and nothing else: `auto` is not a level the wire
    /// has, so it must not become one here either.
    #[test]
    fn only_pis_own_levels_parse() {
        for level in ThinkingConfig::LADDER {
            assert_eq!(
                ThinkingConfig::parse_level(&level.to_string()).as_ref(),
                Some(&level),
                "{level} is a level pi sends"
            );
        }
        assert_eq!(ThinkingConfig::parse_level(" HIGH "), Some(ThinkingConfig::Effort(Effort::High)));
        for word in ["", "auto", "adaptive", "on", "toggle", "turbo"] {
            assert_eq!(ThinkingConfig::parse_level(word), None, "{word:?} is not a level");
        }
    }

    /// The ladder is pi's order, off first, which is the order the picker draws and the chord cycles.
    #[test]
    fn the_ladder_is_pis_order() {
        let names: Vec<String> = ThinkingConfig::LADDER.iter().map(ToString::to_string).collect();
        assert_eq!(names, ["off", "minimal", "low", "medium", "high", "xhigh", "max"]);
    }

    /// Every rung knows where it sits, and the one word that is not a rung does not.
    #[test]
    fn a_rung_knows_its_index_on_the_ladder() {
        for (index, level) in ThinkingConfig::LADDER.into_iter().enumerate() {
            assert_eq!(level.ladder_index(), Some(index), "{level} sits on rung {index}");
        }
        assert_eq!(ThinkingConfig::Adaptive.ladder_index(), None);
    }
}
