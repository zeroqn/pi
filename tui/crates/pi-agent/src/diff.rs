//! The edit body: pi's display diff turned into lines the code view can render.
//!
//! maki computed its own diff from `(before, after)` with the `similar` crate. pi does that on the host and
//! sends the result in the edit tool's `details`: `diff` is a display form, one line per shown line —
//! `"<sign><right-padded line number> <text>"` with `+`, `-` or a space, and a `...` gap marker — and
//! `patch` is a real unified patch, carried for "copy as patch". The code view renders the display form,
//! which numbers every line it shows — that is what its gutter draws — and each such number is what the
//! reader sees, so nothing has to be inferred from a `@@` header. `similar` is not a dependency of this
//! tree at all: the host already computed the diff.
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

/// Parse pi's edit `details.diff` into hunks the code view can render: one hunk per run of lines between
/// gap markers, numbered from the padded line numbers the host wrote.
///
/// The grammar is the one pi's own TUI uses (`^([+-\s])(\s*\d*)\s(.*)$`): a sign, an optional padded line
/// number, a single space, then the text — so the text keeps its own leading spaces whatever the padding
/// width was.
///
/// A gap marker here starts a new hunk and its line numbers restart there, which is what the code view
/// draws: the row's own hints (+N -M, the search text) read the same hunks, so one parse feeds both.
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
/// space. `(None, text)` when the host wrote no number (a gap marker's own line, for one).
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
}
