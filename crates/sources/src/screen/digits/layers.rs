//! The colors of an image, each a layer that may hold its text.
//!
//! An application draws one piece of text in a flat color, and may draw
//! the same text in another color a moment later: white while it counts,
//! gold when it is done. So a reader keeps no color. It splits each image
//! into its few colors and asks of each in turn whether its pixels are
//! characters it knows.
//!
//! 1. **Colors.** The image's pixels are counted by color, to the nearest 16
//!    of red, green, and blue. The most common color is the first, and each
//!    next most common one more than [`SAME_COLOR`] from every color so far
//!    is another, up to [`MAX_COLORS`]. A pixel has the color nearest to
//!    its own.
//!
//!    The blend along an anti-aliased edge is no color of its own. Where
//!    a color lies between two others, each piece of it, the pixels that
//!    touch one another, is a blend when it is thin and has both of those
//!    colors close by. A color that is blends and specks is left out. So each
//!    pixel of an edge goes to the side it is mostly of, and a stroke is
//!    as wide in its layer at any size and at any fraction of a pixel.
//!    Thin text of a color that happens to lie between two others stays
//!    text: the edge of white text on black passes through gray, and only
//!    the pieces along that edge are blends.
//! 2. **Background.** The color most of the image's outermost pixels have
//!    is the background. Its pixels are ink only where pixels of other
//!    colors close them in, as an outline does, so white text with an
//!    outline reads over a white background. What closes them in has to
//!    reach the background itself: the inside of such a text's `0` is
//!    closed in by the outline around its hole, which only the `0`
//!    touches, and is no ink.
//! 3. **Layers.** Every color is a layer: its pixels, but for the image's
//!    outermost ones. One more layer holds the pixels of every color but
//!    the background's, for text that is no one color, such as a gradient.

use std::cmp::Reverse;
use std::iter::repeat_n;
use std::ops::{BitOr, Range};

use super::super::{Image, Rgb, Size};
use super::ink::{Ink, index, merge};
use super::pieces::{Pieces, Touch};
use super::shade::{self, Darker};
use super::shape::Bounds;

/// The most colors an image is split into.
const MAX_COLORS: usize = 12;

/// Two colors whose red, green, and blue are each no further apart than
/// this are one color.
const SAME_COLOR: u8 = 40;

/// The bits of each of red, green, and blue that colors are counted by.
const COUNTED_BITS: u32 = 4;

/// How many colors there are to count.
const COUNTED: usize = 1 << (COUNTED_BITS * 3);

/// How many times the pixels of a piece of a color that have its color on
/// every side its pixels may be, and the piece still be the blend along an
/// edge when its color lies between two others. A stroke three pixels wide
/// has more.
const THIN: usize = 8;

/// How much red, green, or blue must differ between two colors to say
/// how far between them a third lies.
const TELLING: u8 = 48;

/// How far past either of two colors, or apart from channel to channel, a
/// color may lie and still be a blend of the two, in parts of 256 of the
/// way from one to the other.
const BLEND_SLACK: i32 = 64;

/// How far red, green, and blue may each be from a layer's color in a
/// pixel that is all the layer's.
const PURE: u8 = 6;

/// How many pixels around a pixel on an edge are looked at for the color
/// the layer meets there.
const MEETS: usize = 2;

/// How many pixels across and down those pixels are.
const AROUND: usize = MEETS + 1 + MEETS;

/// How many places a pixel can have in an image, more than a window's
/// pixels. A [`spread`] is less than 2 to the power of 36, so it fits a
/// `u64` this many times over.
const PLACES: u64 = 1 << 28;

/// How many pixels that touch one another the smallest piece of a color
/// has that can be a character: a point two pixels wide.
const SPECK: usize = 4;

/// The darkest color.
const BLACK: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 0,
};

/// One layer of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Layer {
    /// The pixels of one color, by its place among the image's colors.
    Color(u8),
    /// The pixels of every color but the background's.
    Every,
}

/// An image split into its colors.
#[derive(Debug)]
pub(super) struct Layers {
    size: Size,
    /// Each pixel's own color, row by row from the top.
    pixels: Vec<Rgb>,
    /// Each pixel's color, as its place among `colors`, row by row from
    /// the top.
    color: Vec<u8>,
    /// Whether each pixel reaches the image's outermost pixels through
    /// pixels of its own color.
    open: Vec<bool>,
    /// Which color's layer each pixel is ink of, or [`NO_LAYER`] for a
    /// pixel that is ink of none: one of the image's outermost, or
    /// background that reaches them. Of the background's color it holds
    /// every pixel other colors close in, which [`Layers::ink`] narrows.
    inked: Vec<u8>,
    /// The image's colors, the most common first.
    colors: Vec<Rgb>,
    /// The background's place among `colors`.
    background: u8,
}

/// One of the counted colors, and the pixels an image has of it.
struct Counted {
    /// Which of the counted colors it is, from [`counted`].
    color: u16,
    pixels: u32,
    /// How many of the image's outermost pixels it has.
    outermost: u32,
    /// The red, green, and blue of its pixels, summed.
    sums: [u32; 3],
}

impl Counted {
    /// Adds `pixels` pixels of the color `pixel`.
    fn add(&mut self, pixel: Rgb, pixels: u32) {
        self.pixels = self.pixels.saturating_add(pixels);
        let channels = [pixel.red, pixel.green, pixel.blue];
        for (sum, channel) in self.sums.iter_mut().zip(channels) {
            *sum = sum.saturating_add(u32::from(channel).saturating_mul(pixels));
        }
    }

    /// The mean color of its pixels: a flat color itself, where the counted
    /// color holds one.
    fn mean(&self) -> Rgb {
        let [red, green, blue] = self.sums.map(|sum| {
            let mean = sum.checked_div(self.pixels).unwrap_or(0);
            u8::try_from(mean).unwrap_or(u8::MAX)
        });
        Rgb { red, green, blue }
    }
}

/// The colors found in an image, before the blends along its edges are
/// told from the colors of their own.
struct Palette {
    /// The most common colors, each with whether it may be a blend.
    found: Vec<(Rgb, bool)>,
    /// Each pixel's place in `found`, row by row from the top, or
    /// [`NO_LAYER`] for a color past the last one found.
    placed: Vec<u8>,
}

