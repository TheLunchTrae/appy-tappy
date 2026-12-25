//! What the value and automation editors show under a live reading while
//! debug details show: how long the check took, how old the frame was, and
//! the scores behind its reading.
//!
//! Working the scores out costs more than a read, such as scoring each
//! character against every learned glyph, so the runtime never does. Each
//! comes from the calculation its check decides with, so the scores and the
//! reading always agree.

use std::hint;
use std::time::{Duration, Instant};

use appytappy_config::signal::Value;
use appytappy_sources::screen::check::{Check, CheckError, average};
use appytappy_sources::screen::digits::{CharacterScore, GlyphScore};
use appytappy_sources::screen::{Image, Rgb};
use serde::Serialize;

/// A live reading's debug details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadingDetails {
    /// How long the check took to read the region, in microseconds.
    #[cfg_attr(test, ts(type = "number"))]
    pub(crate) took_us: u64,
    /// How long ago the frame it read arrived, in milliseconds.
    #[cfg_attr(test, ts(type = "number"))]
    pub(crate) frame_age_ms: u64,
    /// The check's scores, or `None` when the region has none.
    pub(crate) workings: Option<WorkingsView>,
    /// Why the check could not read the region or compare its pixels.
    pub(crate) problem: Option<String>,
}

/// How a check came to its reading of one region.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum WorkingsView {
    /// Each character's closest glyphs, left to right.
    Number {
        /// The characters.
        characters: Vec<CharacterView>,
    },
    /// The bar's pixels near either color, and those nearer the filled one.
    #[serde(rename_all = "camelCase")]
    BarFill {
        /// The pixels nearer the filled color.
        #[cfg_attr(test, ts(type = "number"))]
        filled: u64,
        /// The pixels near either color.
        #[cfg_attr(test, ts(type = "number"))]
        counted: u64,
    },
    /// The region's average color, the color looked for, and the tolerance.
    Color {
        /// The region's average color.
        average: ReadingColor,
        /// The color the check looks for.
        color: ReadingColor,
        /// How far each of red, green, and blue may be.
        tolerance: u8,
    },
    /// Each state's distance from the region.
    State {
        /// The states, in the check's order.
        states: Vec<StateView>,
    },
}

/// A character's closest glyph and the closest of another character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CharacterView {
    /// The closest glyph, if the reference has any.
    pub(crate) best: Option<GlyphView>,
    /// The closest glyph of another character, if the reference has one.
    pub(crate) runner_up: Option<GlyphView>,
    /// Whether the value leaves the character out, so it reads as text and
    /// not as a part of the number.
    pub(crate) left_out: bool,
}

/// How close a character is to one glyph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GlyphView {
    /// The glyph's character.
    pub(crate) character: String,
    /// How far the character's shape is from the glyph's, from 0 for the
    /// same shape to 1000.
    pub(crate) distance: u16,
    /// Whether the character is close enough to read as this glyph.
    pub(crate) matches: bool,
}

/// A color's red, green, and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ReadingColor {
    /// Red.
    pub(crate) red: u8,
    /// Green.
    pub(crate) green: u8,
    /// Blue.
    pub(crate) blue: u8,
}

/// How far the region is from one state's picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct StateView {
    /// The state's name.
    pub(crate) name: String,
    /// The summed difference of the compared channels.
    #[cfg_attr(test, ts(type = "number"))]
    pub(crate) total: u64,
    /// How many channels were compared.
    #[cfg_attr(test, ts(type = "number"))]
    pub(crate) channels: u64,
    /// The largest average difference that shows the state.
    pub(crate) tolerance: u8,
    /// Whether the region is within the tolerance. The read is the closest
    /// state that is.
    pub(crate) within: bool,
    /// Whether the read took this state.
    pub(crate) read: bool,
}

