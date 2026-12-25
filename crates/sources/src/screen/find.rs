//! Finding a picture in an area of a frame, such as a button a click
//! presses wherever it moved to within its panel.
//!
//! A [`PictureSearch`] takes the closest place in the area within its
//! tolerance, over the pixels its [`Mask`] keeps. Comparing the pixels at
//! every place would take long, so it first works out a lower bound for each:
//! the picture is cut into tiles, and where a tile's summed channels differ
//! from the area's by some amount, its pixels differ by at least as much. The
//! place with the least bound is nearly always the closest, so it is compared
//! first, and then only the places whose bound could still beat it.

use std::ops::Range;

use super::mask::{Mask, MaskError};
use super::masked::{MaskedPicture, most_within, runs_of};
use super::{Image, Size};

/// A picture to look for, with the pixels it compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureSearch {
    picture: MaskedPicture,
    /// The tiles each place's bound adds up, those of the same rows together.
    tiles: Box<[Tile]>,
    /// The compared pixels no tile holds, along the edges of a mask: each run
    /// of them is a tile one row high. They are added only for a place that
    /// `tiles` do not rule out.
    edges: Box<[Tile]>,
    tolerance: u8,
}

/// A rectangle of compared pixels, and their blue, green, and red summed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tile {
    rows: Range<usize>,
    columns: Range<usize>,
    sum: u32,
}

impl Tile {
    /// Adds to each place's bound, going across, how far the tile's sum is from
    /// the area's there. `left_of` sums, for each column of the area, the
    /// pixels left of it in the tile's rows.
    fn add_differences(&self, bounds: &mut [u32], left_of: &[u32]) -> Option<()> {
        let starts = left_of.get(self.columns.start..)?;
        let ends = left_of.get(self.columns.end..)?;
        for ((bound, start), end) in bounds.iter_mut().zip(starts).zip(ends) {
            let found = end.wrapping_sub(*start);
            *bound = bound.wrapping_add(found.abs_diff(self.sum));
        }
        Some(())
    }
}

/// About how many tiles a picture is cut into. More give a closer bound, and
/// each costs time at every place.
const TILES: usize = 32;

/// The least and the most a tile's sides are, whatever the picture's size.
const TILE_SIDES: (usize, usize) = (8, 32);

/// Cuts `picture` into tiles, and the runs of pixels at their edges.
fn cut(picture: &MaskedPicture) -> Option<(Vec<Tile>, Vec<Tile>)> {
    let width = usize::try_from(picture.size().width).ok()?;
    let mut kept = picture.kept();
    let (least, most) = TILE_SIDES;
    let side = kept.len().checked_div(TILES)?.isqrt().clamp(least, most);
    let sums = Sums::new(picture.picture())?;
    let tile = |rows: Range<usize>, columns: Range<usize>| {
        let sum = sums.of(&rows, &columns)?;
        Some(Tile { rows, columns, sum })
    };
    let mut tiles = Vec::new();
    for (rows, columns) in blocks(picture, side)? {
        for left in columns.clone().step_by(side) {
            let right = left.checked_add(side)?.min(columns.end);
            tiles.push(tile(rows.clone(), left..right)?);
        }
        for row in kept.chunks_exact_mut(width).take(rows.end).skip(rows.start) {
            row.get_mut(columns.clone())?.fill(false);
        }
    }
    let edges = runs_of(&kept, width)
        .into_iter()
        .map(|run| tile(run.row..run.row.checked_add(1)?, run.columns))
        .collect::<Option<_>>()?;
    Some((tiles, edges))
}

/// Rectangles of compared pixels, at most `most_rows` high: each row's longest
/// run, narrowed to what it shares with the rows above while that holds more
/// pixels than the rows above alone.
fn blocks(picture: &MaskedPicture, most_rows: usize) -> Option<Vec<(Range<usize>, Range<usize>)>> {
    let mut blocks: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    for runs in picture.runs().chunk_by(|one, other| one.row == other.row) {
        let longest = runs.iter().max_by_key(|run| run.columns.len())?;
        let (start, end) = (longest.columns.start, longest.columns.end);
        let below = longest.row.checked_add(1)?;
        if let Some((rows, columns)) = blocks.last_mut()
            && rows.end == longest.row
            && rows.len() < most_rows
        {
            let shared = columns.start.max(start)..columns.end.min(end);
            let taller = rows.start..below;
            if taller.len().checked_mul(shared.len()) > rows.len().checked_mul(columns.len()) {
                (*rows, *columns) = (taller, shared);
                continue;
            }
        }
        blocks.push((longest.row..below, start..end));
    }
    Some(blocks)
}

