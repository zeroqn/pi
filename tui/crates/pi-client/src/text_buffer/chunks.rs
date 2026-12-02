//! A list of things placed in a text, sorted by where they start and cut
//! into pieces that copies share. An edit moves the pieces after it, and a
//! change copies only the piece it lands in, so a copy for every parse costs a
//! pointer per piece.
//!
//! Carried verbatim from `maki-lua/src/chunks.rs` at maki `cdef2f59` (MIT,
//! (c) Tony Solomonik): the composer's mark engine (`super::marks`) stores its
//! marks in it. Nothing in it ever mentioned Lua.

use std::iter;
use std::sync::Arc;

/// An edit steps over every piece and rewrites the one under it, so its
/// cost is the number of pieces plus the length of one. This keeps both
/// small for the tens of thousands of marks a large input carries.
pub const PIECE_LEN: usize = 128;

pub trait Spot: Clone {
    fn start(&self) -> usize;
    fn end(&self) -> usize;
    fn shift(&mut self, by: isize);
}

#[derive(Clone)]
struct Piece<T> {
    /// Added to every position in `items`.
    shift: isize,
    items: Arc<Vec<T>>,
    /// Where the first and the last item start and the furthest one ends,
    /// with `shift` in.
    first: usize,
    last: usize,
    end: usize,
}

impl<T: Spot> Piece<T> {
    fn new(items: Vec<T>) -> Self {
        let mut piece = Self {
            shift: 0,
            items: Arc::new(items),
            first: 0,
            last: 0,
            end: 0,
        };
        piece.measure();
        piece
    }

    fn at(&self, pos: usize) -> usize {
        shifted(pos, self.shift)
    }

    fn measure(&mut self) {
        let (Some(first), Some(last)) = (self.items.first(), self.items.last()) else {
            return;
        };
        self.first = self.at(first.start());
        self.last = self.at(last.start());
        self.end = self.at(self.items.iter().map(Spot::end).max().unwrap_or(0));
    }

    /// The items, with `shift` folded into them, and copied first when
    /// another copy of the list shares them.
    fn items_mut(&mut self) -> &mut Vec<T> {
        let items = Arc::make_mut(&mut self.items);
        if self.shift != 0 {
            for item in items.iter_mut() {
                item.shift(self.shift);
            }
            self.shift = 0;
        }
        items
    }

    fn move_by(&mut self, by: isize) {
        self.shift += by;
        self.first = shifted(self.first, by);
        self.last = shifted(self.last, by);
        self.end = shifted(self.end, by);
    }
}

/// Pieces hold about {LEN} items: they split above twice it and merge below
/// half of it.
#[derive(Clone)]
pub struct Chunks<T, const LEN: usize = PIECE_LEN> {
    pieces: Vec<Piece<T>>,
}

impl<T, const LEN: usize> Default for Chunks<T, LEN> {
    fn default() -> Self {
        Self { pieces: Vec::new() }
    }
}

impl<T: Spot, const LEN: usize> Chunks<T, LEN> {
    /// {items} must be sorted by start.
    pub fn from_sorted(items: Vec<T>) -> Self {
        let mut items = items.into_iter();
        let pieces = iter::from_fn(|| {
            let piece: Vec<T> = items.by_ref().take(LEN).collect();
            (!piece.is_empty()).then(|| Piece::new(piece))
        })
        .collect();
        Self { pieces }
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Every item, with how far it moved since it was put in.
    #[cfg(test)]
    pub fn iter(&self) -> impl Iterator<Item = (isize, &T)> {
        self.pieces
            .iter()
            .flat_map(|piece| piece.items.iter().map(|item| (piece.shift, item)))
    }

    /// The items touching `from..=to`. Every piece is looked at, so this is
    /// for few items or a rare call.
    pub fn touching(&self, from: usize, to: usize) -> impl Iterator<Item = (isize, &T)> {
        self.pieces
            .iter()
            .filter(move |piece| piece.first <= to && piece.end >= from)
            .flat_map(move |piece| {
                piece
                    .items
                    .iter()
                    .filter(move |item| {
                        piece.at(item.start()) <= to && piece.at(item.end()) >= from
                    })
                    .map(move |item| (piece.shift, item))
            })
    }

    /// Moves the items through an edit that replaced {start}..{old_end}
    /// with text ending at {new_end}. A piece starting at or after {old_end}
    /// only adds to its shift, so {remap} has to move such an item by what
    /// the edit added too. It sees, with its shift in, every item of a piece
    /// the edit reaches and returns false to take one out. It must keep the
    /// starts in order and leave an item before {start} that does not reach
    /// past it as it is, since pieces of only those are skipped.
    pub fn remap(
        &mut self,
        start: usize,
        old_end: usize,
        new_end: usize,
        mut remap: impl FnMut(&mut T) -> bool,
    ) {
        let by = new_end.cast_signed() - old_end.cast_signed();
        for piece in &mut self.pieces {
            if piece.first >= old_end {
                piece.move_by(by);
            } else if piece.last >= start || piece.end > start {
                piece.items_mut().retain_mut(&mut remap);
                piece.measure();
            }
        }
        self.pieces.retain(|piece| !piece.items.is_empty());
    }
}

/// {pos} moved by {by}. A spot never moves past either end of the text.
pub fn shifted(pos: usize, by: isize) -> usize {
    debug_assert!(
        pos.checked_add_signed(by).is_some(),
        "{pos} shifted by {by} leaves the text"
    );
    pos.saturating_add_signed(by)
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

    impl Spot for (usize, usize) {
        fn start(&self) -> usize {
            self.0
        }
        fn end(&self) -> usize {
            self.1
        }
        fn shift(&mut self, by: isize) {
            self.0 = shifted(self.0, by);
            self.1 = shifted(self.1, by);
        }
    }

    fn spots(chunks: &Chunks<(usize, usize)>) -> Vec<(usize, usize)> {
        chunks
            .iter()
            .map(|(shift, item)| {
                let mut item = *item;
                item.shift(shift);
                item
            })
            .collect()
    }

    /// An edit whose items take out whole pieces, rewrite the ones it
    /// reaches and only shift the ones after it.
    #[test_case(10  ; "one_piece")]
    #[test_case(500 ; "many_pieces")]
    fn remap_moves_and_drops_like_a_sorted_list(count: usize) {
        const INSERTED: usize = 3;
        let items: Vec<_> = (0..count).map(|at| (at * 10, at * 10 + 5)).collect();
        let mut chunks = Chunks::from_sorted(items.clone());
        let mut plain = items;

        let (start, old_end) = (count * 2 + 3, count * 6 + 3);
        let new_end = start + INSERTED;
        let by = new_end.cast_signed() - old_end.cast_signed();
        let remap = |item: &mut (usize, usize)| {
            if item.0 >= old_end {
                item.shift(by);
                true
            } else {
                item.1 <= start
            }
        };
        chunks.remap(start, old_end, new_end, remap);
        plain.retain_mut(remap);
        assert_eq!(spots(&chunks), plain);

        let (from, to) = (start, new_end + 100);
        let touching: Vec<_> = chunks
            .touching(from, to)
            .map(|(shift, item)| shifted(item.0, shift))
            .collect();
        let expected: Vec<_> = plain
            .iter()
            .filter(|item| item.0 <= to && item.1 >= from)
            .map(|item| item.0)
            .collect();
        assert_eq!(touching, expected);
    }
}
