//! Text drawn for tests the way a game draws a counter: bold strokes with
//! an outline on a colored background, anti-aliased, at any size and at any
//! fraction of a pixel, in any [`Colors`].
//!
//! The same character then lands on the pixel grid a little differently
//! each time, as it does in an application that scales its interface or
//! centers a number whose width changes. The strokes are made up here, so
//! the tests carry no application's font.
//!
//! [`paint`] draws from rows of cells instead, for a test about single pixels.

use crate::screen::{Image, Size};

/// Sub-samples along each side of a pixel: its color is the mean of
/// `SAMPLES` by `SAMPLES` points.
const SAMPLES: u32 = 4;

/// Half a stroke's width, in digit heights: a bold font.
const STROKE: f64 = 0.09;

/// The outline's width, in digit heights.
const OUTLINE: f64 = 0.05;

/// The space between two characters' outlines, in digit heights, unless a
/// [`Pen`] says otherwise.
const GAP: f64 = 0.12;

/// A color's blue, green, and red.
pub(crate) type Bgr = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Colors {
    pub(crate) ink: Bgr,
    pub(crate) outline: Bgr,
    pub(crate) background: Bgr,
}

impl Colors {
    /// White text with a black outline on orange.
    pub(crate) const PLAIN: Self = Self {
        ink: [255, 255, 255],
        outline: [0, 0, 0],
        background: [60, 120, 200],
    };
}

/// A stroke's center line, from one point to another. In a glyph the
/// points are in digit heights, across from the glyph's left and down from
/// the digits' top, so a digit spans 0 to 1 down; on a canvas they are in
/// pixels.
type Stroke = [(f64, f64); 2];

/// How a `%` is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Percent {
    /// Its slash runs under one ring and over the other, so the three
    /// share columns and read as one character.
    Joined,
    /// Its rings stand clear of its slash, with blank columns between the
    /// three marks.
    Apart,
}

/// Where and how large text is drawn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pen {
    /// The digits' height in pixels, between the center lines of their top
    /// and bottom strokes.
    pub(crate) height: f64,
    /// Where the first character's center lines start: pixels across and
    /// down the canvas, fractions included.
    pub(crate) at: (f64, f64),
    /// How each `%` is drawn.
    pub(crate) percent: Percent,
    pub(crate) colors: Colors,
    /// The space between two characters' outlines, in digit heights. Below
    /// zero the outlines run into each other, as they do in a game that
    /// sets its characters tight.
    pub(crate) gap: f64,
}

impl Pen {
    /// A pen for digits `height` pixels tall that starts `across` pixels
    /// from the canvas's left, with room for the outline above.
    pub(crate) fn new(height: f64, across: f64) -> Self {
        Self {
            height,
            at: (across, height * 0.25),
            percent: Percent::Joined,
            colors: Colors::PLAIN,
            gap: GAP,
        }
    }
}

/// The strokes that join `points` in order, back to the first when
/// `closed`.
fn strokes(points: &[(f64, f64)], closed: bool) -> Vec<Stroke> {
    let mut all: Vec<Stroke> = points.windows(2).map(|pair| [pair[0], pair[1]]).collect();
    if closed && let (Some(&last), Some(&first)) = (points.last(), points.first()) {
        all.push([last, first]);
    }
    all
}

/// A twelve-sided ring around (`across`, `down`).
fn ring(across: f64, down: f64, radius: f64) -> Vec<Stroke> {
    let points: Vec<(f64, f64)> = (0..12_u8)
        .map(|corner| {
            let angle = std::f64::consts::TAU * f64::from(corner) / 12.0;
            (
                radius.mul_add(angle.cos(), across),
                radius.mul_add(angle.sin(), down),
            )
        })
        .collect();
    strokes(&points, true)
}

const SIX: [(f64, f64); 12] = [
    (0.55, 0.05),
    (0.3, 0.0),
    (0.1, 0.15),
    (0.0, 0.5),
    (0.0, 0.8),
    (0.15, 1.0),
    (0.45, 1.0),
    (0.6, 0.8),
    (0.6, 0.6),
    (0.45, 0.45),
    (0.15, 0.45),
    (0.0, 0.6),
];