/// The blue, green, and red of an image, summed over each rectangle that
/// starts at its top-left corner. The sum of any other is four of these apart.
struct Sums {
    /// How many sums each row holds: one more than the image has pixels.
    stride: usize,
    /// Row by row, the sum of the pixels above and left of each. They wrap,
    /// and the sum of a tile, far smaller, comes out right all the same.
    sums: Vec<u32>,
}

impl Sums {
    fn new(image: &Image) -> Option<Self> {
        let stride = usize::try_from(image.size().width).ok()?.checked_add(1)?;
        let rows = usize::try_from(image.size().height).ok()?.checked_add(1)?;
        let mut sums = Vec::with_capacity(stride.checked_mul(rows)?);
        let mut above = vec![0_u32; stride];
        sums.extend_from_slice(&above);
        for row in image.rows() {
            let mut left = 0_u32;
            for (sum, &[blue, green, red, _]) in above.iter_mut().skip(1).zip(row) {
                for channel in [blue, green, red] {
                    left = left.wrapping_add(u32::from(channel));
                }
                *sum = sum.wrapping_add(left);
            }
            sums.extend_from_slice(&above);
        }
        Some(Self { stride, sums })
    }

    /// The sums of the pixels above row `row`, from those left of `column` on,
    /// or `None` past the image.
    fn above(&self, row: usize, column: usize) -> Option<&[u32]> {
        let start = row.checked_mul(self.stride)?;
        let end = start.checked_add(self.stride)?;
        self.sums.get(start.checked_add(column)?..end)
    }

    /// The summed channels of the pixels at `rows` and `columns`, or `None`
    /// when they are not all in the image.
    fn of(&self, rows: &Range<usize>, columns: &Range<usize>) -> Option<u32> {
        let left_of = |column: usize| {
            let above = self.above(rows.start, column)?.first()?;
            Some(self.above(rows.end, column)?.first()?.wrapping_sub(*above))
        };
        Some(left_of(columns.end)?.wrapping_sub(left_of(columns.start)?))
    }
}

/// Where a picture was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    /// The picture's left edge in the image searched.
    pub x: u32,
    /// The picture's top edge in the image searched.
    pub y: u32,
    /// How alike the place is to the picture, from 0 to 100 percent.
    pub likeness: u8,
}

impl PictureSearch {
    /// A search for `picture`. It compares only the pixels `mask` keeps, or
    /// every pixel without one. `tolerance` is how far, on average, each
    /// compared pixel's red, green, and blue may be from the picture's.
    ///
    /// # Errors
    ///
    /// Returns [`MaskError::SizeMismatch`] when the mask's size differs from
    /// the picture's.
    pub fn new(picture: Image, mask: Option<&Mask>, tolerance: u8) -> Result<Self, MaskError> {
        let picture = MaskedPicture::new(picture, mask)?;
        // Without tiles every bound is 0, and every place is compared.
        let (tiles, edges) = cut(&picture).unwrap_or_default();
        Ok(Self {
            picture,
            tiles: tiles.into_boxed_slice(),
            edges: edges.into_boxed_slice(),
            tolerance,
        })
    }

    /// The picture's size.
    #[must_use]
    pub const fn size(&self) -> Size {
        self.picture.size()
    }

    /// The closest place in `image` where the picture is within its
    /// tolerance, or `None` when it is nowhere, including when the picture
    /// does not fit in `image`. A tie goes to the place found first, going
    /// across each row from the top.
    #[must_use]
    pub fn find(&self, image: &Image) -> Option<Found> {
        let across = image.size().width.checked_sub(self.size().width)?;
        let down = image.size().height.checked_sub(self.size().height)?;
        let across = usize::try_from(across).ok()?.checked_add(1)?;
        let down = usize::try_from(down).ok()?.checked_add(1)?;
        let sums = Sums::new(image)?;
        let bounds = self.bounds(&sums, across, down)?;
        let difference = |place: usize, bound: u32, limit: u64| {
            let (x, y) = (place.checked_rem(across)?, place.checked_div(across)?);
            self.with_edges(bound, &sums, x, y, limit)?;
            self.picture.difference(image, x, y, limit)
        };
        let tolerated = most_within(self.picture.channels(), self.tolerance);
        let (likeliest, &least) = bounds.iter().enumerate().min_by_key(|&(_, bound)| bound)?;
        // Places as close as the likeliest stay in: one before it wins.
        let mut limit = difference(likeliest, least, tolerated).unwrap_or(tolerated);
        let mut closest = None;
        for (place, &bound) in bounds.iter().enumerate() {
            if u64::from(bound) <= limit
                && let Some(total) = difference(place, bound, limit)
            {
                closest = Some((place, total));
                // Only a place closer than this one can take its place.
                let Some(closer) = total.checked_sub(1) else {
                    break;
                };
                limit = closer;
            }
        }
        let (place, total) = closest?;
        let x = u32::try_from(place.checked_rem(across)?).ok()?;
        let y = u32::try_from(place.checked_div(across)?).ok()?;
        Some(self.found((x, y, total)))
    }

