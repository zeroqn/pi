//! Which model specs this client will offer.
//!
//! This is client config, not a mirror of the host. pi's own scoping (`enabledModels`, `--models`) is
//! matched over `provider/modelId` with minimatch and is **not on the wire**: `get_available_models`
//! answers the whole catalogue a configured provider exposes, and `ctx.scopedModels` exists only inside
//! an extension. So a client that draws a picker from `get_available_models` and a list of recent
//! models has to hold its own filter, and this is it: a spec it allows is one it will offer and then
//! apply with `set_model`; a spec it does not allow is one it never shows at all.
//!
//! Patterns match the whole spec with `*` (any run of characters, `/` included — the pattern is written
//! for a two-part `provider/model` spec, so a separator-aware glob would make `anthropic-*` miss every
//! model) and `?` (one character). Everything else is literal, and case matters: model ids are
//! case-sensitive on the wire.

use std::fmt;

/// A policy that offers every model, which is what a client with no config should do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelPolicy {
    /// Empty means "no allow-list", not "nothing allowed" — the same distinction pi's `enabledModels`
    /// draws, and the one a user gets wrong if the field is ever spelled as an empty list.
    allowed: Vec<String>,
    excluded: Vec<String>,
}

impl ModelPolicy {
    /// Build a policy from the two pattern lists a config file carries.
    ///
    /// The only failure is an empty pattern: it matches no spec, so it is never what a user meant, and
    /// silently ignoring it would leave them looking at a picker that hides everything with no
    /// explanation. There is no syntax to get wrong beyond that — the matcher has no character classes
    /// and no escapes, so nothing else can fail to compile.
    pub fn new(allowed: &[String], excluded: &[String]) -> Result<Self, ConfigError> {
        for (field, patterns) in [("allowed_models", allowed), ("excluded_models", excluded)] {
            if patterns.iter().any(String::is_empty) {
                return Err(ConfigError::EmptyModelPattern { field });
            }
        }
        Ok(Self {
            allowed: allowed.to_vec(),
            excluded: excluded.to_vec(),
        })
    }

    /// Whether this client may offer `spec` (a `provider/modelId`).
    pub fn allows(&self, spec: &str) -> bool {
        (self.allowed.is_empty() || self.allowed.iter().any(|p| glob_matches(p, spec)))
            && !self.excluded.iter().any(|p| glob_matches(p, spec))
    }
}

/// A pattern that cannot be used. Named so the warning a loader prints names the field the user wrote,
/// not just the pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    EmptyModelPattern { field: &'static str },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyModelPattern { field } => {
                write!(
                    f,
                    "{field} contains an empty pattern, which matches no model"
                )
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// Whole-string `*`/`?` globbing, iteratively: a backtracking-on-`*` scan, so a pattern like `a*a*a*b`
/// against a long spec cannot blow the stack the way a recursive matcher would.
fn glob_matches(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.as_bytes(), text.as_bytes());
    let (mut p, mut t) = (0, 0);
    let mut star: Option<usize> = None;
    let mut resume = 0;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == b'?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            p += 1;
            resume = t;
        } else if let Some(star) = star {
            // The `*` that got us here takes one more character and the rest of the pattern is retried.
            p = star + 1;
            resume += 1;
            t = resume;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|b| *b == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(allowed: &[&str], excluded: &[&str]) -> ModelPolicy {
        let owned =
            |patterns: &[&str]| patterns.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
        ModelPolicy::new(&owned(allowed), &owned(excluded)).expect("patterns are usable")
    }

    #[test]
    fn an_empty_policy_offers_everything() {
        let policy = ModelPolicy::default();
        assert!(policy.allows("anthropic/claude-sonnet-4-5"));
        assert!(policy.allows("anything/at-all"));
    }

    #[test]
    fn an_allow_list_hides_everything_else() {
        let policy = policy(&["anthropic/*", "openai/gpt-5"], &[]);
        assert!(policy.allows("anthropic/claude-sonnet-4-5"));
        assert!(policy.allows("openai/gpt-5"));
        assert!(!policy.allows("openai/gpt-5-mini"));
        assert!(!policy.allows("google/gemini-3"));
    }

    #[test]
    fn a_deny_list_narrows_an_allow_list() {
        let policy = policy(&["anthropic/*"], &["*/claude-haiku-4-5"]);
        assert!(policy.allows("anthropic/claude-sonnet-4-5"));
        assert!(!policy.allows("anthropic/claude-haiku-4-5"));
    }

    #[test]
    fn a_star_crosses_the_provider_separator() {
        // A separator-aware glob would make `anthropic*sonnet*` miss every model, because the `/` between
        // the provider and the model id would stop the star.
        let filter = policy(&["anthropic*sonnet*"], &[]);
        assert!(filter.allows("anthropic/claude-sonnet-4-5"));
        assert!(!filter.allows("anthropic/claude-haiku-4-5"));
        assert!(policy(&["anthropic?claude*"], &[]).allows("anthropic/claude-sonnet-4-5"));
    }

    #[test]
    fn a_question_mark_is_one_character() {
        let policy = policy(&["a/model-?", "a/model-??"], &[]);
        assert!(policy.allows("a/model-1"));
        assert!(policy.allows("a/model-12"));
        assert!(!policy.allows("a/model-123"));
        assert!(!policy.allows("a/model-"));
    }

    #[test]
    fn a_pattern_is_matched_against_the_whole_spec() {
        // The spec is `provider/model`, so a bare model id names nothing.
        assert!(!policy(&["sonnet"], &[]).allows("anthropic/sonnet"));
        assert!(policy(&["anthropic/sonnet"], &[]).allows("anthropic/sonnet"));
    }

    #[test]
    fn an_empty_pattern_is_the_one_thing_that_cannot_be_used() {
        let error = ModelPolicy::new(&[String::new()], &[]).unwrap_err();
        assert_eq!(
            error,
            ConfigError::EmptyModelPattern {
                field: "allowed_models"
            }
        );
        assert!(error.to_string().contains("allowed_models"));
    }
}