impl Palette {
    /// The colors of `pixels`, an image of `size` row by row from the top.
    fn of(pixels: &[Rgb], size: Size) -> Self {
        // The counted colors the image has. Then the place among them of each
        // color there is to count, and of each pixel's.
        let mut seen: Vec<Counted> = Vec::new();
        let mut seen_at = vec![None; COUNTED];
        let mut counted_at: Vec<u16> = Vec::with_capacity(pixels.len());
        for run in pixels.chunk_by(Rgb::eq) {
            let Some(&pixel) = run.first() else {
                continue;
            };
            let color = counted(pixel);
            let Some(place) = seen_at.get_mut(usize::from(color)) else {
                continue;
            };
            let place = *place.get_or_insert_with(|| {
                seen.push(Counted {
                    color,
                    pixels: 0,
                    outermost: 0,
                    sums: [0; 3],
                });
                u16::try_from(seen.len().saturating_sub(1)).unwrap_or(u16::MAX)
            });
            if let Some(counted) = seen.get_mut(usize::from(place)) {
                counted.add(pixel, u32::try_from(run.len()).unwrap_or(u32::MAX));
            }
            counted_at.extend(repeat_n(place, run.len()));
        }
        for at in outermost(size) {
            let place = counted_at.get(at).copied().map(usize::from);
            if let Some(counted) = place.and_then(|place| seen.get_mut(place)) {
                counted.outermost = counted.outermost.saturating_add(1);
            }
        }
        // The counted color most of the outermost pixels have. It is what
        // lies behind the image and no blend, however thin: a region as
        // large as a panel is given with one pixel of the window around it.
        let behind = seen
            .iter()
            .max_by_key(|counted| (counted.outermost, Reverse(counted.color)))
            .map(|counted| counted.color);
        let mut common: Vec<(usize, &Counted)> = seen.iter().enumerate().collect();
        common.sort_unstable_by_key(|(_, counted)| (Reverse(counted.pixels), counted.color));
        // The most common colors, each with whether it may be a blend, and
        // the place among them of each counted color the image has.
        let mut found: Vec<(Rgb, bool)> = Vec::new();
        let mut found_at = vec![NO_LAYER; seen.len()];
        for (at, counted) in common {
            let color = counted.mean();
            let mut place = found.iter().position(|&(one, _)| same(one, color));
            if place.is_none() && found.len() < MAX_COLORS.saturating_mul(2) {
                place = Some(found.len());
                found.push((color, Some(counted.color) != behind));
            }
            if let (Some(place), Some(found_at)) = (place, found_at.get_mut(at)) {
                *found_at = u8::try_from(place).unwrap_or(NO_LAYER);
            }
        }
        let placed = counted_at
            .iter()
            .map(|&at| found_at.get(usize::from(at)).copied().unwrap_or(NO_LAYER))
            .collect();
        Self { found, placed }
    }
}

/// The layer of a pixel that is ink of no layer. An image has fewer colors.
const NO_LAYER: u8 = u8::MAX;
const _: () = assert!(MAX_COLORS < NO_LAYER as usize);

impl Layers {
    /// Splits `image` into its colors, as it shows without a shade over
    /// a part of it ([`shade::lit`]).
    pub(super) fn new(image: &Image) -> Self {
        let size = image.size();
        let width = index(size.width).max(1);
        let mut pixels: Vec<Rgb> = image
            .pixels()
            .iter()
            .map(|&pixel| Rgb::of_pixel(pixel))
            .collect();
        let mut palette = Palette::of(&pixels, size);
        let mut blends = blends_among(&palette, width);
        let colors: Vec<Rgb> = palette.found.iter().map(|&(color, _)| color).collect();
        // The color each pixel is all of, where it is no blend.
        let own: Vec<Option<u8>> = palette
            .placed
            .iter()
            .zip(&blends.mixed)
            .map(|(&placed, &mixed)| {
                let gone = blends
                    .gone
                    .get(usize::from(placed))
                    .copied()
                    .unwrap_or(true);
                (!mixed && !gone).then_some(placed)
            })
            .collect();
        if let Some(lit) = shade::lit(&pixels, size, &colors, &own) {
            pixels = lit;
            palette = Palette::of(&pixels, size);
            blends = blends_among(&palette, width);
        }
        let Palette { found, placed } = palette;
        let Blends { gone, mixed } = blends;
        // The place among `colors` of each color found that is one.
        let mut kept = Vec::with_capacity(found.len());
        let mut colors: Vec<Rgb> = Vec::new();
        for (&(color, _), &gone) in found.iter().zip(&gone) {
            let place = (!gone && colors.len() < MAX_COLORS)
                .then(|| u8::try_from(colors.len()).ok())
                .flatten();
            kept.push(place);
            colors.extend(place.map(|_| color));
        }
        // The place of the color nearest `pixel`, of those with a
        // [`bit`] in `among`.
        //
        // A blend of two colors goes to the nearer of the two, and not to
        // a third that happens to lie nearer than either: the gray between
        // a white outline and a dark background is no part of red text.
        let nearest_to = |pixel: Rgb, among: u32| {
            let others = || {
                (0..=u8::MAX)
                    .zip(&colors)
                    .filter(|&(place, _)| among & bit(usize::from(place)) != 0)
            };
            let blends =
                |one: Rgb| others().any(|(_, &other)| other != one && between(pixel, one, other));
            let away = |&(_, &one): &(u8, &Rgb)| apart(one, pixel);
            let nearest = others().min_by_key(away)?;
            let blended = if blends(*nearest.1) {
                Some(nearest)
            } else {
                others().filter(|&(_, &one)| blends(one)).min_by_key(away)
            };
            Some(blended.unwrap_or(nearest).0)
        };
        let solid: Vec<u8> = placed
            .iter()
            .zip(&mixed)
            .map(|(&placed, &mixed)| {
                kept.get(usize::from(placed))
                    .copied()
                    .flatten()
                    .filter(|_| !mixed)
                    .unwrap_or(NO_LAYER)
            })
            .collect();
        // The colors that lie within no two others, a [`bit`] to each:
        // the lightest of white, gray, and black is one, though it is
        // close enough to the gray to count as a blend a little past it.
        let ends = (0..colors.len())
            .zip(&colors)
            .filter(|&(place, &color)| {
                let others = || {
                    (0..colors.len())
                        .zip(&colors)
                        .filter(move |&(other, _)| other != place)
                };
                !others().any(|(one, &first)| {
                    others().any(|(other, &second)| one < other && blend(color, first, second, 0))
                })
            })
            .map(|(place, _)| bit(place))
            .fold(0_u32, BitOr::bitor);
        // A blend goes to the nearest color. One that lies within two
        // others has to touch it to take it: the edge of white on black
        // passes through the color of gray text elsewhere in the image,
        // or of the gray inside a white outline, and is no part of
        // either.
        let color: Vec<u8> = (0..)
            .zip(pixels.iter().zip(&solid))
            .map(|(at, (&pixel, &solid_here))| {
                if solid_here != NO_LAYER {
                    return solid_here;
                }
                nearest_to(pixel, ends | touching(&solid, width, at)).unwrap_or(0)
            })
            .collect();
        let mut edge = [0_u32; MAX_COLORS];
        for at in outermost(size) {
            if let Some(count) = color
                .get(at)
                .and_then(|&place| edge.get_mut(usize::from(place)))
            {
                *count = count.saturating_add(1);
            }
        }
        // Of two colors with as many of the outermost pixels, the more
        // common in the image.
        let background = (0..=u8::MAX)
            .zip(edge)
            .max_by_key(|&(place, count)| (count, Reverse(place)))
            .map_or(0, |(place, _)| place);
        let open = open(width, &color);
        let mut inked: Vec<u8> = color
            .iter()
            .zip(&open)
            .map(|(&color, &open)| {
                if open && color == background {
                    NO_LAYER
                } else {
                    color
                }
            })
            .collect();
        for at in outermost(size) {
            if let Some(inked) = inked.get_mut(at) {
                *inked = NO_LAYER;
            }
        }
        Self {
            size,
            pixels,
            color,
            open,
            inked,
            colors,
            background,
        }
    }

