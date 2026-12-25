//! A saved value's check, rebuilt from its application's file.
//!
//! The setup app saves a value as plain data: the window size it was drawn
//! at, its region, and its check, which names a picture or a reference, then
//! the side of the window it is pinned to and any fixes, each the value
//! drawn again at another size. A reference is the characters of a font,
//! learned from its own pictures. The runtime turns that back into a
//! [`SavedValue`] here, which says where and how the value reads at each
//! window size. Anything else that reads a saved value should too, so a
//! value reads the same wherever it is read.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io;
use std::sync::Arc;

use appytappy_config::app_file::{
    CheckDef, CheckDefError, FixDef, MAX_FIXES, PinDef, ReferenceDef, RegionDef, ScreenDef,
    SizeChangesDef, SizeDef, StateDef, is_label_character,
};
use appytappy_config::signal::StateName;

use super::check::{BarFill, Check, ColorMatch, ImageMatch, StateMatch};
use super::digits::{self, DigitReader, LearnError};
use super::scale::scaled;
use super::{EmptyRegion, Image, ImageError, Region, Size};

mod kept;

use kept::Kept;

/// A saved value's first drawing: the window size it was drawn at, its
/// region, and its check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedCheck {
    /// The window's size when the region was drawn. The region means
    /// something only at this size, or scaled from it.
    pub window_size: Size,
    /// The region of the window's content the check reads.
    pub region: Region,
    /// The check.
    pub check: Check,
}

/// A saved value drawn again at another window size, which it reads there
/// exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedFix {
    /// The window's size when it was drawn.
    pub window_size: Size,
    /// The region at that size.
    pub region: Region,
    /// Its own check: its state pictures, or the reference learned at this
    /// size. `None` reads with the first drawing's check.
    pub check: Option<Check>,
}

/// A saved value, ready to read at each window size it reads at.
///
/// [`SavedValue::at`] resolves a window size: the drawing made at that
/// size exactly, the first or a fix; else, while its application's window
/// changes size often, the first drawing scaled to it with
/// [`scaled`]; else nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedValue {
    /// Its first drawing, which other sizes scale from.
    pub drawn: SavedCheck,
    /// Its fixes, each at a window size of its own.
    pub fixes: Vec<SavedFix>,
    /// The side of the window its region stays at as the window changes
    /// size.
    pub pin: PinDef,
    /// Whether it reads at window sizes it was not drawn at.
    pub size_changes: SizeChangesDef,
}

/// Where and with what a value reads at one window size, from
/// [`SavedValue::at`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtSize {
    /// The region of the window's content its check is given: the value's
    /// region, and for a number the pixels around it that its reader's rule
    /// reads it from ([`digits::reads`]).
    pub region: Region,
    /// Which check reads it.
    check: Drawing,
}

/// The check a value reads with at one size.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Drawing {
    /// The first drawing's.
    First,
    /// The fix at this position's own.
    Fix(usize),
    /// The first drawing's state check with its pictures redrawn at the
    /// region's scaled size. Every copy of the drawing shares them.
    Resized(Arc<Check>),
}

/// Why a value does not read at a window size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// Its application's window changes size rarely, and it has no drawing
    /// at this size.
    NotDrawn,
    /// Scaled to this size, its region is empty or reaches outside the
    /// window.
    Outside,
    /// Scaled to this size, its state pictures leave no pixel to compare.
    TooSmall,
}

impl fmt::Display for Unread {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotDrawn => "it is read only at the window sizes it was drawn at",
            Self::Outside => "scaled to this window size, its region reaches outside the window",
            Self::TooSmall => "scaled to this window size, its states leave no pixel to compare",
        })
    }
}

impl SavedValue {
    /// Where it reads on a window of the size it was first drawn at, where
    /// it always reads.
    #[must_use]
    pub fn first(&self) -> AtSize {
        self.reading(self.drawn.region, self.drawn.window_size, Drawing::First)
    }

    /// Where `check` reads `region` of a window of `size`: a number's
    /// reader is given the region and the pixels around it
    /// ([`digits::reads`]).
    fn reading(&self, region: Region, size: Size, check: Drawing) -> AtSize {
        let mut at = AtSize { region, check };
        if matches!(self.check(&at), Check::Number { .. }) {
            at.region = digits::reads(region, size);
        }
        at
    }

    /// Where and with what it reads on a window of `size`: the drawing made
    /// at that size, the first or a fix; else, while its application's
    /// window changes size often, the first drawing scaled to it, with a
    /// state check's pictures redrawn at the scaled region's size. Each call
    /// redraws them, so a caller resolves each size once.
    ///
    /// # Errors
    ///
    /// Returns why it does not read at that size.
    pub fn at(&self, size: Size) -> Result<AtSize, Unread> {
        if size == self.drawn.window_size {
            return Ok(self.first());
        }
        if let Some((position, fix)) = self
            .fixes
            .iter()
            .enumerate()
            .find(|(_, fix)| fix.window_size == size)
        {
            return Ok(self.reading(fix.region, size, Drawing::Fix(position)));
        }
        let region = match self.size_changes {
            SizeChangesDef::Rarely => return Err(Unread::NotDrawn),
            SizeChangesDef::Often => {
                scaled(self.drawn.region, self.drawn.window_size, size, self.pin)
                    .ok_or(Unread::Outside)?
            },
        };
        let check = match &self.drawn.check {
            Check::State(states) if region.size() != self.drawn.region.size() => {
                let resized = states.resized(region.size()).ok_or(Unread::TooSmall)?;
                Drawing::Resized(Arc::new(Check::State(resized)))
            },
            Check::Number { .. } | Check::BarFill(_) | Check::Color(_) | Check::State(_) => {
                Drawing::First
            },
        };
        Ok(self.reading(region, size, check))
    }

    /// The check that reads it where `at` says.
    #[must_use]
    pub fn check<'value>(&'value self, at: &'value AtSize) -> &'value Check {
        match &at.check {
            Drawing::First => &self.drawn.check,
            Drawing::Fix(position) => self
                .fixes
                .get(*position)
                .and_then(|fix| fix.check.as_ref())
                .unwrap_or(&self.drawn.check),
            Drawing::Resized(check) => check,
        }
    }

    /// Every window size it was drawn at, the first drawing's first.
    pub fn drawn_sizes(&self) -> impl Iterator<Item = Size> {
        std::iter::once(self.drawn.window_size).chain(self.fixes.iter().map(|fix| fix.window_size))
    }
}

/// What one load of an application learned from its pictures, for the next
/// load of it, which learns only from pictures that changed.
///
/// Everything is found by what it was made from, the pictures' own bytes
/// and their labels, and never by a file's name or date. What a value adds
/// to it, such as the characters it reads, is worked out in each load.
#[derive(Debug, Default)]
pub struct LearnedPictures {
    /// The reader after each picture of a reference, by the digest of that
    /// picture and those before it with their labels. So a picture added,
    /// changed or broken leaves what the ones before it taught.
    readers: Kept<Arc<DigitReader>>,
    /// Each state's picture, by the digest of its bytes and of the size and
    /// the tolerance it is compared with.
    states: Kept<ImageMatch>,
}

