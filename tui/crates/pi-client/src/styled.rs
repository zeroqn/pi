//! The client's own rendering vocabulary: styled lines, built here rather than
//! received.
//!
//! pi's wire sends a tool's output as a string, never as rendered lines, so the
//! client is the thing that turns text into a [`BufferSnapshot`] of
//! [`SnapshotLine`]s of [`SnapshotSpan`]s, each span carrying a [`SpanStyle`].
//! None of that shape crosses the wire, so the types live in the client.
//!
//! Carried from `maki-agent/src/types.rs` at maki `cdef2f59` (MIT, (c) Tony
//! Solomonik), plain data only: the `SharedBuf`/`BufWatch` watch machinery and
//! the plugin click handlers were that crate's own seam and are gone.
//!
//! A [`SpanStyle::Named`] names a theme style, so a span asks for a role
//! ("keyword") rather than a colour, and [`SpanColor::Ansi`] with
//! [`SpanColor::Default`] keep terminal-owned colours symbolic all the way to
//! paint: the client never has to guess what a palette index looks like on the
//! user's terminal.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BufferSnapshot {
    pub lines: Arc<Vec<SnapshotLine>>,
    /// How many leading lines say what the buffer is about, like the command
    /// above a bash output. A tool row that moved to the background keeps
    /// only these, because the rest now streams in the task's tab.
    #[serde(skip)]
    pub head: usize,
}

impl BufferSnapshot {
    pub fn from_arc(lines: Arc<Vec<SnapshotLine>>) -> Self {
        Self { lines, head: 0 }
    }

    /// The [`Self::head`] lines alone, or `None` when there are none.
    pub fn head_only(&self) -> Option<Self> {
        let head = self.head.min(self.lines.len());
        (head > 0).then(|| Self {
            lines: Arc::new(self.lines[..head].to_vec()),
            head,
        })
    }

    pub fn plain_text(text: String) -> Self {
        Self::from_arc(Arc::new(vec![SnapshotLine::plain(text)]))
    }

    pub fn first_line_text(&self) -> String {
        self.lines
            .first()
            .map(|l| l.spans.iter().map(|s| s.text.as_str()).collect())
            .unwrap_or_default()
    }

    /// Search matches against this, so it must mirror exactly what the UI
    /// renders.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            for span in &line.spans {
                out.push_str(&span.text);
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SnapshotLine {
    pub spans: Vec<SnapshotSpan>,
}

impl SnapshotLine {
    pub fn plain(text: String) -> Self {
        Self {
            spans: vec![SnapshotSpan {
                text,
                style: SpanStyle::Default,
            }],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotSpan {
    pub text: String,
    pub style: SpanStyle,
}

/// A style a span asks for: nothing, a named theme style, or inline attributes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum SpanStyle {
    #[default]
    Default,
    Named(String),
    Inline(InlineStyle),
}

/// A color kept symbolic. `Ansi` and `Default` keep terminal-owned colors
/// symbolic all the way to the renderer, so the client never has to guess
/// what a given index looks like on the user's terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SpanColor {
    /// Serializes as `[r, g, b]`, matching sessions written before palette
    /// colors existed.
    Rgb((u8, u8, u8)),
    Ansi(u8),
    /// Serializes as the string `"default"`, the same spelling themes use.
    Default(DefaultColor),
}

/// Gives [`SpanColor::Default`] a distinct serialized shape under
/// `#[serde(untagged)]`, which has no room for a unit variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultColor {
    Default,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InlineStyle {
    pub fg: Option<SpanColor>,
    pub bg: Option<SpanColor>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub dim: bool,
    pub strikethrough: bool,
    pub reversed: bool,
}