    /// The layers that hold ink, in the order a read asks them: the colors
    /// from the one with the most ink, the more common of two with as much,
    /// and then [`Layer::Every`]. The background's color is counted with
    /// every pixel of it that other colors close in, which is no fewer than
    /// its ink.
    pub(super) fn all(&self) -> Vec<Layer> {
        let mut held = [0_u32; MAX_COLORS];
        for &layer in &self.inked {
            if let Some(count) = held.get_mut(usize::from(layer)) {
                *count = count.saturating_add(1);
            }
        }
        let mut colors: Vec<(u32, u8)> = (0..=u8::MAX)
            .zip(held)
            .take(self.colors.len())
            .filter(|&(_, count)| count > 0)
            .map(|(place, count)| (count, place))
            .collect();
        colors.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let every = colors.iter().any(|&(_, place)| place != self.background);
        let mut all: Vec<Layer> = colors
            .into_iter()
            .map(|(_, place)| Layer::Color(place))
            .collect();
        if every {
            all.push(Layer::Every);
        }
        all
    }

    pub(super) fn ink(&self, layer: Layer) -> Ink {
        let background = self.background;
        let inked = match layer {
            Layer::Color(place) if place == background => {
                closed_in(index(self.size.width).max(1), &self.color, background)
            },
            Layer::Color(place) => self.inked.iter().map(|&layer| layer == place).collect(),
            Layer::Every => self
                .inked
                .iter()
                .map(|&layer| layer != NO_LAYER && layer != background)
                .collect(),
        };
        Ink::new(inked, self.size)
    }

    /// The color of `layer`, or `None` for [`Layer::Every`], which has
    /// none.
    pub(super) fn color(&self, layer: Layer) -> Option<Rgb> {
        match layer {
            Layer::Color(place) => self.colors.get(usize::from(place)).copied(),
            Layer::Every => None,
        }
    }

    /// How much of each pixel `within` some bounds is `layer`'s, row by row,
    /// from none of it at 0 to all of it at 255, where `ink` is the layer's
    /// ink. A pixel on an anti-aliased edge is a blend of the layer's color
    /// and what the layer meets there, among the colors within [`MEETS`]
    /// pixels: the background's and, where one stands apart from both, a
    /// third, such as an outline's. The pixel is the layer's by its share
    /// of the blend that comes closest to its color.
    ///
    /// Only ink and the pixels around it are any of the layer's, and so is
    /// no pixel outside the image.
    pub(super) fn shares(&self, layer: Layer, ink: &Ink, within: &Bounds) -> Vec<u8> {
        let mut shares = vec![0; within.columns.len().saturating_mul(within.rows.len())];
        let Some(background) = self.background() else {
            return shares;
        };
        let own = self.color(layer);
        // Without a color of its own, the text is what is not the
        // background.
        let met = Met::around(self, within, own.unwrap_or(background), background);
        let width = index(self.size.width);
        let columns = index(within.columns.start)..index(within.columns.end).min(width);
        let rows = shares.chunks_mut(within.columns.len().max(1));
        for (row, (y, shares)) in within.rows.clone().zip(rows).enumerate() {
            let start = index(y).saturating_mul(width);
            let places = start.saturating_add(columns.start)..start.saturating_add(columns.end);
            let pixels = self.pixels.get(places.clone()).unwrap_or_default();
            let colors = self.color.get(places).unwrap_or_default();
            let beside = ink.beside(y);
            let beside = beside.get(columns.clone()).unwrap_or_default();
            let here = pixels.iter().zip(colors).zip(beside).zip(shares);
            for (column, (((&pixel, &place), &beside), share)) in here.enumerate() {
                if !beside {
                    continue;
                }
                let met = || met.at(column, row).unwrap_or(pixel);
                let color = self.colors.get(usize::from(place)).copied();
                *share = match own {
                    Some(own) if pixel.near(own, PURE) => u8::MAX,
                    // All of another color.
                    Some(_) if color.is_some_and(|other| pixel.near(other, PURE)) => 0,
                    Some(own) => {
                        let met = met();
                        unmixed(pixel, own, met, background)
                            .unwrap_or_else(|| part(pixel, own, met))
                    },
                    // A pixel of another color than the background's is the
                    // text's by how far it lies from the background toward
                    // its color, and one of the background's color by how
                    // far toward the color furthest from it nearby.
                    None if pixel.near(background, PURE) => 0,
                    None if place == self.background => {
                        u8::MAX.saturating_sub(part(pixel, background, met()))
                    },
                    None => color.map_or(0, |color| part(pixel, color, background)),
                };
            }
        }
        shares
    }

    /// Whether `layer` holds the background's color: the pixels of it
    /// that other colors close in.
    pub(super) fn is_background(&self, layer: Layer) -> bool {
        layer == Layer::Color(self.background)
    }

    pub(super) fn background(&self) -> Option<Rgb> {
        self.colors.get(usize::from(self.background)).copied()
    }

