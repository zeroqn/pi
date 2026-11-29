use std::ops::Range;

use crate::plugin_types::TextEdit;

use super::TextBuffer;

pub(crate) fn text_edit(start: usize, stop: usize, text: &str) -> TextEdit {
    TextEdit {
        start,
        stop,
        text: text.into(),
    }
}

/// Where every placed mark sits, in order.
pub(crate) fn mark_ranges(buffer: &TextBuffer) -> Vec<Range<usize>> {
    let mut ranges: Vec<_> = buffer
        .marks()
        .touching(0..=usize::MAX)
        .map(|mark| mark.bytes)
        .collect();
    ranges.sort_by_key(|bytes| (bytes.start, bytes.end));
    ranges
}
