//! Extension widgets: blocks of plain lines an extension pins above or below the composer.
//!
//! RPC mode carries **strings only** — a component factory cannot cross the wire, so `widgetLines` is
//! `string[]` or absent (wire spec, `setWidget`). The ordering, the clear and the cap are pi's own TUI's
//! (`interactive-mode.ts`'s `setExtensionWidget`/`MAX_WIDGET_LINES`), kept so an extension written for pi's
//! TUI reads the same here:
//!
//! - a set is a *remove, then insert*: a key moving from `aboveEditor` to `belowEditor` moves to the end of
//!   its new block, and re-setting a key in place moves it to the end too (pi deletes from both maps first);
//! - an absent `widgetLines` clears the key from either block;
//! - one widget contributes at most [`MAX_LINES`] lines, then a truncation line, because a runaway widget
//!   would otherwise push the transcript off screen.
//!
//! The rows are plain, styled by the painter: nothing here measures text, so a widget's height is its line
//! count and the painter clips a long line at the terminal's width.

/// pi's `InteractiveMode.MAX_WIDGET_LINES`: a widget past this many lines is cut and says so.
pub(crate) const MAX_LINES: usize = 10;
/// What pi prints where it cut a widget.
pub(crate) const TRUNCATED: &str = "... (widget truncated)";

struct Entry {
    key: String,
    lines: Vec<String>,
    below: bool,
}

/// The widgets of one session, in the order their keys were last set.
#[derive(Default)]
pub(crate) struct ExtensionWidgets {
    entries: Vec<Entry>,
}

impl ExtensionWidgets {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// `setWidget`: absent {lines} clears {key} wherever it is, otherwise the key lands at the end of its
    /// block with this text.
    pub(crate) fn set(&mut self, key: &str, lines: Option<Vec<String>>, below: bool) {
        self.entries.retain(|entry| entry.key != key);
        let Some(lines) = lines else { return };
        self.entries.push(Entry {
            key: key.to_string(),
            lines,
            below,
        });
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The rows of one block, in key order, already capped and truncated the way pi does it.
    pub(crate) fn rows(&self, below: bool) -> Vec<&str> {
        let mut rows = Vec::new();
        for entry in self.entries.iter().filter(|entry| entry.below == below) {
            rows.extend(entry.lines.iter().take(MAX_LINES).map(String::as_str));
            if entry.lines.len() > MAX_LINES {
                rows.push(TRUNCATED);
            }
        }
        rows
    }

    /// How many terminal rows one block wants.
    pub(crate) fn height(&self, below: bool) -> u16 {
        self.rows(below).len().min(u16::MAX as usize) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(texts: &[&str]) -> Option<Vec<String>> {
        Some(texts.iter().map(|t| t.to_string()).collect())
    }

    #[test]
    fn a_set_key_lands_above_unless_it_says_below() {
        let mut widgets = ExtensionWidgets::new();
        widgets.set("a", lines(&["one"]), false);
        widgets.set("b", lines(&["two"]), true);
        assert_eq!(widgets.rows(false), vec!["one"]);
        assert_eq!(widgets.rows(true), vec!["two"]);
        assert_eq!((widgets.height(false), widgets.height(true)), (1, 1));
    }

    /// pi deletes the key from both blocks before it inserts, so a move between placements, and a re-set
    /// in place, both put the key last.
    #[test]
    fn a_reset_key_moves_to_the_end_of_its_block() {
        let mut widgets = ExtensionWidgets::new();
        widgets.set("a", lines(&["a1"]), false);
        widgets.set("b", lines(&["b1"]), false);
        widgets.set("a", lines(&["a2"]), false);
        assert_eq!(widgets.rows(false), vec!["b1", "a2"]);

        widgets.set("a", lines(&["a3"]), true);
        assert_eq!(widgets.rows(false), vec!["b1"]);
        assert_eq!(widgets.rows(true), vec!["a3"]);
    }

    #[test]
    fn an_absent_array_clears_the_key_from_either_block() {
        let mut widgets = ExtensionWidgets::new();
        widgets.set("a", lines(&["x"]), false);
        widgets.set("b", lines(&["y"]), true);
        widgets.set("a", None, false);
        widgets.set("b", None, false);
        assert!(widgets.is_empty());
        assert!(widgets.rows(false).is_empty() && widgets.rows(true).is_empty());
    }

    #[test]
    fn a_tall_widget_is_cut_and_says_so() {
        let many: Vec<String> = (0..MAX_LINES + 3).map(|i| format!("line {i}")).collect();
        let mut widgets = ExtensionWidgets::new();
        widgets.set("tall", Some(many), false);
        let rows = widgets.rows(false);
        assert_eq!(rows.len(), MAX_LINES + 1);
        assert_eq!(rows[MAX_LINES], TRUNCATED);
    }

    #[test]
    fn two_widgets_of_one_block_stack_in_key_order() {
        let mut widgets = ExtensionWidgets::new();
        widgets.set("first", lines(&["1a", "1b"]), false);
        widgets.set("second", lines(&["2a"]), false);
        assert_eq!(widgets.rows(false), vec!["1a", "1b", "2a"]);
    }
}