    /// The pixels of every color but that of `own` that pixels of other
    /// colors close in: what else the image shows that could be a
    /// character, such as text in another color. A color that reaches the
    /// image's edge is the scene behind the text, and none of its pixels
    /// there count, but for those that show one of the image's colors under
    /// a shade ([`Darker::shows`]): text so dark that it is the background's
    /// color to a reader.
    pub(super) fn others(&self, own: Layer) -> Ink {
        let mut inked: Vec<bool> = self
            .color
            .iter()
            .zip(&self.open)
            .map(|(&color, &open)| !open && Layer::Color(color) != own)
            .collect();
        let width = index(self.size.width).max(1);
        let foreground = self
            .colors
            .iter()
            .copied()
            .filter(|&color| Some(color) != self.background());
        for (column, behind) in self.columns_under_shade(own) {
            let inked = inked.iter_mut().skip(column).step_by(width);
            let pixels = down(&self.pixels, width, column);
            let places = down(&self.color, width, column).zip(down(&self.open, width, column));
            for (inked, (&pixel, (&color, &open))) in inked.zip(pixels.zip(places)) {
                if open && color == self.background {
                    *inked = behind.shows(foreground.clone(), pixel);
                }
            }
        }
        Ink::new(inked, self.size)
    }

    /// The columns that show darker at their top and at their bottom than
    /// most of the columns with ink of `own` do, each with what lies behind
    /// it.
    fn columns_under_shade(&self, own: Layer) -> Vec<(usize, Darker)> {
        let width = index(self.size.width).max(1);
        let last = self.pixels.len().saturating_sub(width);
        let behind = || {
            let bottom = self.pixels.iter().skip(last);
            let ends = self.pixels.iter().zip(bottom).take(width);
            ends.map(|(&top, &bottom)| [top, bottom])
        };
        let mut with_text = vec![false; width];
        for row in self.inked.chunks(width) {
            for (with_text, &layer) in with_text.iter_mut().zip(row) {
                *with_text |= Layer::Color(layer) == own;
            }
        }
        let mut lit: Vec<[Rgb; 2]> = behind()
            .zip(with_text)
            .filter(|&(_, with_text)| with_text)
            .map(|(ends, _)| ends)
            .collect();
        let lit = lit.as_flattened_mut();
        lit.sort_unstable_by_key(|&color| apart(color, BLACK));
        let Some(&lit) = lit.get(lit.len().div_euclid(2)) else {
            return Vec::new();
        };
        (0..)
            .zip(behind())
            .filter_map(|(column, ends)| Some((column, Darker::than(lit, ends)?)))
            .collect()
    }
}

/// The values in `column` of `all`, which holds rows `width` long.
fn down<T>(all: &[T], width: usize, column: usize) -> impl Iterator<Item = &T> {
    all.iter().skip(column).step_by(width)
}

/// The bit that stands for the color at `place` among those found.
fn bit(place: usize) -> u32 {
    u32::try_from(place)
        .ok()
        .and_then(|place| 1_u32.checked_shl(place))
        .unwrap_or(0)
}

/// Which colors the pixel at `at` and those that touch it have, a [`bit`]
/// to each. `placed` holds each pixel's color, in rows `width` long.
fn touching(placed: &[u8], width: usize, at: usize) -> u32 {
    let column = at.checked_rem(width).unwrap_or(0);
    let row = at.saturating_sub(column);
    let columns = column.saturating_sub(1)..column.saturating_add(2).min(width);
    [row.checked_sub(width), Some(row), row.checked_add(width)]
        .into_iter()
        .flatten()
        .filter_map(|row| {
            placed.get(row.checked_add(columns.start)?..row.checked_add(columns.end)?)
        })
        .flatten()
        .map(|&color| bit(usize::from(color)))
        .fold(0, BitOr::bitor)
}

/// Which colors have a pixel within [`MEETS`] of each pixel, a [`bit`] to
/// each. `placed` holds each pixel's color, in rows `width` long.
fn close_by(placed: &[u8], width: usize) -> Vec<u32> {
    let mut met = vec![0; placed.len()];
    // A row with [`MEETS`] places of no color on each side of it.
    let mut padded = vec![0; width.saturating_add(AROUND.saturating_sub(1))];
    let mut across = vec![0; width];
    for (y, row) in placed.chunks(width).enumerate() {
        for (bits, &color) in padded.iter_mut().skip(MEETS).zip(row) {
            *bits = bit(usize::from(color));
        }
        across.fill(0);
        for near in padded.windows(width) {
            merge(&mut across, near);
        }
        let first = y.saturating_sub(MEETS);
        let rows = y.saturating_add(MEETS + 1).saturating_sub(first);
        for met in met.chunks_mut(width).skip(first).take(rows) {
            merge(met, &across);
        }
    }
    met
}

/// What the pixels of a color are that are no blends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rest {
    /// None, or pieces of fewer than [`SPECK`] pixels.
    Specks,
    /// A piece large enough to be a character among them.
    Text,
}

/// The blends among the colors found in an image.
struct Blends {
    /// Whether each color found is the blend along an edge, all of it,
    /// and no color of its own.
    gone: Vec<bool>,
    /// Whether each pixel is a blend, though its color is one of the
    /// image's: another color's edge passes through that color.
    mixed: Vec<bool>,
}

/// Which of the colors found in an image are the blend along an edge and
/// no color of their own, and which pixels of the rest are blends, in rows
/// `width` long.
///
/// A color between two others may be the blend along their edge,
/// whichever of the three is the most common: an outline less than two
/// pixels wide has fewer pixels of its own color than of its blends. A
/// color whose other pixels are only specks is gone too, since those are
/// blends that lie apart from one of their two colors. The least common
/// color is judged first, and a color that is gone is no end of another.
fn blends_among(Palette { found, placed }: &Palette, width: usize) -> Blends {
    let mut blends = Blends {
        gone: vec![false; found.len()],
        mixed: vec![false; placed.len()],
    };
    let strokes = Strokes::of(placed, width);
    for (place, &(color, may)) in found.iter().enumerate().rev() {
        if !may {
            continue;
        }
        let (mixed, rest) = mixed(found, &blends.gone, &strokes, place, color);
        if rest == Rest::Specks && !mixed.is_empty() {
            if let Some(gone) = blends.gone.get_mut(place) {
                *gone = true;
            }
            continue;
        }
        for run in mixed {
            blends.mixed.get_mut(run).unwrap_or_default().fill(true);
        }
    }
    blends
}

