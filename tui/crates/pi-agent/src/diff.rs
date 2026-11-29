//! The edit body: pi's unified patch turned into lines the code view can render.
//!
//! maki computed its own diff from `(before, after)` with the `similar` crate. pi does that on the host and
//! sends the result in the edit tool's `details`: `diff` is a display form, one line per shown line —
//! `"<sign><right-padded line number> <text>"` with `+`, `-` or a space, and a `...` gap marker — and
//! `patch` is a real unified patch. The code view renders the patch, because only a `@@` header carries the
//! position a change is numbered from: the display form's line numbers restart at every gap marker and say
//! nothing about where the gap left off. The display form stays for the row's own hints (its annotation
//! counts its `+` and `-` lines), and `similar` is not a dependency of this tree at all.
//!
//! Carried vocabulary: `DiffLine`, `DiffSpan` and `DiffHunk` are maki's, from
//! `maki-agent/src/diff.rs` at maki `cdef2f59` (MIT, (c) Tony Solomonik), because the code view and the
//! tool body render them; only the producer changed.

use serde::{Deserialize, Serialize};

/// A contiguous group of changes plus its surrounding context, as the host grouped them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiffHunk {
    /// 1-based line of the first shown line in the old file, when the host numbered it.
    pub before_start: usize,
    /// 1-based line of the first shown line in the new file, when the host numbered it.
    pub after_start: usize,
    pub lines: Vec<DiffLine>,
}

/// One shown line of a diff.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DiffLine {
    Unchanged(String),
    Added(Vec<DiffSpan>),
    Removed(Vec<DiffSpan>),
}

/// A piece of one diff line. pi's display diff has no intra-line emphasis, so `emphasized` is always false
/// for a line parsed from it; the field stays because the renderer styles emphasized spans differently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiffSpan {
    pub text: String,
    pub emphasized: bool,
}

/// A gap marker in pi's display form: `width + 2` spaces then `...`.
const GAP_MARKER: &str = "...";

/// Parse pi's edit `details.diff` into hunks: one hunk per run of lines between gap markers, numbered from
/// the padded line numbers the host wrote.
///
/// The grammar is the one pi's own TUI uses (`^([+-\s])(\s*\d*)\s(.*)$`): a sign, an optional padded line
/// number, a single space, then the text — so the text keeps its own leading spaces whatever the padding
/// width was.
///
/// The code view does not render this form: it renders the patch ([`parse_unified_patch`]), whose `@@`
/// header numbers a change exactly, while a gap marker here throws the position away. This is what the
/// row's own hints read instead — the `+N -M` annotation and the search text — so a caller holding only
/// `details.diff` still gets lines it can count rather than one string.
pub fn parse_display_diff(diff: &str) -> Vec<DiffHunk> {
    let mut hunks = Vec::new();
    let mut lines = Vec::new();
    let mut before_start = 0usize;
    let mut after_start = 0usize;

    let mut flush = |lines: &mut Vec<DiffLine>, before: &mut usize, after: &mut usize| {
        if lines.is_empty() {
            return;
        }
        hunks.push(DiffHunk {
            before_start: *before,
            after_start: *after,
            lines: std::mem::take(lines),
        });
        *before = 0;
        *after = 0;
    };

    for raw in diff.lines() {
        let Some((sign, rest)) = split_sign(raw) else {
            // A line this build cannot read is shown as context rather than dropped.
            lines.push(DiffLine::Unchanged(raw.to_owned()));
            continue;
        };
        if rest.trim() == GAP_MARKER {
            flush(&mut lines, &mut before_start, &mut after_start);
            continue;
        }
        let (number, text) = split_number(rest);
        let number = number.unwrap_or(0);
        match sign {
            '+' => {
                if after_start == 0 {
                    after_start = number;
                }
                lines.push(DiffLine::Added(vec![DiffSpan {
                    text: text.to_owned(),
                    emphasized: false,
                }]));
            }
            '-' => {
                if before_start == 0 {
                    before_start = number;
                }
                lines.push(DiffLine::Removed(vec![DiffSpan {
                    text: text.to_owned(),
                    emphasized: false,
                }]));
            }
            _ => {
                if before_start == 0 {
                    before_start = number;
                }
                if after_start == 0 {
                    after_start = number;
                }
                lines.push(DiffLine::Unchanged(text.to_owned()));
            }
        }
    }
    flush(&mut lines, &mut before_start, &mut after_start);
    hunks
}

fn split_sign(line: &str) -> Option<(char, &str)> {
    let mut chars = line.chars();
    let sign = chars.next()?;
    matches!(sign, '+' | '-' | ' ').then(|| (sign, chars.as_str()))
}

