//! Plain-Rust copies of the plain-data types the client used to take from the
//! Lua plugin API. Every one of them was a `maki-lua` export at maki
//! `cdef2f59` (MIT, (c) Tony Solomonik) and is reproduced here because the
//! composer, the split layout and the terminal cursor still speak it, while
//! nothing is a plugin's any more:
//!
//! - `TextEdit`, `InputMarks`: `maki-lua/src/api/util/command.rs` (`:654`,
//!   `:697`) — the text the buffer's edit API takes and the marks that ride
//!   along with it.
//! - `SyntaxInput`: `maki-lua/src/api/ui/syntax.rs` (`:101`) — the input a
//!   tree-sitter rule re-parsed from. Tree-sitter is gone with the plugin
//!   seam, so the client only ever holds the empty value of this type.
//! - `Axis`, `Split`: `maki-lua/src/api/util/command.rs` (`:306`, `:293`) —
//!   the direction vocabulary of a carved window.
//! - `CursorStyle`, `CursorShape`: `maki-lua/src/api/keymap.rs` (`:94`, `:76`)
//!   — the shape the terminal draws the caret with.
//! - `BuiltinAction`: `maki-lua/src/api/util/command.rs` (`:744`) — the
//!   vocabulary a keybinding or `/command` runs, minus `background`, which
//!   asked the plugin host for a task hook.
//!
//! The Lua-only halves are not carried: the offset guards, the permission
//! checks, the `maki.` table parsing and the template matcher of a plugin
//! rule all died with their caller.

use crate::text_buffer::Mark;

/// The actions a key or `/command` can run. Lua saw these through
/// `maki.ui.action` as the snake_case variant names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum BuiltinAction {
    FilePicker,
    Search,
    Help,
    PlanToggle,
    PlanEditor,
    EditInput,
    PopQueue,
    PrevChat,
    NextChat,
    ModelPicker,
    InputRaw,
    Undo,
    Redo,
    HistoryPrev,
    HistoryNext,
    Newline,
}


/// Offsets are flat byte counts into the whole input, newlines counted as one
/// byte each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub start: usize,
    pub stop: usize,
    pub text: String,
}

impl TextEdit {
    pub fn changes_text(&self) -> bool {
        self.start != self.stop || !self.text.is_empty()
    }
}

/// Everything one plugin's namespace `ns` holds from now on.
pub struct InputMarks {
    pub ns: String,
    pub marks: Vec<Mark>,
}

/// What a tree-sitter rule re-parsed from. Nothing parses the input any more
/// (the parse thread, the rules and the plugin that fed them are gone), so
/// the client only ever holds the empty value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyntaxInput;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Split {
    #[default]
    None,
    Above,
    Below,
    Left,
    Right,
    Panel,
}

/// The renderer and layout read `Axis` rather than matching on `Split`, so a
/// new direction never needs a new match arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Reserves rows: a band on the top or bottom edge.
    Vertical,
    /// Reserves columns: a band on the left or right edge.
    Horizontal,
}

/// `at_start` means the top or left edge, otherwise the bottom or right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub axis: Axis,
    pub at_start: bool,
}

impl Split {
    pub fn parse(s: &str) -> Self {
        match s {
            "above" => Self::Above,
            "below" => Self::Below,
            "left" => Self::Left,
            "right" => Self::Right,
            "panel" => Self::Panel,
            _ => Self::None,
        }
    }

    /// The one place a direction turns into geometry, so the mapping lives in
    /// a single spot. `None` means the split is off.
    pub fn edge(self) -> Option<Edge> {
        Some(match self {
            Self::None | Self::Panel => return None,
            Self::Above => Edge {
                axis: Axis::Vertical,
                at_start: true,
            },
            Self::Below => Edge {
                axis: Axis::Vertical,
                at_start: false,
            },
            Self::Left => Edge {
                axis: Axis::Horizontal,
                at_start: true,
            },
            Self::Right => Edge {
                axis: Axis::Horizontal,
                at_start: false,
            },
        })
    }

    /// Every real direction, in carve order: columns before rows.
    pub const ALL: [Split; 4] = [Split::Left, Split::Right, Split::Above, Split::Below];
}

/// `Default` is whatever the user configured their terminal to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Default,
    Block,
    Bar,
    Underline,
}

/// `blink` means nothing for `Default`, which keeps the terminal's own blink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorStyle {
    pub shape: CursorShape,
    pub blink: bool,
}

impl CursorStyle {
    pub const DEFAULT: Self = Self {
        shape: CursorShape::Default,
        blink: false,
    };

    pub fn new(shape: CursorShape, blink: bool) -> Self {
        Self {
            shape,
            blink: blink && shape != CursorShape::Default,
        }
    }
}