/// The runs of pixels of `color`, at `place` among `found`, that are a
/// blend of two of the others that are not `gone` themselves, by where each
/// is in the image, and what the rest of the color's pixels are. A color
/// that lies between no two of the others has no blends.
///
/// A piece of the color, the pixels that touch one another, is a blend
/// when it is thin, with few pixels that have the color on every side,
/// and a quarter of its pixels have both colors close by. A stroke of
/// text in the color is no blend, and neither is a point with only the
/// background around it.
fn mixed(
    found: &[(Rgb, bool)],
    gone: &[bool],
    strokes: &Strokes<'_>,
    place: usize,
    color: Rgb,
) -> (Vec<Range<usize>>, Rest) {
    let others = || {
        found
            .iter()
            .zip(gone)
            .enumerate()
            .filter(move |&(other, (_, &gone))| other != place && !gone)
            .map(|(other, (&(color, _), _))| (other, color))
    };
    // The colors toward `end`: `end`, and each color between it and this
    // one, which is a blend nearer that end.
    let toward = |(end, end_color): (usize, Rgb)| {
        found
            .iter()
            .enumerate()
            .filter(|&(other, &(other_color, _))| {
                other == end || (other != place && between(other_color, color, end_color))
            })
            .map(|(other, _)| bit(other))
            .fold(0_u32, BitOr::bitor)
    };
    let pairs: Vec<(u32, u32)> = others()
        .enumerate()
        .flat_map(|(skip, one)| {
            others()
                .skip(skip.saturating_add(1))
                .map(move |other| (one, other))
        })
        .filter(|&((_, one), (_, other))| between(color, one, other))
        .map(|(one, other)| (toward(one), toward(other)))
        .collect();
    if pairs.is_empty() {
        return (Vec::new(), Rest::Text);
    }
    let sizes = strokes.sizes(place, &pairs);
    let (mut mixed, mut rest) = (Vec::new(), Rest::Specks);
    for (piece, run) in strokes.of_color(place) {
        let Some(size) = sizes.get(piece) else {
            continue;
        };
        let thin = size.inner.saturating_mul(THIN) < size.pixels;
        if thin && size.beside.saturating_mul(4) >= size.pixels {
            mixed.push(run);
        } else if size.pixels >= SPECK {
            rest = Rest::Text;
        }
    }
    (mixed, rest)
}

/// The pieces of each color of an image, whose pixels touch side to side or
/// corner to corner.
struct Strokes<'image> {
    /// Each pixel's color, in rows `width` long.
    placed: &'image [u8],
    width: usize,
    pieces: Pieces,
    /// Which colors lie close by each pixel ([`close_by`]).
    met: Vec<u32>,
}

/// How many pixels a piece has.
#[derive(Debug, Clone, Copy, Default)]
struct StrokeSize {
    pixels: usize,
    /// Those that have the piece's color on every side: they and their
    /// four neighbors.
    inner: usize,
    /// Those with both colors of a pair close by.
    beside: usize,
}

impl<'image> Strokes<'image> {
    fn of(placed: &'image [u8], width: usize) -> Self {
        Self {
            placed,
            width,
            pieces: Pieces::of(placed, width, Touch::Corners),
            met: close_by(placed, width),
        }
    }

    /// The runs of the color at `place`, each with its piece.
    fn of_color(&self, place: usize) -> impl Iterator<Item = (usize, Range<usize>)> {
        self.pieces.runs().filter(move |(_, run)| {
            let color = self.placed.get(run.start);
            color.is_some_and(|&color| usize::from(color) == place)
        })
    }

    /// How large each piece of the color at `place` is, where `pairs` holds
    /// the two sides of each edge the color can be the blend of, the
    /// [`bit`]s of the colors toward each.
    fn sizes(&self, place: usize, pairs: &[(u32, u32)]) -> Vec<StrokeSize> {
        let mut sizes = vec![StrokeSize::default(); self.pieces.count()];
        for (piece, run) in self.of_color(place) {
            let met = self.met.get(run.clone()).unwrap_or_default();
            let beside = |&&met: &&u32| {
                pairs
                    .iter()
                    .any(|&(one, other)| met & one != 0 && met & other != 0)
            };
            if let Some(size) = sizes.get_mut(piece) {
                size.pixels = size.pixels.saturating_add(run.len());
                size.inner = size.inner.saturating_add(self.inner(&run));
                size.beside = size
                    .beside
                    .saturating_add(met.iter().filter(beside).count());
            }
        }
        sizes
    }

    /// How many pixels of `run` have its color on every side.
    fn inner(&self, run: &Range<usize>) -> usize {
        let color = self.placed.get(run.start);
        // Those at the run's ends have another color, or the image's edge,
        // on one side.
        let (from, to) = (run.start.saturating_add(1), run.end.saturating_sub(1));
        let row = |from: Option<usize>, to: Option<usize>| {
            let row = from
                .zip(to)
                .and_then(|(from, to)| self.placed.get(from..to));
            row.unwrap_or_default().iter()
        };
        row(from.checked_sub(self.width), to.checked_sub(self.width))
            .zip(row(
                from.checked_add(self.width),
                to.checked_add(self.width),
            ))
            .filter(|&(above, below)| Some(above) == color && Some(below) == color)
            .count()
    }
}

/// Whether two colors are one color to a reader.
pub(super) fn same(one: Rgb, other: Rgb) -> bool {
    one.near(other, SAME_COLOR)
}

/// Which of the counted colors `color` is.
fn counted(color: Rgb) -> u16 {
    let kept = |channel: u8| u16::from(channel >> (u8::BITS.saturating_sub(COUNTED_BITS)));
    // Each channel has bits of its own, so the sum is the three side by
    // side.
    (kept(color.red) << (COUNTED_BITS.saturating_mul(2)))
        .saturating_add(kept(color.green) << COUNTED_BITS)
        .saturating_add(kept(color.blue))
}

fn less(color: Rgb, from: Rgb) -> [i32; 3] {
    [
        i32::from(color.red).saturating_sub(i32::from(from.red)),
        i32::from(color.green).saturating_sub(i32::from(from.green)),
        i32::from(color.blue).saturating_sub(i32::from(from.blue)),
    ]
}

fn dot(a: [i32; 3], b: [i32; 3]) -> i32 {
    a.into_iter()
        .zip(b)
        .map(|(a, b)| a.saturating_mul(b))
        .fold(0, i32::saturating_add)
}

/// How much of `pixel` is `own`, from 0 to 255, when it is a blend of
/// `own` and `met`: how far it lies from `met` toward `own`. Where `met`
/// is as good as `own`, nothing else is there, and the pixel is all `own`.
fn part(pixel: Rgb, own: Rgb, met: Rgb) -> u8 {
    let toward = less(own, met);
    let whole = dot(toward, toward);
    if whole < i32::from(TELLING).saturating_mul(i32::from(TELLING)) {
        return u8::MAX;
    }
    let part = dot(less(pixel, met), toward)
        .saturating_mul(i32::from(u8::MAX))
        .checked_div(whole)
        .unwrap_or(0);
    u8::try_from(part.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX)
}

