//! The pieces of an image: pixels of one kind that reach each other through
//! pixels of that kind.
//!
//! Most of an image is a few long runs, the pixels of one kind next to each
//! other in a row, so a piece is found from its runs and not pixel by pixel.

use std::cmp::Ordering;
use std::ops::Range;

/// Which pixels touch each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Touch {
    /// Those side to side: above, below, left, and right.
    Sides,
    /// Those side to side and those corner to corner.
    Corners,
}

/// The runs of an image and the piece each belongs to.
#[derive(Debug)]
pub(super) struct Pieces {
    width: usize,
    /// Where each run starts, row by row from the top, and then where the
    /// image ends: a run ends where the next one starts.
    starts: Vec<usize>,
    /// Each run's piece, by its number.
    piece_of: Vec<usize>,
    /// How many pieces there are.
    count: usize,
}

impl Pieces {
    /// The pieces of an image whose pixels are of `kinds`, in rows `width`
    /// long from the top.
    pub(super) fn of<Kind: PartialEq>(kinds: &[Kind], width: usize, touch: Touch) -> Self {
        let width = width.max(1);
        let mut starts = Vec::new();
        let mut end = 0_usize;
        for run in kinds.chunks(width).flat_map(|row| row.chunk_by(Kind::eq)) {
            starts.push(end);
            end = end.saturating_add(run.len());
        }
        starts.push(end);
        starts.shrink_to_fit();
        let mut pieces: Vec<usize> = (0..starts.len().saturating_sub(1)).collect();
        let kind = |run: usize| starts.get(run).and_then(|&start| kinds.get(start));
        each_above(&starts, width, touch, |above, below| {
            if kind(above) == kind(below) {
                join(&mut pieces, above, below);
            }
        });
        // The first run of a piece holds itself and takes the next number.
        // The others hold an earlier run of theirs, which has its number by
        // the time theirs is asked for.
        let mut count = 0_usize;
        for run in 0..pieces.len() {
            let earlier = pieces.get(run).copied().unwrap_or(run);
            let mut number = pieces.get(earlier).copied().unwrap_or(0);
            if earlier == run {
                number = count;
                count = count.saturating_add(1);
            }
            if let Some(piece) = pieces.get_mut(run) {
                *piece = number;
            }
        }
        Self {
            width,
            starts,
            piece_of: pieces,
            count,
        }
    }

    /// How many pieces there are.
    pub(super) const fn count(&self) -> usize {
        self.count
    }

    /// Each run's piece and where its pixels are, row by row from the top.
    pub(super) fn runs(&self) -> impl Iterator<Item = (usize, Range<usize>)> {
        self.piece_of
            .iter()
            .zip(self.starts.array_windows())
            .map(|(&piece, &[start, end])| (piece, start..end))
    }

    /// Whether each pixel is in a piece that `holds(piece, start)`, where
    /// `start` is one of the piece's pixels.
    pub(super) fn pixels(&self, holds: impl Fn(usize, usize) -> bool) -> Vec<bool> {
        let mut held = vec![false; self.starts.last().copied().unwrap_or(0)];
        for (piece, run) in self.runs() {
            if holds(piece, run.start) {
                held.get_mut(run).unwrap_or_default().fill(true);
            }
        }
        held
    }

    /// Whether each piece has one of the image's outermost pixels.
    pub(super) fn outermost(&self) -> Vec<bool> {
        let mut outermost = vec![false; self.count];
        let end = self.starts.last().copied().unwrap_or(0);
        let inner_rows = self.width..end.saturating_sub(self.width);
        for (piece, run) in self.runs() {
            let at_a_side = [run.start, run.end]
                .iter()
                .any(|place| place.is_multiple_of(self.width));
            if at_a_side || !inner_rows.contains(&run.start) {
                mark(&mut outermost, piece);
            }
        }
        outermost
    }

    /// The pieces `marked` and those that touch one of them, side to side.
    pub(super) fn and_beside(&self, marked: &[bool]) -> Vec<bool> {
        let mut all = marked.to_vec();
        let mut touch = |one: usize, other: usize| {
            if let (Some(&one), Some(&other)) = (self.piece_of.get(one), self.piece_of.get(other))
                && [one, other]
                    .iter()
                    .any(|&piece| marked.get(piece) == Some(&true))
            {
                mark(&mut all, one);
                mark(&mut all, other);
            }
        };
        for (after, start) in self.starts.iter().enumerate().skip(1) {
            if !start.is_multiple_of(self.width) {
                touch(after.saturating_sub(1), after);
            }
        }
        each_above(&self.starts, self.width, Touch::Sides, touch);
        all
    }
}

/// Marks `piece`.
fn mark(marked: &mut [bool], piece: usize) {
    if let Some(marked) = marked.get_mut(piece) {
        *marked = true;
    }
}