/// Split the padded line number off the rest of the line: digits and spaces up to the single separating
/// space. `(None, text)` when the host wrote no number (a gap marker's line, or a patch-only line).
fn split_number(rest: &str) -> (Option<usize>, &str) {
    // The host writes `<padding><number> <text>`: the padding is right-alignment ahead of the number,
    // and the single space after the number is the only separator. Everything after it is the text,
    // leading indentation included.
    let padding = rest.len() - rest.trim_start_matches(' ').len();
    let after_padding = &rest[padding..];
    let digits = after_padding.len() - after_padding.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number_text, after_number) = after_padding.split_at(digits);
    let Some(number) = number_text.parse::<usize>().ok() else {
        // No number at all: drop the sign's single space and take the rest.
        return (None, rest.strip_prefix(' ').unwrap_or(rest));
    };
    (
        Some(number),
        after_number.strip_prefix(' ').unwrap_or(after_number),
    )
}

/// Parse pi's edit `details.patch` into hunks the code view can render.
///
/// `patch` is a real unified patch, so its `@@` header is the only thing in a tool result that says where a
/// change actually sits:
///
/// ```text
/// --- e.txt
/// +++ e.txt
/// @@ -1,3 +1,3 @@
///  alpha
/// -beta
/// +BETA
///  gamma
/// ```
///
/// The number before the comma is the old file's start, the one after the `+` is the new file's. The counts
/// are ignored, because a hunk keeps a line for every line it shows and this build reads the lines
/// themselves; a header without a count (`@@ -1 +1 @@`) is as legal as one with.
///
/// Inside a hunk the first character decides: `' '` is context, `'-'` a removal, `'+'` an addition, and the
/// sign is not part of the text. A `\ No newline at end of file` line is a marker about the neighbouring
/// line rather than a shown line, so it is dropped; an empty line is kept as context, because a body line
/// with no text is still a body line.
pub fn parse_unified_patch(patch: &str) -> Vec<DiffHunk> {
    let mut hunks: Vec<DiffHunk> = Vec::new();
    let mut current: Option<DiffHunk> = None;

    for raw in patch.lines() {
        if is_patch_header(raw) {
            // `--- `/`+++ `/`diff --git`/`index` lines: the file the patch is against, not its body. A
            // header after a hunk closes it, so the lines below are never numbered from the hunk above.
            if let Some(hunk) = current.take() {
                hunks.push(hunk);
            }
            continue;
        }
        if let Some((before_start, after_start)) = parse_hunk_header(raw) {
            if let Some(hunk) = current.take() {
                hunks.push(hunk);
            }
            current = Some(DiffHunk {
                before_start,
                after_start,
                lines: Vec::new(),
            });
            continue;
        }
        let Some(hunk) = current.as_mut() else {
            // Anything before the first `@@` describes the patch or the file, not a shown line.
            continue;
        };
        if raw.is_empty() {
            hunk.lines.push(DiffLine::Unchanged(String::new()));
            continue;
        }
        let Some((sign, text)) = split_sign(raw) else {
            // `\ No newline at end of file`, and any other line this build cannot read: it marks a
            // line rather than being one.
            continue;
        };
        let text = text.to_owned();
        match sign {
            '+' => hunk.lines.push(DiffLine::Added(vec![DiffSpan {
                text,
                emphasized: false,
            }])),
            '-' => hunk.lines.push(DiffLine::Removed(vec![DiffSpan {
                text,
                emphasized: false,
            }])),
            _ => hunk.lines.push(DiffLine::Unchanged(text)),
        }
    }
    if let Some(hunk) = current.take() {
        hunks.push(hunk);
    }
    hunks
}

/// A patch line that names a file rather than showing one of its lines.
fn is_patch_header(line: &str) -> bool {
    line.starts_with("--- ")
        || line.starts_with("+++ ")
        || line.starts_with("diff --git ")
        || line.starts_with("index ")
}

/// `@@ -a,b +c,d @@` (or `@@ -a +c @@`) as `(a, c)`. The counts are not read: the hunk's own lines are.
fn parse_hunk_header(line: &str) -> Option<(usize, usize)> {
    let rest = line.strip_prefix("@@ -")?;
    let (before_start, rest) = parse_range(rest)?;
    let rest = rest.strip_prefix(" +")?;
    let (after_start, rest) = parse_range(rest)?;
    rest.strip_prefix(" @@")?;
    Some((before_start, after_start))
}

