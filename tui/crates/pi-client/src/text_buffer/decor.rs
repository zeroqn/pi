//! Marks decorate the input without being part of its text: a highlight, a
//! language to color a range in, virtual text that is drawn but never sent.
//!
//! Carried from `maki-lua/src/api/ui/marks.rs` at maki `cdef2f59` (MIT,
//! (c) Tony Solomonik), the plain-data half only: the `maki.marks` table
//! parsing, the rule that stamped marks from a pattern or a tree-sitter parse
//! and the permissions in front of them were the plugin seam and are gone.
//! What is left is the vocabulary the composer's mark engine
//! ([`super::marks`]) and its layout speak.

use std::sync::Arc;

use crate::styled::{SnapshotSpan, SpanStyle};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum VirtTextPos {
    /// After the end of the line, like Neovim's default.
    #[default]
    Eol,
    /// Right before the character at the mark's start.
    Inline,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reveal {
    #[default]
    Never,
    /// While the cursor is inside the range or on either edge of it. Edges
    /// count, because there the caret would sit right next to hidden text and
    /// the user could not tell which side of it they type on.
    Cursor,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Decoration {
    pub hl: Option<SpanStyle>,
    /// Drawn in place of the range, and `""` hides it. A range over line
    /// breaks joins the lines it spans into one. An edit inside the range
    /// drops the mark, because what the text stood for is gone.
    pub conceal: Option<String>,
    pub reveal: Reveal,
    /// The cursor steps over the range and a delete that cuts into it takes
    /// all of it, so an edit only lands inside from a plugin, and that drops
    /// the mark.
    pub atomic: bool,
    pub virt_text: Vec<SnapshotSpan>,
    pub virt_text_pos: VirtTextPos,
    pub lang: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Mark {
    pub start: usize,
    /// `None` makes a point mark.
    pub stop: Option<usize>,
    /// Shared, so a rule stamping one look over many ranges stores it once.
    pub decoration: Arc<Decoration>,
}

impl Mark {
    pub fn end(&self) -> usize {
        self.stop.unwrap_or(self.start)
    }
}

impl Decoration {
    pub fn is_inline_virt(&self) -> bool {
        self.virt_text_pos == VirtTextPos::Inline && !self.virt_text.is_empty()
    }

    /// Conceals and inline virtual text change how many rows a line takes.
    pub fn shapes_rows(&self) -> bool {
        self.conceal.is_some() || self.is_inline_virt()
    }
}
