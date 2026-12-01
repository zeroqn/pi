use crate::theme;

use pi_highlight::StyledSegment;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

pub use pi_highlight::TAB_SPACES;

pub(crate) fn warmup() {
    refresh_syntax_theme();
    pi_highlight::warmup();
}

pub(crate) fn is_ready() -> bool {
    pi_highlight::is_ready()
}

/// Also publishes every named style to Lua, behind `maki.ui.theme_style`.
pub(crate) fn refresh_syntax_theme() {
    install_syntax_theme(&theme::current());
}

/// Hands `theme` to the highlighter: the process palette in a client, and — in a test, which runs beside
/// others in one process — this thread's, so a palette installed by one test never repaints another's
/// renders.
pub(crate) fn install_syntax_theme(theme: &theme::Theme) {
    let styles: std::collections::HashMap<String, pi_highlight::UiStyle> = theme::STYLE_NAMES
        .iter()
        .map(|name| ((*name).to_owned(), ui_style(theme::style_in(theme, name))))
        .collect();
    #[cfg(test)]
    {
        pi_highlight::set_thread_theme(theme.syntax.clone(), styles);
    }
    #[cfg(not(test))]
    {
        pi_highlight::set_theme(theme.syntax.clone());
        pi_highlight::set_ui_styles(styles);
    }
}

fn ui_style(style: Style) -> pi_highlight::UiStyle {
    let has = |m: Modifier| style.add_modifier.contains(m);
    pi_highlight::UiStyle {
        fg: style.fg.map(theme::segment_color),
        bg: style.bg.map(theme::segment_color),
        bold: has(Modifier::BOLD),
        italic: has(Modifier::ITALIC),
        underline: has(Modifier::UNDERLINED),
        dim: has(Modifier::DIM),
        strikethrough: has(Modifier::CROSSED_OUT),
        reversed: has(Modifier::REVERSED),
    }
}

pub fn highlight_line(hl: &mut pi_highlight::Highlighter, text: &str) -> Vec<Span<'static>> {
    hl.highlight_line(text)
        .into_iter()
        .map(|seg| {
            let style = convert_segment(&seg);
            Span::styled(seg.text, style)
        })
        .collect()
}

pub fn fallback_span(text: &str) -> Span<'static> {
    Span::styled(
        pi_highlight::normalize_text(text),
        theme::current().code_block,
    )
}

pub fn highlight_ansi(lang: &str, code: &str) -> String {
    let theme = theme::current();
    install_syntax_theme(&theme);
    pi_highlight::highlight_ansi(lang, code, theme::segment_color(theme.background))
}

fn convert_segment(seg: &StyledSegment) -> Style {
    let mut style = theme::segment_style(seg.fg);
    if seg.bold {
        style = style.add_modifier(Modifier::BOLD);
    }
    if seg.italic {
        style = style.add_modifier(Modifier::ITALIC);
    }
    if seg.underline {
        style = style.add_modifier(Modifier::UNDERLINED);
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;
    use pi_highlight::SegmentColor;
    use ratatui::style::Color;

    #[test]
    fn convert_segment_modifiers() {
        let all_mods = StyledSegment {
            text: "x".into(),
            fg: SegmentColor::Rgb((255, 0, 128)),
            bold: true,
            italic: true,
            underline: true,
        };
        let style = convert_segment(&all_mods);
        assert_eq!(style.fg, Some(Color::Rgb(255, 0, 128)));
        assert!(style.add_modifier.contains(Modifier::BOLD));
        assert!(style.add_modifier.contains(Modifier::ITALIC));
        assert!(style.add_modifier.contains(Modifier::UNDERLINED));

        let no_mods = StyledSegment {
            text: "plain".into(),
            fg: SegmentColor::Rgb((100, 100, 100)),
            bold: false,
            italic: false,
            underline: false,
        };
        let style = convert_segment(&no_mods);
        assert_eq!(style.fg, Some(Color::Rgb(100, 100, 100)));
        assert!(style.add_modifier.is_empty());
    }

    #[test]
    fn fallback_span_normalizes() {
        let span = fallback_span("\thello\n");
        let expected = format!("{TAB_SPACES}hello");
        assert_eq!(span.content.as_ref(), expected);
    }
}