impl LearnedPictures {
    /// What [`reader`] returns.
    fn reader(
        &mut self,
        reference: &ReferenceDef,
        mut picture: impl FnMut(&str) -> io::Result<Vec<u8>>,
    ) -> Result<DigitReader, SavedError> {
        let mut reader = Arc::<DigitReader>::default();
        let mut lessons = DefaultHasher::new();
        for sample in &reference.samples {
            let bytes = read(&sample.image, &mut picture)?;
            (&sample.text, &bytes).hash(&mut lessons);
            reader = self.readers.get_or_make(lessons.finish(), || {
                let image = Image::decode_png(&bytes).map_err(|source| SavedError::Picture {
                    name: sample.image.clone(),
                    source,
                })?;
                let mut learning = DigitReader::clone(&reader);
                learning
                    .learn(&image, &sample.text)
                    .map_err(|source| SavedError::Learn {
                        name: sample.image.clone(),
                        source,
                    })?;
                Ok(Arc::new(learning))
            })?;
        }
        Ok(Arc::unwrap_or_clone(reader))
    }

    /// A state's picture `name`, which must be `size`, compared within
    /// `tolerance` and only where its mask, its transparent pixels, keeps
    /// pixels.
    fn state(
        &mut self,
        name: &str,
        size: Size,
        tolerance: u8,
        picture: &mut impl FnMut(&str) -> io::Result<Vec<u8>>,
    ) -> Result<ImageMatch, SavedError> {
        let bytes = read(name, picture)?;
        let mut hasher = DefaultHasher::new();
        (size.width, size.height, tolerance, &bytes).hash(&mut hasher);
        self.states.get_or_make(hasher.finish(), || {
            let unreadable = |source| SavedError::Picture {
                name: name.to_owned(),
                source,
            };
            let (saved, mask) = Image::decode_png_masked(&bytes).map_err(unreadable)?;
            if saved.size() != size {
                return Err(SavedError::PictureSize {
                    name: name.to_owned(),
                    found: saved.size(),
                    expected: size,
                });
            }
            // The mask came from the same file, so its size always fits.
            ImageMatch::new(saved, mask.as_ref(), tolerance)
                .map_err(|error| unreadable(ImageError::Mask(error)))
        })
    }

    fn for_the_next_load(self) -> Self {
        Self {
            readers: self.readers.for_the_next_load(),
            states: self.states.for_the_next_load(),
        }
    }
}

/// The readers of one application's references, each built the first time
/// a value reads with it and kept for the values after it, so loading an
/// application decodes each reference's pictures once.
///
/// It is for one load of the application: it never looks at a reference's
/// pictures again, so every value built with it must take its pictures from
/// the same files. A reference that cannot be read is not kept, and is read
/// again for the next value that names it.
#[derive(Debug)]
pub struct Readers<'app> {
    references: &'app [ReferenceDef],
    /// The reader of each reference built so far, in the references' order.
    built: Vec<Option<DigitReader>>,
    learned_pictures: LearnedPictures,
}

impl<'app> Readers<'app> {
    /// The readers of `references`, an application's, none of them built
    /// yet.
    #[must_use]
    pub fn new(references: &'app [ReferenceDef]) -> Self {
        Self::with_learned_pictures(references, LearnedPictures::default())
    }

    /// The readers of `references`, none of them built yet, which learn
    /// only from the pictures the application's last load did not learn
    /// from.
    #[must_use]
    pub fn with_learned_pictures(
        references: &'app [ReferenceDef],
        learned_pictures: LearnedPictures,
    ) -> Self {
        Self {
            references,
            built: vec![None; references.len()],
            learned_pictures,
        }
    }

    /// What this load learned, for the application's next one.
    #[must_use]
    pub fn into_learned_pictures(self) -> LearnedPictures {
        self.learned_pictures.for_the_next_load()
    }

    /// The reader of the reference `id`, with every character the reference
    /// learns from its pictures, which `picture` returns the bytes of.
    ///
    /// # Errors
    ///
    /// Returns [`SavedError::NoReference`] when the application has no such
    /// reference, and what [`reader`] returns when it cannot be built.
    pub fn reader(
        &mut self,
        id: &str,
        picture: impl FnMut(&str) -> io::Result<Vec<u8>>,
    ) -> Result<&DigitReader, SavedError> {
        let (reference, built) = self
            .references
            .iter()
            .zip(&mut self.built)
            .find(|(known, _)| known.id == id)
            .ok_or_else(|| SavedError::NoReference { id: id.to_owned() })?;
        match built {
            Some(reader) => Ok(reader),
            None => Ok(built.insert(self.learned_pictures.reader(reference, picture)?)),
        }
    }

    /// The reader of the reference `id` for a number that reads
    /// `characters`, or every character for `None`: with its glyphs for
    /// the characters both the reference and the number read, chosen here
    /// once, so a read matches against no others. A reference whose list
    /// names no character reads every character, as one without a list
    /// does.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::reader`] does, [`SavedError::NotRead`] when the
    /// reference reads none of the number's characters, and
    /// [`SavedError::NoCharacters`] when it has learned none of the
    /// characters both read.
    pub fn reading(
        &mut self,
        id: &str,
        characters: Option<&str>,
        picture: impl FnMut(&str) -> io::Result<Vec<u8>>,
    ) -> Result<DigitReader, SavedError> {
        let reference = self.references.iter().find(|known| known.id == id);
        let guesses = reference.is_some_and(|known| known.guesses);
        let own = reference
            .and_then(|known| known.characters.as_deref())
            .filter(|own| own.chars().any(is_label_character));
        let reader = self.reader(id, picture)?.clone();
        if let (Some(own), Some(needs)) = (own, characters)
            && !needs
                .chars()
                .any(|character| is_label_character(character) && own.contains(character))
        {
            return Err(SavedError::NotRead {
                id: id.to_owned(),
                characters: needs.to_owned(),
            });
        }
        reader
            .reading(own)
            .and_then(|reader| reader.reading(characters))
            .map(|reader| {
                if guesses {
                    reader.with_guesses(own, characters)
                } else {
                    reader
                }
            })
            .ok_or_else(|| SavedError::NoCharacters {
                id: id.to_owned(),
                characters: characters.or(own).unwrap_or_default().to_owned(),
            })
    }

    /// These readers, with `learned` as the reader of the reference `id`,
    /// which must be what [`reader`] learns from that reference's pictures.
    /// A value that reads with it then learns nothing again, and its
    /// pictures are never asked for. An `id` the application has no
    /// reference for changes nothing.
    #[must_use]
    pub fn learned(mut self, id: &str, learned: DigitReader) -> Self {
        if let Some((_, built)) = self
            .references
            .iter()
            .zip(&mut self.built)
            .find(|(known, _)| known.id == id)
        {
            *built = Some(learned);
        }
        self
    }
}

