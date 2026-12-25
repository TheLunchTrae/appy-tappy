//! Sharing: one zip file that holds one or more applications, each as its
//! `app.json` and the pictures that file names, and the automations that
//! watch their values, which another user imports.
//!
//! The file holds [`SHARE_FILE`], which gives the layout's format and how
//! many applications it holds, and a folder for each application, numbered
//! from 1: `1/app.json` and the pictures it names, and so on. An
//! application is shared whole, or with only the values or the reference
//! the user exports and the references they read with. Each keeps the build
//! its values were checked against and how they were made, and leaves out
//! the overlay and the name of a file it was imported from, which belong to
//! the machine they were set on. [`AUTOMATIONS_FILE`], when the file holds
//! any automation, lists them turned off, and names each application by its
//! folder's number, as [`app_label`] spells it; the pictures their clicks
//! look for are in [`CLICKS`].
//!
//! An imported file is a trust boundary. [`Shared::unpack`] takes only what
//! [`SHARE_FILE`], each `app.json`, and [`AUTOMATIONS_FILE`] name, reads no
//! more than [`MAX_SHARED_BYTES`] in all, decodes no picture until every
//! picture's header says that together they hold no more pixels than
//! [`LARGEST_PICTURE`], and holds each application to the rules a saved
//! file is held to: [`AppFile::parse`], then `saved::build` for each value
//! with one `saved::Readers` for its references, as the runtime reads them.
//! Each automation is held to what the runtime asks of one it runs,
//! `Runnable::new`, against the file's applications, apart from their
//! anti-cheat class, which the importer sets, and with each value it watches
//! read once with the applications rather than once for each automation.
//! Each picture takes the name the setup app gives it, whatever the file
//! calls it, so no two values or references share a picture and a later
//! save in the setup app replaces only its own, and each click picture a
//! name of its own in [`CLICKS`].
//! [`add_into`] gives what an import adds to a saved application IDs, names
//! and pictures of its own the same way.
//! [`pack`] holds what it exports to the same rules: it stops at the first
//! picture that takes the zip file past [`MAX_SHARED_BYTES`], and reads back
//! what it packed, so a file AppyTappy exports is one it imports.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io::{self, Cursor, Read as _};

use appytappy_config::anti_cheat::AntiCheatClass;
use appytappy_config::app_file::{AppFile, AppFileError, CheckDef, OriginDef};
use appytappy_config::automation_file::{
    ActionDef, AutomationDef, AutomationsError, AutomationsFile, FORMAT as AUTOMATIONS_FORMAT,
};
use appytappy_config::names::{
    click_picture_name, new_reference_id, new_value_id, sample_name, state_image_name,
};
use appytappy_config::store::APP_FILE;
use appytappy_sources::automation::{Problem, click_searches};
use appytappy_sources::screen::saved::{self, SavedError};
use appytappy_sources::screen::{Image, ImageError, LARGEST_PICTURE};
use serde::{Deserialize, Serialize};
use zip::ZipArchive;
use zip::result::ZipError;

use crate::check_spec::Pictures;
use crate::stores::SavedApp;
use crate::words::free_name;
use crate::zip_pack::ZipPack;

/// The largest file an import reads, and the most its entries may unpack to,
/// in bytes. A definition is far smaller: its pictures are crops of a window.
pub(crate) const MAX_SHARED_BYTES: usize = 16 * 1024 * 1024;

/// The entry that says what a shared file holds.
const SHARE_FILE: &str = "share.json";

/// The entry that lists the automations a shared file holds, when it holds
/// any.
const AUTOMATIONS_FILE: &str = "automations.json";

/// The folder of the pictures the shared automations' clicks look for.
const CLICKS: &str = "clicks";

/// The layout of a shared file that this build makes and reads.
const SHARE_FORMAT: u32 = 1;

/// [`SHARE_FILE`]'s contents.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShareFile {
    /// The layout's format, [`SHARE_FORMAT`].
    format: u32,
    /// How many applications the file holds, each in its numbered folder.
    apps: usize,
}

/// How the shared automations name the application at `index`, counted
/// from 0: its folder's number, counted from 1.
pub(crate) fn app_label(index: usize) -> String {
    index.saturating_add(1).to_string()
}

/// The entry `name` in the folder of the application at `index`.
fn entry_name(index: usize, name: &str) -> String {
    format!("{}/{name}", app_label(index))
}

/// The entry of the click picture `name`.
fn click_entry(name: &str) -> String {
    format!("{CLICKS}/{name}")
}

/// Whose picture a shared file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holder {
    /// The application at this index, counted from 0.
    App(usize),
    /// An automation's click.
    Click,
}

/// What a shared file holds: one application or more, in the order the
/// file lists them, and the automations that watch their values.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shared {
    apps: Vec<SharedApp>,
    automations: SharedAutomations,
}

/// Automations as they are shared: turned off, naming each application by
/// [`app_label`], with every picture their clicks look for, each named as
/// [`click_picture_name`] numbers them in the order the clicks come.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SharedAutomations {
    automations: Vec<AutomationDef>,
    /// The click pictures by file name, so they pack in one order.
    pictures: BTreeMap<String, Vec<u8>>,
}

/// An application as it is shared: its file, without an overlay, and every
/// picture the file names, each of which the runtime can read and each
/// named as a saved file names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SharedApp {
    file: AppFile,
    /// The pictures by file name, so they pack in one order.
    pictures: BTreeMap<String, Vec<u8>>,
}

