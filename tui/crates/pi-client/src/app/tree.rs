//! `/tree` on this client's side: read pi's tree, open the selector, and hand the pick back to pi.
//!
//! The client decides nothing about the session here. Which entries exist, where the leaf is and where it
//! may move are pi's facts: `get_tree` answers all three, and the pick leaves as pi's own in-session
//! navigation, through this repository's `tree-nav` extension command. The two settings that shape the
//! panel — the filter mode it opens in, and whether the summary question is asked — are pi's own
//! `settings.json` keys, read here so a user who set them in pi gets the same panel in rpi.

use std::path::PathBuf;

use serde_json::Value;

use crate::components::Action;
use crate::components::tree::model::FilterMode;

use super::App;

impl App {
    /// `/tree` and `Esc Esc`: ask pi for the session's tree. One request, on demand — `get_tree` is the
    /// heaviest getter on the wire, so it is not read at connect.
    pub(super) fn open_tree_picker(&mut self) -> Vec<Action> {
        vec![Action::ReadTree]
    }

    /// `get_tree`'s answer: open the selector on it, in pi's configured filter mode.
    pub(crate) fn adopt_tree(&mut self, wire: &Value) -> Vec<Action> {
        let (mode, skip_summary) = pi_tree_settings();
        match self.tree_selector.open(wire, mode, skip_summary) {
            Ok(()) => vec![],
            Err(message) => {
                self.status_bar.flash(message);
                vec![]
            }
        }
    }
}

/// pi's own settings file, or `Null` when it is absent, unreadable or not JSON. A file this client cannot
/// read must leave the host's documented defaults in place, never invent one of its own.
pub(crate) fn pi_settings() -> Value {
    let path = pi_storage::pi_sessions::agent_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("settings.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or(Value::Null)
}

/// pi's `treeFilterMode` and `branchSummarySkipPrompt`.
///
/// A setting this client cannot read answers the default pi itself documents (`settings-defaults.ts:46`).
pub(crate) fn pi_tree_settings() -> (FilterMode, bool) {
    let value = pi_settings();
    let mode = match value.get("treeFilterMode").and_then(Value::as_str) {
        Some("no-tools") => FilterMode::NoTools,
        Some("user-only") => FilterMode::UserOnly,
        Some("labeled-only") => FilterMode::LabeledOnly,
        Some("all") => FilterMode::All,
        _ => FilterMode::Default,
    };
    let skip = value
        .get("branchSummarySkipPrompt")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    (mode, skip)
}

/// What `Esc Esc` does, which is pi's own choice in its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DoubleEscape {
    /// pi's default (`settings-defaults.ts:45`).
    Tree,
    Fork,
    None,
}

pub(crate) fn double_escape_action() -> DoubleEscape {
    match pi_settings().get("doubleEscapeAction").and_then(Value::as_str) {
        Some("fork") => DoubleEscape::Fork,
        Some("none") => DoubleEscape::None,
        _ => DoubleEscape::Tree,
    }
}

/// The second-escape hint, named for what the press will actually do.
pub(crate) fn double_escape_hint(action: DoubleEscape) -> &'static str {
    match action {
        DoubleEscape::Tree => "Press esc again to rewind...",
        DoubleEscape::Fork => "Press esc again to fork...",
        DoubleEscape::None => "Press esc again...",
    }
}
