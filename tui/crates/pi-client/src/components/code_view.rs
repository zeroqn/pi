use crate::highlight::{fallback_span, highlight_line};
use crate::markdown::{should_truncate, truncation_notice};
use crate::theme;

use pi_agent::diff::{DiffLine, DiffSpan, parse_unified_patch};
use pi_agent::{ToolInput, ToolOutput};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use syntect::parsing::SyntaxReference;

fn nr_width(max_nr: usize) -> usize {
    max_nr.max(1).ilog10() as usize + 1
}

fn gutter(nr_str: &str) -> Span<'static> {
    gutter_styled(nr_str, theme::current().diff_line_nr)
}

fn gutter_styled(nr_str: &str, style: Style) -> Span<'static> {
    Span::styled(format!("{nr_str} "), style)
}

fn gap_ellipsis() -> Line<'static> {
    Line::from(vec![
        Span::styled("...".to_owned(), theme::current().tool_dim),
        Span::raw("  ".to_owned()),
    ])
}

fn truncation_line(truncated: usize) -> Line<'static> {
    Line::from(Span::styled(
        truncation_notice(truncated),
        theme::current().tool_dim,
    ))
}

fn highlight_spans(hl: &mut pi_highlight::Highlighter, text: &str) -> Vec<Span<'static>> {
    let with_nl = format!("{text}\n");
    highlight_line(hl, &with_nl)
        .into_iter()
        .filter(|span| !span.content.is_empty())
        .collect()
}

fn render_code(
    mut hl: Option<pi_highlight::Highlighter>,
    start_line: usize,
    code_lines: &[String],
    total_count: usize,
    max_lines: usize,
) -> (Vec<Line<'static>>, bool) {
    let capped = code_lines.len().min(max_lines);
    let hidden = total_count.saturating_sub(capped);
    let has_truncation = should_truncate(hidden);
    let display_count = if has_truncation {
        capped
    } else {
        code_lines.len()
    };
    let max_nr = start_line + display_count.saturating_sub(1);
    let w = nr_width(max_nr);

    let mut lines: Vec<Line<'static>> = code_lines
        .iter()
        .take(display_count)
        .enumerate()
        .map(|(i, text)| {
            let nr = start_line + i;
            let mut spans = vec![gutter(&format!("{nr:>w$}"))];
            match &mut hl {
                Some(h) => spans.extend(highlight_spans(h, text)),
                None => spans.push(fallback_span(text)),
            }
            Line::from(spans)
        })
        .collect();

    if has_truncation {
        lines.push(truncation_line(hidden));
    }
    (lines, has_truncation)
}

/// The edit body: pi's unified patch, one shown line per line.
///
/// It renders `details.patch` rather than `details.diff`, because the patch's `@@` header is what numbers a
/// change: the display form restarts its line numbers after every `...` gap and cannot say where the hunk
/// resumed. The host sends no file content with either form, so a line is highlighted on its own instead of
/// inheriting the parser state of everything above it.
fn render_diff(syntax: Option<&'static SyntaxReference>, patch: &str) -> Vec<Line<'static>> {
    let hunks = parse_unified_patch(patch);
    let Some(last) = hunks.last() else {
        return Vec::new();
    };
    let numbered = last
        .lines
        .iter()
        .filter(|l| !matches!(l, DiffLine::Added(_)))
        .count();
    let w = nr_width(last.before_start + numbered.saturating_sub(1));

    let mut lines = Vec::new();
    for (i, hunk) in hunks.iter().enumerate() {
        if i > 0 {
            lines.push(gap_ellipsis());
        }

        let mut line_nr = hunk.before_start;
        for dl in &hunk.lines {
            lines.push(render_hunk_line(dl, syntax, &mut line_nr, w));
        }
    }

    lines
}

fn numbered_gutter(line_nr: &mut usize, w: usize, style: Style) -> Span<'static> {
    let span = gutter_styled(&format!("{line_nr:>w$}"), style);
    *line_nr += 1;
    span
}

