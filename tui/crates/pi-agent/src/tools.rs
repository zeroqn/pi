//! The client-side view of pi's tools: their names, and how a call's raw `args` become a headline.
//!
//! pi does not send a rendered header. `tool_execution_start` carries `{toolCallId, toolName, args}` and
//! `tool_execution_end` carries `{result, isError, durationMs}`, so the summary a tool row shows is the
//! client's own work — ticket 03 put it here rather than in the driver, because only the render side knows
//! how wide the row is.
//!
//! There is deliberately no tool registry: pi owns the tools, their schemas and their execution. What the
//! client needs is a name and a string, which is what this module is.

use serde_json::Value;

/// What the client calls the session's own chat, as opposed to a subagent's.
pub const MAIN_TASK_ID: &str = "main";

/// pi's builtin tool names, as `tool_execution_start.toolName` spells them.
pub const BASH_TOOL_NAME: &str = "bash";
pub const READ_TOOL_NAME: &str = "read";
pub const WRITE_TOOL_NAME: &str = "write";
pub const EDIT_TOOL_NAME: &str = "edit";
pub const GREP_TOOL_NAME: &str = "grep";
pub const GLOB_TOOL_NAME: &str = "glob";
pub const LS_TOOL_NAME: &str = "ls";
pub const TASK_TOOL_NAME: &str = "task";

/// What the transcript says when a file search found nothing: pi's `find` tool words it
/// "No files found matching pattern", and the client's own `NO_FILES_FOUND` line is the picker's.
pub const NO_FILES_FOUND: &str = "No files found";

/// The suffix a call's annotation carries when it was cut short by a timeout, e.g. `1h2m timeout`.
const TIMEOUT_SUFFIX: &str = " timeout";
const COMPACT_DURATION_UNITS: [char; 3] = ['h', 'm', 's'];

/// The headline of a call: what a tool row shows before its output.
///
/// Falls back to the tool's name when nothing in the arguments names anything, so a row is never blank: an
/// unknown tool (an extension's own) still reads as itself.
pub fn summarize(name: &str, args: &Value) -> String {
    let arg = |key: &str| args.get(key).and_then(Value::as_str).map(first_line);
    match name {
        BASH_TOOL_NAME => arg("command").unwrap_or_else(|| name.to_string()),
        READ_TOOL_NAME => with_range(arg("path"), args),
        WRITE_TOOL_NAME | EDIT_TOOL_NAME => arg("path").unwrap_or_else(|| name.to_string()),
        GREP_TOOL_NAME => match (arg("pattern"), arg("path")) {
            (Some(pattern), Some(path)) => format!("{pattern} in {path}"),
            (Some(pattern), None) => pattern,
            _ => name.to_string(),
        },
        GLOB_TOOL_NAME | LS_TOOL_NAME => arg("pattern")
            .or_else(|| arg("path"))
            .unwrap_or_else(|| name.to_string()),
        TASK_TOOL_NAME => arg("description")
            .or_else(|| arg("prompt"))
            .unwrap_or_else(|| name.to_string()),
        _ => arg("description")
            .or_else(|| arg("command"))
            .or_else(|| arg("path"))
            .unwrap_or_else(|| name.to_string()),
    }
}

/// A short suffix for the row, when the arguments say something the headline does not (`44-88` for a read).
pub fn start_annotation(name: &str, args: &Value) -> Option<String> {
    if name != READ_TOOL_NAME {
        return None;
    }
    let offset = args.get("offset").and_then(Value::as_u64)?;
    let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(0);
    Some(match limit {
        0 => format!("from {offset}"),
        limit => format!("{offset}-{}", offset + limit.saturating_sub(1)),
    })
}

/// Whether an annotation says a call hit its timeout rather than reporting work: the client hides those
/// from the body, because the timeout is already on the row.
pub fn is_timeout_annotation(note: &str) -> bool {
    note.strip_suffix(TIMEOUT_SUFFIX).is_some_and(|span| {
        !span.is_empty()
            && span
                .chars()
                .all(|c| c.is_ascii_digit() || COMPACT_DURATION_UNITS.contains(&c))
    })
}

fn with_range(path: Option<String>, args: &Value) -> String {
    let Some(path) = path else {
        return READ_TOOL_NAME.to_string();
    };
    match (args.get("offset").and_then(Value::as_u64), args.get("limit").and_then(Value::as_u64)) {
        (Some(offset), Some(limit)) => format!("{path}:{offset}-{}", offset + limit),
        (Some(offset), None) => format!("{path}:{offset}"),
        _ => path,
    }
}

fn first_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    let mut out: String = line.chars().take(120).collect();
    if line.chars().count() > 120 {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_bash_call_is_its_command() {
        assert_eq!(summarize(BASH_TOOL_NAME, &json!({"command": "cargo test\n"})), "cargo test");
    }

    #[test]
    fn a_read_shows_its_range() {
        let args = json!({"path": "src/main.rs", "offset": 10, "limit": 5});
        assert_eq!(summarize(READ_TOOL_NAME, &args), "src/main.rs:10-15");
        assert_eq!(start_annotation(READ_TOOL_NAME, &args), Some("10-14".to_string()));
    }

    #[test]
    fn an_unknown_tool_reads_as_itself() {
        assert_eq!(summarize("my_extension_tool", &json!({})), "my_extension_tool");
    }

    #[test]
    fn a_timeout_annotation_is_not_work() {
        assert!(is_timeout_annotation("1h2m3s timeout"));
        assert!(!is_timeout_annotation("12 lines"));
        assert!(!is_timeout_annotation(" timeout"));
    }
}