/// The strokes of `character` and the width of their center lines, in digit
/// heights.
fn glyph(character: char, percent: Percent) -> (Vec<Stroke>, f64) {
    match character {
        '0' => (
            strokes(
                &[
                    (0.15, 0.0),
                    (0.45, 0.0),
                    (0.6, 0.2),
                    (0.6, 0.8),
                    (0.45, 1.0),
                    (0.15, 1.0),
                    (0.0, 0.8),
                    (0.0, 0.2),
                ],
                true,
            ),
            0.6,
        ),
        '1' => (strokes(&[(0.0, 0.25), (0.2, 0.0), (0.2, 1.0)], false), 0.2),
        '2' => (
            strokes(
                &[
                    (0.0, 0.2),
                    (0.15, 0.0),
                    (0.45, 0.0),
                    (0.6, 0.2),
                    (0.6, 0.4),
                    (0.0, 1.0),
                    (0.6, 1.0),
                ],
                false,
            ),
            0.6,
        ),
        '3' => (
            strokes(
                &[
                    (0.0, 0.1),
                    (0.2, 0.0),
                    (0.45, 0.0),
                    (0.6, 0.15),
                    (0.6, 0.35),
                    (0.4, 0.5),
                    (0.6, 0.65),
                    (0.6, 0.85),
                    (0.45, 1.0),
                    (0.2, 1.0),
                    (0.0, 0.9),
                ],
                false,
            ),
            0.6,
        ),
        '4' => (
            strokes(&[(0.45, 1.0), (0.45, 0.0), (0.0, 0.7), (0.6, 0.7)], false),
            0.6,
        ),
        '5' => (
            strokes(
                &[
                    (0.6, 0.0),
                    (0.05, 0.0),
                    (0.0, 0.45),
                    (0.4, 0.4),
                    (0.6, 0.55),
                    (0.6, 0.85),
                    (0.45, 1.0),
                    (0.15, 1.0),
                    (0.0, 0.9),
                ],
                false,
            ),
            0.6,
        ),
        '6' => (strokes(&SIX, false), 0.6),
        '7' => (strokes(&[(0.0, 0.0), (0.6, 0.0), (0.25, 1.0)], false), 0.6),
        '8' => {
            let mut all = strokes(
                &[
                    (0.15, 0.0),
                    (0.45, 0.0),
                    (0.55, 0.12),
                    (0.55, 0.33),
                    (0.45, 0.45),
                    (0.15, 0.45),
                    (0.05, 0.33),
                    (0.05, 0.12),
                ],
                true,
            );
            all.extend(strokes(
                &[
                    (0.15, 0.45),
                    (0.45, 0.45),
                    (0.6, 0.6),
                    (0.6, 0.85),
                    (0.45, 1.0),
                    (0.15, 1.0),
                    (0.0, 0.85),
                    (0.0, 0.6),
                ],
                true,
            ));
            (all, 0.6)
        },
        // A 6 turned upside down.
        '9' => {
            let turned: Vec<(f64, f64)> = SIX
                .iter()
                .map(|&(across, down)| (0.6 - across, 1.0 - down))
                .collect();
            (strokes(&turned, false), 0.6)
        },
        '.' => (vec![[(0.0, 0.97), (0.0, 0.97)]], 0.0),
        ',' => (vec![[(0.08, 0.97), (0.0, 1.2)]], 0.08),
        '-' => (vec![[(0.0, 0.55), (0.3, 0.55)]], 0.3),
        '%' => match percent {
            Percent::Joined => {
                let mut all = ring(0.16, 0.2, 0.16);
                all.extend(ring(0.74, 0.8, 0.16));
                all.push([(0.15, 1.0), (0.75, 0.0)]);
                (all, 0.9)
            },
            Percent::Apart => {
                let mut all = ring(0.16, 0.2, 0.16);
                all.extend(ring(1.24, 0.8, 0.16));
                all.push([(0.62, 1.0), (0.78, 0.0)]);
                (all, 1.4)
            },
        },
        other => panic!("no glyph for {other:?}"),
    }
}

/// How far (`across`, `down`) is from `stroke`'s center line.
fn distance([(left, top), (right, bottom)]: Stroke, across: f64, down: f64) -> f64 {
    let (run, fall) = (right - left, bottom - top);
    let length = run.hypot(fall).powi(2);
    let along = if length == 0.0 {
        0.0
    } else {
        ((across - left).mul_add(run, (down - top) * fall) / length).clamp(0.0, 1.0)
    };
    (across - along.mul_add(run, left)).hypot(down - along.mul_add(fall, top))
}

