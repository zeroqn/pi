//! The corner card a message too wide for the status bar is drawn in.
//!
//! The bar spends one row, and a message can outrun it: measured at 80 columns, `no pi host for this tab`
//! stopped at "it shows its stored", and the cut said nothing. So the bar hands a message it cannot show
//! in full to this card, and the card wraps it over as many rows as it needs. A word wider than the card,
//! a session id or a path, is broken at the limit rather than lost: that is ratatui's own word wrapper.
//!
//! The card is drawn over the transcript and takes no rows from it. A band would shrink the area the
//! transcript draws in, and a transcript pinned to its bottom would scroll up under a message the user
//! did not ask for.

use crate::components::modal::inset;
use crate::theme;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

/// The widest the card gets. A longer message wraps or breaks; it is not cut.
const MAX_WIDTH: u16 = 60;
/// The card may cover one half of the transcript at most, so a long message cannot hide the screen.
const MAX_HEIGHT_SHARE: u16 = 2;
/// The border on each side, and one cell of padding inside it, so the text is not drawn on the border.
const CHROME: u16 = 4;
/// Narrower than this holds nothing readable. The bar keeps its cut instead of drawing a card this small.
const MIN_WIDTH: u16 = 8;
/// The shortest a card gets: two borders and one row of text.
const MIN_HEIGHT: u16 = 3;
/// Columns of margin on each side of the screen, so the card never touches the edge.
const SCREEN_MARGIN: u16 = 2;

/// The rect the card takes in {area}: the top-right corner, sized by the wrapped text.
pub fn area(area: Rect, text: &str) -> Rect {
    let width = card_width(area.width);
    let inner = width.saturating_sub(CHROME);
    if inner == 0 || area.height < MIN_HEIGHT {
        return Rect::default();
    }
    let rows = Paragraph::new(text)
        .wrap(Wrap { trim: false })
        .line_count(inner) as u16;
    let height = (rows + 2).min(height_cap(area.height)).min(area.height);
    if height < MIN_HEIGHT {
        return Rect::default();
    }
    Rect::new(area.right().saturating_sub(width), area.y, width, height)
}

/// Draws {text} as a card in the top-right corner of {area}, and answers the rect it took. A card with
/// nothing to say takes none, and a zero rect is how it says so.
pub fn draw(frame: &mut Frame, area: Rect, text: Option<&str>) -> Rect {
    let Some(text) = text else {
        return Rect::default();
    };
    let rect = self::area(area, text);
    if rect.width == 0 {
        return Rect::default();
    }
    // Clear first: a card is not a hole. Without it the transcript's own cells show between the words.
    frame.render_widget(Clear, rect);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::current().panel_border)
        // The window's background, not the theme's: a card is a frame drawn over the same window.
        .style(Style::new().bg(theme::background()));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    // Inside the border, and one cell in from it: the width the height was counted at, so the text is
    // never drawn on a border and never given a row it has no words for.
    let paragraph = Paragraph::new(text)
        .wrap(Wrap { trim: false })
        .style(theme::current().status_notice);
    frame.render_widget(paragraph, inset(inner, 1));
    rect
}

/// The rows of text the card is showing: its height less the two borders. A card that drew nothing is
/// the bar's own one row, which is where the message went instead.
pub fn text_rows(rect: Rect) -> u16 {
    rect.height.saturating_sub(2).max(1)
}

fn card_width(screen: u16) -> u16 {
    let width = MAX_WIDTH.min(screen.saturating_sub(SCREEN_MARGIN));
    if width < MIN_WIDTH { 0 } else { width }
}