/// One shown line: numbered from the old file, then the sign and the text the reader sees.
fn render_hunk_line(
    dl: &DiffLine,
    syntax: Option<&'static SyntaxReference>,
    line_nr: &mut usize,
    w: usize,
) -> Line<'static> {
    let theme = theme::current();
    match dl {
        DiffLine::Unchanged(t) => {
            let mut spans = vec![
                numbered_gutter(line_nr, w, theme.diff_line_nr),
                Span::raw("  "),
            ];
            spans.extend(syntax_to_spans(line_spans(syntax, t), t));
            Line::from(spans)
        }
        DiffLine::Removed(ds) => {
            let mut spans = vec![numbered_gutter(line_nr, w, theme.diff_old_line_nr)];
            spans.extend(diff_change_spans(
                "- ",
                ds,
                line_spans(syntax, &diff_line_text(ds)),
                theme.diff_old_sign,
                theme.diff_old,
                theme.diff_old_emphasis,
            ));
            Line::from(spans)
        }
        DiffLine::Added(ds) => {
            let mut spans = vec![gutter_styled(&" ".repeat(w), theme.diff_new_line_nr)];
            spans.extend(diff_change_spans(
                "+ ",
                ds,
                line_spans(syntax, &diff_line_text(ds)),
                theme.diff_new_sign,
                theme.diff_new,
                theme.diff_new_emphasis,
            ));
            Line::from(spans)
        }
    }
}

/// A changed line's text, which is what the highlighter is given.
fn diff_line_text(ds: &[DiffSpan]) -> String {
    ds.iter().map(|s| s.text.as_str()).collect()
}