    /// A lower bound on the difference at each place, `across` of them in each
    /// of `down` rows, from the tiles alone. One that wraps, for a picture of
    /// millions of pixels, is only lower still.
    fn bounds(&self, sums: &Sums, across: usize, down: usize) -> Option<Vec<u32>> {
        let mut bounds = vec![0_u32; across.checked_mul(down)?];
        let mut left_of = Vec::new();
        for (y, bounds) in bounds.chunks_exact_mut(across).enumerate() {
            for tiles in self.tiles.chunk_by(|one, other| one.rows == other.rows) {
                let rows = &tiles.first()?.rows;
                let above = sums.above(y.checked_add(rows.start)?, 0)?;
                let through = sums.above(y.checked_add(rows.end)?, 0)?;
                left_of.clear();
                left_of.extend(
                    through
                        .iter()
                        .zip(above)
                        .map(|(through, above)| through.wrapping_sub(*above)),
                );
                for tile in tiles {
                    tile.add_differences(bounds, &left_of)?;
                }
            }
        }
        Some(bounds)
    }

    /// `bound`, for the place at (`x`, `y`), with the edges added, or `None`
    /// once it passes `limit`.
    fn with_edges(&self, bound: u32, sums: &Sums, x: usize, y: usize, limit: u64) -> Option<u64> {
        let mut bound = u64::from(bound);
        for Tile { rows, columns, sum } in &self.edges {
            let rows = y.checked_add(rows.start)?..y.checked_add(rows.end)?;
            let columns = x.checked_add(columns.start)?..x.checked_add(columns.end)?;
            let found = sums.of(&rows, &columns)?;
            bound = bound.wrapping_add(u64::from(found.abs_diff(*sum)));
            if bound > limit {
                return None;
            }
        }
        Some(bound)
    }

    /// The place at (`x`, `y`) whose difference is `total`, with its
    /// likeness.
    fn found(&self, (x, y, total): (u32, u32, u64)) -> Found {
        let most = self.picture.channels().saturating_mul(255);
        let unlike = total
            .saturating_mul(100)
            .checked_div(most)
            .unwrap_or_default();
        Found {
            x,
            y,
            likeness: u8::try_from(100_u64.saturating_sub(unlike)).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image of `width` by `height` whose pixel at (x, y) is gray
    /// `shade(x, y)`.
    fn image(width: u32, height: u32, shade: impl Fn(u32, u32) -> u8) -> Image {
        let mut bgra = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let gray = shade(x, y);
                bgra.extend([gray, gray, gray, 255]);
            }
        }
        Image::new(Size { width, height }, bgra).unwrap()
    }

    /// The grays of a 3x2 picture, row by row: each pixel differs.
    const GRAYS: [u8; 6] = [20, 60, 100, 140, 180, 220];

    fn picture() -> Image {
        image(3, 2, gray_of)
    }

    /// The picture's gray at (`x`, `y`).
    fn gray_of(x: u32, y: u32) -> u8 {
        let index = y.checked_mul(3).and_then(|row| row.checked_add(x)).unwrap();
        GRAYS[usize::try_from(index).unwrap()]
    }

    /// A 10x6 image of `background` with copies of the picture: each at its
    /// top-left (x, y), every channel raised by its `off`.
    fn area(background: u8, copies: &[(u32, u32, u8)]) -> Image {
        image(10, 6, |x, y| {
            copies
                .iter()
                .find_map(|&(left, top, off)| {
                    let across = x.checked_sub(left).filter(|&across| across < 3)?;
                    let down = y.checked_sub(top).filter(|&down| down < 2)?;
                    Some(gray_of(across, down).saturating_add(off))
                })
                .unwrap_or(background)
        })
    }

    /// Where `search` finds its picture in `image`.
    fn place(search: &PictureSearch, image: &Image) -> Option<(u32, u32)> {
        search.find(image).map(|found| (found.x, found.y))
    }

    /// A mask of `rows`, whose `#` are the pixels it keeps.
    fn mask(rows: &[&str]) -> Mask {
        let size = Size {
            width: u32::try_from(rows[0].len()).unwrap(),
            height: u32::try_from(rows.len()).unwrap(),
        };
        let kept = rows.concat().chars().map(|pixel| pixel == '#').collect();
        Mask::new(size, kept).unwrap()
    }