/// Rebuilds the value `screen` describes, with its application's `readers`,
/// read as its window's `size_changes` say.
///
/// `picture` returns the bytes of a PNG file the check, a fix or a
/// reference names, such as `status-1.png`.
///
/// This is the one place that decides whether a saved value's pictures and
/// regions can be read, so a value that breaks a rule here stops only
/// itself. The rules of the check's own settings are the file's, which
/// [`CheckDef::check`] states and this reports as [`SavedError::Check`].
///
/// # Errors
///
/// Returns the [`SavedError`] that says what cannot be read as saved.
pub fn build(
    screen: &ScreenDef,
    readers: &mut Readers<'_>,
    size_changes: SizeChangesDef,
    mut picture: impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<SavedValue, SavedError> {
    let (region, window_size) = place(screen.region, screen.window_size)?;
    screen.check.check().map_err(SavedError::Check)?;
    let mut images = state_images(screen.check.states())?;
    let check = match &screen.check {
        CheckDef::Number {
            reference,
            whole,
            characters,
        } => Check::Number {
            reader: readers.reading(reference, characters.as_deref(), &mut picture)?,
            whole: *whole,
        },
        // `CheckDef::check` refused the same colors, the one thing
        // `BarFill::new` refuses.
        CheckDef::BarFill { filled, empty } => Check::BarFill(
            BarFill::new((*filled).into(), (*empty).into())
                .ok_or(SavedError::Check(CheckDefError::SameColors))?,
        ),
        CheckDef::Color { color, tolerance } => Check::Color(ColorMatch {
            color: (*color).into(),
            tolerance: *tolerance,
        }),
        CheckDef::State { states, tolerance } => {
            let images: Vec<&str> = states.iter().map(|state| state.image.as_str()).collect();
            state_match(
                states,
                &images,
                region.size(),
                *tolerance,
                &mut readers.learned_pictures,
                &mut picture,
            )?
        },
    };
    if screen.fixes.len() > MAX_FIXES {
        return Err(SavedError::TooManyFixes);
    }
    let mut sizes = BTreeSet::from([(window_size.width, window_size.height)]);
    let fixes = screen
        .fixes
        .iter()
        .map(|fix| {
            let in_fix = |source: SavedError| SavedError::Fix {
                window_size: fix.window_size.into(),
                source: Box::new(source),
            };
            if !sizes.insert((fix.window_size.width, fix.window_size.height)) {
                return Err(in_fix(SavedError::SameSize));
            }
            for image in &fix.images {
                if !images.insert(image) {
                    return Err(in_fix(SavedError::SamePicture(image.clone())));
                }
            }
            build_fix(fix, &screen.check, readers, &mut picture).map_err(in_fix)
        })
        .collect::<Result<_, _>>()?;
    Ok(SavedValue {
        drawn: SavedCheck {
            window_size,
            region,
            check,
        },
        fixes,
        pin: screen.pin(),
        size_changes,
    })
}

fn place(region: RegionDef, size: SizeDef) -> Result<(Region, Size), SavedError> {
    let window_size = Size::from(size);
    let region = Region::try_from(region).map_err(|EmptyRegion| SavedError::EmptyRegion)?;
    if region.fits(window_size) {
        Ok((region, window_size))
    } else {
        Err(SavedError::OutsideWindow { window_size })
    }
}

fn build_fix(
    fix: &FixDef,
    check: &CheckDef,
    readers: &mut Readers<'_>,
    picture: &mut impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<SavedFix, SavedError> {
    let (region, window_size) = place(fix.region, fix.window_size)?;
    let states = check.states();
    if fix.images.len() != states.len() {
        return Err(SavedError::FixPictures {
            found: fix.images.len(),
            states: states.len(),
        });
    }
    let own = match (check, &fix.reference) {
        (
            CheckDef::Number {
                whole, characters, ..
            },
            Some(reference),
        ) => Some(Check::Number {
            reader: readers.reading(reference, characters.as_deref(), &mut *picture)?,
            whole: *whole,
        }),
        (CheckDef::State { states, tolerance }, None) => {
            let images: Vec<&str> = fix.images.iter().map(String::as_str).collect();
            Some(state_match(
                states,
                &images,
                region.size(),
                *tolerance,
                &mut readers.learned_pictures,
                picture,
            )?)
        },
        (CheckDef::Number { .. } | CheckDef::BarFill { .. } | CheckDef::Color { .. }, None) => None,
        (CheckDef::BarFill { .. } | CheckDef::Color { .. } | CheckDef::State { .. }, Some(_)) => {
            return Err(SavedError::FixReference);
        },
    };
    Ok(SavedFix {
        window_size,
        region,
        check: own,
    })
}

fn state_match(
    states: &[StateDef],
    images: &[&str],
    size: Size,
    tolerance: u8,
    learned_pictures: &mut LearnedPictures,
    picture: &mut impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<Check, SavedError> {
    let states = states
        .iter()
        .zip(images)
        .enumerate()
        .map(|(index, (state, image))| {
            // `CheckDef::check` refused the names `StateName::new` refuses.
            let name = StateName::new(&state.name).map_err(|error| {
                SavedError::Check(CheckDefError::StateName {
                    position: index.saturating_add(1),
                    error,
                })
            })?;
            Ok((
                name,
                learned_pictures.state(image, size, tolerance, picture)?,
            ))
        })
        .collect::<Result<_, SavedError>>()?;
    Ok(Check::State(StateMatch::new(states)))
}

fn state_images(states: &[StateDef]) -> Result<BTreeSet<&str>, SavedError> {
    let mut images = BTreeSet::new();
    for state in states {
        if !images.insert(state.image.as_str()) {
            return Err(SavedError::SamePicture(state.image.clone()));
        }
    }
    Ok(images)
}

/// A reader with the characters `reference` learns from its pictures, which
/// `picture` returns the bytes of. The pictures may be any size: each is
/// text in the reference's font.
///
/// # Errors
///
/// Returns a [`SavedError`] when a picture cannot be read or decoded, or the
/// reader cannot learn from it.
pub fn reader(
    reference: &ReferenceDef,
    picture: impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<DigitReader, SavedError> {
    LearnedPictures::default().reader(reference, picture)
}

/// The bytes `picture` returns for the picture `name`.
fn read(
    name: &str,
    picture: &mut impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<Vec<u8>, SavedError> {
    picture(name).map_err(|source| SavedError::Missing {
        name: name.to_owned(),
        source,
    })
}

/// A saved value cannot be read as saved.
#[derive(Debug)]
pub enum SavedError {
    /// The region has no width or no height.
    EmptyRegion,
    /// The region does not fit inside the window size it was drawn at.
    OutsideWindow {
        /// The window size it was drawn at.
        window_size: Size,
    },
    /// A picture the check names cannot be read.
    Missing {
        /// The picture's file name.
        name: String,
        /// Why it cannot be read.
        source: io::Error,
    },
    /// A picture the check names is not a PNG file AppyTappy can read.
    Picture {
        /// The picture's file name.
        name: String,
        /// Why it cannot be decoded.
        source: ImageError,
    },
    /// A picture's size differs from the region's.
    PictureSize {
        /// The picture's file name.
        name: String,
        /// The picture's size.
        found: Size,
        /// The region's size.
        expected: Size,
    },
    /// The check breaks a rule of its own settings.
    Check(CheckDefError),
    /// The value has more than [`MAX_FIXES`] fixes.
    TooManyFixes,
    /// A fix is at the window size of the first drawing or another fix.
    SameSize,
    /// A fix's pictures do not number one for each state of the check.
    FixPictures {
        /// How many it has.
        found: usize,
        /// How many states the check has.
        states: usize,
    },
    /// A fix names a reference, but the check reads no number.
    FixReference,
    /// One of the value's fixes cannot be read.
    Fix {
        /// The window size the fix was drawn at.
        window_size: Size,
        /// Why.
        source: Box<SavedError>,
    },
    /// Two states use this picture.
    SamePicture(String),
    /// A number reads with a reference the application does not have.
    NoReference {
        /// The reference's ID.
        id: String,
    },
    /// A number reads only characters that its reference does not read.
    NotRead {
        /// The reference's ID.
        id: String,
        /// The characters the number reads.
        characters: String,
    },
    /// A number reads only characters that its reference knows none of.
    NoCharacters {
        /// The reference's ID.
        id: String,
        /// The characters the number reads.
        characters: String,
    },
    /// A reference cannot learn from one of its pictures.
    Learn {
        /// The picture's file name.
        name: String,
        /// Why it cannot learn from it.
        source: LearnError,
    },
}

impl fmt::Display for SavedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyRegion => formatter.write_str("its region is empty"),
            Self::OutsideWindow { window_size } => write!(
                formatter,
                "its region lies outside the {window_size} window it was drawn on"
            ),
            Self::Missing { name, .. } => write!(formatter, "its picture {name} cannot be read"),
            Self::Picture {
                name,
                source: ImageError::TooLarge { size },
            } => write!(
                formatter,
                "its picture {name} is {size}, larger than AppyTappy reads"
            ),
            Self::Picture { name, .. } => {
                write!(
                    formatter,
                    "its picture {name} is not a PNG file it can read"
                )
            },
            Self::PictureSize {
                name,
                found,
                expected,
            } => write!(
                formatter,
                "its picture {name} is {found} but its region is {expected}"
            ),
            Self::Check(error) => write!(formatter, "{error}"),
            Self::TooManyFixes => write!(formatter, "it has more than {MAX_FIXES} fixes"),
            Self::SameSize => formatter.write_str("it is drawn at this size already"),
            Self::FixPictures { found, states } => write!(
                formatter,
                "it has {found} state pictures for the check's {states} states"
            ),
            Self::FixReference => {
                formatter.write_str("it names a reference, but its check reads no number")
            },
            Self::Fix {
                window_size,
                source,
            } => write!(formatter, "at {window_size}, {source}"),
            Self::SamePicture(name) => {
                write!(formatter, "two of its states use the picture {name}")
            },
            Self::NoReference { id } => {
                write!(formatter, "its reference {id} is not saved")
            },
            Self::NotRead { id, characters } => write!(
                formatter,
                "its reference {id} reads none of the characters it needs, {characters:?}"
            ),
            Self::NoCharacters { id, characters } => write!(
                formatter,
                "its reference {id} knows none of the characters it needs, {characters:?}"
            ),
            Self::Learn { name, source } => {
                write!(
                    formatter,
                    "its reference cannot learn from the picture {name}: {source}"
                )
            },
        }
    }
}

impl Error for SavedError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Missing { source, .. } => Some(source),
            Self::Picture { source, .. } => Some(source),
            Self::Learn { source, .. } => Some(source),
            Self::Fix { source, .. } => Some(source.as_ref()),
            Self::EmptyRegion
            | Self::OutsideWindow { .. }
            | Self::PictureSize { .. }
            | Self::Check(_)
            | Self::TooManyFixes
            | Self::SameSize
            | Self::FixPictures { .. }
            | Self::FixReference
            | Self::SamePicture(_)
            | Self::NoReference { .. }
            | Self::NotRead { .. }
            | Self::NoCharacters { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use appytappy_config::app_file::{ColorDef, OriginDef, SampleDef, StateDef};
    use appytappy_config::names::sample_name;
    use appytappy_config::signal::{Number, Value};

    use super::*;
    use crate::screen::digits::drawn::draw_in;
    use crate::screen::mask::Mask;

    const OFTEN: SizeChangesDef = SizeChangesDef::Often;

    const RED: ColorDef = ColorDef::new(255, 0, 0);
    const GRAY: ColorDef = ColorDef::new(40, 40, 40);

    /// A `width` by 2 image of one color.
    fn solid(width: u32, color: ColorDef) -> Image {
        let pixel = [color.blue, color.green, color.red, u8::MAX];
        let pixels = usize::try_from(width.checked_mul(2).expect("small")).expect("small");
        Image::new(Size::new(width, 2), pixel.repeat(pixels)).expect("matching length")
    }

    fn screen(check: CheckDef) -> ScreenDef {
        ScreenDef {
            window_size: SizeDef::new(800, 600),
            region: RegionDef::new(10, 20, 4, 2),
            check,
            pin: None,
            reading_area: false,
            fixes: Vec::new(),
        }
    }

    fn pictures(files: &[(&str, &Image)]) -> BTreeMap<String, Vec<u8>> {
        files
            .iter()
            .map(|(name, image)| ((*name).to_owned(), image.encode_png().expect("encodes")))
            .collect()
    }

    /// `image` as a PNG file whose every pixel is fully transparent.
    fn transparent(image: &Image) -> Vec<u8> {
        let size = image.size();
        let rgba: Vec<u8> = image
            .pixels()
            .iter()
            .flat_map(|&[blue, green, red, _alpha]| [red, green, blue, 0])
            .collect();
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, size.width, size.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&rgba))
            .expect("encodes");
        bytes
    }

    fn from(files: &BTreeMap<String, Vec<u8>>) -> impl FnMut(&str) -> io::Result<Vec<u8>> {
        |name| {
            files
                .get(name)
                .cloned()
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        }
    }

    #[test]
    fn a_saved_color_reads_with_its_tolerance() {
        let built = build(
            &screen(CheckDef::Color {
                color: RED,
                tolerance: 10,
            }),
            &mut Readers::new(&[]),
            OFTEN,
            from(&BTreeMap::new()),
        )
        .expect("builds");
        assert_eq!(
            built.drawn.check.read(&solid(4, RED)),
            Ok(Value::Flag(true))
        );
        assert_eq!(
            built.drawn.check.read(&solid(4, GRAY)),
            Ok(Value::Flag(false))
        );
    }

    fn state_check(states: &[(&str, &str)]) -> ScreenDef {
        screen(CheckDef::State {
            states: states
                .iter()
                .map(|(name, image)| StateDef {
                    name: (*name).to_owned(),
                    image: (*image).to_owned(),
                })
                .collect(),
            tolerance: 0,
        })
    }

    fn state(name: &str) -> Value {
        Value::State(StateName::new(name).expect("valid"))
    }

    #[test]
    fn a_state_check_ignores_its_pictures_transparent_pixels() {
        let icon = solid(4, RED);
        // Only the left half of each row belongs to the icon.
        let mask = Mask::new(icon.size(), [true, true, false, false].repeat(2)).unwrap();
        let mut files = BTreeMap::new();
        files.insert(
            "icon.png".to_owned(),
            icon.encode_png_masked(&mask).unwrap(),
        );
        let built = build(
            &state_check(&[("Shown", "icon.png")]),
            &mut Readers::new(&[]),
            OFTEN,
            from(&files),
        )
        .expect("builds");
        let red = [RED.blue, RED.green, RED.red, u8::MAX];
        let gray = [GRAY.blue, GRAY.green, GRAY.red, u8::MAX];
        let row = [red, red, gray, gray].concat();
        let changed = Image::new(icon.size(), [row.clone(), row].concat()).unwrap();
        assert_eq!(built.drawn.check.read(&changed), Ok(state("Shown")));
        assert_eq!(
            built.drawn.check.read(&solid(4, GRAY)),
            Ok(Value::State(StateName::none()))
        );
    }

    #[test]
    fn a_bar_reads_its_fill() {
        let bar = build(
            &screen(CheckDef::BarFill {
                filled: RED,
                empty: GRAY,
            }),
            &mut Readers::new(&[]),
            OFTEN,
            from(&BTreeMap::new()),
        )
        .expect("builds");
        assert_eq!(
            bar.drawn.check.read(&solid(4, RED)),
            Ok(Value::Number(Number::new(100.0).expect("finite")))
        );
    }

    #[test]
    fn a_state_check_reads_the_state_its_region_shows() {
        let white = ColorDef::new(255, 255, 255);
        let files = pictures(&[("red.png", &solid(4, RED)), ("gray.png", &solid(4, GRAY))]);
        let built = build(
            &state_check(&[("Red", "red.png"), ("Gray", "gray.png")]),
            &mut Readers::new(&[]),
            OFTEN,
            from(&files),
        )
        .expect("builds");
        assert_eq!(built.drawn.check.read(&solid(4, RED)), Ok(state("Red")));
        assert_eq!(built.drawn.check.read(&solid(4, GRAY)), Ok(state("Gray")));
        assert_eq!(
            built.drawn.check.read(&solid(4, white)),
            Ok(Value::State(StateName::none()))
        );
    }

    /// "11" as two separate red columns on gray, 4 by 2 pixels drawn
    /// `scale` times larger, with a pixel of gray around them.
    fn elevens(scale: u32) -> Image {
        let size = Size::new(
            scale.saturating_mul(4).saturating_add(2),
            scale.saturating_mul(2).saturating_add(2),
        );
        let bgra = (0..size.height)
            .flat_map(|y| (0..size.width).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let across = x.wrapping_sub(1);
                let inside = across < scale.saturating_mul(4)
                    && (1..size.height.saturating_sub(1)).contains(&y);
                if inside && across.div_euclid(scale).is_multiple_of(2) {
                    [0, 0, 255, 255]
                } else {
                    [40, 40, 40, 255]
                }
            })
            .collect();
        Image::new(size, bgra).expect("matching length")
    }

    fn counter(text: &str) -> ReferenceDef {
        ReferenceDef {
            id: "counter".to_owned(),
            name: "Counter".to_owned(),
            origin: OriginDef::ByHand,
            samples: vec![SampleDef {
                image: sample_name("counter", 1),
                text: text.to_owned(),
            }],
            characters: None,
            guesses: false,
        }
    }

    #[test]
    fn a_number_reads_with_its_reference_at_any_size() {
        // The sample is taller than the region, and its own size.
        let files = pictures(&[(&sample_name("counter", 1), &elevens(3))]);
        let number = CheckDef::Number {
            reference: "counter".to_owned(),
            whole: true,
            characters: None,
        };
        let built = build(
            &screen(number.clone()),
            &mut Readers::new(&[counter("11")]),
            OFTEN,
            from(&files),
        )
        .expect("builds");
        assert_eq!(
            built.drawn.check.read(&elevens(1)),
            Ok(Value::Number(Number::new(11.0).expect("finite")))
        );
        // The region with the pixel around it on each side, at the size it
        // was drawn at and at twice that.
        let region_at = |width, height| built.at(Size::new(width, height)).map(|at| at.region);
        assert_eq!(region_at(800, 600).ok(), Region::new(9, 19, 6, 4));
        assert_eq!(region_at(1600, 1200).ok(), Region::new(19, 39, 10, 6));
        assert!(matches!(
            built.drawn.check,
            Check::Number { whole: true, .. }
        ));
        // A sample's transparency means nothing, even when every pixel is
        // transparent.
        let mut clear = BTreeMap::new();
        clear.insert(sample_name("counter", 1), transparent(&elevens(3)));
        let from_clear = build(
            &screen(number),
            &mut Readers::new(&[counter("11")]),
            OFTEN,
            from(&clear),
        )
        .expect("builds");
        assert_eq!(
            from_clear.drawn.check.read(&elevens(1)),
            Ok(Value::Number(Number::new(11.0).expect("finite")))
        );
        let error = build(
            &screen(CheckDef::Number {
                reference: "counter".to_owned(),
                whole: false,
                characters: None,
            }),
            &mut Readers::new(&[counter("111")]),
            OFTEN,
            from(&files),
        )
        .expect_err("two characters, not three");
        assert_eq!(
            error.to_string(),
            "its reference cannot learn from the picture ref-counter-1.png: it shows 2 characters \
             but the text has 3. Characters that touch count as one"
        );
        assert!(error.source().is_some());
    }

    /// Red rings on gray, 16 pixels tall and each as wide as `widths`
    /// says, a blank column apart and a pixel in from each edge.
    fn rings(widths: &[usize]) -> Image {
        let line = |fill: &str| {
            let rings: Vec<String> = widths
                .iter()
                .map(|width| format!("#{}#", fill.repeat(width.saturating_sub(2))))
                .collect();
            rings.join(".")
        };
        let mut rows = vec![line("."); 16];
        rows[0] = line("#");
        rows[15] = line("#");
        draw_in(&rows, [0, 0, 255], [40, 40, 40])
    }

    #[test]
    fn a_number_reads_only_the_characters_it_is_told_to() {
        // The reference knows a letter and the digit that looks like it, a
        // column wider, so each shape matches both and the letter's own
        // glyph is closer.
        let files = pictures(&[
            (&sample_name("counter", 1), &rings(&[10, 11])),
            ("ref-letters-1.png", &rings(&[10])),
        ]);
        let number = |characters: Option<&str>| {
            screen(CheckDef::Number {
                reference: "counter".to_owned(),
                whole: false,
                characters: characters.map(str::to_owned),
            })
        };
        let read = |characters: Option<&str>| {
            build(
                &number(characters),
                &mut Readers::new(&[counter("O0")]),
                OFTEN,
                from(&files),
            )
            .expect("builds")
            .drawn
            .check
            .read(&rings(&[10]))
        };
        let zero = Ok(Value::Number(Number::new(0.0).expect("finite")));
        assert!(read(None).is_err());
        assert!(read(Some("O")).is_err());
        // Characters the reference has yet to learn are passed over.
        assert_eq!(read(Some("0123456789")), zero);
        let error = build(
            &number(Some("%")),
            &mut Readers::new(&[counter("O0")]),
            OFTEN,
            from(&files),
        )
        .expect_err("it knows none of them");
        assert_eq!(
            error.to_string(),
            "its reference counter knows none of the characters it needs, \"%\""
        );
        assert!(error.source().is_none());
        // A reference that reads only digits reads them for a number that
        // names none, and a number reads none it leaves out.
        let digits = || {
            let mut reference = counter("O0");
            reference.characters = Some("0123456789".to_owned());
            reference
        };
        let read_digits = |characters: Option<&str>| {
            build(
                &number(characters),
                &mut Readers::new(&[digits()]),
                OFTEN,
                from(&files),
            )
        };
        assert_eq!(
            read_digits(None)
                .expect("builds")
                .drawn
                .check
                .read(&rings(&[10])),
            zero
        );
        assert_eq!(
            read_digits(Some("O"))
                .expect_err("the reference reads no letter")
                .to_string(),
            "its reference counter reads none of the characters it needs, \"O\""
        );
        // A list that names no character reads every character.
        let blank = || {
            let mut reference = counter("O0");
            reference.characters = Some(" ".to_owned());
            reference
        };
        assert!(
            build(
                &number(Some("O")),
                &mut Readers::new(&[blank()]),
                OFTEN,
                from(&files)
            )
            .is_ok()
        );
        // A fix that reads with its own reference reads the same characters
        // of it.
        let mut fixed = number(Some("0"));
        fixed.fixes = vec![FixDef {
            reference: Some("letters".to_owned()),
            ..fix_at(1000, 500, (5, 5, 2, 2), &[])
        }];
        let mut letters = counter("O");
        letters.id = "letters".to_owned();
        letters.samples[0].image = "ref-letters-1.png".to_owned();
        let error = build(
            &fixed,
            &mut Readers::new(&[counter("O0"), letters]),
            OFTEN,
            from(&files),
        )
        .expect_err("the fix's reference knows no digit");
        assert_eq!(
            error.to_string(),
            "at 1000x500, its reference letters knows none of the characters it needs, \"0\""
        );
    }

    #[test]
    fn an_application_s_values_build_each_reference_s_reader_once() {
        let files = pictures(&[(&sample_name("counter", 1), &rings(&[10, 11]))]);
        let number = |characters: &str| {
            screen(CheckDef::Number {
                reference: "counter".to_owned(),
                whole: false,
                characters: Some(characters.to_owned()),
            })
        };
        let mut asked = Vec::new();
        let references = [counter("O0")];
        let mut readers = Readers::new(&references);
        let mut built = Vec::new();
        for characters in ["0", "O", "O0"] {
            let picture = |name: &str| {
                asked.push(name.to_owned());
                from(&files)(name)
            };
            built.push(build(&number(characters), &mut readers, OFTEN, picture).expect("builds"));
        }
        // Three values and the reference itself read its one picture once.
        assert!(readers.reader("counter", from(&files)).is_ok());
        assert_eq!(asked, [sample_name("counter", 1)]);
        // Each value reads with its own characters of the reader.
        assert_ne!(built[0], built[1]);
    }

    #[test]
    fn a_value_of_a_reference_that_guesses_reads_with_a_reader_that_takes_guesses() {
        let files = pictures(&[(&sample_name("counter", 1), &elevens(3))]);
        let number = screen(CheckDef::Number {
            reference: "counter".to_owned(),
            whole: false,
            characters: None,
        });
        let reader = |guesses: bool| {
            let reference = ReferenceDef {
                guesses,
                ..counter("11")
            };
            let built = build(
                &number,
                &mut Readers::new(&[reference]),
                OFTEN,
                from(&files),
            );
            match built.expect("builds").drawn.check {
                Check::Number { reader, .. } => reader,
                other => panic!("no number check: {other:?}"),
            }
        };
        assert!(reader(true).guesses());
        assert!(!reader(false).guesses());
    }
    #[test]
    fn a_reader_learned_already_is_read_with_and_its_pictures_are_not_asked_for() {
        let references = [counter("O0")];
        let files = pictures(&[(&sample_name("counter", 1), &rings(&[10, 11]))]);
        let learned = reader(&references[0], from(&files)).expect("learns");
        let number = screen(CheckDef::Number {
            reference: "counter".to_owned(),
            whole: false,
            characters: None,
        });
        let from_pictures =
            build(&number, &mut Readers::new(&references), OFTEN, from(&files)).expect("builds");
        let mut readers = Readers::new(&references).learned("counter", learned);
        let built = build(&number, &mut readers, OFTEN, from(&BTreeMap::new()))
            .expect("read with the reader handed in, with no picture");
        assert_eq!(built, from_pictures);
        // A reader for no reference the application has is not kept.
        let mut unknown = Readers::new(&references).learned("other", DigitReader::new());
        assert!(matches!(
            build(&number, &mut unknown, OFTEN, from(&BTreeMap::new())),
            Err(SavedError::Missing { .. })
        ));
    }

    #[test]
    fn a_load_after_another_reads_references_as_a_first_one_does() {
        let (first, second) = (rings(&[10, 11]), rings(&[10, 12]));
        let names = [1, 2].map(|number| sample_name("counter", number));
        let mut learned = LearnedPictures::default();
        let mut load = |texts: &[&str], files: &BTreeMap<String, Vec<u8>>| {
            let references = [ReferenceDef {
                samples: names
                    .iter()
                    .zip(texts)
                    .map(|(image, text)| SampleDef {
                        image: image.clone(),
                        text: (*text).to_owned(),
                    })
                    .collect(),
                ..counter("")
            }];
            let mut readers =
                Readers::with_learned_pictures(&references, std::mem::take(&mut learned));
            // As two automations that watch the same number.
            for _ in 0..2 {
                let read = readers.reader("counter", from(files)).cloned();
                let fresh = reader(&references[0], from(files));
                assert_eq!(
                    read.map_err(|error| error.to_string()),
                    fresh.map_err(|error| error.to_string())
                );
            }
            let made = readers.learned_pictures.readers.now.len();
            let missed = readers.learned_pictures.readers.before.len();
            learned = readers.into_learned_pictures();
            assert_eq!(learned.readers.before.len(), made);
            (made, missed)
        };
        let saved = |one: &Image, other: &Image| pictures(&[(&names[0], one), (&names[1], other)]);
        let both = saved(&first, &second);
        let mut torn = both.clone();
        torn.get_mut(&names[1]).expect("saved").truncate(40);
        let mut gone = both.clone();
        gone.remove(&names[1]);
        let same = ["O0", "O0"];
        assert_eq!(load(&same, &both), (2, 0));
        assert_eq!(load(&same, &both), (2, 0), "all of it taken over");
        assert_eq!(load(&["O0", "0O"], &both), (2, 1), "a label changed");
        assert_eq!(load(&same, &torn), (1, 1));
        assert_eq!(load(&same, &both), (2, 0), "mended");
        assert_eq!(load(&same, &gone), (1, 1));
        assert_eq!(load(&["O0"], &both), (1, 0), "one box taken away");
        assert_eq!(load(&same, &saved(&second, &first)), (2, 1), "swapped");
        assert_eq!(load(&["0O", "O0"], &both), (2, 2));
        assert_eq!(load(&["O00", "O0"], &both), (0, 2), "a label that misfits");
    }

    #[test]
    fn a_load_after_another_compares_with_a_state_s_picture_as_a_first_one_does() {
        let files = pictures(&[("a.png", &solid(4, RED)), ("b.png", &solid(4, GRAY))]);
        let mut swapped = files.clone();
        let picture = swapped.insert("a.png".to_owned(), files["b.png"].clone());
        swapped.insert("b.png".to_owned(), picture.expect("saved"));
        let same = state_check(&[("A", "a.png"), ("B", "b.png")]);
        let mut looser = same.clone();
        looser.check = match same.check.clone() {
            CheckDef::State { states, .. } => CheckDef::State {
                states,
                tolerance: 9,
            },
            other => other,
        };
        let mut narrower = same.clone();
        narrower.region.width = 3;
        let mut learned = LearnedPictures::default();
        for (screen, files, taken_over) in [
            (&same, &files, 0),
            (&same, &files, 2),
            (&same, &swapped, 2),
            (&looser, &swapped, 0),
            (&narrower, &swapped, 0),
            (&same, &swapped, 0),
        ] {
            let before = learned.states.before.len();
            let mut readers = Readers::with_learned_pictures(&[], learned);
            let built = build(screen, &mut readers, OFTEN, from(files));
            let fresh = build(screen, &mut Readers::new(&[]), OFTEN, from(files));
            assert_eq!(
                built.map_err(|error| error.to_string()),
                fresh.map_err(|error| error.to_string())
            );
            let left = readers.learned_pictures.states.before.len();
            assert_eq!(before.checked_sub(left), Some(taken_over));
            learned = readers.into_learned_pictures();
        }
    }

    #[test]
    fn a_reference_that_cannot_be_read_is_read_again_for_the_next_value() {
        let references = [counter("O0")];
        let mut readers = Readers::new(&references);
        let gone = readers
            .reader("counter", from(&BTreeMap::new()))
            .expect_err("no picture");
        assert!(matches!(gone, SavedError::Missing { .. }), "{gone:?}");
        let files = pictures(&[(&sample_name("counter", 1), &rings(&[10, 11]))]);
        assert!(readers.reader("counter", from(&files)).is_ok());
        // Once built, it is kept, whatever the pictures say now.
        assert!(readers.reader("counter", from(&BTreeMap::new())).is_ok());
    }

    #[test]
    fn broken_pictures_and_regions_say_what_is_wrong() {
        let reference = |image: &str| state_check(&[("Shown", image)]);
        let mut files = pictures(&[("small.png", &solid(3, RED))]);
        files.insert("broken.png".to_owned(), b"not a picture".to_vec());
        // Only a header, which says the picture is one column wider than the
        // largest AppyTappy reads: it is refused before any of it decodes.
        let mut huge = Vec::new();
        png::Encoder::new(&mut huge, 7681, 4320)
            .write_header()
            .expect("a header");
        files.insert("huge.png".to_owned(), huge);
        let problems = ["gone.png", "broken.png", "huge.png", "small.png"].map(|name| {
            let error = build(
                &reference(name),
                &mut Readers::new(&[]),
                OFTEN,
                from(&files),
            )
            .expect_err("refused");
            (error.to_string(), error.source().is_some())
        });
        assert_eq!(
            problems,
            [
                ("its picture gone.png cannot be read".to_owned(), true),
                (
                    "its picture broken.png is not a PNG file it can read".to_owned(),
                    true
                ),
                (
                    "its picture huge.png is 7681x4320, larger than AppyTappy reads".to_owned(),
                    true
                ),
                (
                    "its picture small.png is 3x2 but its region is 4x2".to_owned(),
                    false
                ),
            ]
        );
        let mut empty = reference("small.png");
        empty.region.width = 0;
        let error = build(&empty, &mut Readers::new(&[]), OFTEN, from(&files)).expect_err("empty");
        assert_eq!(error.to_string(), "its region is empty");
        assert!(error.source().is_none());
        let mut outside = reference("small.png");
        outside.region.x = 797;
        let error =
            build(&outside, &mut Readers::new(&[]), OFTEN, from(&files)).expect_err("outside");
        assert_eq!(
            error.to_string(),
            "its region lies outside the 800x600 window it was drawn on"
        );
        assert!(error.source().is_none());
        outside.region.x = 796;
        let edge = build(&outside, &mut Readers::new(&[]), OFTEN, from(&files));
        assert!(
            matches!(edge, Err(SavedError::PictureSize { .. })),
            "touching the edge fits, so only the picture is wrong: {edge:?}"
        );
    }

    #[test]
    fn a_state_check_names_each_state_and_picture_once() {
        let files = pictures(&[("a.png", &solid(4, RED)), ("b.png", &solid(4, GRAY))]);
        let refused = |states: &[(&str, &str)]| {
            build(
                &state_check(states),
                &mut Readers::new(&[]),
                OFTEN,
                from(&files),
            )
            .expect_err("refused")
        };
        let same = refused(&[("Paused", "a.png"), ("paused", "b.png")]);
        assert!(
            matches!(
                &same,
                SavedError::Check(CheckDefError::SameStateName(name)) if name == "paused"
            ),
            "{same:?}"
        );
        assert_eq!(same.to_string(), "two of its states are named \"paused\"");
        let refused = |states: &[(&str, &str)]| refused(states).to_string();
        assert_eq!(
            refused(&[("Paused", "a.png"), ("Live", "a.png")]),
            "two of its states use the picture a.png"
        );
    }

    fn filled(size: Size, color: ColorDef) -> Image {
        let pixel = [color.blue, color.green, color.red, u8::MAX];
        let pixels =
            usize::try_from(size.width.checked_mul(size.height).expect("small")).expect("small");
        Image::new(size, pixel.repeat(pixels)).expect("matching length")
    }

    fn fix_at(width: u32, height: u32, region: (u32, u32, u32, u32), images: &[&str]) -> FixDef {
        FixDef {
            window_size: SizeDef::new(width, height),
            region: RegionDef::new(region.0, region.1, region.2, region.3),
            images: images.iter().map(|&image| image.to_owned()).collect(),
            reference: None,
        }
    }

    /// A red-or-gray state check drawn at 800x600 on (10, 20, 4, 2), with
    /// a fix at 1000x500 on (5, 5, 2, 2) whose pictures are swapped, so a
    /// read tells which drawing read it.
    fn red_or_gray() -> (ScreenDef, BTreeMap<String, Vec<u8>>) {
        let mut screen = state_check(&[("Red", "status-1.png"), ("Gray", "status-2.png")]);
        screen.fixes = vec![fix_at(
            1000,
            500,
            (5, 5, 2, 2),
            &["status-1-1.png", "status-1-2.png"],
        )];
        let files = pictures(&[
            ("status-1.png", &solid(4, RED)),
            ("status-2.png", &solid(4, GRAY)),
            ("status-1-1.png", &filled(Size::new(2, 2), GRAY)),
            ("status-1-2.png", &filled(Size::new(2, 2), RED)),
        ]);
        (screen, files)
    }

    #[test]
    fn a_value_reads_its_drawing_at_its_size_and_scales_elsewhere() {
        let (screen, files) = red_or_gray();
        let value = build(&screen, &mut Readers::new(&[]), OFTEN, from(&files)).expect("builds");
        // Its center is in the top-left third of the window.
        assert_eq!(value.pin, PinDef::TopLeft);
        let drawn = value.at(Size::new(800, 600)).expect("reads");
        assert_eq!(drawn.region, Region::new(10, 20, 4, 2).expect("not empty"));
        assert_eq!(value.check(&drawn).read(&solid(4, RED)), Ok(state("Red")));
        // At the fix's size, the fix reads exactly, with its own pictures.
        let fixed = value.at(Size::new(1000, 500)).expect("reads");
        assert_eq!(fixed.region, Region::new(5, 5, 2, 2).expect("not empty"));
        assert_eq!(
            value.check(&fixed).read(&filled(Size::new(2, 2), RED)),
            Ok(state("Gray"))
        );
        // Twice as tall, the first drawing scales: twice as far from the top
        // left, and its pictures twice the size.
        let doubled = value.at(Size::new(1600, 1200)).expect("reads");
        assert_eq!(
            doubled.region,
            Region::new(20, 40, 8, 4).expect("not empty")
        );
        let check = value.check(&doubled);
        assert_eq!(
            check.read(&filled(Size::new(8, 4), GRAY)),
            Ok(state("Gray"))
        );
        assert_eq!(check.read(&filled(Size::new(8, 4), RED)), Ok(state("Red")));
        let copy = doubled.clone();
        assert!(
            std::ptr::eq(value.check(&copy), check),
            "a copy shares the redrawn pictures"
        );
        // Only wider, the region keeps its size, so the drawing reads as it is.
        let wider = value.at(Size::new(1000, 600)).expect("reads");
        assert_eq!(wider.check, Drawing::First);
        assert_eq!(value.check(&wider).read(&solid(4, GRAY)), Ok(state("Gray")));
        assert_eq!(
            value.drawn_sizes().collect::<Vec<_>>(),
            [Size::new(800, 600), Size::new(1000, 500)]
        );
    }

    #[test]
    fn a_value_that_cannot_scale_says_why() {
        let (screen, files) = red_or_gray();
        let rarely = build(
            &screen,
            &mut Readers::new(&[]),
            SizeChangesDef::Rarely,
            from(&files),
        )
        .expect("builds");
        assert_eq!(rarely.at(Size::new(1600, 1200)), Err(Unread::NotDrawn));
        assert!(rarely.at(Size::new(1000, 500)).is_ok(), "a fix still reads");
        assert!(rarely.at(Size::new(800, 600)).is_ok());
        let often = build(&screen, &mut Readers::new(&[]), OFTEN, from(&files)).expect("builds");
        // Too narrow for the region pinned left at 10 to 14.
        assert_eq!(often.at(Size::new(12, 600)), Err(Unread::Outside));
        // A quarter as tall scales the 2 rows to 1 but every gray-over-red
        // mask pixel of a sparse picture to nothing.
        let mut sparse = state_check(&[("Dot", "dot.png")]);
        sparse.region.width = 4;
        let icon = solid(4, RED);
        let mask = Mask::new(
            icon.size(),
            vec![true, false, false, false, false, false, false, false],
        )
        .expect("keeps one");
        let mut dotted = BTreeMap::new();
        dotted.insert(
            "dot.png".to_owned(),
            icon.encode_png_masked(&mask).expect("encodes"),
        );
        let dot = build(&sparse, &mut Readers::new(&[]), OFTEN, from(&dotted)).expect("builds");
        assert_eq!(dot.at(Size::new(400, 300)), Err(Unread::TooSmall));
        assert_eq!(
            [Unread::NotDrawn, Unread::Outside, Unread::TooSmall].map(|unread| unread.to_string()),
            [
                "it is read only at the window sizes it was drawn at",
                "scaled to this window size, its region reaches outside the window",
                "scaled to this window size, its states leave no pixel to compare",
            ]
        );
    }

    #[test]
    fn a_number_fix_reads_with_the_reference_learned_at_its_size() {
        let files = pictures(&[
            (&sample_name("counter", 1), &elevens(3)),
            (&sample_name("big", 1), &elevens(2)),
            (&sample_name("big", 2), &rings(&[10])),
        ]);
        let mut big = counter("11");
        big.id = "big".to_owned();
        big.samples[0].image = sample_name("big", 1);
        // One character more tells its reader from the counter's.
        big.samples.push(SampleDef {
            image: sample_name("big", 2),
            text: "0".to_owned(),
        });
        let mut screen = screen(CheckDef::Number {
            reference: "counter".to_owned(),
            whole: true,
            characters: None,
        });
        screen.fixes = vec![
            FixDef {
                reference: Some("big".to_owned()),
                ..fix_at(1000, 500, (0, 0, 8, 4), &[])
            },
            fix_at(400, 300, (0, 0, 4, 2), &[]),
        ];
        let references = [counter("11"), big];
        let value =
            build(&screen, &mut Readers::new(&references), OFTEN, from(&files)).expect("builds");
        let own = value.at(Size::new(1000, 500)).expect("reads");
        assert!(matches!(
            value.check(&own),
            Check::Number { whole: true, .. }
        ));
        assert_ne!(value.check(&own), &value.drawn.check, "its own reference");
        let shared = value.at(Size::new(400, 300)).expect("reads");
        assert_eq!(value.check(&shared), &value.drawn.check);
        assert_eq!(
            value.check(&own).read(&elevens(2)),
            Ok(Value::Number(Number::new(11.0).expect("finite")))
        );
        screen.fixes[0].reference = Some("gone".to_owned());
        let error = build(&screen, &mut Readers::new(&references), OFTEN, from(&files))
            .expect_err("missing");
        assert_eq!(
            error.to_string(),
            "at 1000x500, its reference gone is not saved"
        );
        assert!(error.source().is_some());
    }

    #[test]
    fn a_value_may_have_as_many_fixes_as_the_most_and_no_more() {
        let mut screen = screen(CheckDef::Color {
            color: RED,
            tolerance: 10,
        });
        let fixes = |count: usize| -> Vec<FixDef> {
            (0..count)
                .map(|n| {
                    fix_at(
                        1000 + u32::try_from(n).expect("small"),
                        500,
                        (0, 0, 1, 1),
                        &[],
                    )
                })
                .collect()
        };
        screen.fixes = fixes(MAX_FIXES);
        let built = build(
            &screen,
            &mut Readers::new(&[]),
            OFTEN,
            from(&BTreeMap::new()),
        )
        .expect("builds");
        assert_eq!(built.fixes.len(), MAX_FIXES);
        screen.fixes = fixes(MAX_FIXES + 1);
        assert_eq!(
            build(
                &screen,
                &mut Readers::new(&[]),
                OFTEN,
                from(&BTreeMap::new())
            )
            .expect_err("one too many")
            .to_string(),
            format!("it has more than {MAX_FIXES} fixes")
        );
    }

    #[test]
    fn fixes_that_do_not_suit_the_value_say_what_is_wrong() {
        let (states, files) = red_or_gray();
        let refused = |change: &dyn Fn(&mut ScreenDef)| {
            let mut screen = states.clone();
            change(&mut screen);
            build(&screen, &mut Readers::new(&[]), OFTEN, from(&files))
                .expect_err("refused")
                .to_string()
        };
        assert_eq!(
            refused(&|screen| screen.fixes[0].window_size = SizeDef::new(800, 600)),
            "at 800x600, it is drawn at this size already"
        );
        assert_eq!(
            refused(&|screen| screen.fixes.push(screen.fixes[0].clone())),
            "at 1000x500, it is drawn at this size already"
        );
        assert_eq!(
            refused(&|screen| {
                screen.fixes[0].images.pop();
            }),
            "at 1000x500, it has 1 state pictures for the check's 2 states"
        );
        assert_eq!(
            refused(&|screen| screen.fixes[0].images[1] = "status-1.png".to_owned()),
            "at 1000x500, two of its states use the picture status-1.png"
        );
        assert_eq!(
            refused(&|screen| screen.fixes[0].region.width = 3),
            "at 1000x500, its picture status-1-1.png is 2x2 but its region is 3x2"
        );
        assert_eq!(
            refused(&|screen| screen.fixes[0].region.x = 999),
            "at 1000x500, its region lies outside the 1000x500 window it was drawn on"
        );
        assert_eq!(
            refused(&|screen| screen.fixes[0].reference = Some("counter".to_owned())),
            "at 1000x500, it names a reference, but its check reads no number"
        );
        let color = screen(CheckDef::Color {
            color: RED,
            tolerance: 1,
        });
        let mut pictured = color.clone();
        pictured.fixes = vec![fix_at(1000, 500, (0, 0, 2, 2), &["x.png"])];
        let error =
            build(&pictured, &mut Readers::new(&[]), OFTEN, from(&files)).expect_err("refused");
        assert_eq!(
            error.to_string(),
            "at 1000x500, it has 1 state pictures for the check's 0 states"
        );
        let mut plain = color;
        plain.fixes = vec![fix_at(1000, 500, (0, 0, 2, 2), &[])];
        let value = build(&plain, &mut Readers::new(&[]), OFTEN, from(&files)).expect("builds");
        assert_eq!(
            value.fixes[0].check, None,
            "a color fix reads with the value's own check"
        );
    }
}