/// The bytes of the zip file that shares each file of `apps` with the
/// pictures of the saved application beside it, and `automations`, which
/// name the applications by [`app_label`], with the click pictures
/// `click_picture` answers for, which [`Shared::unpack`] reads back. Each
/// file is its saved application's, or a part of it.
///
/// # Errors
///
/// Returns a [`ShareError`] when a picture a file or an automation names is
/// missing or cannot be read, when packing fails, or when
/// [`Shared::unpack`] would refuse the file, such as one that holds more
/// than [`MAX_SHARED_BYTES`].
pub(crate) fn pack(
    apps: &[(AppFile, SavedApp)],
    automations: Vec<AutomationDef>,
    mut click_picture: impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<Vec<u8>, ShareError> {
    let files = apps.iter().map(|(file, _saved)| file.clone()).collect();
    pack_with(files, automations, |holder, name, most| {
        let missing = |source: io::Error, whose: &str| {
            if source.kind() == io::ErrorKind::NotFound {
                ShareError::NoPicture(format!("{name} of {whose}"))
            } else {
                ShareError::Read(source)
            }
        };
        match holder {
            Holder::App(index) => {
                let (_file, saved) = apps
                    .get(index)
                    .ok_or_else(|| ShareError::NoPicture(name.to_owned()))?;
                saved
                    .picture_within(name, most)
                    .map_err(|source| missing(source, &saved.file.name))
            },
            Holder::Click => {
                click_picture(name).map_err(|source| missing(source, "your automations"))
            },
        }
    })
}

/// The bytes of the zip file that shares `files` and `automations` with the
/// pictures `picture` answers for each holder, packed as they are read.
/// `picture` is told the most bytes a whole export holds, so it can read no
/// picture past one byte more than that; [`pack`] reads an application's
/// pictures so, and a click picture, which is small, whole. A file past
/// [`MAX_SHARED_BYTES`] is refused at the picture that takes it there, so
/// no picture after it is read.
fn pack_with(
    mut files: Vec<AppFile>,
    mut automations: Vec<AutomationDef>,
    mut picture: impl FnMut(Holder, &str, u64) -> Result<Vec<u8>, ShareError>,
) -> Result<Vec<u8>, ShareError> {
    let most = u64::try_from(MAX_SHARED_BYTES).unwrap_or(u64::MAX);
    let mut zip = ZipPack::new();
    let mut budget = MAX_SHARED_BYTES;
    let mut add = |name: &str, bytes: &[u8]| {
        budget = budget
            .checked_sub(bytes.len())
            .ok_or(ShareError::TooLarge)?;
        zip.add(name, bytes).map_err(ShareError::Pack)
    };
    let about = ShareFile {
        format: SHARE_FORMAT,
        apps: files.len(),
    };
    let about = serde_json::to_string(&about).map_err(|error| ShareError::Pack(error.into()))?;
    add(SHARE_FILE, about.as_bytes())?;
    let mut held = 0;
    for (index, file) in files.iter_mut().enumerate() {
        strip(file);
        share(
            file,
            &mut held,
            |name| picture(Holder::App(index), name, most),
            |name, bytes| add(&entry_name(index, &name), &bytes),
        )?;
        add(&entry_name(index, APP_FILE), file.to_json().as_bytes())?;
    }
    if !automations.is_empty() {
        share_clicks(
            &mut automations,
            &mut held,
            |name| picture(Holder::Click, name, most),
            |name, bytes| add(&click_entry(&name), &bytes),
        )?;
        let listed = AutomationsFile {
            format: AUTOMATIONS_FORMAT,
            automations,
        };
        add(AUTOMATIONS_FILE, listed.to_json().as_bytes())?;
    }
    let packed = zip.finish().map_err(ShareError::Pack)?;
    Shared::unpack(&packed).map(|_read| packed)
}

impl Shared {
    /// Reads a shared file's bytes.
    ///
    /// # Errors
    ///
    /// Returns a [`ShareError`] when the bytes are not a zip file, hold too
    /// much, hold no [`SHARE_FILE`] or one of another format, hold no
    /// application, lack an `app.json` it lists or hold one that breaks a
    /// rule of [`AppFile::parse`], lack a picture an `app.json` or an
    /// automation names, hold a value or a reference the runtime could not
    /// read, or hold an [`AUTOMATIONS_FILE`] that does not read or an
    /// automation the runtime could not run.
    pub(crate) fn unpack(bytes: &[u8]) -> Result<Self, ShareError> {
        if bytes.len() > MAX_SHARED_BYTES {
            return Err(ShareError::TooLarge);
        }
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(ShareError::Zip)?;
        // Which of two entries with one name is read is the reader's
        // choice, and another tool may show the user the other one.
        if archive.has_duplicate_names() {
            return Err(ShareError::SameName);
        }
        let mut budget = MAX_SHARED_BYTES;
        let about = entry(&mut archive, SHARE_FILE, &mut budget)?.ok_or(ShareError::NotShared)?;
        let about: ShareFile =
            serde_json::from_slice(&about).map_err(|error| ShareError::About(error.to_string()))?;
        if about.format != SHARE_FORMAT {
            return Err(ShareError::Format(about.format));
        }
        if about.apps == 0 {
            return Err(ShareError::Empty);
        }
        // Each `app.json` is read before the next is looked for, so a count
        // larger than the file holds stops at the first that is missing.
        let mut files = Vec::new();
        for index in 0..about.apps {
            let name = entry_name(index, APP_FILE);
            let json =
                entry(&mut archive, &name, &mut budget)?.ok_or(ShareError::NoAppFile(name))?;
            let json = String::from_utf8(json)
                .map_err(|error| ShareError::File(AppFileError::Json(error.to_string())))?;
            files.push(AppFile::parse(&json).map_err(ShareError::File)?);
        }
        let automations = match entry(&mut archive, AUTOMATIONS_FILE, &mut budget)? {
            None => Vec::new(),
            Some(json) => {
                let json = String::from_utf8(json).map_err(|error| {
                    ShareError::Automations(AutomationsError::Json(error.to_string()))
                })?;
                AutomationsFile::parse(&json)
                    .map_err(ShareError::Automations)?
                    .automations
            },
        };
        Self::new(files, automations, |holder, name| {
            let name = match holder {
                Holder::App(index) => entry_name(index, name),
                Holder::Click => click_entry(name),
            };
            entry(&mut archive, &name, &mut budget)?.ok_or(ShareError::NoPicture(name))
        })
    }

    /// `files`, each of which passed [`AppFile::check`], and `automations`,
    /// as they are shared, without what [`strip`] leaves out, with the
    /// pictures `picture` answers for each holder, as [`share`] and
    /// [`share_clicks`] take them, once every value and reference reads from
    /// them as the runtime would read it and every automation runs with them
    /// as [`check_automation`] says. No picture is decoded until every one is
    /// taken, and together they hold no more pixels than [`LARGEST_PICTURE`],
    /// counting a click picture once for each click.
    fn new(
        files: Vec<AppFile>,
        mut automations: Vec<AutomationDef>,
        mut picture: impl FnMut(Holder, &str) -> Result<Vec<u8>, ShareError>,
    ) -> Result<Self, ShareError> {
        let mut held = 0;
        let apps: Vec<SharedApp> = files
            .into_iter()
            .enumerate()
            .map(|(index, mut file)| {
                strip(&mut file);
                SharedApp::take(file, &mut held, |name| picture(Holder::App(index), name))
            })
            .collect::<Result<_, _>>()?;
        let mut pictures = BTreeMap::new();
        share_clicks(
            &mut automations,
            &mut held,
            |name| picture(Holder::Click, name),
            |name, bytes| {
                pictures.insert(name, bytes);
                Ok(())
            },
        )?;
        apps.iter().try_for_each(SharedApp::read)?;
        let files: Vec<&AppFile> = apps.iter().map(SharedApp::file).collect();
        let open = OpenApps::new(&files);
        for automation in &automations {
            check_automation(automation, &open, |name| {
                pictures
                    .get(name)
                    .cloned()
                    .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
            })
            .map_err(|problem| ShareError::Automation {
                name: automation.name.clone(),
                problem: Box::new(problem),
            })?;
        }
        Ok(Self {
            apps,
            automations: SharedAutomations {
                automations,
                pictures,
            },
        })
    }

    /// The applications, in the order the file lists them.
    pub(crate) fn apps(&self) -> &[SharedApp] {
        &self.apps
    }

    /// The automations, in the order the file lists them.
    pub(crate) fn automations(&self) -> &[AutomationDef] {
        &self.automations.automations
    }

    /// The applications and the automations, to save.
    pub(crate) fn into_parts(self) -> (Vec<SharedApp>, SharedAutomations) {
        (self.apps, self.automations)
    }
}

impl SharedAutomations {
    /// The automations and their click pictures, to save.
    pub(crate) fn into_parts(self) -> (Vec<AutomationDef>, BTreeMap<String, Vec<u8>>) {
        (self.automations, self.pictures)
    }
}

/// Applications as [`check_automation`] checks an automation against them:
/// named by [`app_label`], with the anti-cheat class none, since the
/// importer sets a new application's class and an application an import
/// adds to keeps its own. An automation that presses keys or clicks shows
/// that it cannot run once it is saved for an application whose class is
/// not none.
pub(crate) struct OpenApps {
    labels: Vec<String>,
    files: Vec<AppFile>,
}

impl OpenApps {
    /// `files`, in the order [`app_label`] numbers them.
    pub(crate) fn new(files: &[&AppFile]) -> Self {
        Self {
            labels: (0..files.len()).map(app_label).collect(),
            files: files
                .iter()
                .map(|file| AppFile {
                    anti_cheat: AntiCheatClass::None,
                    ..(*file).clone()
                })
                .collect(),
        }
    }

    /// The applications by label, as `AutomationDef::compile` takes them.
    fn listed(&self) -> Vec<(&str, &AppFile)> {
        self.labels
            .iter()
            .map(String::as_str)
            .zip(&self.files)
            .collect()
    }
}

/// Checks that `automation`, which names applications by [`app_label`], runs
/// with the applications `open` as the runtime would run it, with the click
/// pictures `click_picture` answers for: what `Runnable::new` checks, apart
/// from building the watched value's check, which reading the applications
/// checks once for each value however many automations watch it.
///
/// # Errors
///
/// Returns what stops it, as `Runnable::new` says it.
pub(crate) fn check_automation(
    automation: &AutomationDef,
    open: &OpenApps,
    click_picture: impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<(), Problem> {
    let compiled = automation.compile(&open.listed()).map_err(Problem::Rule)?;
    click_searches(&compiled, click_picture).map(|_searches| ())
}

/// Hands `keep` each picture `picture` answers for the names the clicks of
/// `automations` look for, turns each automation off, and names each picture
/// in it as `keep` was told: as [`click_picture_name`] numbers them, in the
/// order the clicks come, so a file made elsewhere names no picture outside
/// [`CLICKS`]. Each picture's size is read from its header and added to
/// `held`, as [`share`] does.
fn share_clicks(
    automations: &mut [AutomationDef],
    held: &mut u64,
    mut picture: impl FnMut(&str) -> Result<Vec<u8>, ShareError>,
    mut keep: impl FnMut(String, Vec<u8>) -> Result<(), ShareError>,
) -> Result<(), ShareError> {
    let mut number = 0_u32;
    for automation in automations {
        automation.enabled = false;
        let name = automation.name.clone();
        for action in automation.every_action_mut() {
            let ActionDef::Click { at, .. } = action else {
                continue;
            };
            let Some(image) = at.image_mut() else {
                continue;
            };
            let bytes = picture(image)?;
            let size = Image::png_size(&bytes).map_err(|source| ShareError::ClickPicture {
                automation: name.clone(),
                image: image.clone(),
                source,
            })?;
            *held = held.saturating_add(size.pixels());
            if *held > LARGEST_PICTURE.pixels() {
                return Err(ShareError::TooManyPixels);
            }
            number = number.saturating_add(1);
            let named = click_picture_name(number);
            keep(named.clone(), bytes)?;
            *image = named;
        }
    }
    Ok(())
}

impl SharedApp {
    /// `file`, which passed [`AppFile::check`], as it is shared, with the
    /// pictures `picture` answers for the names in it, as [`share`] takes
    /// them and counts their pixels into `held`. Nothing is decoded yet.
    fn take(
        mut file: AppFile,
        held: &mut u64,
        picture: impl FnMut(&str) -> Result<Vec<u8>, ShareError>,
    ) -> Result<Self, ShareError> {
        let mut pictures = BTreeMap::new();
        share(&mut file, held, picture, |name, bytes| {
            pictures.insert(name, bytes);
            Ok(())
        })?;
        Ok(Self { file, pictures })
    }

    /// Reads every value and reference as the runtime would read it.
    ///
    /// Reading the values decodes each picture once: each has one place
    /// that names it, and [`read_all`] builds each reference's reader once.
    fn read(&self) -> Result<(), ShareError> {
        read_all(&self.file, |name| {
            self.pictures
                .get(name)
                .cloned()
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        })
    }

    /// The application's file.
    pub(crate) const fn file(&self) -> &AppFile {
        &self.file
    }

    /// The application's file, to change before it is saved.
    pub(crate) const fn file_mut(&mut self) -> &mut AppFile {
        &mut self.file
    }

    /// The application's file and its pictures, to save.
    pub(crate) fn into_parts(self) -> (AppFile, Pictures) {
        (self.file, self.pictures.into_iter().collect())
    }
}

/// What [`add_into`] adds: the pictures to save beside the application, and
/// the new ID of each value it added, by its ID in the shared file.
pub(crate) struct Added {
    /// The pictures the added values and references name.
    pub(crate) pictures: Pictures,
    /// The added values' new IDs, by their IDs in the shared file.
    pub(crate) values: BTreeMap<String, String>,
}

/// Adds the values and references of `added` to `target`, under IDs and
/// names that `target` has for none of its own, and answers the pictures
/// they name, to save beside it, with the values' new IDs. No new picture takes the name of one that
/// `target` names. The values read with the references that came with
/// them, and at `target`'s [size changes](AppFile::size_changes).
/// `target`'s window, anti-cheat class, and overlay stay as they are, and so
/// does its checked build, unless it has no value and `added` has: then it
/// takes `added`'s.
///
/// # Errors
///
/// Returns a [`ShareError`] when a value cannot be read at `target`'s size
/// changes, as the runtime would read it.
pub(crate) fn add_into(target: &mut AppFile, added: SharedApp) -> Result<Added, ShareError> {
    let SharedApp {
        file: mut adding,
        pictures,
    } = added;
    // A saved picture can outlive the ID that named it, such as one a
    // value's copy still names after the value is deleted, so an ID that
    // owns the name of a picture the target names is taken too. No ID has a
    // hyphen, so a picture's name starts with its owner's ID.
    let images = target.images();
    let owners = |prefix: &str| -> Vec<String> {
        images
            .iter()
            .filter_map(|image| image.strip_prefix(prefix)?.split('-').next())
            .map(str::to_owned)
            .collect()
    };
    let (pictured_references, pictured_values) = (owners("ref-"), owners(""));
    let mut ids: Vec<String> = target.references.iter().map(|it| it.id.clone()).collect();
    ids.extend(pictured_references);
    let mut names: Vec<String> = target.references.iter().map(|it| it.name.clone()).collect();
    let mut renamed = BTreeMap::new();
    for reference in &mut adding.references {
        let id = new_reference_id(&reference.name, &as_strs(&ids));
        reference.name = free_name(&as_strs(&names), &reference.name);
        names.push(reference.name.clone());
        ids.push(id.clone());
        renamed.insert(std::mem::replace(&mut reference.id, id.clone()), id);
    }
    let renamed_reference = |reference: &mut String| {
        if let Some(id) = renamed.get(reference.as_str()) {
            id.clone_into(reference);
        }
    };
    let mut ids: Vec<String> = target.values.iter().map(|it| it.id.clone()).collect();
    ids.extend(pictured_values);
    let mut names: Vec<String> = target.values.iter().map(|it| it.name.clone()).collect();
    let mut values = BTreeMap::new();
    for value in &mut adding.values {
        let id = new_value_id(&value.name, &as_strs(&ids));
        values.insert(std::mem::replace(&mut value.id, id.clone()), id);
        value.name = free_name(&as_strs(&names), &value.name);
        ids.push(value.id.clone());
        names.push(value.name.clone());
        if let CheckDef::Number { reference, .. } = &mut value.screen.check {
            renamed_reference(reference);
        }
        for fix in &mut value.screen.fixes {
            if let Some(reference) = &mut fix.reference {
                renamed_reference(reference);
            }
        }
    }
    adding.size_changes = target.size_changes;
    // Taken again under the new IDs, so each picture takes its new owner's
    // name, and read at the target's size changes.
    let mut held = 0;
    let adding = SharedApp::take(adding, &mut held, |name| {
        pictures
            .get(name)
            .cloned()
            .ok_or_else(|| ShareError::NoPicture(name.to_owned()))
    })?;
    adding.read()?;
    let (adding, pictures) = adding.into_parts();
    // One build is checked for all of an application's values, so a target
    // with values keeps its own, and one without takes the build the added
    // values were checked against.
    if target.values.is_empty() && !adding.values.is_empty() {
        target.checked = adding.checked;
    }
    target.references.extend(adding.references);
    target.values.extend(adding.values);
    Ok(Added { pictures, values })
}

/// `owned` as string slices.
fn as_strs(owned: &[String]) -> Vec<&str> {
    owned.iter().map(String::as_str).collect()
}

/// Leaves out of `file` what belongs to the machine it was saved on: the
/// overlay, and the names of the files its values and references were
/// imported from. A shared file says that its maker imported a value or a
/// reference, and not from which file of theirs.
fn strip(file: &mut AppFile) {
    file.overlay = None;
    for origin in file.origins_mut() {
        if let OriginDef::Imported { file: from } = origin {
            from.clear();
        }
    }
}

/// Hands `keep` each picture `picture` answers for the names in `file`,
/// which passed [`AppFile::check`], and names it in `file` as `keep` was
/// told.
///
/// Each picture is asked for once for each place that names it and takes
/// that place's own name: a sample's as [`sample_name`] numbers them, a
/// state's as [`state_image_name`] does, with a fix's pictures in the set
/// of its place among the fixes. A file made elsewhere can name a picture
/// anything a folder can hold, such as another value's next picture, which
/// a later save would overwrite.
///
/// Each picture's size is read from its header as it is taken and added to
/// `held`, and none is kept once `held` is more pixels than
/// [`LARGEST_PICTURE`]: a picture's pixels cost many times the bytes of a
/// file that compresses them, so the file's own limit bounds none.
fn share(
    file: &mut AppFile,
    held: &mut u64,
    mut picture: impl FnMut(&str) -> Result<Vec<u8>, ShareError>,
    mut keep: impl FnMut(String, Vec<u8>) -> Result<(), ShareError>,
) -> Result<(), ShareError> {
    let mut take = |image: &mut String,
                    name: String,
                    owner: &dyn Fn(SavedError) -> ShareError|
     -> Result<(), ShareError> {
        let bytes = picture(image)?;
        let size = Image::png_size(&bytes).map_err(|source| {
            owner(SavedError::Picture {
                name: image.clone(),
                source,
            })
        })?;
        *held = held.saturating_add(size.pixels());
        if *held > LARGEST_PICTURE.pixels() {
            return Err(ShareError::TooManyPixels);
        }
        keep(name.clone(), bytes)?;
        *image = name;
        Ok(())
    };
    for reference in &mut file.references {
        let owner = |source| ShareError::Reference {
            name: reference.name.clone(),
            source,
        };
        for (sample, number) in reference.samples.iter_mut().zip(1..) {
            take(
                &mut sample.image,
                sample_name(&reference.id, number),
                &owner,
            )?;
        }
    }
    for value in &mut file.values {
        let owner = |source| ShareError::Value {
            name: value.name.clone(),
            source,
        };
        if let CheckDef::State { states, .. } = &mut value.screen.check {
            for (state, number) in states.iter_mut().zip(1..) {
                take(
                    &mut state.image,
                    state_image_name(&value.id, None, number),
                    &owner,
                )?;
            }
        }
        for (fix, set) in value.screen.fixes.iter_mut().zip(1..) {
            for (image, number) in fix.images.iter_mut().zip(1..) {
                take(
                    image,
                    state_image_name(&value.id, Some(set), number),
                    &owner,
                )?;
            }
        }
    }
    Ok(())
}

/// Reads each value of `file` and each of its references, as the runtime
/// does, from the pictures `saved` answers for their names.
fn read_all(
    file: &AppFile,
    mut saved: impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<(), ShareError> {
    let mut readers = saved::Readers::new(&file.references);
    for value in &file.values {
        saved::build(&value.screen, &mut readers, file.size_changes, &mut saved).map_err(
            |source| ShareError::Value {
                name: value.name.clone(),
                source,
            },
        )?;
    }
    // A reference no value reads with is shared too, so it has to learn.
    for reference in &file.references {
        readers
            .reader(&reference.id, &mut saved)
            .map_err(|source| ShareError::Reference {
                name: reference.name.clone(),
                source,
            })?;
    }
    Ok(())
}

/// The bytes of the entry `name` of `archive`, or `None` when it has none.
/// `budget` is how many bytes the entries may still unpack to, which the
/// entry's own length is taken from: what an entry says its size is cannot
/// be trusted, so it is read only that far.
fn entry(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    budget: &mut usize,
) -> Result<Option<Vec<u8>>, ShareError> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(ShareError::Zip(error)),
    };
    // One byte past the budget tells an entry that fits from one that does
    // not.
    let limit = u64::try_from(*budget).map_or(u64::MAX, |budget| budget.saturating_add(1));
    let mut bytes = Vec::new();
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(ShareError::Read)?;
    *budget = budget
        .checked_sub(bytes.len())
        .ok_or(ShareError::TooLarge)?;
    Ok(Some(bytes))
}

/// What the user exports cannot be shared, or a shared file cannot be used.
/// Each reads as the end of a sentence about the file, such as "it holds no
/// application".
#[derive(Debug)]
pub(crate) enum ShareError {
    /// The bytes are not a zip file, or not one this build can read.
    Zip(ZipError),
    /// The file, or what it unpacks to, is larger than
    /// [`MAX_SHARED_BYTES`].
    TooLarge,
    /// The zip file holds two entries with one name.
    SameName,
    /// The zip file holds no [`SHARE_FILE`], so AppyTappy did not make it.
    NotShared,
    /// [`SHARE_FILE`] cannot be read.
    About(String),
    /// [`SHARE_FILE`] gives another format than [`SHARE_FORMAT`].
    Format(u32),
    /// [`SHARE_FILE`] lists no application.
    Empty,
    /// The zip file holds no `app.json` at the entry it names.
    NoAppFile(String),
    /// `app.json` cannot be used, such as one of another format.
    File(AppFileError),
    /// A picture an `app.json` names is not with it: by its entry's name in
    /// a file read, or with its application's name in one made.
    NoPicture(String),
    /// The pictures together hold more pixels than [`LARGEST_PICTURE`].
    TooManyPixels,
    /// A picture or an entry cannot be read.
    Read(io::Error),
    /// The zip file cannot be made.
    Pack(io::Error),
    /// The value named `name` cannot be read as saved.
    Value {
        /// The value's name.
        name: String,
        /// Why.
        source: SavedError,
    },
    /// The reference named `name` cannot learn its pictures.
    Reference {
        /// The reference's name.
        name: String,
        /// Why.
        source: SavedError,
    },
    /// [`AUTOMATIONS_FILE`] cannot be used, such as one of another format.
    Automations(AutomationsError),
    /// The picture `image` that a click of the automation named `automation`
    /// looks for is not a PNG file.
    ClickPicture {
        /// The automation's name.
        automation: String,
        /// The picture's name.
        image: String,
        /// Why.
        source: ImageError,
    },
    /// The automation named `name` cannot run with what the file holds.
    Automation {
        /// The automation's name.
        name: String,
        /// Why.
        problem: Box<Problem>,
    },
}

impl fmt::Display for ShareError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zip(ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED)) => {
                formatter.write_str("it is protected with a password")
            },
            // An entry packed another way than deflate is found when it is
            // read, so it comes as either error.
            Self::Zip(
                ZipError::UnsupportedArchive(_) | ZipError::CompressionMethodNotSupported(_),
            ) => formatter.write_str("it uses a compression AppyTappy can't read"),
            Self::Read(error) if error.kind() == io::ErrorKind::Unsupported => {
                formatter.write_str("it uses a compression AppyTappy can't read")
            },
            Self::Zip(_) => formatter.write_str("it is not a zip file AppyTappy can read"),
            Self::TooLarge => write!(
                formatter,
                "it holds more than {} MB",
                MAX_SHARED_BYTES / (1024 * 1024)
            ),
            Self::SameName => formatter.write_str("it holds two files with the same name"),
            Self::NotShared => formatter.write_str("it is not a file AppyTappy shares"),
            Self::About(error) => write!(formatter, "its {SHARE_FILE} is not valid: {error}"),
            Self::Format(format) => write!(
                formatter,
                "it has format {format}, but this version of AppyTappy reads format {SHARE_FORMAT}"
            ),
            Self::Empty => formatter.write_str("it holds no application"),
            Self::NoAppFile(name) => write!(formatter, "it holds no {name}"),
            Self::File(error) => write!(formatter, "{error}"),
            Self::NoPicture(name) => write!(formatter, "the picture {name} is missing"),
            Self::TooManyPixels => write!(
                formatter,
                "its pictures together hold more pixels than one {LARGEST_PICTURE} picture"
            ),
            Self::Read(error) => write!(formatter, "it cannot be read ({error})"),
            Self::Pack(error) => write!(formatter, "its file cannot be made ({error})"),
            Self::Value { name, source } => {
                write!(formatter, "the value {name} cannot be read: {source}")
            },
            Self::Reference { name, source } => {
                write!(formatter, "the reference {name} cannot be read: {source}")
            },
            Self::Automations(error) => write!(formatter, "{error}"),
            Self::ClickPicture {
                automation,
                image,
                source,
            } => write!(
                formatter,
                "the picture {image} of the automation {automation} cannot be read: {source}"
            ),
            Self::Automation { name, problem } => {
                write!(formatter, "the automation {name} cannot run: {problem}")
            },
        }
    }
}

