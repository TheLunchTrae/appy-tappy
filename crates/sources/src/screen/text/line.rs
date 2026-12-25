//! A number's ink as the text reader takes it.

use std::ops::Range;

use super::super::digits::Ink;

/// One line of text for the text reader: gray pixels, one byte each, row by
/// row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// Its pixels: 0 is black, 255 white.
    pub pixels: Vec<u8>,
}

/// The white around a line's ink, in pixels on each side. The text reader's
/// model takes a line cut close to its text, as the lines it learned from
/// are, and scales it to its input height. White before the first character
/// wider than about a fifth of the line's height makes it drop or double
/// that character, white above and below shrinks the text it sees, and ink
/// that touches an edge reads worse. Two pixels keep the ink off the edges
/// at every text height.
const MARGIN: u32 = 2;

impl Line {
    /// `ink` as the text reader takes it: black ink on white, cut to the
    /// line of text with two pixels of white around it. Black on white reads
    /// better than the application's own colors, which can be any pair. The
    /// line is the rows the number reader takes as the text, and the
    /// nearest mark on each side of them. `None` without ink.
    #[must_use]
    pub fn of(ink: &Ink) -> Option<Self> {
        let size = ink.size();
        let rows = rows(ink)?;
        let inked = |x: &u32| rows.clone().any(|y| ink.at(*x, y));
        let left = (0..size.width).find(inked)?;
        let right = (0..size.width).rfind(inked)?.saturating_add(1);
        let around = MARGIN.saturating_mul(2);
        let width = right.saturating_sub(left).saturating_add(around);
        let height = rows.end.saturating_sub(rows.start).saturating_add(around);
        let stride = usize::try_from(width).ok()?;
        let skipped = usize::try_from(MARGIN).ok()?;
        let mut pixels = vec![u8::MAX; stride.checked_mul(usize::try_from(height).ok()?)?];
        for (row, y) in pixels.chunks_exact_mut(stride).skip(skipped).zip(rows) {
            for (pixel, x) in row.iter_mut().skip(skipped).zip(left..right) {
                if ink.at(x, y) {
                    *pixel = 0;
                }
            }
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }
}

/// The rows of the line of text in `ink`, with the nearest mark on each side
/// of them: the dot of an i or an accent, which the number reader has no use
/// for and the text reader needs to tell the letters apart. A dot sits about
/// a tenth to a fifth of the letters' height from them. Only the nearest mark
/// joins, so a column of stray pixels adds at most one. A line that the
/// region cuts to a few rows joins too: the region is meant to hold one line.
fn rows(ink: &Ink) -> Option<Range<u32>> {
    let size = ink.size();
    let letters = ink.line(0..size.width, 0..size.height)?;
    let height = letters.end.saturating_sub(letters.start);
    let near = Near {
        gap: (height / 4).max(1),
        tallest: (height / 2).max(1),
    };
    let inked = |y: u32| (0..size.width).any(|x| ink.at(x, y));
    let start = near
        .mark((0..letters.start).rev(), inked)
        .unwrap_or(letters.start);
    let end = near
        .mark(letters.end..size.height, inked)
        .map_or(letters.end, |last| last.saturating_add(1));
    Some(start..end)
}

#[derive(Debug, Clone, Copy)]
struct Near {
    gap: u32,
    tallest: u32,
}

impl Near {
    /// The row furthest from the letters of the mark that `outward`, the
    /// rows past one side of them going away from them, holds first, or
    /// `None` when the first inked rows there are too far or too tall.
    fn mark(self, outward: impl Iterator<Item = u32>, inked: impl Fn(u32) -> bool) -> Option<u32> {
        let mut blank = 0_u32;
        let mut mark: Option<(u32, u32)> = None;
        for y in outward {
            match (inked(y), mark) {
                (false, None) => {
                    blank = blank.saturating_add(1);
                    if blank > self.gap {
                        return None;
                    }
                },
                (true, None) => mark = Some((y, 1)),
                (true, Some((_, rows))) => {
                    if rows >= self.tallest {
                        return None;
                    }
                    mark = Some((y, rows.saturating_add(1)));
                },
                (false, Some((last, _))) => return Some(last),
            }
        }
        mark.map(|(last, _)| last)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::digits::DigitReader;
    use super::super::super::digits::drawn::draw_in;

    use super::*;

    /// The ink of `rows` of `#`, with a pixel of background all around them.
    fn ink(rows: &[&str]) -> Ink {
        DigitReader::new().ink(&draw_in(rows, [255; 3], [0; 3]))
    }

    #[test]
    fn the_line_is_the_text_s_rows_in_black_on_white_with_a_margin() {
        // Text two by two with a gap in its second row, a mark one blank row
        // under it, and a stray pixel above it, further left.
        let line = Line::of(&ink(&[
            "#...", "....", "....", "..##", "...#", "....", "..#.",
        ]))
        .expect("ink");
        assert_eq!(
            (line.width, line.height),
            (6, 8),
            "two by four with the mark, and a margin of two"
        );
        let black: Vec<usize> = line
            .pixels
            .iter()
            .enumerate()
            .filter_map(|(index, &pixel)| (pixel == 0).then_some(index))
            .collect();
        assert_eq!(black, [14, 15, 21, 32], "the stray pixel is no part of it");
        assert!(line.pixels.iter().all(|&pixel| pixel == 0 || pixel == 255));
    }

    /// The rows of the line in ink drawn as `#`, counted from the first of
    /// `drawn`.
    fn rows_in(drawn: &[&str]) -> Option<Range<u32>> {
        let rows = rows(&ink(drawn))?;
        Some(rows.start.checked_sub(1)?..rows.end.checked_sub(1)?)
    }

    #[test]
    fn a_dot_or_an_accent_near_the_letters_joins_the_line() {
        let two_rows_one_blank_row_above = [
            ".#.", ".#.", "...", "###", "#.#", "#.#", "###", //
        ];
        assert_eq!(rows_in(&two_rows_one_blank_row_above), Some(0..7));
        // A quarter of eight rows is two.
        let two_blank_rows_above_eight = [
            ".#.", "...", "...", "###", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "###",
        ];
        assert_eq!(rows_in(&two_blank_rows_above_eight), Some(0..11));
    }

    #[test]
    fn a_nearby_line_of_text_stays_out_of_the_line() {
        let letters = ["###"; 8];
        let lighter = ["..#"; 5];
        for blank in [1, 2] {
            let below: Vec<&str> = letters
                .iter()
                .chain(&["..."; 2][..blank])
                .chain(&lighter)
                .copied()
                .collect();
            assert_eq!(rows_in(&below), Some(0..8), "{blank} blank rows below");
            let above: Vec<&str> = lighter
                .iter()
                .chain(&["..."; 2][..blank])
                .chain(&letters)
                .copied()
                .collect();
            let first = u32::try_from(blank).expect("small").saturating_add(5);
            assert_eq!(
                rows_in(&above),
                Some(first..first.saturating_add(8)),
                "{blank} blank rows above"
            );
        }
    }

    #[test]
    fn a_column_of_specks_adds_only_the_nearest() {
        let specks = [
            "#..", "...", "#..", "...", "#..", "...", "#..", "...", "###", "###", "###", "###",
            "...", "#..", "...", "#..",
        ];
        assert_eq!(rows_in(&specks), Some(6..14));
    }

    #[test]
    fn an_image_without_ink_has_no_line() {
        assert_eq!(Line::of(&ink(&["..."])), None);
    }
}