/// A range of a `@@` header — `1,3` or `1` — keeping whatever follows it. The count after the comma is
/// read only to be stepped over.
fn parse_range(text: &str) -> Option<(usize, &str)> {
    let (number, rest) = split_digits(text);
    let start = number.parse::<usize>().ok()?;
    let Some(counted) = rest.strip_prefix(',') else {
        return Some((start, rest));
    };
    let (_, rest) = split_digits(counted);
    Some((start, rest))
}

/// Split the leading digits off `text`: where they stop, and that first digit may be absent.
fn split_digits(text: &str) -> (&str, &str) {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text.split_at(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDIT_DIFF: &str = " 1 alpha\n-2 beta\n+2 BETA\n 3 gamma";

    #[test]
    fn parses_the_hosts_display_diff() {
        let hunks = parse_display_diff(EDIT_DIFF);
        assert_eq!(hunks.len(), 1);
        let hunk = &hunks[0];
        assert_eq!(hunk.before_start, 1);
        assert_eq!(hunk.after_start, 1);
        assert_eq!(
            hunk.lines,
            vec![
                DiffLine::Unchanged("alpha".to_string()),
                DiffLine::Removed(vec![DiffSpan {
                    text: "beta".to_string(),
                    emphasized: false
                }]),
                DiffLine::Added(vec![DiffSpan {
                    text: "BETA".to_string(),
                    emphasized: false
                }]),
                DiffLine::Unchanged("gamma".to_string()),
            ]
        );
    }

    #[test]
    fn a_gap_marker_starts_a_new_hunk() {
        let hunks = parse_display_diff(" 1 a\n  ...\n 9 b");
        assert_eq!(hunks.len(), 2);
        assert_eq!(hunks[1].lines, vec![DiffLine::Unchanged("b".to_string())]);
    }

    #[test]
    fn text_keeps_its_own_indentation() {
        let hunks = parse_display_diff(" 1     indented\n+2 more");
        assert_eq!(hunks[0].lines[0], DiffLine::Unchanged("    indented".to_string()));
        assert_eq!(
            hunks[0].lines[1],
            DiffLine::Added(vec![DiffSpan {
                text: "more".to_string(),
                emphasized: false
            }])
        );
    }

    /// The patch pi actually sends for an edit of one line: `details.patch`, verbatim.
    const EDIT_PATCH: &str = "--- e.txt\n+++ e.txt\n@@ -1,3 +1,3 @@\n alpha\n-beta\n+BETA\n gamma\n";

    fn span(text: &str) -> Vec<DiffSpan> {
        vec![DiffSpan {
            text: text.to_string(),
            emphasized: false,
        }]
    }

    #[test]
    fn parses_the_hosts_unified_patch() {
        let hunks = parse_unified_patch(EDIT_PATCH);
        assert_eq!(hunks.len(), 1);
        let hunk = &hunks[0];
        assert_eq!(hunk.before_start, 1);
        assert_eq!(hunk.after_start, 1);
        assert_eq!(
            hunk.lines,
            vec![
                DiffLine::Unchanged("alpha".to_string()),
                DiffLine::Removed(span("beta")),
                DiffLine::Added(span("BETA")),
                DiffLine::Unchanged("gamma".to_string()),
            ]
        );
    }

    #[test]
    fn each_hunk_takes_its_starts_from_its_own_header() {
        let patch = "--- a/src/e.txt\n+++ b/src/e.txt\nindex 1a2b3c4..5d6e7f8 100644\n\
                     @@ -1,2 +1,2 @@\n one\n-two\n+TWO\n\
                     @@ -10,2 +10,2 @@\n ten\n-eleven\n+ELEVEN\n";
        let hunks = parse_unified_patch(patch);
        assert_eq!(hunks.len(), 2);
        assert_eq!((hunks[0].before_start, hunks[0].after_start), (1, 1));
        assert_eq!((hunks[1].before_start, hunks[1].after_start), (10, 10));
        assert_eq!(
            hunks[1].lines,
            vec![
                DiffLine::Unchanged("ten".to_string()),
                DiffLine::Removed(span("eleven")),
                DiffLine::Added(span("ELEVEN")),
            ]
        );
    }

    #[test]
    fn a_no_newline_marker_is_not_a_shown_line() {
        let hunks = parse_unified_patch(
            "--- a\n+++ b\n@@ -1 +1 @@\n-old\n\\ No newline at end of file\n+new\n",
        );
        assert_eq!(hunks.len(), 1);
        assert_eq!(
            hunks[0].lines,
            vec![DiffLine::Removed(span("old")), DiffLine::Added(span("new"))]
        );
    }
}