/// The color a layer meets around each pixel of a part of an image, for the
/// pixels on its edges: of those within [`MEETS`] pixels the one furthest
/// off the line through the layer's color and the background's, where that
/// is far enough to tell three colors apart ([`unmixed`]), and otherwise the
/// one furthest from the layer's.
struct Met<'image> {
    pixels: &'image [Rgb],
    /// For each pixel of the part and of [`MEETS`] more rows above and
    /// below it, row by row, the furthest of the pixels up to [`MEETS`] left
    /// and right of it: how far off its color is, times [`PLACES`], and its
    /// place in the image. So the largest of several is the furthest of them
    /// all, the last of equals.
    furthest: Vec<u64>,
    /// How many pixels across the part is.
    across: usize,
}

impl<'image> Met<'image> {
    /// What a layer of the color `own` meets around the pixels `within` some
    /// bounds of `layers`.
    fn around(layers: &'image Layers, within: &Bounds, own: Rgb, background: Rgb) -> Self {
        let along = less(own, background);
        let whole = dot(along, along);
        // The square of a color's distance from the line, times `whole`,
        // where it tells, is more than any two colors are apart.
        let tells = telling_spread(whole);
        let far = |color: Rgb| {
            let to = less(color, background);
            let (across, away) = (dot(along, to), dot(to, to));
            let spread = spread(whole, across, away);
            if tells.is_some_and(|telling| spread >= telling) {
                spread
            } else {
                // How far the color is from `own`, squared.
                let twice = across.saturating_mul(2);
                i64::from(away.saturating_add(whole).saturating_sub(twice))
            }
        };
        let width = index(layers.size.width);
        let columns = index(within.columns.start)..index(within.columns.end);
        let left = columns.start.saturating_sub(MEETS);
        let right = columns.end.saturating_add(MEETS).min(width);
        let rows = index(within.rows.start)
            ..index(within.rows.end).saturating_add(AROUND.saturating_sub(1));
        let mut furthest = Vec::with_capacity(columns.len().saturating_mul(rows.len()));
        let mut far_of_row = Vec::new();
        for row in rows {
            // 0 stands for a pixel the image does not have: less than for
            // any it has.
            far_of_row.clear();
            far_of_row.resize(MEETS.saturating_sub(columns.start), 0);
            let start = row.checked_sub(MEETS).map(|y| y.saturating_mul(width));
            let mut place = start.map_or(usize::MAX, |start| start.saturating_add(left));
            let end = start.map_or(usize::MAX, |start| start.saturating_add(right));
            let pixels = layers.pixels.get(place..end).unwrap_or_default();
            for run in pixels.chunk_by(Rgb::eq) {
                let far = run.first().map_or(0, |&color| far(color).unsigned_abs());
                let far = far.saturating_mul(PLACES);
                let places = place..place.saturating_add(run.len());
                place = places.end;
                far_of_row.extend(places.map(|place| {
                    let place = u64::try_from(place).unwrap_or(0);
                    far.saturating_add(place)
                }));
            }
            far_of_row.resize(columns.len().saturating_add(AROUND.saturating_sub(1)), 0);
            furthest.extend(far_of_row.array_windows::<AROUND>().map(most));
        }
        Self {
            pixels: &layers.pixels,
            furthest,
            across: columns.len(),
        }
    }

    /// The color met around the pixel in `column` of `row` of the part, the
    /// last of those as far off.
    fn at(&self, column: usize, row: usize) -> Option<Rgb> {
        let above = row.saturating_mul(self.across).saturating_add(column);
        let around = self.furthest.get(above..)?.iter().step_by(self.across);
        let furthest = most(around.take(AROUND));
        let place = usize::try_from(furthest.rem_euclid(PLACES)).ok()?;
        self.pixels.get(place).copied()
    }
}

/// The largest of `numbers`, or 0 without any.
fn most<'a>(numbers: impl IntoIterator<Item = &'a u64>) -> u64 {
    numbers
        .into_iter()
        .fold(0, |most, &number| most.max(number))
}

/// How far a color lies off the line through a layer's color and the
/// background's: its distance from the line, squared, times `whole`, the
/// squared length of the line between those two. `across` is the product of
/// the ways from the background to the layer's color and to this one, and
/// `away` the squared length of the latter.
fn spread(whole: i32, across: i32, away: i32) -> i64 {
    let across = i64::from(across);
    i64::from(away)
        .saturating_mul(i64::from(whole))
        .saturating_sub(across.saturating_mul(across))
}

/// The least [`spread`] of a color that is a third beside a layer's color
/// and the background's, whose squared distance is `whole`. `None` where
/// those two are too near each other to tell a third apart.
fn telling_spread(whole: i32) -> Option<i64> {
    let telling = i32::from(TELLING).saturating_mul(i32::from(TELLING));
    (whole >= telling).then(|| i64::from(telling).saturating_mul(i64::from(whole)))
}

/// How much of `pixel` is `own`, from 0 to 255, when it is a blend of
/// `own`, `met`, and `background`: the three shares that come closest to
/// its color. `None` where `met` lies too near the line through the
/// other two to tell three colors apart.
fn unmixed(pixel: Rgb, own: Rgb, met: Rgb, background: Rgb) -> Option<u8> {
    let (own, met, pixel) = (
        less(own, background),
        less(met, background),
        less(pixel, background),
    );
    let wide = |a: [i32; 3], b: [i32; 3]| i64::from(dot(a, b));
    let (whole, across) = (dot(own, own), dot(own, met));
    let spread = spread(whole, across, dot(met, met));
    if telling_spread(whole).is_none_or(|telling| spread < telling) {
        return None;
    }
    let part = wide(own, pixel)
        .saturating_mul(wide(met, met))
        .saturating_sub(wide(met, pixel).saturating_mul(i64::from(across)))
        .saturating_mul(i64::from(u8::MAX))
        .checked_div(spread)?;
    Some(u8::try_from(part.clamp(0, i64::from(u8::MAX))).unwrap_or(u8::MAX))
}

/// Whether `color` is a blend of `one` and `other`, or a little past
/// either as the color of an edge's pixel can be: [`blend`] with
/// [`BLEND_SLACK`] past.
fn between(color: Rgb, one: Rgb, other: Rgb) -> bool {
    blend(color, one, other, BLEND_SLACK)
}

