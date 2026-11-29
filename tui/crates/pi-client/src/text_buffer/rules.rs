//! A line's rule marks are worked out the first time anyone asks about the
//! line, and kept until an edit touches it. So a keystroke matches only the
//! lines it changed.
//!
//! The frame, the cursor and the layout all ask the same way, and the answer
//! comes from the line's text alone. That is why a line far off screen, which
//! the layout counts but never draws, gets the same marks it would get on
//! screen.
//!
//! The one rule left is the client's own: a `!` line is a shell command, so
//! its `!` and the command after it are painted. A plugin's pattern rule and
//! its tree-sitter rule were matched here too, and went with the Lua seam.

use std::cell::OnceCell;
use std::iter::repeat_with;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use crate::styled::SpanStyle;

use super::decor::Decoration;
use super::marks::Placed;
use crate::app::shell::parse_shell_prefix;

const SHELL_LANG: &str = "bash";
const SHELL_PREFIX_STYLE: &str = "shell_prefix";
/// The `!` composes over the command it opens, and both over nothing else, so
/// the two ranks only have to differ.
const SHELL_COMMAND_RANK: usize = 0;
const SHELL_PREFIX_RANK: usize = 1;

static SHELL_COMMAND: LazyLock<Arc<Decoration>> = LazyLock::new(|| {
    Arc::new(Decoration {
        lang: Some(SHELL_LANG.into()),
        ..Decoration::default()
    })
});
static SHELL_PREFIX: LazyLock<Arc<Decoration>> = LazyLock::new(|| {
    Arc::new(Decoration {
        hl: Some(SpanStyle::Named(SHELL_PREFIX_STYLE.into())),
        ..Decoration::default()
    })
});

/// Which of the client's own rules an input runs. The default has none, for
/// inputs like a picker's search where a `!` means nothing.
#[derive(Default)]
pub struct RuleSet {
    shell: bool,
}

impl RuleSet {
    /// The `!` of a shell line and bash over the command after it: what every
    /// input the user composes a prompt in wants.
    pub fn shell() -> Arc<Self> {
        Arc::new(Self { shell: true })
    }
}

/// Offsets are kept from the start of the line, so an edit on a line above
/// moves the line without making its marks stale.
struct Derived {
    bytes: Range<usize>,
    decoration: Arc<Decoration>,
    rank: usize,
}

pub(super) struct RuleMarks {
    set: Arc<RuleSet>,
    lines: Vec<OnceCell<Box<[Derived]>>>,
}

impl RuleMarks {
    pub fn new(set: Arc<RuleSet>, lines: usize) -> Self {
        Self {
            set,
            lines: repeat_with(OnceCell::new).take(lines).collect(),
        }
    }

    pub fn splice(&mut self, old: Range<usize>, new_lines: usize) {
        self.lines
            .splice(old, repeat_with(OnceCell::new).take(new_lines));
    }

    pub fn line<'a>(
        &'a self,
        y: usize,
        text: &str,
        line: Range<usize>,
    ) -> impl Iterator<Item = Placed<'a>> {
        let derived = self.lines[y].get_or_init(|| {
            (self.set.shell && line.start == 0)
                .then(|| shell_marks(&text[line.clone()]))
                .into_iter()
                .flatten()
                .collect()
        });
        derived.iter().map(move |mark| {
            let bytes = line.start + mark.bytes.start..line.start + mark.bytes.end;
            Placed::derived(bytes, &mark.decoration, mark.rank)
        })
    }
}

/// The `!` of a prompt Enter runs as a shell line, and bash over the command
/// after it, read with `parse_shell_prefix` so the look cannot disagree with
/// the send. Only the first line counts, since a line's marks come from its
/// own text.
fn shell_marks(first_line: &str) -> impl Iterator<Item = Derived> {
    let lead = first_line.len() - first_line.trim_start().len();
    let prefix = parse_shell_prefix(first_line.trim());
    prefix.into_iter().flat_map(move |prefix| {
        let command = lead + prefix.prefix_len;
        [
            Derived {
                bytes: lead..command,
                decoration: Arc::clone(&SHELL_PREFIX),
                rank: SHELL_PREFIX_RANK,
            },
            Derived {
                bytes: command..first_line.len(),
                decoration: Arc::clone(&SHELL_COMMAND),
                rank: SHELL_COMMAND_RANK,
            },
        ]
    })
}