/// The details of `check` reading `region`, a crop of a frame that arrived
/// `frame_age` ago. The read is timed on its own, so the time is what the
/// runtime's read of the region takes, without the scores.
pub(crate) fn details(check: &Check, region: &Image, frame_age: Duration) -> ReadingDetails {
    let started = Instant::now();
    // Kept from being optimized away, so the time is a whole read's.
    let read = hint::black_box(check.read(region));
    let took = started.elapsed();
    let (workings, problem) = match WorkingsView::of(check, region) {
        Ok(mut view) => {
            if let (WorkingsView::State { states }, Ok(Value::State(name))) = (&mut view, &read)
                && let Some(state) = states.iter_mut().find(|state| state.name == name.as_str())
            {
                state.read = true;
            }
            (Some(view), read.err().map(|error| error.to_string()))
        },
        Err(error) => (None, Some(error.to_string())),
    };
    ReadingDetails {
        took_us: u64::try_from(took.as_micros()).unwrap_or(u64::MAX),
        frame_age_ms: u64::try_from(frame_age.as_millis()).unwrap_or(u64::MAX),
        workings,
        problem,
    }
}

impl WorkingsView {
    /// How `check` reads `region`: the scores behind [`Check::read`], with no
    /// state marked as read yet.
    ///
    /// # Errors
    ///
    /// Returns the [`CheckError`] a read would, apart from a number with no
    /// digits or an unknown character, whose scores still show why, and a
    /// bar with no pixel near either color, which shows as none counted.
    fn of(check: &Check, region: &Image) -> Result<Self, CheckError> {
        Ok(match check {
            Check::Number { reader, .. } => {
                let characters = reader.explain(region).map_err(CheckError::Number)?;
                Self::Number {
                    characters: characters.into_iter().map(CharacterView::from).collect(),
                }
            },
            Check::BarFill(bar) => {
                let (filled, counted) = bar.count(region);
                Self::BarFill { filled, counted }
            },
            Check::Color(color) => Self::Color {
                average: average(region).into(),
                color: color.color.into(),
                tolerance: color.tolerance,
            },
            Check::State(check) => {
                let states = check.states.iter().map(|(name, picture)| {
                    let difference = picture.difference(region)?;
                    Ok(StateView {
                        name: name.as_str().to_owned(),
                        total: difference.total,
                        channels: difference.channels,
                        tolerance: picture.tolerance,
                        within: difference.within(picture.tolerance),
                        read: false,
                    })
                });
                Self::State {
                    states: states.collect::<Result<_, _>>()?,
                }
            },
        })
    }
}

impl From<CharacterScore> for CharacterView {
    fn from(score: CharacterScore) -> Self {
        Self {
            best: score.best.map(GlyphView::from),
            runner_up: score.runner_up.map(GlyphView::from),
            left_out: score.left_out,
        }
    }
}

impl From<GlyphScore> for GlyphView {
    fn from(score: GlyphScore) -> Self {
        Self {
            character: score.character.to_string(),
            distance: score.distance,
            matches: score.matches(),
        }
    }
}

impl From<Rgb> for ReadingColor {
    fn from(color: Rgb) -> Self {
        Self {
            red: color.red,
            green: color.green,
            blue: color.blue,
        }
    }
}

#[cfg(test)]
mod tests {
    use appytappy_config::signal::StateName;
    use appytappy_sources::screen::Size;
    use appytappy_sources::screen::check::{BarFill, ColorMatch, ImageMatch, StateMatch};

    use super::*;

    /// A row of pixels, white for `#` and black for `.`.
    fn row(cells: &str) -> Image {
        let bgra = cells
            .chars()
            .flat_map(|cell| {
                let value = if cell == '#' { 255 } else { 0 };
                [value, value, value, 255]
            })
            .collect();
        let size = Size {
            width: u32::try_from(cells.len()).expect("fits"),
            height: 1,
        };
        Image::new(size, bgra).expect("matching length")
    }

    /// A state check of `states`, each a name and its picture, all with
    /// `tolerance`.
    fn states(states: &[(&str, &str)], tolerance: u8) -> Check {
        Check::State(StateMatch::new(
            states
                .iter()
                .map(|(name, picture)| {
                    (
                        StateName::new(name).expect("a name"),
                        ImageMatch::new(row(picture), None, tolerance).expect("a picture"),
                    )
                })
                .collect(),
        ))
    }

    /// The names of the states `details` marks as read.
    fn read(details: &ReadingDetails) -> Vec<String> {
        let Some(WorkingsView::State { states }) = &details.workings else {
            panic!("state workings: {details:?}");
        };
        states
            .iter()
            .filter(|state| state.read)
            .map(|state| state.name.clone())
            .collect()
    }