/// Whether `color` is a blend of `one` and `other`: it lies about as far
/// from `one` toward `other` in each of red, green, and blue that tells
/// the two apart, no further `past` either than that many parts of 256
/// of the way between them, and keeps what they share.
fn blend(color: Rgb, one: Rgb, other: Rgb, past: i32) -> bool {
    let channels = [
        (color.red, one.red, other.red),
        (color.green, one.green, other.green),
        (color.blue, one.blue, other.blue),
    ];
    let (mut least, mut most) = (i32::MAX, i32::MIN);
    for (color, one, other) in channels {
        if one.abs_diff(other) < TELLING {
            // A channel the two share says nothing of how far, but a
            // blend keeps it.
            if color.abs_diff(one) >= TELLING || color.abs_diff(other) >= TELLING {
                return false;
            }
            continue;
        }
        let (color, one, other) = (i32::from(color), i32::from(one), i32::from(other));
        // How far along, in parts of 256.
        let along = color
            .saturating_sub(one)
            .saturating_mul(256)
            .checked_div(other.saturating_sub(one))
            .unwrap_or(0);
        if along < past.saturating_neg() || along > past.saturating_add(256) {
            return false;
        }
        least = least.min(along);
        most = most.max(along);
    }
    most.saturating_sub(least) <= BLEND_SLACK
}

/// How far apart two colors are: the sum over red, green, and blue.
fn apart(one: Rgb, other: Rgb) -> u16 {
    [
        one.red.abs_diff(other.red),
        one.green.abs_diff(other.green),
        one.blue.abs_diff(other.blue),
    ]
    .into_iter()
    .map(u16::from)
    .sum()
}

/// The places of the outermost pixels of an image of `size`: its first and
/// last rows and columns.
fn outermost(size: Size) -> impl Iterator<Item = usize> {
    let (width, height) = (index(size.width), index(size.height));
    let last_row = height.saturating_sub(1).saturating_mul(width);
    let rows = (0..width).flat_map(move |x| [x, last_row.saturating_add(x)]);
    let columns = (0..height).flat_map(move |y| {
        let start = y.saturating_mul(width);
        [start, start.saturating_add(width.saturating_sub(1))]
    });
    rows.chain(columns)
}

/// Whether each pixel of an image reaches its outermost pixels through
/// pixels of its own `color`: up, down, left, or right. `color` holds each
/// pixel's color in rows `width` long.
fn open(width: usize, color: &[u8]) -> Vec<bool> {
    let pieces = Pieces::of(color, width, Touch::Sides);
    let open = pieces.outermost();
    pieces.pixels(|piece, _| open.get(piece) == Some(&true))
}