/// Highlights one line on its own, from a fresh parser: a patch carries no file content above a hunk.
fn line_spans(syntax: Option<&'static SyntaxReference>, text: &str) -> Option<Vec<Span<'static>>> {
    syntax.map(|syntax| highlight_spans(&mut pi_highlight::Highlighter::for_syntax(syntax), text))
}

fn syntax_to_spans(syntax: Option<Vec<Span<'static>>>, text: &str) -> Vec<Span<'static>> {
    match syntax {
        Some(s) => s,
        None => vec![fallback_span(text)],
    }
}

fn diff_change_spans(
    prefix: &'static str,
    ds: &[DiffSpan],
    syntax: Option<Vec<Span<'static>>>,
    sign: Style,
    base: Style,
    emph: Style,
) -> Vec<Span<'static>> {
    let mut spans = vec![Span::styled(
        prefix,
        theme::current().code_block.patch(sign),
    )];
    match syntax {
        Some(syn) => spans.extend(merge_syntax_with_diff(&syn, ds, base, emph)),
        None => {
            let full: String = ds.iter().map(|s| s.text.as_str()).collect();
            spans.push(Span::styled(
                pi_highlight::normalize_text(&full),
                base.patch(theme::current().code_block),
            ));
        }
    }
    spans
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SectionFlags {
    pub script: bool,
    pub output: bool,
}

impl SectionFlags {
    pub fn any(self) -> bool {
        self.script || self.output
    }
}

#[derive(Clone, Copy)]
pub struct RenderLimits {
    pub script: usize,
    pub output: usize,
}

impl RenderLimits {
    pub fn new(expanded: SectionFlags, output_limit: usize) -> Self {
        Self {
            script: if expanded.script {
                usize::MAX
            } else {
                output_limit
            },
            output: if expanded.output {
                usize::MAX
            } else {
                output_limit
            },
        }
    }

    pub fn is_output_expanded(self) -> bool {
        self.output == usize::MAX
    }
}

pub struct ToolContent {
    pub lines: Vec<Line<'static>>,
    pub truncation: SectionFlags,
}

pub fn render_tool_content(
    input: Option<&ToolInput>,
    output: Option<&ToolOutput>,
    highlight: bool,
    limits: RenderLimits,
) -> ToolContent {
    let mut lines = Vec::new();
    let mut truncation = SectionFlags::default();
    if let Some(ToolInput::Code { language, code }) = input {
        let code_lines: Vec<String> = code
            .trim_end_matches('\n')
            .lines()
            .map(String::from)
            .collect();
        let total = code_lines.len();
        let hl = highlight.then(|| pi_highlight::Highlighter::for_token(language));
        let (code_result, trunc) = render_code(hl, 1, &code_lines, total, limits.script);
        truncation.script = trunc;
        lines.extend(code_result);
    }
    // Only a diff has a body the code view draws; plain text and an image are the tool row's.
    let (output_lines, output_trunc) = match output {
        Some(ToolOutput::Diff { path, patch, .. }) => (
            render_diff(highlight.then(|| pi_highlight::syntax_for_path(path)), patch),
            false,
        ),
        _ => (Vec::new(), false),
    };
    truncation.output = output_trunc;
    if !lines.is_empty() && !output_lines.is_empty() {
        lines.push(Line::default());
    }
    lines.extend(output_lines);
    ToolContent { lines, truncation }
}

fn merge_syntax_with_diff(
    syntax_spans: &[Span<'static>],
    diff_spans: &[DiffSpan],
    base: Style,
    emphasis: Style,
) -> Vec<Span<'static>> {
    let mut result = Vec::new();

    let syn_iter = syntax_spans
        .iter()
        .flat_map(|span| span.content.chars().map(move |c| (c, span.style)));

    let mut diff_iter = diff_spans.iter().flat_map(|ds| {
        let bg = if ds.emphasized { emphasis } else { base };
        ds.text.chars().map(move |_| bg)
    });

    let mut current_text = String::new();
    let mut current_style: Option<Style> = None;

    for (syn_char, syn_style) in syn_iter {
        let bg = diff_iter.next().unwrap_or(base);
        let combined = syn_style.patch(bg);

        if current_style == Some(combined) {
            current_text.push(syn_char);
        } else {
            if !current_text.is_empty() {
                result.push(Span::styled(
                    std::mem::take(&mut current_text),
                    current_style.unwrap(),
                ));
            }
            current_text.push(syn_char);
            current_style = Some(combined);
        }
    }

    if !current_text.is_empty() {
        result.push(Span::styled(current_text, current_style.unwrap()));
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    fn plain(text: &str) -> DiffSpan {
        DiffSpan {
            text: text.into(),
            emphasized: false,
        }
    }

    use ratatui::style::Color;

    const READ_MAX_LINES: usize = 5;

    fn spans_text(spans: &[Span]) -> String {
        spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test_case(20, 20, READ_MAX_LINES + 1 ; "truncates_with_ellipsis")]
    #[test_case(3,  3,  3                    ; "no_truncation_when_short")]
    #[test_case(5,  50, 5 + 1                ; "total_exceeds_available_lines")]
    #[test_case(6,  6,  6                    ; "one_hidden_shows_all")]
    fn render_code_line_count(input_lines: usize, total: usize, expected: usize) {
        let code_lines: Vec<String> = (0..input_lines).map(|i| format!("line {i}")).collect();
        let (result, _) = render_code(
            Some(pi_highlight::Highlighter::for_path("test.rs")),
            1,
            &code_lines,
            total,
            READ_MAX_LINES,
        );
        assert_eq!(result.len(), expected);
    }

    #[test]
    fn merge_syntax_with_diff_emphasis_split() {
        let base = Style::new().bg(Color::Red);
        let emph = Style::new().bg(Color::Green);
        let syn = vec![Span::styled("abcde", Style::new().fg(Color::White))];
        let diff = vec![
            plain("abc"),
            DiffSpan {
                text: "de".into(),
                emphasized: true,
            },
        ];
        let result = merge_syntax_with_diff(&syn, &diff, base, emph);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].content.as_ref(), "abc");
        assert_eq!(result[0].style.fg, Some(Color::White));
        assert_eq!(result[0].style.bg, Some(Color::Red));
        assert_eq!(result[1].content.as_ref(), "de");
        assert_eq!(result[1].style.bg, Some(Color::Green));
    }

    #[test]
    fn merge_syntax_longer_than_diff_preserves_trailing() {
        let base = Style::new().bg(Color::Red);
        let syn = vec![
            Span::styled("ab", Style::new().fg(Color::Blue)),
            Span::styled("cd", Style::new().fg(Color::Cyan)),
        ];
        let diff = vec![plain("ab")];
        let result = merge_syntax_with_diff(&syn, &diff, base, Style::default());
        assert_eq!(spans_text(&result), "abcd");
    }

    #[test]
    fn diff_change_spans_uses_sign_style_for_prefix_only() {
        theme::set(
            theme::Theme::from_toml(
                r##"
[palette]
foreground = "#ffffff"

[ui]
code_block = { fg = "foreground" }
"##,
            )
            .expect("theme must parse"),
        );
        let sign = Style::new().fg(Color::Red);
        let base = Style::new().bg(Color::Blue);
        let emph = Style::new().bg(Color::Green);
        let ds = vec![plain("x")];
        let result = diff_change_spans("- ", &ds, None, sign, base, emph);
        assert_eq!(result[0].content.as_ref(), "- ");
        assert_eq!(result[0].style.fg, Some(Color::Red));
        assert_eq!(result[1].style.bg, Some(Color::Blue));
    }

    #[test]
    fn numbered_gutter_applies_given_style_and_advances_counter() {
        let style = Style::new().bg(Color::Magenta);
        let mut nr = 5;
        let span = numbered_gutter(&mut nr, 2, style);
        assert_eq!(span.content.as_ref(), " 5 ");
        assert_eq!(span.style.bg, Some(Color::Magenta));
        assert_eq!(nr, 6);
    }

    const DIFF_GUTTER_TEST_THEME: &str = r##"
[palette]
old_sign = "#111111"
old_code = "#222222"
old_nr = "#333333"
new_sign = "#444444"
new_code = "#555555"
new_nr = "#666666"

[ui]
diff_old = { fg = "old_code" }
diff_new = { fg = "new_code" }
diff_old_sign = { fg = "old_sign" }
diff_new_sign = { fg = "new_sign" }
diff_old_line_nr = { fg = "old_nr" }
diff_new_line_nr = { fg = "new_nr" }
"##;

    #[test]
    fn render_diff_wires_dedicated_sign_and_line_nr_styles() {
        theme::set(theme::Theme::from_toml(DIFF_GUTTER_TEST_THEME).expect("theme must parse"));

        let lines = render_diff(
            None,
            "--- a/e.txt\n+++ b/e.txt\n@@ -1,2 +1,2 @@\n keep\n-old\n+new\n",
        );

        let old_sign_fg = Some(Color::Rgb(0x11, 0x11, 0x11));
        let old_nr_fg = Some(Color::Rgb(0x33, 0x33, 0x33));
        let new_sign_fg = Some(Color::Rgb(0x44, 0x44, 0x44));
        let new_nr_fg = Some(Color::Rgb(0x66, 0x66, 0x66));

        let unchanged = &lines[0];
        assert_eq!(unchanged.spans[0].style, theme::current().diff_line_nr);

        let removed = &lines[1];
        assert_eq!(removed.spans[0].style.fg, old_nr_fg);
        assert_eq!(removed.spans[1].content.as_ref(), "- ");
        assert_eq!(removed.spans[1].style.fg, old_sign_fg);

        let added = &lines[2];
        assert_eq!(added.spans[0].content.as_ref().trim(), "");
        assert_eq!(added.spans[0].style.fg, new_nr_fg);
        assert_eq!(added.spans[1].content.as_ref(), "+ ");
        assert_eq!(added.spans[1].style.fg, new_sign_fg);
    }

    #[test_case("héllo",           &["hé", "llo"]          ; "accented")]
    #[test_case("🦀x",              &["🦀", "x"]            ; "emoji")]
    #[test_case("sep := \"│\"",     &["sep := \"", "│\""]   ; "box_drawing")]
    #[test_case("日本語",           &["日本", "語"]         ; "cjk")]
    fn merge_syntax_with_diff_multibyte(input: &str, parts: &[&str]) {
        let base = Style::new().bg(Color::Red);
        let emph = Style::new().bg(Color::Green);
        let syn = vec![Span::styled(
            input.to_owned(),
            Style::new().fg(Color::White),
        )];
        let diff: Vec<DiffSpan> = parts
            .iter()
            .enumerate()
            .map(|(i, &t)| DiffSpan {
                text: t.into(),
                emphasized: i == 0,
            })
            .collect();
        let result = merge_syntax_with_diff(&syn, &diff, base, emph);
        assert_eq!(spans_text(&result), input);
    }
}
