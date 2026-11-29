//! The client's answer vocabulary for a tool-call confirmation.
//!
//! pi has no permission taxonomy on the wire: an extension decides what to confirm and asks through
//! `extension_ui_request` (`select`/`confirm`), which is why the ask arrives as
//! [`AgentEvent::PermissionRequest`](crate::AgentEvent::PermissionRequest) and why nothing here decides
//! anything. What is left is the prompt's own vocabulary — what a keypress means — and the guidance a denial
//! carries back to the model.

/// What a denial tells the model when the user gives no guidance of their own.
pub const DEFAULT_DENY_GUIDANCE: &str =
    "Do not retry. Try a different approach or ask the user for guidance.";

/// The answers the confirmation prompt can produce.
///
/// The `Always…` variants name a rule the prompt saves in the client's own project trust state; pi itself
/// never sees them, but the next ask of the same scope does, before it reaches the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionAnswer {
    AllowOnce,
    AllowSession,
    AllowAlwaysProject,
    AllowAlwaysGlobal,
    Deny,
    DenyWithGuidance(String),
    DenyAlwaysProject,
    DenyAlwaysGlobal,
    /// Nobody can see the prompt, so nobody will ever answer it.
    Unattended,
}

impl PermissionAnswer {
    pub fn is_allow(&self) -> bool {
        matches!(
            self,
            Self::AllowOnce | Self::AllowSession | Self::AllowAlwaysProject | Self::AllowAlwaysGlobal
        )
    }

    /// The spelling the answer channel carries.
    pub fn encode(&self) -> String {
        match self {
            Self::AllowOnce => "allow".to_string(),
            Self::AllowSession => "allow_session".to_string(),
            Self::AllowAlwaysProject => "allow_always_project".to_string(),
            Self::AllowAlwaysGlobal => "allow_always_global".to_string(),
            Self::Deny => "deny".to_string(),
            Self::DenyWithGuidance(guidance) => format!("deny:{guidance}"),
            Self::DenyAlwaysProject => "deny_always_project".to_string(),
            Self::DenyAlwaysGlobal => "deny_always_global".to_string(),
            Self::Unattended => "unattended".to_string(),
        }
    }

    pub fn decode(raw: &str) -> Option<Self> {
        Some(match raw {
            "allow" => Self::AllowOnce,
            "allow_session" => Self::AllowSession,
            "allow_always_project" => Self::AllowAlwaysProject,
            "allow_always_global" => Self::AllowAlwaysGlobal,
            "deny" => Self::Deny,
            "deny_always_project" => Self::DenyAlwaysProject,
            "deny_always_global" => Self::DenyAlwaysGlobal,
            "unattended" => Self::Unattended,
            other => Self::DenyWithGuidance(other.strip_prefix("deny:")?.to_string()),
        })
    }
}

/// An answer stamped with the request it answers, which is all the answer channel carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaggedAnswer {
    pub request_id: String,
    pub answer: PermissionAnswer,
}

/// Separates the id from the answer on the answer channel: neither half can contain it.
const ANSWER_ID_SEPARATOR: char = '\u{1f}';

impl TaggedAnswer {
    pub fn new(request_id: impl Into<String>, answer: PermissionAnswer) -> Self {
        Self {
            request_id: request_id.into(),
            answer,
        }
    }

    pub fn encode(&self) -> String {
        format!("{}{ANSWER_ID_SEPARATOR}{}", self.request_id, self.answer.encode())
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let (request_id, answer) = raw.split_once(ANSWER_ID_SEPARATOR)?;
        Some(Self::new(request_id, PermissionAnswer::decode(answer)?))
    }
}

/// The scopes an "always allow" answer would save, broadened from the call's own scope so the rule covers
/// the next call of the same kind.
///
/// This is the client's own rule vocabulary — pi reads no rules from the client — so it stays a string
/// function over the scope the request carried.
pub fn generalized_scopes(tool: &pi_config::ToolKey, scopes: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    scopes
        .iter()
        .map(|scope| generalize_scope(tool, scope))
        .filter(|scope| seen.insert(scope.clone()))
        .collect()
}

fn generalize_scope(tool: &pi_config::ToolKey, scope: &str) -> String {
    match tool {
        pi_config::ToolKey::Native(name) if ["write", "edit"].contains(&name.as_ref()) => {
            match std::path::Path::new(scope).parent() {
                Some(dir) if !dir.as_os_str().is_empty() => format!("{}/**", dir.display()),
                _ => "*".to_string(),
            }
        }
        _ => scope.to_string(),
    }
}