/// Which pixels of the `background` color are closed in by what reaches
/// the background that is open, which reaches the image's edge: the pixels
/// of other colors that touch what is open, or reach it through pixels of
/// other colors, close in the background-colored pixels they touch, and
/// those the ones they reach through their color. `color` holds each
/// pixel's color in rows `width` long.
fn closed_in(width: usize, color: &[u8], background: u8) -> Vec<bool> {
    // The pieces of the background's color and those of all others
    // together: what touches a piece of one kind is of the other.
    let is_background: Vec<bool> = color.iter().map(|&color| color == background).collect();
    let pieces = Pieces::of(&is_background, width, Touch::Sides);
    let open = pieces.outermost();
    let closing_in = pieces.and_beside(&open);
    let closed_in = pieces.and_beside(&closing_in);
    pieces.pixels(|piece, start| {
        is_background.get(start) == Some(&true)
            && open.get(piece) == Some(&false)
            && closed_in.get(piece) == Some(&true)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_most_common_colors_are_found_and_a_pixel_of_another_has_none() {
        let levels = [0, 60, 120, 180];
        let colors = levels
            .iter()
            .flat_map(|&red| levels.map(|green| (red, green)))
            .flat_map(|(red, green)| [Rgb::new(red, green, 0), Rgb::new(red, green, 200)]);
        // 26 pixels of the first color, one less of the next, and so on.
        let counts = (1..=26_usize).rev();
        let pixels: Vec<Rgb> = colors
            .zip(counts)
            .flat_map(|(color, count)| repeat_n(color, count))
            .collect();
        let width = u32::try_from(pixels.len()).unwrap();
        let palette = Palette::of(&pixels, Size::new(width, 1));
        assert_eq!(palette.found.len(), 24);
        let last: Vec<u8> = palette.placed.iter().rev().take(6).copied().collect();
        assert_eq!(last, [NO_LAYER, NO_LAYER, NO_LAYER, 23, 23, 23]);
    }

    #[test]
    fn only_what_reaches_the_open_background_closes_in_pixels_of_its_color() {
        // The background as `.` and `x`, another color as `#`: the `x` are
        // the pixels closed in.
        let closes_in = |rows: &[&str]| {
            let width = rows[0].len();
            let drawn: Vec<char> = rows.iter().flat_map(|row| row.chars()).collect();
            let color: Vec<u8> = drawn.iter().map(|&pixel| u8::from(pixel == '#')).collect();
            let closed = closed_in(width, &color, 0);
            let wanted: Vec<bool> = drawn.iter().map(|&pixel| pixel == 'x').collect();
            assert_eq!(closed, wanted, "{rows:?}");
        };
        // A `0` in the background's color with an outline: the outline in
        // its hole touches the `0` alone, and closes in nothing.
        closes_in(&[
            ".........",
            ".#######.",
            ".#xxxxx#.",
            ".#x###x#.",
            ".#x#.#x#.",
            ".#x###x#.",
            ".#xxxxx#.",
            ".#######.",
            ".........",
        ]);
        // An outline along the image's edge, and one with a gap.
        closes_in(&["####", "#xx#", "####"]);
        closes_in(&["#.##", "#..#", "####"]);
        // One pixel, which reaches no other.
        closes_in(&["###", "#x#", "###"]);
    }

    #[test]
    fn a_character_beside_the_text_counts_whole_over_darker_ground_too() {
        // Red text, and a white `0` on the right, where the ground is half
        // as light. The ground inside the `0` shows no color under a shade,
        // and counts because the `0` closes it in.
        let size = Size::new(20, 9);
        let bgra = (0..size.height)
            .flat_map(|y| (0..size.width).map(move |x| (x, y)))
            .flat_map(|(x, y)| match (x, y) {
                (2..6, 2..7) => [0, 0, 220, 255],
                (14..16, 4) => [20, 20, 20, 255],
                (12..18, 2..7) => [255; 4],
                (10.., _) => [20, 20, 20, 255],
                _ => [40, 40, 40, 255],
            })
            .collect();
        let layers = Layers::new(&Image::new(size, bgra).unwrap());
        let red = layers.all().into_iter().find(|&layer| {
            let color = layers.color(layer);
            color.is_some_and(|color| color.near(Rgb::new(220, 0, 0), PURE))
        });
        let others = layers.others(red.unwrap());
        for y in 0..size.height {
            for x in 0..size.width {
                let zero = (12..18).contains(&x) && (2..7).contains(&y);
                assert_eq!(others.at(x, y), zero, "{x}, {y}");
            }
        }
    }

    #[test]
    fn two_colors_that_differ_by_just_enough_in_a_channel_tell_how_far_a_blend_lies() {
        // Red differs by `TELLING` between the two, so a color as far past
        // one of them as a blend may lie is a blend, though it is further
        // from the other than colors that share a channel may be.
        let (one, other) = (Rgb::new(0, 0, 0), Rgb::new(TELLING, 0, 0));
        assert!(between(Rgb::new(60, 0, 0), one, other));
        assert!(!between(Rgb::new(61, 0, 0), one, other));
        // So is one as far past the other end, a quarter of the way.
        let (one, other) = (Rgb::new(100, 0, 0), Rgb::new(228, 0, 0));
        assert!(between(Rgb::new(68, 0, 0), one, other));
        assert!(!between(Rgb::new(67, 0, 0), one, other));
    }

    #[test]
    fn three_colors_just_far_enough_apart_are_told_apart() {
        // The layer's color and the one it meets are each `TELLING` from
        // the background, in different channels.
        let (own, met, background) = (
            Rgb::new(TELLING, 0, 0),
            Rgb::new(0, TELLING, 0),
            Rgb::new(0, 0, 0),
        );
        assert_eq!(unmixed(own, own, met, background), Some(u8::MAX));
        assert_eq!(unmixed(met, own, met, background), Some(0));
        // A color nearer the background than that, at 47, says nothing.
        assert_eq!(unmixed(own, Rgb::new(47, 0, 0), met, background), None);
        assert_eq!(unmixed(own, own, Rgb::new(0, 47, 0), background), None);
    }

    #[test]
    fn a_pixel_on_an_edge_is_a_layer_s_by_its_share_of_the_blend() {
        let (black, red, green) = (Rgb::new(0, 0, 0), Rgb::new(200, 0, 0), Rgb::new(0, 200, 0));
        // The shares of a row of pixels, each with its color's place, and of
        // the pixels past its end and below it.
        let shares = |row: &[(Rgb, u8)], layer: Layer| {
            let width = u32::try_from(row.len()).unwrap();
            let size = Size::new(width, 1);
            let color: Vec<u8> = row.iter().map(|&(_, place)| place).collect();
            let layers = Layers {
                size,
                pixels: row.iter().map(|&(pixel, _)| pixel).collect(),
                color: color.clone(),
                open: vec![false; row.len()],
                inked: Vec::new(),
                colors: vec![black, red, green],
                background: 0,
            };
            let ink = Ink::new(color.iter().map(|&place| place == 1).collect(), size);
            let within = Bounds {
                columns: 0..width.saturating_add(1),
                rows: 0..2,
            };
            let mut shares = layers.shares(layer, &ink, &within);
            assert!(shares.split_off(row.len()).iter().all(|&share| share == 0));
            shares
        };
        let edges = [
            (black, 0),
            (Rgb::new(50, 0, 0), 0),
            (red, 1),
            (red, 1),
            (Rgb::new(150, 0, 0), 1),
            // As good as black, so none of it is red.
            (Rgb::new(6, 0, 0), 0),
            (black, 0),
            // Too far from the red for any of it, though no pure black.
            (Rgb::new(20, 0, 0), 0),
        ];
        assert_eq!(
            shares(&edges, Layer::Color(1)),
            [0, 63, 255, 255, 191, 0, 0, 0]
        );
        assert_eq!(
            shares(&edges, Layer::Every),
            [0, 64, 255, 255, 191, 0, 0, 0]
        );
        // Half red, a quarter green, and the rest black. Between red and
        // green alone, it would be three eighths red.
        let three = [(red, 1), (Rgb::new(100, 50, 0), 1), (green, 2), (black, 0)];
        assert_eq!(shares(&three, Layer::Color(1)), [255, 127, 0, 0]);
    }

    #[test]
    fn a_piece_of_a_color_between_two_others_is_a_blend_when_thin_with_both_close_by() {
        let (black, gray, white) = (
            Rgb::new(0, 0, 0),
            Rgb::new(128, 128, 128),
            Rgb::new(255, 255, 255),
        );
        let found = [(black, false), (gray, true), (white, true)];
        // The gray pixels of `rows` that are blends, in order, and what
        // is left of the gray.
        let blends = |rows: &[&str]| {
            let placed: Vec<u8> = rows
                .iter()
                .flat_map(|row| row.bytes())
                .map(|cell| match cell {
                    b'b' => 0,
                    b'g' => 1,
                    _ => 2,
                })
                .collect();
            let width = rows.first().map_or(0, |row| row.len());
            let strokes = Strokes::of(&placed, width);
            let (blends, rest) = mixed(&found, &[false; 3], &strokes, 1, gray);
            (blends.into_iter().flatten().collect(), rest)
        };
        // A line a pixel wide between white and black is the edge's blend.
        let line = ["wwwwwwww", "gggggggg", "bbbbbbbb"];
        assert_eq!(blends(&line), ((8..16).collect(), Rest::Specks));
        // So is one with both colors within two pixels of a quarter of it.
        let quarter = ["wwwwwwww", "ggggwbww", "wwwwwwww"];
        assert_eq!(blends(&quarter), ((8..12).collect(), Rest::Specks));
        // Eight pixels with one that has gray on every side are no
        // thinner than a stroke, and stay.
        let cross = ["wwwgwwww", "wggggggw", "bbbgbbbb"];
        assert_eq!(blends(&cross), (Vec::new(), Rest::Text));
        // A pixel with white around it and no black is no blend of the
        // two, and too small to be text.
        let alone = ["wwwww", "wwwww", "wwgww", "wwwww", "wwwww"];
        assert_eq!(blends(&alone), (Vec::new(), Rest::Specks));
    }

    #[test]
    fn a_blend_of_two_colors_just_far_enough_apart_is_shared_between_them() {
        let (own, met) = (Rgb::new(TELLING, 0, 0), Rgb::new(0, 0, 0));
        assert_eq!(part(own, own, met), u8::MAX);
        assert_eq!(part(met, own, met), 0);
        // Colors nearer than that, at 47, are one, and the pixel is all
        // the layer's.
        assert_eq!(part(met, Rgb::new(47, 0, 0), met), u8::MAX);
    }
}