impl Error for ShareError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Zip(error) => Some(error),
            Self::File(error) => Some(error),
            Self::Read(error) | Self::Pack(error) => Some(error),
            Self::Value { source, .. } | Self::Reference { source, .. } => Some(source),
            Self::Automations(error) => Some(error),
            Self::Automation { problem, .. } => Some(&**problem),
            Self::ClickPicture { source, .. } => Some(source),
            Self::TooLarge
            | Self::SameName
            | Self::NotShared
            | Self::About(_)
            | Self::Format(_)
            | Self::Empty
            | Self::NoAppFile(_)
            | Self::NoPicture(_)
            | Self::TooManyPixels => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use appytappy_config::anti_cheat::AntiCheatClass;
    use appytappy_config::app_file::{
        BuildDef, CheckedDef, FORMAT, FixDef, OverlayDef, ReferenceDef, RegionDef, SampleDef,
        ScreenDef, SizeChangesDef, SizeDef, StateDef, ValueDef, WindowDef,
    };
    use appytappy_config::window_match::WindowFacts;
    use appytappy_sources::screen::{Image, Size};
    use proptest::prelude::*;
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;

    /// An application named `name` with no values.
    fn app(name: &str) -> AppFile {
        AppFile {
            format: FORMAT,
            name: name.to_owned(),
            window: WindowDef::exact(WindowFacts {
                title: "Example App",
                class: "ExampleWindow",
                executable: "Example.exe",
            }),
            size_changes: SizeChangesDef::Often,
            anti_cheat: AntiCheatClass::None,
            overlay: None,
            checked: None,
            values: Vec::new(),
            references: Vec::new(),
        }
    }

    /// A PNG of `width` by `height` pixels, each the pixel `bgra`.
    fn png(width: u32, height: u32, bgra: [u8; 4]) -> Vec<u8> {
        let pixels = (0..height)
            .flat_map(|_row| 0..width)
            .flat_map(|_column| bgra)
            .collect();
        Image::new(Size { width, height }, pixels)
            .expect("matching length")
            .encode_png()
            .expect("encodes")
    }

    /// A state value with the ID `id` that covers a `width` by `height`
    /// window, and the name of its one state's picture.
    fn state_value(id: &str, width: u32, height: u32) -> (ValueDef, String) {
        let image = state_image_name(id, None, 1);
        let value = ValueDef {
            id: id.to_owned(),
            name: format!("Value {id}"),
            origin: OriginDef::ByHand,
            screen: ScreenDef {
                window_size: SizeDef { width, height },
                region: RegionDef {
                    x: 0,
                    y: 0,
                    width,
                    height,
                },
                check: CheckDef::State {
                    states: vec![StateDef {
                        name: "Shown".to_owned(),
                        image: image.clone(),
                    }],
                    tolerance: 4,
                },
                pin: None,
                reading_area: false,
                fixes: Vec::new(),
            },
        };
        (value, image)
    }

    /// The reference `digits`, which reads red text, with `samples` samples
    /// that each show `11`.
    fn digits(samples: usize) -> ReferenceDef {
        ReferenceDef {
            id: "digits".to_owned(),
            name: "Digits".to_owned(),
            origin: OriginDef::ByHand,
            samples: (1..=samples)
                .map(|number| SampleDef {
                    image: sample_name("digits", number),
                    text: "11".to_owned(),
                })
                .collect(),
            characters: None,
            guesses: false,
        }
    }

    /// A picture of `11`: two red strokes with gray around them, 5 by 4
    /// pixels drawn `scale` times larger.
    fn eleven(scale: u32) -> Vec<u8> {
        let wide = usize::try_from(scale).expect("small");
        let (red, gray) = ([0, 0, 255, 255], [40, 40, 40, 255]);
        let row = |cells: [[u8; 4]; 5]| {
            cells
                .iter()
                .flat_map(|pixel| pixel.repeat(wide))
                .collect::<Vec<u8>>()
                .repeat(wide)
        };
        let blank = row([gray; 5]);
        let strokes = row([gray, red, gray, red, gray]);
        let size = Size {
            width: scale.saturating_mul(5),
            height: scale.saturating_mul(4),
        };
        Image::new(size, [blank.clone(), strokes.repeat(2), blank].concat())
            .expect("matching length")
            .encode_png()
            .expect("encodes")
    }

    /// `Example App` with the state value `status`, and its picture.
    fn with_status() -> (AppFile, String, Vec<u8>) {
        let mut file = app("Example App");
        let (value, image) = state_value("status", 2, 2);
        file.values.push(value);
        (file, image, png(2, 2, [0, 0, 255, 255]))
    }

    /// A zip file of `entries`, as anyone could make one, each stored as it
    /// is or deflated.
    fn raw_zip(method: CompressionMethod, entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(method);
        for (name, bytes) in entries {
            zip.start_file(*name, options).expect("starts");
            zip.write_all(bytes).expect("packs");
        }
        zip.finish().expect("packs").into_inner()
    }

    /// The `share.json` of a file of `apps` applications.
    fn about(apps: usize) -> Vec<u8> {
        format!(r#"{{"format":1,"apps":{apps}}}"#).into_bytes()
    }

    /// A shared file of one application, whose folder holds `entries`, as
    /// anyone could make one, each stored as it is or deflated.
    fn zip_with(method: CompressionMethod, entries: &[(&str, &[u8])]) -> Vec<u8> {
        let about = about(1);
        let named: Vec<(String, &[u8])> = entries
            .iter()
            .map(|(name, bytes)| (format!("1/{name}"), *bytes))
            .collect();
        let entries: Vec<(&str, &[u8])> = std::iter::once((SHARE_FILE, about.as_slice()))
            .chain(named.iter().map(|(name, bytes)| (name.as_str(), *bytes)))
            .collect();
        raw_zip(method, &entries)
    }

    /// The one application of `shared`.
    fn only(shared: Shared) -> SharedApp {
        let [app] = <[SharedApp; 1]>::try_from(shared.into_parts().0).expect("one application");
        app
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        zip_with(CompressionMethod::Deflated, entries)
    }

    /// `picture` with `more` bytes after its end, which a PNG reader leaves
    /// unread and deflate packs to almost nothing.
    fn padded(picture: &[u8], more: usize) -> Vec<u8> {
        [picture, &vec![0; more]].concat()
    }

    /// What reading `bytes` says, as the user reads it.
    fn refusal(bytes: &[u8]) -> String {
        Shared::unpack(bytes)
            .expect_err("the file is refused")
            .to_string()
    }

    #[test]
    fn a_file_is_refused_for_what_it_lacks_or_cannot_be_read_as() {
        let (file, image, picture) = with_status();
        let json = file.to_json();
        assert_eq!(
            refusal(b"not a zip file"),
            "it is not a zip file AppyTappy can read"
        );
        assert_eq!(
            refusal(&zip_of(&[(&image, &picture)])),
            "it holds no 1/app.json"
        );
        assert_eq!(
            refusal(&zip_of(&[(APP_FILE, &[0xff, 0xfe])])),
            "the file is not valid: invalid utf-8 sequence of 1 bytes from index 0"
        );
        let newer = json.replace("\"format\": 1", "\"format\": 2");
        assert_eq!(
            refusal(&zip_of(&[(APP_FILE, newer.as_bytes()), (&image, &picture)])),
            "the file has format 2, but this version of AppyTappy reads format 1"
        );
        let unnamed = json.replace("\"name\": \"Example App\"", "\"name\": \" \"");
        assert_eq!(
            refusal(&zip_of(&[
                (APP_FILE, unnamed.as_bytes()),
                (&image, &picture)
            ])),
            "the application has no name",
            "a rule a saved file is held to"
        );
        assert_eq!(
            refusal(&zip_of(&[(APP_FILE, json.as_bytes())])),
            "the picture 1/status-1.png is missing"
        );
        // Refused from its header, or once its pixels are found missing,
        // each in the words a saved file's would be.
        for (bytes, read) in [(&b"text"[..], "no header"), (&header(2, 2), "no pixels")] {
            let unread = Shared::unpack(&zip_of(&[(APP_FILE, json.as_bytes()), (&image, bytes)]))
                .expect_err(read);
            assert_eq!(
                unread.to_string(),
                "the value Value status cannot be read: its picture status-1.png is not a PNG \
                 file it can read",
                "{read}"
            );
            assert!(
                unread.source().is_some_and(<dyn Error>::is::<SavedError>),
                "the cause is kept"
            );
        }
        let mut taught = app("Example App");
        taught.references.push(digits(1));
        for bytes in [&b"text"[..], &header(2, 2)] {
            let unread = Shared::unpack(&zip_of(&[
                (APP_FILE, taught.to_json().as_bytes()),
                ("ref-digits-1.png", bytes),
            ]))
            .expect_err("a reference no value reads with is read too");
            assert_eq!(
                unread.to_string(),
                "the reference Digits cannot be read: its picture ref-digits-1.png is not a PNG \
                 file it can read"
            );
            assert!(
                unread.source().is_some_and(<dyn Error>::is::<SavedError>),
                "the cause is kept"
            );
        }
        let other_size = png(3, 2, [0, 0, 255, 255]);
        assert!(
            refusal(&zip_of(&[
                (APP_FILE, json.as_bytes()),
                (&image, &other_size)
            ]))
            .starts_with("the value Value status cannot be read: "),
            "a picture of another size than its region"
        );
    }

    #[test]
    fn a_file_is_read_no_further_than_the_most_it_may_hold() {
        let (file, image, picture) = with_status();
        let json = file.to_json();
        let over = vec![b' '; MAX_SHARED_BYTES.checked_add(1).expect("fits")];
        assert_eq!(refusal(&over), "it holds more than 16 MB");
        // Spaces pack to almost nothing, so the zip file itself is small.
        let spaced = [json.as_bytes(), &over].concat();
        let bomb = zip_of(&[(APP_FILE, &spaced), (&image, &picture)]);
        assert!(bomb.len() < MAX_SHARED_BYTES / 16);
        assert_eq!(refusal(&bomb), "it holds more than 16 MB");
        // The budget is one for the whole file: each of two pictures fits
        // alone, in a zip file that is itself small, and both do not.
        let mut file = file;
        let (second, second_image) = state_value("other", 2, 2);
        file.values.push(second);
        let json = file.to_json();
        let large = padded(&picture, MAX_SHARED_BYTES / 16 * 9);
        let both = zip_of(&[
            (APP_FILE, json.as_bytes()),
            (&image, &large),
            (&second_image, &large),
        ]);
        assert!(both.len() < MAX_SHARED_BYTES / 16);
        assert_eq!(refusal(&both), "it holds more than 16 MB");
        let one = zip_of(&[
            (APP_FILE, json.as_bytes()),
            (&image, &large),
            (&second_image, &picture),
        ]);
        Shared::unpack(&one).expect("one such picture fits");
    }

    /// A PNG file whose header says its picture is `width` by `height`
    /// pixels, of 8-bit gray, with no pixels after it.
    fn header(width: u32, height: u32) -> Vec<u8> {
        let chunk = |kind: &[u8; 4], data: &[u8]| {
            let mut crc = flate2::Crc::new();
            crc.update(kind);
            crc.update(data);
            let length = u32::try_from(data.len()).expect("short");
            [
                &length.to_be_bytes()[..],
                kind,
                data,
                &crc.sum().to_be_bytes(),
            ]
            .concat()
        };
        let size = [width.to_be_bytes(), height.to_be_bytes()].concat();
        [
            &b"\x89PNG\r\n\x1a\n"[..],
            &chunk(b"IHDR", &[&size[..], &[8, 0, 0, 0, 0]].concat()),
            &chunk(b"IEND", &[]),
        ]
        .concat()
    }

    /// What importing state values with pictures of `sizes` says, whose
    /// headers alone give their sizes.
    fn refusal_of_sizes(sizes: &[(u32, u32)]) -> String {
        let mut file = app("Example App");
        let mut pictures = Vec::new();
        for (number, &(width, height)) in sizes.iter().enumerate() {
            let (value, image) = state_value(&format!("value_{number}"), width, height);
            file.values.push(value);
            pictures.push((image, header(width, height)));
        }
        let json = file.to_json();
        let entries: Vec<(&str, &[u8])> = std::iter::once((APP_FILE, json.as_bytes()))
            .chain(
                pictures
                    .iter()
                    .map(|(name, bytes)| (name.as_str(), bytes.as_slice())),
            )
            .collect();
        refusal(&zip_of(&entries))
    }

    const TOO_MANY_PIXELS: &str =
        "its pictures together hold more pixels than one 7680x4320 picture";

    #[test]
    fn no_picture_is_decoded_past_the_pixels_one_picture_may_hold() {
        // Two halves of the largest picture are read, and found to have no
        // pixels after their headers.
        assert_eq!(
            refusal_of_sizes(&[(7680, 2160), (7680, 2160)]),
            "the value Value value_0 cannot be read: its picture value_0-1.png is not a PNG \
             file it can read"
        );
        // One row more is refused before either is decoded.
        assert_eq!(
            refusal_of_sizes(&[(7680, 2160), (7680, 2161)]),
            TOO_MANY_PIXELS
        );
        // Each picture is held to what AppyTappy reads, whatever the total.
        let wide = Shared::unpack(&{
            let (mut file, image, _picture) = with_status();
            file.values[0].screen.window_size.width = 8193;
            file.values[0].screen.region.width = 8193;
            zip_of(&[
                (APP_FILE, file.to_json().as_bytes()),
                (&image, &header(8193, 2)),
            ])
        })
        .expect_err("wider than AppyTappy reads");
        assert_eq!(
            wide.to_string(),
            "the value Value status cannot be read: its picture status-1.png is 8193x2, larger \
             than AppyTappy reads"
        );
        assert!(wide.source().is_some(), "the cause is kept");
    }

    /// A number value with the ID `id` that reads an 8 by 4 region with the
    /// reference `digits`.
    fn number_value(id: &str) -> ValueDef {
        let (mut value, _image) = state_value(id, 8, 4);
        value.screen.check = CheckDef::Number {
            reference: "digits".to_owned(),
            whole: false,
            characters: None,
        };
        value
    }

    #[test]
    fn checking_a_file_reads_each_reference_s_pictures_once() {
        // One reference with one sample, which three values read with.
        let mut file = app("Example App");
        file.references.push(digits(1));
        file.values = ["first", "second", "third"].map(number_value).to_vec();
        let picture = eleven(2);
        let mut asked = Vec::new();
        read_all(&file, |name| {
            asked.push(name.to_owned());
            Ok(picture.clone())
        })
        .expect("each value reads");
        assert_eq!(asked, [file.references[0].samples[0].image.clone()]);
    }

    proptest! {
        #[test]
        fn an_import_is_refused_when_its_pictures_hold_more_pixels_than_one_may(
            sizes in prop::collection::vec((1_u32..=7680, 1_u32..=4320), 1..4),
        ) {
            let pixels = sizes.iter().try_fold(0_u64, |sum, &(width, height)| {
                u64::from(width)
                    .checked_mul(u64::from(height))
                    .and_then(|pixels| sum.checked_add(pixels))
            });
            let over = pixels.expect("fits") > LARGEST_PICTURE.pixels();
            prop_assert_eq!(refusal_of_sizes(&sizes) == TOO_MANY_PIXELS, over);
        }
    }

    #[test]
    fn an_application_that_could_not_be_imported_is_not_packed() {
        let (file, image, picture) = with_status();
        let large = padded(&picture, MAX_SHARED_BYTES);
        let held = |name: &str| {
            assert_eq!(name, image);
            Ok(large.clone())
        };
        Shared::new(vec![file.clone()], Vec::new(), |_holder, name| held(name))
            .expect("each value reads");
        assert_eq!(
            pack_with(vec![file], Vec::new(), |_holder, name, _most| held(name))
                .expect_err("too large to import")
                .to_string(),
            "it holds more than 16 MB"
        );
    }

    #[test]
    fn no_picture_is_read_past_the_most_an_export_holds() {
        let mut file = app("Example App");
        let mut pictures = BTreeMap::new();
        for (id, more) in [
            ("first", MAX_SHARED_BYTES / 2),
            ("second", MAX_SHARED_BYTES / 2),
            ("third", 0),
        ] {
            let (value, image) = state_value(id, 2, 2);
            file.values.push(value);
            pictures.insert(image, padded(&png(2, 2, [0, 0, 255, 255]), more));
        }
        let mut asked = Vec::new();
        let refused = pack_with(vec![file], Vec::new(), |_holder, name, most| {
            assert_eq!(most, 16 * 1024 * 1024, "no picture is read past the most");
            asked.push(name.to_owned());
            Ok(pictures[name].clone())
        })
        .expect_err("too large to export");
        assert_eq!(refused.to_string(), "it holds more than 16 MB");
        assert_eq!(
            asked,
            [
                state_image_name("first", None, 1),
                state_image_name("second", None, 1)
            ],
            "the third picture is never read"
        );
    }

    #[test]
    fn a_zip_file_packed_another_way_says_so() {
        let (file, _image, _picture) = with_status();
        let mut bytes = zip_with(
            CompressionMethod::Stored,
            &[(APP_FILE, file.to_json().as_bytes())],
        );
        // The method is the two bytes 8 past an entry's signature and 10
        // past its signature in the list of entries; 12 is bzip2.
        for (signature, at) in [(b"PK\x03\x04", 8_usize), (b"PK\x01\x02", 10)] {
            let found = bytes
                .windows(4)
                .rposition(|window| window == signature)
                .expect("one entry");
            bytes[found.checked_add(at).expect("small")] = 12;
        }
        assert_eq!(
            refusal(&bytes),
            "it uses a compression AppyTappy can't read"
        );
    }

    #[test]
    fn a_zip_file_with_a_password_says_so() {
        let (file, _image, _picture) = with_status();
        let mut bytes = zip_of(&[(APP_FILE, file.to_json().as_bytes())]);
        // The lowest bit of the flags says an entry is encrypted. They are 6
        // bytes past an entry's signature and 8 past the one that lists it.
        for at in 0..bytes.len() {
            let flags = match bytes[at..].first_chunk() {
                Some(b"PK\x03\x04") => 6,
                Some(b"PK\x01\x02") => 8,
                _ => continue,
            };
            bytes[at..][flags] |= 1;
        }
        assert_eq!(refusal(&bytes), "it is protected with a password");
    }

    #[test]
    fn a_zip_file_with_two_entries_of_one_name_is_refused() {
        let (file, image, picture) = with_status();
        // No zip writer packs two entries with one name, so the second
        // one's name is changed after: in the entry and in the list.
        let other = image.replace("status", "statuz");
        let mut bytes = zip_of(&[
            (APP_FILE, file.to_json().as_bytes()),
            (&image, &picture),
            (&other, b"another picture"),
        ]);
        Shared::unpack(&bytes).expect("reads while the names differ");
        let mut renamed = 0_u8;
        for at in 0..bytes.len() {
            if bytes[at..].starts_with(other.as_bytes()) {
                bytes[at..][..image.len()].copy_from_slice(image.as_bytes());
                renamed = renamed.checked_add(1).expect("two names");
            }
        }
        assert_eq!(renamed, 2);
        assert_eq!(refusal(&bytes), "it holds two files with the same name");
    }

    #[test]
    fn a_file_of_exactly_the_most_an_import_reads_is_read() {
        let (file, image, picture) = with_status();
        let json = file.to_json();
        // An entry the file does not name is not read, so it only makes
        // the zip file larger: stored, by a byte for each of its own.
        let sized = |padding: usize| {
            zip_with(
                CompressionMethod::Stored,
                &[
                    (APP_FILE, json.as_bytes()),
                    (&image, &picture),
                    ("padding", &vec![0; padding]),
                ],
            )
        };
        let rest = MAX_SHARED_BYTES
            .checked_sub(sized(0).len())
            .expect("a small file");
        let most = sized(rest);
        assert_eq!(most.len(), MAX_SHARED_BYTES);
        Shared::unpack(&most).expect("the most a file may be");
        let over = sized(rest.checked_add(1).expect("fits"));
        assert_eq!(refusal(&over), "it holds more than 16 MB");
    }

    #[test]
    fn an_entry_that_cannot_be_read_says_why() {
        let unread = ShareError::Read(io::Error::other("the disk failed"));
        assert_eq!(unread.to_string(), "it cannot be read (the disk failed)");
    }

    #[test]
    fn a_file_that_cannot_be_made_does_not_read_as_one_that_cannot_be_read() {
        let failed = ShareError::Pack(io::Error::other("disk full"));
        assert_eq!(failed.to_string(), "its file cannot be made (disk full)");
        assert!(failed.source().is_some(), "the cause is kept");
    }

    #[test]
    fn each_picture_takes_the_name_a_saved_file_gives_it() {
        let (mut file, _image, red) = with_status();
        let blue = png(2, 2, [255, 0, 0, 255]);
        let (mut other, _own) = state_value("other", 2, 2);
        // Each value's picture named as the other's next would be, a fix
        // that shares its value's picture, and a sample named as a state.
        let CheckDef::State { states, .. } = &mut file.values[0].screen.check else {
            panic!("a state check");
        };
        "other-2.png".clone_into(&mut states[0].image);
        file.values[0].screen.fixes.push(FixDef {
            window_size: SizeDef {
                width: 4,
                height: 4,
            },
            region: RegionDef {
                x: 0,
                y: 0,
                width: 2,
                height: 2,
            },
            images: vec!["other-2.png".to_owned()],
            reference: None,
        });
        let CheckDef::State { states, .. } = &mut other.screen.check else {
            panic!("a state check");
        };
        "status-1.png".clone_into(&mut states[0].image);
        file.values.push(other);
        let mut digits = digits(1);
        "status-2.png".clone_into(&mut digits.samples[0].image);
        file.references.push(digits);
        let eleven = eleven(1);
        let bytes = zip_of(&[
            (APP_FILE, file.to_json().as_bytes()),
            ("other-2.png", &red),
            ("status-1.png", &blue),
            ("status-2.png", &eleven),
        ]);
        let (unpacked, pictures) = only(Shared::unpack(&bytes).expect("reads")).into_parts();
        assert_eq!(
            unpacked.images(),
            [
                "ref-digits-1.png",
                "status-1.png",
                "status-1-1.png",
                "other-1.png"
            ]
        );
        assert_eq!(
            pictures,
            [
                ("other-1.png".to_owned(), blue),
                ("ref-digits-1.png".to_owned(), eleven),
                ("status-1-1.png".to_owned(), red.clone()),
                ("status-1.png".to_owned(), red),
            ],
            "each value reads what it read, from a picture of its own"
        );
    }

    #[test]
    fn only_what_the_file_names_is_taken_and_the_overlay_is_left_out() {
        let (mut file, image, picture) = with_status();
        file.overlay = Some(OverlayDef {
            enabled: true,
            panel: None,
        });
        let theirs = OriginDef::Imported {
            file: "their-file.zip".to_owned(),
        };
        file.values[0].origin = theirs.clone();
        file.references.push(ReferenceDef {
            origin: theirs,
            ..digits(1)
        });
        let sample = sample_name("digits", 1);
        let json = file.to_json();
        let bytes = zip_of(&[
            ("unnamed.png", &picture),
            ("../outside.png", &picture),
            ("program.exe", b"MZ"),
            (APP_FILE, json.as_bytes()),
            (&image, &picture),
            (&sample, &eleven(1)),
        ]);
        let (read, pictures) = only(Shared::unpack(&bytes).expect("reads")).into_parts();
        file.overlay = None;
        let imported = OriginDef::Imported {
            file: String::new(),
        };
        file.values[0].origin = imported.clone();
        file.references[0].origin = imported;
        assert_eq!(read, file, "without what belongs to its maker's machine");
        assert_eq!(pictures, [(sample, eleven(1)), (image, picture)]);
    }

    #[test]
    fn a_file_is_refused_unless_it_says_what_it_holds() {
        let (file, image, picture) = with_status();
        let json = file.to_json();
        assert_eq!(
            refusal(&raw_zip(
                CompressionMethod::Deflated,
                &[(APP_FILE, json.as_bytes()), (&image, &picture)]
            )),
            "it is not a file AppyTappy shares",
            "an application's folder alone"
        );
        let with = |about: &[u8]| {
            refusal(&raw_zip(
                CompressionMethod::Deflated,
                &[
                    (SHARE_FILE, about),
                    ("1/app.json", json.as_bytes()),
                    (&format!("1/{image}"), &picture),
                ],
            ))
        };
        assert_eq!(
            with(br#"{"format":2,"apps":1}"#),
            "it has format 2, but this version of AppyTappy reads format 1"
        );
        assert_eq!(with(&about(0)), "it holds no application");
        assert_eq!(with(&about(2)), "it holds no 2/app.json");
        assert_eq!(
            with(br#"{"format":1,"apps":1,"automations":[]}"#),
            "its share.json is not valid: unknown field `automations`, expected `format` or \
             `apps` at line 1 column 34"
        );
    }

    #[test]
    fn the_pictures_of_every_application_count_against_one_budget() {
        let mut first = app("First");
        let mut second = app("Second");
        let (value, image) = state_value("half", 7680, 2160);
        first.values.push(value.clone());
        second.values.push(value);
        let half = header(7680, 2160);
        let (one, two) = (first.to_json(), second.to_json());
        let entries = |second_picture: &[u8]| {
            raw_zip(
                CompressionMethod::Deflated,
                &[
                    (SHARE_FILE, &about(2)),
                    ("1/app.json", one.as_bytes()),
                    (&format!("1/{image}"), &half),
                    ("2/app.json", two.as_bytes()),
                    (&format!("2/{image}"), second_picture),
                ],
            )
        };
        // Two halves of the largest picture are read, and found to have no
        // pixels after their headers.
        assert!(refusal(&entries(&half)).ends_with("is not a PNG file it can read"));
        assert_eq!(refusal(&entries(&header(7680, 2161))), TOO_MANY_PIXELS);
    }

    /// An automation, turned on, that presses keys and clicks on the picture
    /// `image` in the application `app` when the value `status` of `app`
    /// shows `Shown`.
    fn clicking_automation(app: &str, image: &str) -> AutomationDef {
        use appytappy_config::automation_file::{
            ClickAtDef, ClickButtonDef, ClickDeliveryDef, PointDef, TargetDef, WhenDef,
        };
        use appytappy_config::rule::Comparison;
        AutomationDef {
            id: "press".to_owned(),
            name: "Press".to_owned(),
            enabled: true,
            when: WhenDef {
                app: app.to_owned(),
                value: "status".to_owned(),
                is: Comparison::Equals,
                target: TargetDef::State("Shown".to_owned()),
            },
            actions: vec![
                ActionDef::Keys {
                    keys: "Ctrl+M".to_owned(),
                },
                ActionDef::Click {
                    app: app.to_owned(),
                    button: ClickButtonDef::Left,
                    delivery: ClickDeliveryDef::Cursor,
                    return_focus: true,
                    at: ClickAtDef::Picture {
                        image: image.to_owned(),
                        window_size: SizeDef {
                            width: 100,
                            height: 50,
                        },
                        search: RegionDef {
                            x: 0,
                            y: 0,
                            width: 20,
                            height: 20,
                        },
                        press: PointDef { x: 1, y: 1 },
                        tolerance: 20,
                    },
                },
            ],
            undo: Vec::new(),
            cooldown_ms: 0,
            release_ms: 1000,
        }
    }

    #[test]
    fn a_shared_automation_is_held_to_what_the_runtime_runs_whatever_class_the_file_gives() {
        let (mut file, image, picture) = with_status();
        // The importer sets the class, so one that forbids keys is no
        // reason to refuse an automation that presses them.
        file.anti_cheat = AntiCheatClass::KernelLevel;
        let json = file.to_json();
        let button = png(4, 4, [9, 9, 9, 255]);
        let listed = |automation: AutomationDef| {
            AutomationsFile {
                format: AUTOMATIONS_FORMAT,
                automations: vec![automation],
            }
            .to_json()
        };
        let shared = |automations: &str, click: &[u8]| {
            raw_zip(
                CompressionMethod::Deflated,
                &[
                    (SHARE_FILE, &about(1)),
                    ("1/app.json", json.as_bytes()),
                    (&format!("1/{image}"), &picture),
                    (AUTOMATIONS_FILE, automations.as_bytes()),
                    ("clicks/button.png", click),
                ],
            )
        };
        let read = Shared::unpack(&shared(
            &listed(clicking_automation("1", "button.png")),
            &button,
        ))
        .expect("unpacks");
        let mut expected = clicking_automation("1", "click-1.png");
        expected.enabled = false;
        assert_eq!(
            read.automations(),
            [expected],
            "turned off, with its picture named as the file names its own"
        );
        assert_eq!(
            read.into_parts().1.into_parts().1,
            BTreeMap::from([("click-1.png".to_owned(), button.clone())])
        );
        assert_eq!(
            refusal(&shared(
                &listed(clicking_automation("2", "button.png")),
                &button
            )),
            "the automation Press cannot run: its application 2 is no longer saved or cannot be \
             read"
        );
        let mut elsewhere = clicking_automation("1", "button.png");
        "missing".clone_into(&mut elsewhere.when.value);
        assert_eq!(
            refusal(&shared(&listed(elsewhere), &button)),
            "the automation Press cannot run: Example App no longer has the value it watches"
        );
        assert_eq!(
            refusal(&shared(
                &listed(clicking_automation("1", "other.png")),
                &button
            )),
            "the picture clicks/other.png is missing"
        );
        assert_eq!(
            refusal(&shared(
                &listed(clicking_automation("1", "button.png")),
                b"not a png"
            )),
            "the picture button.png of the automation Press cannot be read: the PNG file could \
             not be decoded"
        );
        assert_eq!(
            refusal(&shared(
                &listed(clicking_automation("1", "button.png")),
                &header(7680, 4320)
            )),
            TOO_MANY_PIXELS,
            "a click's picture counts against the pixels the file may hold"
        );
        assert!(
            refusal(&shared(r#"{"format":99,"automations":[]}"#, &button))
                .starts_with("the automations file has format 99")
        );
    }

    #[test]
    fn click_pictures_may_fill_the_pixel_budget_but_not_pass_it() {
        let mut file = app("Example App");
        let (value, image) = state_value("status", 7680, 2160);
        file.values.push(value);
        let json = file.to_json();
        let automations = AutomationsFile {
            format: AUTOMATIONS_FORMAT,
            automations: vec![clicking_automation("1", "button.png")],
        }
        .to_json();
        let half = header(7680, 2160);
        let shared = |click: &[u8]| {
            raw_zip(
                CompressionMethod::Deflated,
                &[
                    (SHARE_FILE, &about(1)),
                    ("1/app.json", json.as_bytes()),
                    (&format!("1/{image}"), &half),
                    (AUTOMATIONS_FILE, automations.as_bytes()),
                    ("clicks/button.png", click),
                ],
            )
        };
        // Exactly the budget is taken, then found to have no pixels after
        // the headers.
        assert!(refusal(&shared(&half)).ends_with("is not a PNG file it can read"));
        assert_eq!(refusal(&shared(&header(7680, 2161))), TOO_MANY_PIXELS);
    }

    #[test]
    fn what_is_added_to_a_saved_application_takes_ids_names_and_pictures_of_its_own() {
        let mut target = app("Mine");
        target.size_changes = SizeChangesDef::Rarely;
        target.anti_cheat = AntiCheatClass::KernelLevel;
        target.references.push(digits(1));
        target.values.push(number_value("score"));
        // A copy that names the picture of a deleted value, whose ID the
        // added status value would otherwise take.
        let (mut copy, _image) = state_value("copy", 2, 2);
        let CheckDef::State { states, .. } = &mut copy.screen.check else {
            panic!("a state check");
        };
        "value_status-1.png".clone_into(&mut states[0].image);
        target.values.push(copy);
        target.checked = Some(CheckedDef {
            build: BuildDef {
                version: Some("1".to_owned()),
                size: 1,
                modified: 1,
            },
            at: 1,
        });
        let before = target.clone();
        // Their `x` is named as the target's `digits` is, and their
        // `digits` takes another ID, so each renamed reference must be
        // found by its old ID.
        let mut theirs = app("Theirs");
        theirs.references.push(ReferenceDef {
            id: "x".to_owned(),
            samples: vec![SampleDef {
                image: sample_name("x", 1),
                text: "11".to_owned(),
            }],
            ..digits(1)
        });
        theirs.references.push(ReferenceDef {
            name: "Other".to_owned(),
            ..digits(1)
        });
        let mut score = number_value("score");
        score.screen.check = CheckDef::Number {
            reference: "x".to_owned(),
            whole: false,
            characters: None,
        };
        score.screen.fixes.push(FixDef {
            window_size: SizeDef {
                width: 16,
                height: 8,
            },
            region: RegionDef {
                x: 0,
                y: 0,
                width: 8,
                height: 4,
            },
            images: Vec::new(),
            reference: Some("digits".to_owned()),
        });
        theirs.values.push(score);
        let (status, status_image) = state_value("status", 2, 2);
        theirs.values.push(status);
        theirs.checked = None;
        let blue = png(2, 2, [255, 0, 0, 255]);
        let held = BTreeMap::from([
            (sample_name("x", 1), eleven(2)),
            (sample_name("digits", 1), eleven(1)),
            (status_image, blue.clone()),
        ]);
        let added = SharedApp::take(theirs, &mut 0, |name| Ok(held[name].clone())).expect("takes");
        let Added { pictures, .. } = add_into(&mut target, added).expect("adds");
        let ids = |file: &AppFile| -> Vec<(String, String)> {
            file.references
                .iter()
                .map(|it| (it.id.clone(), it.name.clone()))
                .chain(
                    file.values
                        .iter()
                        .map(|it| (it.id.clone(), it.name.clone())),
                )
                .collect()
        };
        assert_eq!(
            ids(&target),
            [
                ("digits", "Digits"),
                ("digits_2", "Digits 2"),
                ("other", "Other"),
                ("score", "Value score"),
                ("copy", "Value copy"),
                ("value_score", "Value score 2"),
                ("value_status_2", "Value status"),
            ]
            .map(|(id, name)| (id.to_owned(), name.to_owned()))
        );
        let added = &target.values[2].screen;
        assert_eq!(
            (&added.check, added.fixes[0].reference.as_deref()),
            (
                &CheckDef::Number {
                    reference: "digits_2".to_owned(),
                    whole: false,
                    characters: None,
                },
                Some("other")
            ),
            "it reads with the references that came with it"
        );
        assert_eq!(
            pictures,
            [
                ("ref-digits_2-1.png".to_owned(), eleven(2)),
                ("ref-other-1.png".to_owned(), eleven(1)),
                ("value_status_2-1.png".to_owned(), blue),
            ],
            "no picture the target names is written over"
        );
        assert_eq!(
            (
                target.window,
                target.size_changes,
                target.anti_cheat,
                target.checked
            ),
            (
                before.window,
                before.size_changes,
                before.anti_cheat,
                before.checked
            ),
            "the saved application's own settings stay"
        );
    }

    #[test]
    fn an_application_without_values_takes_the_build_its_added_values_were_checked_against() {
        let mut target = app("Mine");
        let mut theirs = app("Theirs");
        let (status, status_image) = state_value("status", 2, 2);
        theirs.values.push(status);
        let checked = CheckedDef {
            build: BuildDef {
                version: Some("2".to_owned()),
                size: 2,
                modified: 2,
            },
            at: 2,
        };
        theirs.checked = Some(checked.clone());
        let picture = png(2, 2, [255, 0, 0, 255]);
        let added = SharedApp::take(theirs, &mut 0, |name| {
            assert_eq!(name, status_image);
            Ok(picture.clone())
        })
        .expect("takes");
        add_into(&mut target, added).expect("adds");
        assert_eq!(target.checked, Some(checked));
    }

    prop_compose! {
        /// A definition that can be shared and its pictures by name: a few
        /// state values, each with a picture of its own size and pixels,
        /// and a reference or none with a few samples.
        fn shared()(
            name in "[A-Za-z][A-Za-z0-9 ]{0,20}",
            pictures in prop::collection::vec((1_u32..6, 1_u32..6, any::<[u8; 3]>()), 0..4),
            samples in prop::collection::vec(1_u32..4, 0..3),
            checked in prop::option::of((any::<u32>(), any::<u32>(), prop::option::of("[0-9.]{1,8}"))),
            origin in prop_oneof![
                Just(OriginDef::ByHand),
                Just(OriginDef::Recording),
                "[a-z]{0,8}".prop_map(|file| OriginDef::Imported { file }),
            ],
            anti_cheat in prop::sample::select(vec![
                AntiCheatClass::None,
                AntiCheatClass::UserMode,
                AntiCheatClass::KernelLevel,
                AntiCheatClass::Unknown,
            ]),
        ) -> (AppFile, BTreeMap<String, Vec<u8>>) {
            let mut file = app(&name);
            file.anti_cheat = anti_cheat;
            file.checked = checked.map(|(size, at, version)| CheckedDef {
                build: BuildDef { version, size: size.into(), modified: at.into() },
                at: at.into(),
            });
            let mut held = BTreeMap::new();
            for (number, (width, height, [blue, green, red])) in pictures.into_iter().enumerate() {
                let (mut value, image) = state_value(&format!("value_{number}"), width, height);
                value.origin = origin.clone();
                file.values.push(value);
                held.insert(image, png(width, height, [blue, green, red, 255]));
            }
            if !samples.is_empty() {
                let mut reference = digits(samples.len());
                reference.origin = origin;
                for (sample, scale) in reference.samples.iter().zip(samples) {
                    held.insert(sample.image.clone(), eleven(scale));
                }
                file.references.push(reference);
            }
            (file, held)
        }
    }

    proptest! {
        #[test]
        fn what_is_packed_unpacks_as_it_is_shared(apps in prop::collection::vec(shared(), 1..4)) {
            let files: Vec<AppFile> = apps.iter().map(|(file, _held)| file.clone()).collect();
            let picture = |holder: Holder, name: &str| {
                let Holder::App(index) = holder else {
                    panic!("no automation is shared");
                };
                Ok(apps[index].1[name].clone())
            };
            let shared = Shared::new(files.clone(), Vec::new(), picture).expect("every value reads");
            let packed = pack_with(files, Vec::new(), |holder, name, _most| picture(holder, name))
                .expect("packs");
            prop_assert_eq!(Shared::unpack(&packed).expect("unpacks"), shared);
        }
    }
}