/// Calls `each` with every run and each one of the row below that touches
/// it. `starts` holds where each run starts and where the image ends.
fn each_above(starts: &[usize], width: usize, touch: Touch, mut each: impl FnMut(usize, usize)) {
    let end = |run: usize| starts.get(run.saturating_add(1)).copied();
    let mut above = 0_usize;
    let second_row = starts.iter().position(|&start| start >= width);
    let mut below = second_row.unwrap_or(starts.len());
    // The runs of two rows are walked side by side, and both rows end
    // together, so `above` stays a row behind.
    while let (Some(above_end), Some(below_end)) = (end(above), end(below)) {
        each(above, below);
        let (next_above, next_below) = (above.saturating_add(1), below.saturating_add(1));
        match above_end.saturating_add(width).cmp(&below_end) {
            Ordering::Less => above = next_above,
            Ordering::Greater => below = next_below,
            Ordering::Equal => {
                if touch == Touch::Corners && !below_end.is_multiple_of(width) {
                    each(above, next_below);
                    each(next_above, below);
                }
                (above, below) = (next_above, next_below);
            },
        }
    }
}

/// Makes one piece of those of the runs `one` and `other`, where `pieces`
/// holds an earlier run of its piece for each run but a piece's first,
/// which holds itself.
fn join(pieces: &mut [usize], one: usize, other: usize) {
    let (one, other) = (first(pieces, one), first(pieces, other));
    if let Some(later) = pieces.get_mut(one.max(other)) {
        *later = one.min(other);
    }
}

/// The first run of the piece of `run`. It shortens the way there for the
/// next time. Each step goes to an earlier run, so the loop ends.
fn first(pieces: &mut [usize], mut run: usize) -> usize {
    loop {
        let earlier = pieces.get(run).copied().unwrap_or(run);
        match earlier.cmp(&run) {
            Ordering::Less => {
                let before = pieces.get(earlier).copied().unwrap_or(earlier);
                if let Some(way) = pieces.get_mut(run) {
                    *way = before;
                }
                run = before;
            },
            Ordering::Equal | Ordering::Greater => return run,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The pixels of an image in rows `width` long that touch the one at
    /// `at`.
    fn touching(at: usize, pixels: usize, width: usize, touch: Touch) -> Vec<usize> {
        let place = |at: usize| (at.rem_euclid(width), at.div_euclid(width));
        let (x, y) = place(at);
        (0..pixels)
            .filter(|&other| {
                let (other_x, other_y) = place(other);
                match (x.abs_diff(other_x), y.abs_diff(other_y)) {
                    (0, 1) | (1, 0) => true,
                    (1, 1) => touch == Touch::Corners,
                    _ => false,
                }
            })
            .collect()
    }

    /// Whether each pixel of `kinds` is `marked` or reaches one that is
    /// through pixels of its kind.
    fn spread(kinds: &[u8], width: usize, touch: Touch, mut marked: Vec<bool>) -> Vec<bool> {
        loop {
            let before = marked.clone();
            for at in 0..kinds.len() {
                marked[at] |= touching(at, kinds.len(), width, touch)
                    .into_iter()
                    .any(|other| marked[other] && kinds[other] == kinds[at]);
            }
            if marked == before {
                return marked;
            }
        }
    }

    /// An image of three kinds of pixels, up to seven across and down, and
    /// how many it is across.
    fn image() -> impl Strategy<Value = (Vec<u8>, usize)> {
        (1..8_usize, 1..8_usize).prop_flat_map(|(width, height)| {
            let pixels = width.saturating_mul(height);
            (prop::collection::vec(0..3_u8, pixels), Just(width))
        })
    }

    proptest! {
        #[test]
        fn a_piece_is_the_pixels_that_reach_each_other_through_their_kind(
            (kinds, width) in image(),
            touch in prop::sample::select(vec![Touch::Sides, Touch::Corners]),
        ) {
            let pieces = Pieces::of(&kinds, width, touch);
            let mut piece_of = Vec::new();
            for (piece, run) in pieces.runs() {
                prop_assert_eq!(run.start, piece_of.len());
                piece_of.extend(run.map(|_| piece));
            }
            for (start, &piece) in piece_of.iter().enumerate() {
                let only_start = (0..kinds.len()).map(|at| at == start).collect();
                let reached = spread(&kinds, width, touch, only_start);
                prop_assert_eq!(pieces.pixels(|other, _| other == piece), reached);
                prop_assert!(piece < pieces.count());
            }
        }

        #[test]
        fn the_pieces_at_the_edge_and_those_beside_them_are_found((kinds, width) in image()) {
            let pieces = Pieces::of(&kinds, width, Touch::Sides);
            let beside = |at| touching(at, kinds.len(), width, Touch::Sides);
            // Only a pixel with one on every side is not outermost.
            let outermost = (0..kinds.len()).map(|at| beside(at).len() < 4).collect();
            let outermost = spread(&kinds, width, Touch::Sides, outermost);
            let marked = pieces.outermost();
            prop_assert_eq!(&pieces.pixels(|piece, _| marked[piece]), &outermost);

            let near = (0..kinds.len())
                .map(|at| outermost[at] || beside(at).into_iter().any(|other| outermost[other]))
                .collect();
            let near = spread(&kinds, width, Touch::Sides, near);
            let marked = pieces.and_beside(&marked);
            prop_assert_eq!(pieces.pixels(|piece, _| marked[piece]), near);
        }
    }
}