    #[test]
    fn four_sums_give_any_rectangle_s_channels() {
        let sums = Sums::new(&picture()).unwrap();
        assert_eq!(sums.sums, [0, 0, 0, 0, 0, 60, 240, 540, 0, 480, 1200, 2160]);
        assert_eq!(sums.above(1, 1), Some([60, 240, 540].as_slice()));
        assert_eq!(sums.above(3, 0), None);
        assert_eq!(sums.of(&(0..2), &(1..3)), Some(1680));
        assert_eq!(sums.of(&(1..2), &(0..1)), Some(420));
        assert_eq!(sums.of(&(0..1), &(1..4)), None);
        assert_eq!(sums.of(&(1..3), &(0..1)), None);
    }

    #[test]
    fn a_block_takes_the_rows_that_make_it_larger() {
        let picture = |mask: &Mask| {
            let Size { width, height } = mask.size();
            MaskedPicture::new(image(width, height, |_, _| 0), Some(mask)).unwrap()
        };
        let ragged = picture(&mask(&[
            "#.######", // Its longest run stands for the row.
            "####....", // Shares 2 of the 6 columns: 4 pixels against 6.
            "##......", // Shares 2 of the 4: 4 against 4.
            "##......", "........", "##......",
        ]));
        assert_eq!(
            blocks(&ragged, 8),
            Some(vec![(0..1, 2..8), (1..2, 0..4), (2..4, 0..2), (5..6, 0..2)])
        );
        let round = picture(&mask(&[".##.", "####", ".###", ".###"]));
        assert_eq!(blocks(&round, 8), Some(vec![(0..4, 1..3)]));
        assert_eq!(blocks(&round, 2), Some(vec![(0..2, 1..3), (2..4, 1..4)]));
    }

    #[test]
    fn tiles_and_edges_hold_each_compared_pixel_once() {
        let picture = image(20, 10, |x, _| u8::try_from(x).unwrap());
        let tile = |rows, columns, sum| Tile { rows, columns, sum };
        let whole = PictureSearch::new(picture.clone(), None, 0).unwrap();
        assert_eq!(
            *whole.tiles,
            [
                tile(0..8, 0..8, 672),
                tile(0..8, 8..16, 2208),
                tile(0..8, 16..20, 1680),
                tile(8..10, 0..8, 168),
                tile(8..10, 8..16, 552),
                tile(8..10, 16..20, 420),
            ]
        );
        assert_eq!(*whole.edges, []);
        let middle = "...##############...";
        let mut rows = ["####################"; 10];
        rows[1] = middle;
        rows[9] = ".................##.";
        let search = PictureSearch::new(picture, Some(&mask(&rows)), 0).unwrap();
        assert_eq!(
            *search.tiles,
            [
                tile(0..8, 3..11, 1248),
                tile(0..8, 11..17, 1944),
                tile(8..9, 0..8, 84),
                tile(8..9, 8..16, 276),
                tile(8..9, 16..20, 210),
                tile(9..10, 17..19, 105),
            ]
        );
        assert_eq!(search.edges.len(), 14);
        assert_eq!(search.edges[0], tile(0..1, 0..3, 9));
        assert_eq!(search.edges[13], tile(7..8, 17..20, 162));
    }

    #[test]
    fn a_bound_adds_up_the_differences_of_the_tiles_then_the_edges() {
        let gradient = |x: u32, y: u32| u8::try_from(x * 3 + y * 5).unwrap();
        let picture = image(12, 10, gradient);
        let kept = Mask::new(picture.size(), (0..120).map(|at| at != 11).collect()).unwrap();
        let search = PictureSearch::new(picture, Some(&kept), 0).unwrap();
        // One brighter at (1, 1), over each tile and edge alike.
        let area = image(14, 12, |x, y| {
            if x == 0 || y == 0 {
                0
            } else {
                gradient(x - 1, y - 1) + 1
            }
        });
        let sums = Sums::new(&area).unwrap();
        let bounds = search.bounds(&sums, 3, 3).unwrap();
        assert_eq!(bounds.len(), 9);
        assert_eq!(bounds[4], 336, "112 pixels are in tiles");
        assert_eq!(search.with_edges(336, &sums, 1, 1, 357), Some(357));
        assert_eq!(search.with_edges(336, &sums, 1, 1, 356), None);
        assert_eq!(search.with_edges(0, &sums, 3, 1, 357), None);
    }