fn height_cap(screen: u16) -> u16 {
    (screen / MAX_HEIGHT_SHARE).max(MIN_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;

    const WIDE: u16 = 80;
    const TALL: u16 = 24;
    const NO_HOST: &str = "no pi host for this tab: it shows its stored transcript and cannot send";
    const SESSION_ID: &str = "0123456789abcdef012345678";
    const NO_BREAK: &str = "/a/rather/long/path/with/nowhere/to/break/at/all/anywhere/in/it/at/all";
    /// The rounded border's own glyphs: what is left after they and the padding go is the message.
    const BORDER: &[char] = &[
        '\u{2500}', '\u{2502}', '\u{256d}', '\u{256e}', '\u{256f}', '\u{2570}',
    ];
    const HORIZONTAL: &str = "\u{2500}";

    fn paint(text: &str, width: u16, height: u16) -> (Rect, Buffer) {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a test terminal");
        let mut rect = Rect::default();
        terminal
            .draw(|frame| rect = super::draw(frame, frame.area(), Some(text)))
            .expect("a frame");
        (rect, terminal.backend().buffer().clone())
    }

    /// What the card reads once its border and its padding are taken out of the cells.
    fn shown(rect: Rect, buf: &Buffer) -> String {
        let mut out = String::new();
        for y in rect.top()..rect.bottom() {
            for x in rect.left()..rect.right() {
                out.push_str(buf[(x, y)].symbol());
            }
        }
        out.chars()
            .filter(|c| !c.is_whitespace() && !BORDER.contains(c))
            .collect()
    }

    fn flat(text: &str) -> String {
        text.chars().filter(|c| !c.is_whitespace()).collect()
    }

    /// The defect this card exists for: at 80 columns the bar stopped at "it shows its stored".
    #[test]
    fn the_whole_message_is_on_the_card() {
        let (rect, buf) = paint(NO_HOST, WIDE, TALL);
        assert_eq!(shown(rect, &buf), flat(NO_HOST), "{NO_HOST}");
    }

    /// A session id has no space to wrap on, and losing its tail would leave the user unable to tell a
    /// refusal for one session from a refusal for another.
    #[test]
    fn a_word_with_no_break_is_broken_not_lost() {
        let message = format!(
            "cannot open session {SESSION_ID}: session {SESSION_ID} is open in another pi client process"
        );
        let (rect, buf) = paint(&message, WIDE, TALL);
        assert_eq!(shown(rect, &buf), flat(&message), "{message}");

        let (rect, buf) = paint(NO_BREAK, WIDE, TALL);
        assert_eq!(
            shown(rect, &buf),
            flat(NO_BREAK),
            "a path with no spaces: {NO_BREAK}"
        );
    }

    #[test]
    fn the_card_hangs_on_the_top_right_corner() {
        let (rect, _) = paint(NO_HOST, WIDE, TALL);
        assert_eq!(rect.top(), 0, "the transcript's first row");
        assert_eq!(rect.right(), WIDE, "and its right edge");
        assert!(rect.height > MIN_HEIGHT, "the message took rows");
    }

    /// The bar's one row is the message's own when it fits, and the card is only for the rest.
    #[test]
    fn a_short_message_keeps_one_row() {
        let (rect, _) = paint("Copied", WIDE, TALL);
        assert_eq!(rect.height, MIN_HEIGHT, "one row inside two borders");
    }

    #[test]
    fn the_card_never_covers_half_the_transcript() {
        let long = NO_HOST.repeat(20);
        let (rect, _) = paint(&long, WIDE, TALL);
        assert_eq!(
            rect.height,
            TALL / 2,
            "the cap, not the message's own length"
        );
    }

    #[test]
    fn a_screen_with_no_room_draws_no_card() {
        for (width, height) in [(MIN_WIDTH, TALL), (WIDE, MIN_HEIGHT - 1)] {
            let (rect, buf) = paint(NO_HOST, width, height);
            assert_eq!(rect, Rect::default(), "{width}x{height}");
            assert!(
                !buf.content().iter().any(|c| c.symbol() == HORIZONTAL),
                "and paints nothing either"
            );
        }
    }

    /// The time the message stays is counted in these rows, so they have to be the card's text rows and
    /// not its height: the borders hold no words.
    #[test]
    fn the_rows_it_reports_are_the_rows_of_text() {
        let (rect, _) = paint(NO_HOST, WIDE, TALL);
        assert_eq!(text_rows(rect), 2, "the message wrapped to two rows");
        assert_eq!(text_rows(Rect::default()), 1, "a card that drew nothing is one row");
    }

    #[test]
    fn nothing_to_say_takes_no_rect() {
        let mut terminal = Terminal::new(TestBackend::new(WIDE, TALL)).expect("a test terminal");
        let mut rect = Rect::default();
        terminal
            .draw(|frame| rect = super::draw(frame, frame.area(), None))
            .expect("a frame");
        assert_eq!(rect, Rect::default());
    }
}