    #[test]
    fn the_state_marked_read_is_the_one_the_read_takes() {
        let age = Duration::from_millis(12);
        let check = states(&[("On", "##"), ("Half", "#."), ("Off", "..")], 255);
        let details = details(&check, &row("##"), age);
        assert_eq!(read(&details), ["On"]);
        assert_eq!(details.frame_age_ms, 12);
        assert_eq!(details.problem, None);
        assert_eq!(read(&super::details(&check, &row("#."), age)), ["Half"]);
        // None within its tolerance: the read takes no state of the check.
        let strict = states(&[("On", "##"), ("Off", "..")], 0);
        assert_eq!(
            read(&super::details(&strict, &row("#."), age)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_check_shows_what_its_reading_comes_from() {
        let gray = |light: u8| Rgb::new(light, light, light);
        let bar = Check::BarFill(BarFill::new(gray(255), gray(0)).expect("two colors"));
        assert_eq!(
            WorkingsView::of(&bar, &row("###.")),
            Ok(WorkingsView::BarFill {
                filled: 3,
                counted: 4
            })
        );
        let color = Check::Color(ColorMatch {
            color: gray(255),
            tolerance: 3,
        });
        assert_eq!(
            WorkingsView::of(&color, &row("##..")),
            Ok(WorkingsView::Color {
                average: gray(127).into(),
                color: gray(255).into(),
                tolerance: 3
            })
        );
        let state = |name: &str, total, within| StateView {
            name: name.to_owned(),
            total,
            channels: 6,
            tolerance: 10,
            within,
            read: false,
        };
        assert_eq!(
            WorkingsView::of(&states(&[("On", "##"), ("Off", "..")], 10), &row("##")),
            Ok(WorkingsView::State {
                states: vec![state("On", 0, true), state("Off", 1530, false)]
            })
        );
    }

    #[test]
    fn a_region_the_check_cannot_compare_says_why() {
        let check = states(&[("On", "##")], 255);
        let details = details(&check, &row("###"), Duration::ZERO);
        assert_eq!(details.workings, None);
        assert!(details.problem.is_some());
    }

    #[test]
    fn a_failed_number_keeps_its_reason_beside_its_character_scores() {
        // Each picture has a pixel of background all around its rows.
        let image = |rows: &[&str]| {
            let width = rows[0].len().checked_add(2).unwrap();
            let size = Size {
                width: u32::try_from(width).unwrap(),
                height: u32::try_from(rows.len().checked_add(2).unwrap()).unwrap(),
            };
            let blank = ".".repeat(width);
            let framed: Vec<String> = std::iter::once(blank.clone())
                .chain(rows.iter().map(|row| format!(".{row}.")))
                .chain(std::iter::once(blank))
                .collect();
            Image::new(size, row(&framed.concat()).pixels().as_flattened().to_vec()).unwrap()
        };
        let mut reader = appytappy_sources::screen::digits::DigitReader::new();
        reader.learn(&image(&["#", "#", "#"]), "1").unwrap();
        reader.learn(&image(&["#.#", ".#.", "#.#"]), "%").unwrap();
        reader
            .learn(&image(&["#.....", "#.###.", "#....."]), "1-")
            .unwrap();
        let check = Check::Number {
            reader: reader.clone(),
            whole: false,
        };
        let digits_only = Check::Number {
            reader: reader.reading(Some("1")).unwrap(),
            whole: false,
        };
        for (check, rows) in [
            (&check, ["###", "###", "###"].as_slice()),
            (&check, ["#.#", ".#.", "#.#"].as_slice()),
            (&digits_only, ["....#", "###.#", "....#"].as_slice()),
        ] {
            let image = image(rows);
            let error = check.read(&image).expect_err("the number cannot be read");
            let details = details(check, &image, Duration::ZERO);
            assert_eq!(details.problem, Some(error.to_string()));
            assert!(matches!(
                details.workings,
                Some(WorkingsView::Number { .. })
            ));
        }
        let read = details(&check, &image(&["#.#.#", "#..#.", "#.#.#"]), Duration::ZERO);
        assert_eq!(read.problem, None, "a learned percent ends a valid number");
        assert!(matches!(read.workings, Some(WorkingsView::Number { .. })));
    }
}
