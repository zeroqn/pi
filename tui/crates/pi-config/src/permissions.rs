//! The permission-prompt vocabulary: what the UI asks about, and the rule it can remember.
//!
//! pi has no permission engine — it runs every enabled tool, and an approval flow is an extension's
//! business (`tool_call` hooks, or `extension_ui_request{method:"confirm"}` over RPC). So nothing here is
//! consulted by the host: this is the *client's* record of what the user decided, keyed by the same tool
//! name the model saw. The names matter, because one of them is printed in a prompt and written into the
//! client's own session store, and a rule that names a tool differently from the wire name silently
//! never matches again.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// pi's MCP tool naming: `<server>` and `<tool>` joined as `mcp__server__tool`, which is the string the
/// model calls and the string `--tools 'mcp__radius__*'` filters on.
const MCP_PREFIX: &str = "mcp__";
const MCP_SEPARATOR: &str = "__";
/// A tool name is sent to a provider as a tool name, and every one of them caps that at 64 characters.
const MAX_WIRE_NAME: usize = 64;

/// What a rule does. Only two outcomes: a rule that says "ask" is not a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Allow,
    Deny,
}

/// What happens to a tool no rule names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultEffect {
    Allow,
    Deny,
    #[default]
    Prompt,
}

impl From<Effect> for DefaultEffect {
    fn from(effect: Effect) -> Self {
        match effect {
            Effect::Allow => Self::Allow,
            Effect::Deny => Self::Deny,
        }
    }
}

/// One thing a permission can be about.
///
/// A native tool, or an MCP tool addressed by its server, or a whole server at once. The split is not
/// cosmetic: "allow this server" and "allow this one tool of it" are different answers, and a rule has
/// to record which one the user gave.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ToolKey {
    /// Every tool.
    Wildcard,
    /// A tool pi itself registered (`bash`, `read`, ...).
    Native(Arc<str>),
    /// Every tool of one MCP server, `mcp__server__*`.
    McpServer { server: Arc<str> },
    /// One tool of one MCP server, `mcp__server__tool`.
    McpTool { server: Arc<str>, tool: Arc<str> },
}

/// Written as the string the prompt shows and the session store keeps.
///
/// `ToolKey` deliberately does not implement `Deserialize`: [`ToolKey::parse`] validates the wire name,
/// the server name and the length, and a blanket `Deserialize` would let every one of those checks be
/// skipped by a different entry point.
impl Serialize for ToolKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl ToolKey {
    /// Parse a tool name into a key, validating it at the boundary where the name came from untrusted
    /// input — a stored session file or a permissions file.
    ///
    /// Accepts the wire forms (a bare native name, `mcp__server__tool`, `mcp__server__*`, `mcp__server`
    /// for a whole server, `*`) and the dotted `server.tool` / `server.*` spelling that earlier sessions
    /// stored, because those files outlive the format and a rule that fails to parse is a rule that is
    /// silently gone.
    pub fn parse(name: &str) -> Result<Self, ToolKeyParseError> {
        if name.is_empty() {
            return Err(ToolKeyParseError::EmptyName);
        }
        if name == "*" {
            return Ok(Self::Wildcard);
        }
        if let Some(rest) = name.strip_prefix(MCP_PREFIX) {
            // A bare `mcp__server` names the server's namespace, which is how codemode addresses it.
            let (server, tool) = rest.split_once(MCP_SEPARATOR).unwrap_or((rest, "*"));
            return Self::mcp(server, tool, name);
        }
        if let Some((server, tool)) = name.split_once('.') {
            return Self::mcp(server, tool, name);
        }
        if !is_valid_wire_name(name) {
            return Err(ToolKeyParseError::InvalidToolName(name.to_owned()));
        }
        Ok(Self::Native(name.into()))
    }

    /// A `ToolKey` for a name that is already known to be a native tool.
    ///
    /// # Panics
    ///
    /// Panics on an empty name or one containing `.`, because either is a caller bug: a dotted name is
    /// an MCP tool and belongs in [`Self::parse`].
    pub fn native(name: &str) -> Self {
        match name {
            "*" => Self::Wildcard,
            _ => {
                assert!(!name.is_empty(), "native tool name must not be empty");
                assert!(
                    !name.contains('.'),
                    "native tool name must not contain dots: {name:?} - use ToolKey::parse for MCP tools"
                );
                Self::Native(name.into())
            }
        }
    }

    /// A server-scoped key: `tool == "*"` means the whole server.
    fn mcp(server: &str, tool: &str, key: &str) -> Result<Self, ToolKeyParseError> {
        if server.is_empty() || tool.is_empty() {
            return Err(ToolKeyParseError::MalformedParts(key.to_owned()));
        }
        if !is_valid_server_name(server) {
            return Err(ToolKeyParseError::InvalidServerName(server.to_owned()));
        }
        if tool == "*" {
            return Ok(Self::McpServer {
                server: server.into(),
            });
        }
        Self::mcp_tool(server, tool)
    }

    fn mcp_tool(server: &str, tool: &str) -> Result<Self, ToolKeyParseError> {
        if !is_valid_wire_name(tool) {
            return Err(ToolKeyParseError::InvalidToolName(tool.to_owned()));
        }
        let wire_len = MCP_PREFIX.len() + server.len() + MCP_SEPARATOR.len() + tool.len();
        if wire_len > MAX_WIRE_NAME {
            return Err(ToolKeyParseError::WireNameTooLong {
                server: server.to_owned(),
                tool: tool.to_owned(),
                len: wire_len,
            });
        }
        Ok(Self::McpTool {
            server: server.into(),
            tool: tool.into(),
        })
    }
}