    #[test]
    fn finds_the_picture_where_it_is() {
        let search = PictureSearch::new(picture(), None, 0).unwrap();
        assert_eq!(
            search.size(),
            Size {
                width: 3,
                height: 2
            }
        );
        for (x, y) in [(0, 0), (7, 4), (4, 1), (7, 0), (0, 4)] {
            assert_eq!(
                search.find(&area(0, &[(x, y, 0)])),
                Some(Found {
                    x,
                    y,
                    likeness: 100
                }),
                "{x},{y}"
            );
        }
    }

    #[test]
    fn a_place_within_the_tolerance_counts() {
        let strict = PictureSearch::new(picture(), None, 9).unwrap();
        let loose = PictureSearch::new(picture(), None, 10).unwrap();
        let shifted = area(0, &[(5, 2, 10)]);
        assert_eq!(strict.find(&shifted), None);
        let found = loose.find(&shifted).unwrap();
        assert_eq!((found.x, found.y), (5, 2));
        assert_eq!(found.likeness, 97, "10 of 255 off is about 4 percent");
    }

    #[test]
    fn the_closest_place_wins_and_a_tie_goes_to_the_first() {
        let search = PictureSearch::new(picture(), None, 10).unwrap();
        assert_eq!(
            place(&search, &area(0, &[(0, 0, 5), (5, 3, 2)])),
            Some((5, 3))
        );
        assert_eq!(
            place(&search, &area(0, &[(0, 3, 2), (5, 0, 2)])),
            Some((5, 0)),
            "the upper row is searched first"
        );
        assert_eq!(
            place(&search, &area(0, &[(0, 3, 2), (6, 3, 2)])),
            Some((0, 3)),
            "across a row, the left one is first"
        );
        let found = search.find(&area(0, &[(0, 0, 2), (6, 3, 0)])).unwrap();
        assert_eq!((found.x, found.y, found.likeness), (6, 3, 100));
    }

    #[test]
    fn the_mask_leaves_out_the_background() {
        let picture = picture();
        // Only the middle column is compared, so the copy on a white
        // background is found by that column alone.
        let mask = Mask::new(picture.size(), vec![false, true, false, false, true, false]).unwrap();
        let only_middle = image(10, 6, |x, y| match (x, y) {
            (4, 2) => gray_of(1, 0),
            (4, 3) => gray_of(1, 1),
            _ => 255,
        });
        let unmasked = PictureSearch::new(picture.clone(), None, 10).unwrap();
        let masked = PictureSearch::new(picture, Some(&mask), 10).unwrap();
        assert_eq!(unmasked.find(&only_middle), None);
        let found = masked.find(&only_middle).unwrap();
        assert_eq!((found.x, found.y, found.likeness), (3, 2, 100));
    }

    #[test]
    fn a_mask_that_breaks_up_the_picture_is_followed_from_row_to_row() {
        let picture = picture();
        let mask = mask(&["..#", "#.."]);
        let search = PictureSearch::new(picture, Some(&mask), 0).unwrap();
        let kept_only = image(10, 6, |x, y| match (x, y) {
            (6, 1) => gray_of(2, 0),
            (4, 2) => gray_of(0, 1),
            _ => 0,
        });
        assert_eq!(place(&search, &kept_only), Some((4, 1)));
    }

    #[test]
    fn a_picture_larger_than_the_area_is_nowhere() {
        let search = PictureSearch::new(picture(), None, 255).unwrap();
        assert_eq!(search.find(&image(2, 6, |_, _| 0)), None);
        assert_eq!(search.find(&image(10, 1, |_, _| 0)), None);
        assert_eq!(place(&search, &image(3, 2, |_, _| 0)), Some((0, 0)));
    }

    #[test]
    fn likeness_falls_with_the_difference() {
        let search = PictureSearch::new(image(1, 1, |_, _| 0), None, 255).unwrap();
        let likeness = |gray| search.find(&image(1, 1, |_, _| gray)).unwrap().likeness;
        assert_eq!(likeness(0), 100);
        assert_eq!(likeness(255), 0);
        assert_eq!(likeness(128), 50);
        assert_eq!(likeness(3), 99);
    }

    #[test]
    fn a_mask_of_another_size_is_refused() {
        let mask = Mask::new(
            Size {
                width: 1,
                height: 1,
            },
            vec![true],
        )
        .unwrap();
        assert_eq!(
            PictureSearch::new(picture(), Some(&mask), 0),
            Err(MaskError::SizeMismatch {
                image: Size {
                    width: 3,
                    height: 2
                },
                mask: Size {
                    width: 1,
                    height: 1
                },
            })
        );
    }
}