/// `text` drawn with `pen` on a `canvas`, which must be large enough: what
/// falls outside it is cut off.
pub(crate) fn draw(text: &str, pen: Pen, canvas: Size) -> Image {
    let reach = (STROKE + OUTLINE) * pen.height;
    let mut placed: Vec<Stroke> = Vec::new();
    let (mut across, down) = pen.at;
    for character in text.chars() {
        let (all, width) = glyph(character, pen.percent);
        placed.extend(all.into_iter().map(|stroke| {
            stroke.map(|(x, y)| (x.mul_add(pen.height, across), y.mul_add(pen.height, down)))
        }));
        let advance = 2.0_f64.mul_add(STROKE + OUTLINE, width) + pen.gap;
        across = advance.mul_add(pen.height, across);
    }
    let mut bgra = Vec::new();
    for row in 0..canvas.height {
        for column in 0..canvas.width {
            let (left, top) = (f64::from(column), f64::from(row));
            // Only the strokes near the pixel can color it.
            let near: Vec<Stroke> = placed
                .iter()
                .filter(|[(x0, y0), (x1, y1)]| {
                    left + 1.0 >= x0.min(*x1) - reach
                        && left <= x0.max(*x1) + reach
                        && top + 1.0 >= y0.min(*y1) - reach
                        && top <= y0.max(*y1) + reach
                })
                .copied()
                .collect();
            bgra.extend(if near.is_empty() {
                pen.colors.background
            } else {
                pixel(&near, (left, top), pen.height, pen.colors)
            });
            bgra.push(u8::MAX);
        }
    }
    Image::new(canvas, bgra).expect("a pixel for each of the canvas's")
}

/// The blue, green, and red of the pixel whose corner is (`left`, `top`):
/// the mean of its sub-samples, each ink within a stroke, the outline's
/// color within the outline around it, and background elsewhere.
fn pixel(near: &[Stroke], (left, top): (f64, f64), height: f64, colors: Colors) -> Bgr {
    let (mut sum, mut samples) = ([0_u32; 3], 0_u32);
    let offset = |index: u32| (f64::from(index) + 0.5) / f64::from(SAMPLES);
    for row in 0..SAMPLES {
        for column in 0..SAMPLES {
            let (across, down) = (left + offset(column), top + offset(row));
            let nearest = near
                .iter()
                .map(|&stroke| distance(stroke, across, down))
                .fold(f64::INFINITY, f64::min);
            let color = if nearest <= STROKE * height {
                colors.ink
            } else if nearest <= (STROKE + OUTLINE) * height {
                colors.outline
            } else {
                colors.background
            };
            for (sum, channel) in sum.iter_mut().zip(color) {
                *sum = sum.saturating_add(u32::from(channel));
            }
            samples = samples.saturating_add(1);
        }
    }
    sum.map(|sum| {
        sum.checked_div(samples)
            .and_then(|mean| u8::try_from(mean).ok())
            .expect("a mean of bytes")
    })
}

/// The picture of `rows` whose cells have the colors `palette` gives them.
pub(crate) fn paint(rows: &[impl AsRef<str>], palette: impl Fn(char) -> Bgr) -> Image {
    let size = Size {
        width: u32::try_from(rows[0].as_ref().len()).unwrap(),
        height: u32::try_from(rows.len()).unwrap(),
    };
    let bgra = rows
        .iter()
        .flat_map(|row| row.as_ref().chars())
        .flat_map(|cell| {
            let [blue, green, red] = palette(cell);
            [blue, green, red, 255]
        })
        .collect();
    Image::new(size, bgra).unwrap()
}

/// `rows` with a blank cell on every side: a reader takes none of an image's
/// outermost pixels for ink.
pub(crate) fn margined(rows: &[impl AsRef<str>]) -> Vec<String> {
    let mut all: Vec<String> = rows
        .iter()
        .map(|row| format!(".{}.", row.as_ref()))
        .collect();
    let blank = ".".repeat(all[0].len());
    all.insert(0, blank.clone());
    all.push(blank);
    all
}

/// Draws `rows` of `#` in `ink` and `.` in `paper`, with a margin of `paper`
/// a pixel wide around them.
pub(crate) fn draw_in(rows: &[impl AsRef<str>], ink: Bgr, paper: Bgr) -> Image {
    paint(
        &margined(rows),
        |cell| if cell == '#' { ink } else { paper },
    )
}