impl std::fmt::Display for ToolKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Wildcard => write!(f, "*"),
            Self::Native(name) => write!(f, "{name}"),
            Self::McpServer { server } => write!(f, "{MCP_PREFIX}{server}{MCP_SEPARATOR}*"),
            Self::McpTool { server, tool } => {
                write!(f, "{MCP_PREFIX}{server}{MCP_SEPARATOR}{tool}")
            }
        }
    }
}

/// A tool name as an MCP server may spell it: dashes and dots are common in server names, and `__` is
/// reserved for pi's own separator because the name would otherwise be ambiguous.
fn is_valid_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_WIRE_NAME
        && !name.contains(MCP_SEPARATOR)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// A tool name as an LLM provider accepts it: `^[a-zA-Z0-9_-]{1,64}$`, no dots, no spaces.
fn is_valid_wire_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_WIRE_NAME
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Why a stored or typed tool name is not a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolKeyParseError {
    EmptyName,
    MalformedParts(String),
    InvalidServerName(String),
    InvalidToolName(String),
    WireNameTooLong {
        server: String,
        tool: String,
        len: usize,
    },
}

impl std::fmt::Display for ToolKeyParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => f.write_str("tool name is empty"),
            Self::MalformedParts(key) => {
                write!(
                    f,
                    "malformed tool key: empty server or tool part in {key:?}"
                )
            }
            Self::InvalidServerName(name) => write!(
                f,
                "invalid server name {name:?}: must match [a-zA-Z0-9._-]{{1,64}} without `__`"
            ),
            Self::InvalidToolName(name) => {
                write!(
                    f,
                    "invalid tool name {name:?}: must match [a-zA-Z0-9_-]{{1,64}}"
                )
            }
            Self::WireNameTooLong { server, tool, len } => write!(
                f,
                "wire name mcp__{server}__{tool} is {len} chars, max {MAX_WIRE_NAME}"
            ),
        }
    }
}

impl std::error::Error for ToolKeyParseError {}

/// One remembered answer about one tool, optionally narrowed to one scope (a command prefix, a path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRule {
    pub tool: ToolKey,
    pub scope: Option<String>,
    pub effect: Effect,
}

/// The client's whole permission posture for a session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermissionsConfig {
    pub default: DefaultEffect,
    /// Per-tool overrides, for a tool that differs from the default.
    pub tool_defaults: HashMap<ToolKey, DefaultEffect>,
    /// In the order they were given; the last matching rule wins, which is what makes a later "deny"
    /// able to narrow an earlier "allow".
    pub rules: Vec<PermissionRule>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(name: &str) -> String {
        ToolKey::parse(name).expect(name).to_string()
    }

    #[test]
    fn a_native_tool_round_trips() {
        assert_eq!(parsed("bash"), "bash");
        assert_eq!(parsed("read"), "read");
        assert_eq!(parsed("*"), "*");
        assert_eq!(ToolKey::parse("*"), Ok(ToolKey::Wildcard));
    }

    #[test]
    fn an_mcp_tool_keeps_pi_s_wire_name() {
        // The name the model calls and the name a rule records have to be the same string.
        assert_eq!(parsed("mcp__docs__search"), "mcp__docs__search");
        assert_eq!(parsed("mcp__docs__*"), "mcp__docs__*");
        // A whole namespace, which is how codemode addresses a server.
        assert_eq!(parsed("mcp__docs"), "mcp__docs__*");
        assert_eq!(
            ToolKey::parse("mcp__docs__search"),
            Ok(ToolKey::McpTool {
                server: "docs".into(),
                tool: "search".into()
            })
        );
    }

    #[test]
    fn the_dotted_spelling_still_parses() {
        // Sessions stored before the wire spelling was used wrote `server.tool`; a rule that failed to
        // parse would be silently gone, so both spellings land on the same key.
        assert_eq!(
            ToolKey::parse("docs.search"),
            ToolKey::parse("mcp__docs__search")
        );
        assert_eq!(parsed("docs.*"), "mcp__docs__*");
    }

    #[test]
    fn malformed_names_are_refused() {
        assert_eq!(ToolKey::parse(""), Err(ToolKeyParseError::EmptyName));
        assert!(matches!(
            ToolKey::parse("mcp__docs__"),
            Err(ToolKeyParseError::MalformedParts(_))
        ));
        assert!(matches!(
            ToolKey::parse("mcp__docs__has space"),
            Err(ToolKeyParseError::InvalidToolName(_))
        ));
        assert!(matches!(
            ToolKey::parse("has space"),
            Err(ToolKeyParseError::InvalidToolName(_))
        ));
        let long = format!("mcp__{}__tool", "s".repeat(60));
        assert!(matches!(
            ToolKey::parse(&long),
            Err(ToolKeyParseError::WireNameTooLong { .. })
        ));
    }

    #[test]
    fn a_native_key_can_be_built_without_parsing() {
        assert_eq!(ToolKey::native("bash"), ToolKey::parse("bash").unwrap());
        assert_eq!(ToolKey::native("*"), ToolKey::Wildcard);
    }

    #[test]
    fn a_rule_carries_its_scope_and_effect() {
        let rule = PermissionRule {
            tool: ToolKey::native("bash"),
            scope: Some("cargo *".into()),
            effect: Effect::Deny,
        };
        assert_eq!(rule.tool.to_string(), "bash");
        assert_eq!(rule.scope.as_deref(), Some("cargo *"));
        assert_eq!(rule.effect, Effect::Deny);
    }

    #[test]
    fn the_default_is_to_ask() {
        assert_eq!(PermissionsConfig::default().default, DefaultEffect::Prompt);
        assert_eq!(DefaultEffect::from(Effect::Allow), DefaultEffect::Allow);
        assert_eq!(DefaultEffect::from(Effect::Deny), DefaultEffect::Deny);
    }
}
