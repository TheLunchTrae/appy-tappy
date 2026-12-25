//! Exporting what the user shares as one file, and importing such a file.
//!
//! An import never replaces anything. Each application in the file is saved
//! as a new application, under a new ID and a name no saved application has,
//! or its values and references are added to a saved application, under IDs
//! and names of their own there. The user picks a new application's
//! anti-cheat class, so the class in the file sets nothing, and an
//! application that is added to keeps its own. The automations the file
//! holds are saved turned off, under names and IDs no saved automation has,
//! so none runs until the user turns it on.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::io;

use appytappy_config::anti_cheat::AntiCheatClass;
use appytappy_config::app_file::{AppFile, OriginDef};
use appytappy_config::automation_file::{ActionDef, AutomationDef};
use appytappy_config::store::AppStore;
use serde::{Deserialize, Serialize};

use crate::applications;
use crate::automations;
use crate::check_spec::Pictures;
use crate::sharing::{self, OpenApps, ShareError, Shared, app_label, check_automation};
use crate::stores::{SavedApp, Stores};
use crate::words::{free_name, sentence};

use super::host::Host;
use super::{Changed, Owner};

/// The longest file name an import keeps as where it came from, in
/// characters.
const MAX_FROM_CHARS: usize = 60;

/// What the user exports.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum ExportScope {
    /// A saved application with all its values and references.
    App {
        /// The application's ID.
        app: String,
    },
    /// One value of a saved application, with the references it reads with.
    Value {
        /// The application's ID.
        app: String,
        /// The value's ID.
        value: String,
    },
    /// One reference of a saved application, without a value.
    Reference {
        /// The application's ID.
        app: String,
        /// The reference's ID.
        reference: String,
    },
    /// Every saved application that can be read.
    Everything,
}

/// Which automations an export holds, as the export dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExportView {
    /// The names of the automations the file holds.
    pub(crate) automations: Vec<String>,
    /// The automations that watch a value the file holds and stay out of
    /// it.
    pub(crate) left_out: Vec<LeftOut>,
}

/// An automation an export leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftOut {
    /// Its name.
    pub(crate) name: String,
    /// Why, as a sentence.
    pub(crate) why: String,
}

/// A shared file as the import dialog shows it, before anything is saved.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct SharedView {
    /// The file's applications, in its order.
    pub(crate) apps: Vec<SharedAppView>,
    /// The file's automations, turned off, each naming an application by its
    /// place among `apps`, counted from 1.
    pub(crate) automations: Vec<AutomationDef>,
}

/// One application of a shared file, as the import dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct SharedAppView {
    /// The application's file as the shared file holds it, with the
    /// anti-cheat class its maker set.
    pub(crate) file: AppFile,
    /// The name to offer for a new application: the file's, or that with a
    /// number when a saved application, or one before it in the file, has
    /// it already.
    pub(crate) name: String,
    /// The saved applications for the same executable, which it can be
    /// added to.
    pub(crate) matches: Vec<AppChoice>,
}

/// A saved application an import can add to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppChoice {
    /// Its ID.
    pub(crate) id: String,
    /// Its name.
    pub(crate) name: String,
}

/// What the user chose for an import.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ImportSpec {
    /// The name of the file the bytes came from, kept as where the values
    /// and references were imported from.
    pub(crate) from: String,
    /// What to do with each of the file's applications, in its order.
    pub(crate) apps: Vec<AppImport>,
}

/// What an import does with one application of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum AppImport {
    /// Saves it as a new application.
    #[serde(rename_all = "camelCase")]
    New {
        /// The application's name.
        name: String,
        /// The anti-cheat class the user confirmed, which is saved whatever
        /// the file holds.
        anti_cheat: AntiCheatClass,
    },
    /// Adds its values and references to a saved application.
    Into {
        /// The saved application's ID.
        app: String,
    },
}

/// A saved application an import adds to: its file before the import, its
/// file with what the import adds, and the pictures that adds.
struct Adding {
    before: AppFile,
    after: AppFile,
    pictures: Pictures,
}

/// Where an import saves one application of the file.
enum Target {
    /// As the new application at this place among the new ones.
    New(usize),
    /// Into the saved application `app`, with the new ID of each value it
    /// added, by its ID in the file.
    Into {
        app: String,
        values: BTreeMap<String, String>,
    },
}

/// What an export holds: what to call it, the applications with their saved
/// ones, and the automations, naming the applications by
/// [`app_label`], with those it leaves out.
struct Gathered {
    what: String,
    apps: Vec<(AppFile, SavedApp)>,
    automations: Vec<AutomationDef>,
    left_out: Vec<LeftOut>,
}

impl<H: Host> Owner<H> {
    /// What `scope` names, as the bytes of a file to share.
    pub(crate) fn export_shared(&self, scope: &ExportScope) -> Result<Vec<u8>, String> {
        let stores = self.stores()?;
        let Gathered {
            what,
            apps,
            automations,
            ..
        } = gather(stores, scope)?;
        sharing::pack(&apps, automations, |name| stores.automations.picture(name))
            .map_err(|error| cannot_export(&what, &error))
    }

    /// Which automations the export of `scope` holds and which it leaves
    /// out, for the export dialog. Nothing is saved.
    pub(crate) fn preview_export(&self, scope: &ExportScope) -> Result<ExportView, String> {
        let Gathered {
            automations,
            left_out,
            ..
        } = gather(self.stores()?, scope)?;
        Ok(ExportView {
            automations: automations
                .into_iter()
                .map(|automation| automation.name)
                .collect(),
            left_out,
        })
    }

    /// What the shared file `bytes`, named `from`, holds, for the user to
    /// look over before it is imported. Nothing is saved.
    pub(crate) fn read_shared(&self, bytes: &[u8], from: &str) -> Result<SharedView, String> {
        let shared = unpack(bytes, &file_label(from))?;
        let saved = self
            .stores()?
            .apps
            .load()
            .map_err(|error| error.to_string())?;
        let readable: Vec<(&str, &AppFile)> = saved
            .iter()
            .filter_map(|app| app.file.as_ref().ok().map(|file| (app.id.as_str(), file)))
            .collect();
        let mut taken: Vec<String> = readable
            .iter()
            .map(|(_id, file)| file.name.clone())
            .collect();
        let apps = shared
            .apps()
            .iter()
            .map(|app| {
                let file = app.file().clone();
                let name = free_name(
                    &taken.iter().map(String::as_str).collect::<Vec<_>>(),
                    &file.name,
                );
                taken.push(name.clone());
                let matches = readable
                    .iter()
                    .filter(|(_id, saved)| {
                        saved
                            .window
                            .executable
                            .eq_ignore_ascii_case(&file.window.executable)
                    })
                    .map(|(id, saved)| AppChoice {
                        id: (*id).to_owned(),
                        name: saved.name.clone(),
                    })
                    .collect();
                SharedAppView {
                    file,
                    name,
                    matches,
                }
            })
            .collect();
        Ok(SharedView {
            apps,
            automations: shared.automations().to_vec(),
        })
    }

    /// Imports the shared file `bytes` as `spec` says for each of its
    /// applications, and answers the IDs of the applications it saved: the
    /// new ones, then those it added to. Its automations are saved last,
    /// turned off, naming the applications and values as they were saved.
    /// Nothing is saved unless all of it is.
    pub(crate) fn import_shared(
        &mut self,
        bytes: &[u8],
        spec: ImportSpec,
    ) -> Result<Vec<String>, String> {
        let from = file_label(&spec.from);
        let (apps, shared_automations) = unpack(bytes, &from)?.into_parts();
        if apps.len() != spec.apps.len() {
            return Err(format!(
                "The import does not match {from}. Pick the file again."
            ));
        }
        let stores = self.stores()?;
        let saved = stores.apps.load().map_err(|error| error.to_string())?;
        let mut new: Vec<(AppFile, Pictures)> = Vec::new();
        let mut adding: BTreeMap<String, Adding> = BTreeMap::new();
        let mut targets = Vec::new();
        for (mut app, choice) in apps.into_iter().zip(spec.apps) {
            for origin in app.file_mut().origins_mut() {
                *origin = OriginDef::Imported { file: from.clone() };
            }
            match choice {
                AppImport::New { name, anti_cheat } => {
                    let name = name.trim();
                    if name.is_empty() {
                        return Err("Name the application first.".to_owned());
                    }
                    applications::check_name_free(&saved, None, name)?;
                    if new
                        .iter()
                        .any(|(file, _pictures)| file.name.eq_ignore_ascii_case(name))
                    {
                        return Err(format!(
                            "Two new applications would be called {name}. Pick another name for one of them."
                        ));
                    }
                    let (mut file, pictures) = app.into_parts();
                    name.clone_into(&mut file.name);
                    file.anti_cheat = anti_cheat;
                    targets.push(Target::New(new.len()));
                    new.push((file, pictures));
                },
                AppImport::Into { app: id } => {
                    let into = match adding.entry(id.clone()) {
                        Entry::Occupied(entry) => entry.into_mut(),
                        Entry::Vacant(entry) => {
                            let before = stores.app(entry.key())?.file;
                            entry.insert(Adding {
                                after: before.clone(),
                                before,
                                pictures: Vec::new(),
                            })
                        },
                    };
                    let added = sharing::add_into(&mut into.after, app).map_err(|error| {
                        format!(
                            "AppyTappy cannot import {from} into {}: {error}.",
                            into.before.name
                        )
                    })?;
                    into.pictures.extend(added.pictures);
                    targets.push(Target::Into {
                        app: id,
                        values: added.values,
                    });
                },
            }
        }
        let (shared_automations, click_pictures) = shared_automations.into_parts();
        let ids = save_import(&stores.apps, &new, &adding, |created| {
            let saved = relabel(shared_automations, &targets, created);
            automations::add_imported(stores, saved, &click_pictures)
        })
        .map_err(|error| {
            format!("AppyTappy cannot import {from}: it could not be saved ({error}).")
        })?;
        for id in &ids {
            self.tell(id, Changed::Values);
        }
        Ok(ids)
    }
}

/// Saves the new applications `new`, then the applications `adding` adds
/// to, then what `last` saves once it is told the new applications' IDs, in
/// `new`'s order, and answers the applications' IDs in that order. When a
/// save fails, it removes the new applications it saved and saves each
/// application it added to again as it was before, which removes the
/// pictures it added.
fn save_import(
    apps: &AppStore,
    new: &[(AppFile, Pictures)],
    adding: &BTreeMap<String, Adding>,
    last: impl FnOnce(&[String]) -> io::Result<()>,
) -> io::Result<Vec<String>> {
    let mut created = Vec::new();
    let mut tried = Vec::new();
    let saved: io::Result<()> = 'save: {
        for (file, pictures) in new {
            match apps.create(file, pictures) {
                Ok(id) => created.push(id),
                Err(error) => break 'save Err(error),
            }
        }
        for (id, into) in adding {
            // Tried before it is saved, so a save that wrote some of the
            // pictures is undone too.
            tried.push((id, into));
            if let Err(error) = apps.save(id, &into.after, &into.pictures) {
                break 'save Err(error);
            }
        }
        last(&created)
    };
    if let Err(error) = saved {
        for id in &created {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the save's own error is the one to report; the removal is only cleanup"
            )]
            let _ = apps.remove(id);
        }
        for (id, into) in tried {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the save's own error is the one to report; the restore is only cleanup"
            )]
            let _ = apps.save(id, &into.before, &[]);
        }
        return Err(error);
    }
    Ok(created.into_iter().chain(adding.keys().cloned()).collect())
}

/// The automations of the shared file, which name each application by
/// [`app_label`], naming each as `targets` and `created` say it was saved:
/// a new application by the ID `created` holds at its place, with its
/// values' IDs as the file has them, and one it was added into by that
/// application's ID, with the values' new IDs.
fn relabel(
    mut shared: Vec<AutomationDef>,
    targets: &[Target],
    created: &[String],
) -> Vec<AutomationDef> {
    let saved_as = |label: &str| {
        let target = (0..targets.len())
            .position(|index| app_label(index) == label)
            .and_then(|index| targets.get(index))?;
        Some(match target {
            Target::New(place) => (created.get(*place)?.clone(), None),
            Target::Into { app, values } => (app.clone(), Some(values)),
        })
    };
    for automation in &mut shared {
        // `Shared::unpack` checked that every label names an application of
        // the file and the watched value is one of its values.
        if let Some((app, values)) = saved_as(&automation.when.app) {
            if let Some(id) = values.and_then(|values| values.get(&automation.when.value)) {
                id.clone_into(&mut automation.when.value);
            }
            automation.when.app = app;
        }
        for action in automation.every_action_mut() {
            if let ActionDef::Click { app, .. } = action
                && let Some((id, _values)) = saved_as(app)
            {
                *app = id;
            }
        }
    }
    shared
}

/// What the export of `scope` holds. The automations it holds are those that
/// watch a value it holds and click only in applications it holds, and run
/// with what it holds as [`check_automation`] says; any other that watches
/// a value it holds is left out, with why.
fn gather(stores: &Stores, scope: &ExportScope) -> Result<Gathered, String> {
    let (what, ids, apps) = match scope {
        ExportScope::App { app } => {
            let saved = stores.app(app)?;
            (
                saved.file.name.clone(),
                vec![app.clone()],
                vec![(saved.file.clone(), saved)],
            )
        },
        ExportScope::Value { app, value } => {
            let saved = stores.app(app)?;
            let (name, file) = only_value(&saved.file, value)?;
            (name, vec![app.clone()], vec![(file, saved)])
        },
        ExportScope::Reference { app, reference } => {
            let saved = stores.app(app)?;
            let (name, file) = only_reference(&saved.file, reference)?;
            (name, vec![app.clone()], vec![(file, saved)])
        },
        ExportScope::Everything => {
            let listed = stores.apps.load().map_err(|error| error.to_string())?;
            let readable: Vec<String> = listed
                .into_iter()
                .filter(|app| app.file.is_ok())
                .map(|app| app.id)
                .collect();
            let apps = readable
                .iter()
                .map(|id| stores.app(id).map(|saved| (saved.file.clone(), saved)))
                .collect::<Result<Vec<_>, _>>()?;
            if apps.is_empty() {
                return Err("There is no application to export yet.".to_owned());
            }
            ("your applications".to_owned(), readable, apps)
        },
    };
    let (automations, left_out) = shared_automations(stores, &ids, &apps)?;
    Ok(Gathered {
        what,
        apps,
        automations,
        left_out,
    })
}

/// The saved automations that watch a value of `apps`, the files of the
/// applications `ids` as an export holds them, naming each application by
/// [`app_label`], and those of them that stay out, with why.
fn shared_automations(
    stores: &Stores,
    ids: &[String],
    apps: &[(AppFile, SavedApp)],
) -> Result<(Vec<AutomationDef>, Vec<LeftOut>), String> {
    let saved = stores
        .automations
        .load()
        .map_err(|error| sentence(&format!("AppyTappy cannot read your automations: {error}")))?;
    let listed = stores.apps.load().map_err(|error| error.to_string())?;
    let named = |id: &str| {
        listed
            .iter()
            .find(|app| app.id == id)
            .and_then(|app| app.file.as_ref().ok())
            .map_or_else(|| id.to_owned(), |file| file.name.clone())
    };
    let files: Vec<&AppFile> = apps.iter().map(|(file, _saved)| file).collect();
    let open = OpenApps::new(&files);
    let label = |id: &str| ids.iter().position(|held| held == id).map(app_label);
    let mut held = Vec::new();
    let mut left_out = Vec::new();
    for mut automation in saved.automations {
        let watched = ids
            .iter()
            .position(|id| *id == automation.when.app)
            .filter(|index| {
                files.get(*index).is_some_and(|file| {
                    file.values
                        .iter()
                        .any(|value| value.id == automation.when.value)
                })
            });
        let Some(index) = watched else {
            continue;
        };
        automation.when.app = app_label(index);
        let mut outside = None;
        for action in automation.every_action_mut() {
            if let ActionDef::Click { app, .. } = action {
                match label(app) {
                    Some(held) => *app = held,
                    None => {
                        outside.get_or_insert_with(|| named(app));
                    },
                }
            }
        }
        if let Some(app) = outside {
            left_out.push(LeftOut {
                name: automation.name,
                why: format!("It clicks in {app}, which the file does not hold."),
            });
            continue;
        }
        let checked = check_automation(&automation, &open, |name| stores.automations.picture(name));
        match checked {
            Ok(()) => held.push(automation),
            Err(problem) => left_out.push(LeftOut {
                name: automation.name,
                why: sentence(&problem.to_string()),
            }),
        }
    }
    Ok((held, left_out))
}

/// The name of the value `id` of `file`, and `file` with only that value
/// and the references it reads with.
fn only_value(file: &AppFile, id: &str) -> Result<(String, AppFile), String> {
    let value = file
        .values
        .iter()
        .find(|value| value.id == id)
        .ok_or_else(|| "That value is no longer saved.".to_owned())?;
    let only = AppFile {
        references: file
            .references
            .iter()
            .filter(|reference| value.screen.reads_with(&reference.id))
            .cloned()
            .collect(),
        values: vec![value.clone()],
        ..file.clone()
    };
    Ok((value.name.clone(), only))
}

/// The name of the reference `id` of `file`, and `file` with only that
/// reference and no value.
fn only_reference(file: &AppFile, id: &str) -> Result<(String, AppFile), String> {
    let reference = file
        .reference(id)
        .ok_or_else(|| "That reference is no longer saved.".to_owned())?;
    let only = AppFile {
        references: vec![reference.clone()],
        values: Vec::new(),
        ..file.clone()
    };
    Ok((reference.name.clone(), only))
}

/// Why `what` cannot be exported, as the user reads it, with what to change
/// when the cause is the user's to change.
fn cannot_export(what: &str, error: &ShareError) -> String {
    let change = match error {
        ShareError::TooManyPixels => {
            " Draw smaller regions or fewer states or fixes, or export less at once, then export \
             it again."
        },
        _ => "",
    };
    format!("AppyTappy cannot export {what}: {error}.{change}")
}

/// The shared file `bytes`, or why the file named `from` cannot be
/// imported, as the user reads it.
fn unpack(bytes: &[u8], from: &str) -> Result<Shared, String> {
    Shared::unpack(bytes)
        .map_err(|error: ShareError| format!("AppyTappy cannot import {from}: {error}."))
}

/// Whether `character` shows nothing itself and changes how the text
/// around it shows: a control character, or one of the format characters
/// that reorder or hide text, such as U+202E, which turns the text after
/// it around so that `piz.exe` can read as `exe.zip`, and the tag
/// characters, which spell text that does not show. Not every format
/// character: the ones a script writes its numbers with show.
const fn is_unseen(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{ad}'
                | '\u{61c}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{e0000}'..='\u{e007f}'
        )
}

/// The file name `name` as it is shown and kept: without the characters
/// [`is_unseen`] names or the space around it, and no longer than
/// [`MAX_FROM_CHARS`]. A name with nothing to show reads as `the file`.
fn file_label(name: &str) -> String {
    let shown: String = name
        .chars()
        .filter(|character| !is_unseen(*character))
        .collect();
    let shown: String = shown.trim().chars().take(MAX_FROM_CHARS).collect();
    if shown.trim().is_empty() {
        "the file".to_owned()
    } else {
        shown.trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use appytappy_config::app_file::CheckDef;
    use appytappy_sources::screen::Image;

    use crate::owner::ReferenceSaveSpec;
    use crate::owner::test_support::{
        BAR, FakeHost, Harness, STATE, add_other_bar, capturing_text, characters_in, spec,
        text_frame,
    };
    use crate::stores::SavedApp;

    use super::*;

    /// A harness whose `Example App` has a state with a picture and a bar,
    /// reads with no anti-cheat, and shows its overlay.
    fn with_values(name: &str) -> (Harness, std::path::PathBuf) {
        let (mut harness, _handler, root) = capturing_text(name);
        for (value, check) in [("Icon visible", STATE), ("Progress bar", BAR)] {
            harness
                .ask(|owner| owner.save(&spec("example", value, check)))
                .expect("saves");
        }
        harness
            .ask(|owner| owner.set_anti_cheat("example", AntiCheatClass::None))
            .expect("sets the class");
        harness
            .ask(|owner| owner.set_overlay("example", true))
            .expect("turns the overlay on");
        (harness, root)
    }

    fn saved(harness: &mut Harness, app: &str) -> SavedApp {
        let app = app.to_owned();
        harness
            .ask(move |owner| owner.stores()?.app(&app))
            .expect("saved")
    }

    /// The import of an application of the file as a new one named `name`.
    fn as_new(name: &str, anti_cheat: AntiCheatClass) -> AppImport {
        AppImport::New {
            name: name.to_owned(),
            anti_cheat,
        }
    }

    fn import(
        bytes: &[u8],
        apps: Vec<AppImport>,
    ) -> impl FnOnce(&mut Owner<FakeHost>) -> Result<Vec<String>, String> {
        let spec = ImportSpec {
            from: " friend's\u{7}.zip ".to_owned(),
            apps,
        };
        let bytes = bytes.to_vec();
        move |owner| owner.import_shared(&bytes, spec)
    }

    fn export(scope: ExportScope) -> impl FnOnce(&mut Owner<FakeHost>) -> Result<Vec<u8>, String> {
        move |owner| owner.export_shared(&scope)
    }

    fn whole(app: &str) -> ExportScope {
        ExportScope::App {
            app: app.to_owned(),
        }
    }

    fn read(bytes: &[u8]) -> impl FnOnce(&mut Owner<FakeHost>) -> Result<SharedView, String> {
        let bytes = bytes.to_vec();
        move |owner| owner.read_shared(&bytes, "friend.zip")
    }

    #[test]
    fn an_exported_application_imports_as_a_new_one_with_the_class_the_user_picked() {
        let (mut harness, root) = with_values("share-round-trip");
        harness
            .ask(|owner| owner.save_reference(&reference("Digits", None, LABEL, "")))
            .expect("saves");
        let exported = saved(&mut harness, "example");
        assert!(exported.file.checked.is_some(), "the build is recorded");
        let bytes = harness.ask(export(whole("example"))).expect("exports");
        let view = harness.ask(read(&bytes)).expect("reads");
        let [view] = <[SharedAppView; 1]>::try_from(view.apps).expect("one application");
        assert_eq!(view.name, "Example App 2", "its own name is taken");
        assert_eq!(
            view.matches,
            [AppChoice {
                id: "example".to_owned(),
                name: "Example App".to_owned()
            }],
            "it can be added to the saved one for its executable"
        );
        assert_eq!(
            view.file.anti_cheat,
            AntiCheatClass::None,
            "shown as its maker set it"
        );
        assert_eq!(view.file.overlay, None);
        harness.forget_reloads();
        assert_eq!(
            harness.ask(import(
                &bytes,
                vec![as_new(" Friend's app ", AntiCheatClass::Unknown)]
            )),
            Ok(vec!["example-2".to_owned()])
        );
        assert_eq!(harness.reloads(), 1, "the runtime reads it");
        assert_eq!(
            saved(&mut harness, "example"),
            exported,
            "the application it came from is as it was"
        );
        let imported = saved(&mut harness, "example-2");
        let mut expected = exported.file.clone();
        "Friend's app".clone_into(&mut expected.name);
        expected.anti_cheat = AntiCheatClass::Unknown;
        expected.overlay = None;
        let from = OriginDef::Imported {
            file: "friend's.zip".to_owned(),
        };
        assert!(!expected.values.is_empty() && !expected.references.is_empty());
        for value in &mut expected.values {
            value.origin = from.clone();
            if let CheckDef::State { states, .. } = &mut value.screen.check {
                "icon_visible-1.png".clone_into(&mut states[0].image);
            }
        }
        for reference in &mut expected.references {
            reference.origin = from.clone();
        }
        assert_eq!(imported.file, expected);
        for (new, picture) in expected.images().into_iter().zip(exported.file.images()) {
            assert_eq!(
                imported.picture(new).expect("its picture"),
                exported.picture(picture).expect("the picture"),
            );
        }
        let again = harness.ask(export(whole("example-2"))).expect("exports");
        let again = harness.ask(read(&again)).expect("reads").apps[0]
            .file
            .clone();
        let origins: Vec<&OriginDef> = again
            .values
            .iter()
            .map(|value| &value.origin)
            .chain(again.references.iter().map(|reference| &reference.origin))
            .collect();
        assert_eq!(
            origins,
            vec![
                &OriginDef::Imported {
                    file: String::new()
                };
                origins.len()
            ],
            "the name of the user's own file stays with them"
        );
        assert_eq!(
            harness.ask(import(
                &bytes,
                vec![as_new("friend's APP", AntiCheatClass::Unknown)]
            )),
            Err(
                "Another application is already called friend's APP. Pick another name or edit \
                 Friend's app."
                    .to_owned()
            )
        );
        assert_eq!(
            harness.ask(import(&bytes, vec![as_new(" ", AntiCheatClass::Unknown)])),
            Err("Name the application first.".to_owned())
        );
        assert_eq!(
            harness.ask(import(
                b"text",
                vec![as_new("Other", AntiCheatClass::Unknown)]
            )),
            Err(
                "AppyTappy cannot import friend's.zip: it is not a zip file AppyTappy can read."
                    .to_owned()
            )
        );
        // Things the store does not list take every name a new folder tries.
        let apps = exported.folder.parent().expect("the applications folder");
        for number in 3..=18 {
            std::fs::write(apps.join(format!("example-{number}")), "").expect("writes");
        }
        assert_eq!(
            harness.ask(import(
                &bytes,
                vec![as_new("Other", AntiCheatClass::Unknown)]
            )),
            Err(
                "AppyTappy cannot import friend's.zip: it could not be saved (the 16 names it \
                 tries for the folder of Example.exe are taken)."
                    .to_owned()
            )
        );
        let ids: Vec<String> = harness
            .ask(|owner| {
                owner
                    .stores()?
                    .apps
                    .load()
                    .map_err(|error| error.to_string())
            })
            .expect("lists")
            .into_iter()
            .map(|app| app.id)
            .collect();
        assert_eq!(
            ids,
            ["example", "example-2"],
            "a refused import saves nothing"
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    /// A number that reads the first stroke of [`text_frame`] with the
    /// reference `digits`.
    const COUNT: &str = r#"{"kind":"number","region":{"x":0,"y":0,"width":4,"height":6},
        "reference":{"app":"example","id":"digits"},"whole":true}"#;

    /// The names of the values and of the references of each application
    /// the shared file `bytes` holds.
    fn names(harness: &mut Harness, bytes: &[u8]) -> Vec<(Vec<String>, Vec<String>)> {
        harness
            .ask(read(bytes))
            .expect("reads")
            .apps
            .into_iter()
            .map(|app| {
                (
                    app.file.values.into_iter().map(|it| it.name).collect(),
                    app.file.references.into_iter().map(|it| it.name).collect(),
                )
            })
            .collect()
    }

    fn owned<const N: usize>(names: [&str; N]) -> Vec<String> {
        names.map(str::to_owned).to_vec()
    }

    #[test]
    fn a_value_is_exported_with_the_references_it_reads_with_and_a_reference_alone() {
        let (mut harness, root) = with_values("share-parts");
        for name in ["Digits", "Other"] {
            harness
                .ask(|owner| owner.save_reference(&reference(name, None, LABEL, "")))
                .expect("saves");
        }
        harness
            .ask(|owner| owner.save(&spec("example", "Count", COUNT)))
            .expect("saves");
        let value = |value: &str| ExportScope::Value {
            app: "example".to_owned(),
            value: value.to_owned(),
        };
        let reference = |reference: &str| ExportScope::Reference {
            app: "example".to_owned(),
            reference: reference.to_owned(),
        };
        for (scope, expected) in [
            (value("count"), (owned(["Count"]), owned(["Digits"]))),
            (value("icon_visible"), (owned(["Icon visible"]), owned([]))),
            (reference("other"), (owned([]), owned(["Other"]))),
        ] {
            let bytes = harness.ask(export(scope.clone())).expect("exports");
            assert_eq!(names(&mut harness, &bytes), [expected], "{scope:?}");
        }
        assert_eq!(
            harness.ask(export(value("gone"))),
            Err("That value is no longer saved.".to_owned())
        );
        assert_eq!(
            harness.ask(export(reference("gone"))),
            Err("That reference is no longer saved.".to_owned())
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn an_import_adds_to_a_saved_application_under_names_of_its_own() {
        let (mut harness, root) = with_values("share-into");
        let before = saved(&mut harness, "example");
        let bytes = harness.ask(export(whole("example"))).expect("exports");
        harness.forget_reloads();
        let into = |app: &str| AppImport::Into {
            app: app.to_owned(),
        };
        assert_eq!(
            harness.ask(import(&bytes, vec![into("example")])),
            Ok(vec!["example".to_owned()])
        );
        assert_eq!(harness.reloads(), 1, "the runtime reads it");
        let after = saved(&mut harness, "example");
        let values: Vec<(&str, &str, &OriginDef)> = after
            .file
            .values
            .iter()
            .map(|it| (it.id.as_str(), it.name.as_str(), &it.origin))
            .collect();
        let from = OriginDef::Imported {
            file: "friend's.zip".to_owned(),
        };
        assert_eq!(
            values,
            [
                ("icon_visible", "Icon visible", &OriginDef::ByHand),
                ("progress_bar", "Progress bar", &OriginDef::ByHand),
                ("icon_visible_2", "Icon visible 2", &from),
                ("progress_bar_2", "Progress bar 2", &from),
            ]
        );
        assert_eq!(
            after
                .picture("icon_visible_2-1.png")
                .expect("its own picture"),
            before.picture("icon_visible-1-1.png").expect("the picture")
        );
        assert_eq!(
            (
                &after.file.window,
                after.file.anti_cheat,
                &after.file.overlay
            ),
            (
                &before.file.window,
                before.file.anti_cheat,
                &before.file.overlay
            ),
            "the application keeps its own settings"
        );
        assert_eq!(
            harness.ask(import(&bytes, vec![into("gone")])),
            Err("That application is no longer saved.".to_owned())
        );
        assert_eq!(
            harness.ask(import(&bytes, Vec::new())),
            Err("The import does not match friend's.zip. Pick the file again.".to_owned())
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn everything_exports_and_an_import_saves_all_of_it_or_none() {
        let (mut harness, root) = with_values("share-everything");
        add_other_bar(&mut harness);
        let bytes = harness
            .ask(export(ExportScope::Everything))
            .expect("exports");
        assert_eq!(
            names(&mut harness, &bytes),
            [
                (owned(["Icon visible", "Progress bar"]), owned([])),
                (owned(["Progress bar"]), owned([])),
            ]
        );
        let offered: Vec<String> = harness
            .ask(read(&bytes))
            .expect("reads")
            .apps
            .into_iter()
            .map(|app| app.name)
            .collect();
        assert_eq!(offered, ["Example App 2", "Other App 2"]);
        let both = |first: &str, second: &str| {
            vec![
                as_new(first, AntiCheatClass::Unknown),
                as_new(second, AntiCheatClass::Unknown),
            ]
        };
        assert_eq!(
            harness.ask(import(&bytes, both("Same", "same"))),
            Err(
                "Two new applications would be called same. Pick another name for one of them."
                    .to_owned()
            )
        );
        // The first new application takes example-3 and nothing is left
        // for the second, so the first is removed again.
        let apps = saved(&mut harness, "example")
            .folder
            .parent()
            .expect("the applications folder")
            .to_owned();
        for number in 4..=19 {
            std::fs::write(apps.join(format!("example-{number}")), "").expect("writes");
        }
        let listed = |harness: &mut Harness| -> Vec<String> {
            harness
                .ask(|owner| {
                    owner
                        .stores()?
                        .apps
                        .load()
                        .map_err(|error| error.to_string())
                })
                .expect("lists")
                .into_iter()
                .map(|app| app.id)
                .collect()
        };
        assert!(
            harness
                .ask(import(&bytes, both("First", "Second")))
                .expect_err("the second cannot be saved")
                .ends_with("(the 16 names it tries for the folder of Example.exe are taken)."),
        );
        assert_eq!(
            listed(&mut harness),
            ["example", "example-2"],
            "nothing is saved"
        );
        for number in 4..=19 {
            std::fs::remove_file(apps.join(format!("example-{number}"))).expect("removes");
        }
        assert_eq!(
            harness.ask(import(&bytes, both("First", "Second"))),
            Ok(vec!["example-3".to_owned(), "example-4".to_owned()])
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn two_applications_of_a_file_add_to_one_and_a_failed_add_leaves_it_as_it_was() {
        let (mut harness, root) = with_values("share-into-twice");
        add_other_bar(&mut harness);
        let bytes = harness
            .ask(export(ExportScope::Everything))
            .expect("exports");
        let before = saved(&mut harness, "example");
        let into = || AppImport::Into {
            app: "example".to_owned(),
        };
        // A folder where the first added picture goes fails its save, after
        // a new application was saved.
        let blocked = before.folder.join("icon_visible_2-1.png");
        std::fs::create_dir(&blocked).expect("blocks the picture");
        assert!(
            harness
                .ask(import(
                    &bytes,
                    vec![into(), as_new("First", AntiCheatClass::Unknown)]
                ))
                .expect_err("the picture cannot be written")
                .starts_with("AppyTappy cannot import friend's.zip: it could not be saved ("),
        );
        let ids: Vec<String> = harness
            .ask(|owner| {
                owner
                    .stores()?
                    .apps
                    .load()
                    .map_err(|error| error.to_string())
            })
            .expect("lists")
            .into_iter()
            .map(|app| app.id)
            .collect();
        assert_eq!(ids, ["example", "example-2"], "the new one is removed");
        assert_eq!(
            saved(&mut harness, "example").file,
            before.file,
            "the one added to is as it was"
        );
        std::fs::remove_dir(&blocked).expect("unblocks");
        assert_eq!(
            harness.ask(import(&bytes, vec![into(), into()])),
            Ok(vec!["example".to_owned()])
        );
        let names: Vec<String> = saved(&mut harness, "example")
            .file
            .values
            .into_iter()
            .map(|value| value.name)
            .collect();
        assert_eq!(
            names,
            [
                "Icon visible",
                "Progress bar",
                "Icon visible 2",
                "Progress bar 2",
                "Progress bar 3"
            ],
            "the second adds to what the first added"
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn everything_leaves_out_what_cannot_be_read_and_needs_an_application() {
        let (mut harness, root) = with_values("share-everything-out");
        let apps = saved(&mut harness, "example")
            .folder
            .parent()
            .expect("the applications folder")
            .to_owned();
        std::fs::create_dir(apps.join("broken")).expect("makes a folder");
        std::fs::write(apps.join("broken").join("app.json"), "not json").expect("writes");
        let bytes = harness
            .ask(export(ExportScope::Everything))
            .expect("exports");
        assert_eq!(
            names(&mut harness, &bytes),
            [(owned(["Icon visible", "Progress bar"]), owned([]))]
        );
        std::fs::remove_dir_all(apps.join("example")).expect("removes the application");
        assert_eq!(
            harness.ask(export(ExportScope::Everything)),
            Err("There is no application to export yet.".to_owned())
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn each_new_application_of_a_file_is_offered_a_name_of_its_own() {
        let (mut harness, root) = with_values("share-offered");
        let app = saved(&mut harness, "example");
        let bytes = crate::sharing::pack(
            &[(app.file.clone(), app.clone()), (app.file.clone(), app)],
            Vec::new(),
            |_name| Err(io::Error::from(io::ErrorKind::NotFound)),
        )
        .expect("packs");
        let offered: Vec<String> = harness
            .ask(read(&bytes))
            .expect("reads")
            .apps
            .into_iter()
            .map(|app| app.name)
            .collect();
        assert_eq!(offered, ["Example App 2", "Example App 3"]);
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn an_application_that_could_not_be_imported_is_not_exported() {
        let (mut harness, root) = with_values("share-missing");
        let app = saved(&mut harness, "example");
        let kept = app.picture("icon_visible-1-1.png").expect("its picture");
        std::fs::remove_file(app.folder.join("icon_visible-1-1.png")).expect("removes the picture");
        assert_eq!(
            harness.ask(export(whole("example"))),
            Err(
                "AppyTappy cannot export Example App: the picture icon_visible-1-1.png of Example \
                 App is missing."
                    .to_owned()
            )
        );
        // Larger than an import reads, though each value still reads.
        let other = app.folder.join("icon_visible-1-1.png");
        let mut large = kept;
        large.resize(crate::sharing::MAX_SHARED_BYTES, 0);
        std::fs::write(&other, large).expect("writes the picture");
        assert_eq!(
            harness.ask(export(whole("example"))),
            Err("AppyTappy cannot export Example App: it holds more than 16 MB.".to_owned())
        );
        assert_eq!(
            harness.ask(export(whole("gone"))),
            Err("That application is no longer saved.".to_owned())
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn an_export_too_large_to_read_back_says_what_to_change() {
        assert_eq!(
            cannot_export("Example App", &ShareError::TooManyPixels),
            "AppyTappy cannot export Example App: its pictures together hold more pixels than \
             one 7680x4320 picture. Draw smaller regions or fewer states or fixes, or export less \
             at once, then export it again."
        );
        assert_eq!(
            cannot_export("Example App", &ShareError::Empty),
            "AppyTappy cannot export Example App: it holds no application.",
            "nothing to change"
        );
    }

    #[test]
    fn a_file_name_is_kept_without_what_cannot_be_shown() {
        assert_eq!(file_label(" example.zip\n"), "example.zip");
        assert_eq!(file_label("\u{1b}[2J \t"), "[2J");
        assert_eq!(file_label(" \u{0} "), "the file");
        assert_eq!(
            file_label("appytappy-\u{202e}piz\u{e0041}\u{e007f}.exe\u{200b}\u{feff}"),
            "appytappy-piz.exe",
            "as it is spelled, not turned around"
        );
        let long = "é".repeat(MAX_FROM_CHARS.saturating_add(5));
        assert_eq!(file_label(&long), "é".repeat(MAX_FROM_CHARS));
    }

    /// The reference `name` of `Example App`, new or the saved one
    /// `editing`, taught the first stroke of [`text_frame`] by `labels` and
    /// the recorded readings `recorded`, in the UI's JSON.
    fn reference(
        name: &str,
        editing: Option<&str>,
        labels: &str,
        recorded: &str,
    ) -> ReferenceSaveSpec {
        let editing = editing.map_or_else(String::new, |id| {
            format!(r#""reference":{{"app":"example","id":"{id}"}},"#)
        });
        ReferenceSaveSpec {
            app: "example".to_owned(),
            reference_name: name.to_owned(),
            characters: serde_json::from_str(&format!(
                r#"{{"region":{{"x":0,"y":0,"width":4,"height":6}},"screenshot":0,{editing}
                    "labels":[{labels}],"recorded":[{recorded}]}}"#
            ))
            .expect("valid JSON"),
        }
    }

    const LABEL: &str = r#"{"screenshot":0,"text":"1"}"#;
    const READING: &str = r#"{"reading":0,"text":"1"}"#;

    #[test]
    fn a_reference_says_whether_a_recording_taught_it() {
        let (mut harness, mut handler, root) = capturing_text("share-origin");
        let origins = |harness: &mut Harness| -> Vec<(String, OriginDef)> {
            saved(harness, "example")
                .file
                .references
                .into_iter()
                .map(|reference| (reference.id, reference.origin))
                .collect()
        };
        let save = |harness: &mut Harness, spec: ReferenceSaveSpec| {
            harness
                .ask(|owner| owner.save_reference(&spec))
                .expect("saves");
        };
        save(&mut harness, reference("By hand", None, LABEL, ""));
        save(&mut harness, reference("Other", None, LABEL, ""));
        let region = serde_json::from_str(r#"{"x":0,"y":0,"width":4,"height":6}"#).expect("JSON");
        harness
            .ask(|owner| owner.start_recording(characters_in(region), false))
            .expect("records");
        harness.deliver(&mut handler, Ok(&text_frame()));
        save(&mut harness, reference("Recorded", None, "", READING));
        assert_eq!(
            origins(&mut harness),
            [
                ("by_hand".to_owned(), OriginDef::ByHand),
                ("other".to_owned(), OriginDef::ByHand),
                ("recorded".to_owned(), OriginDef::Recording),
            ],
            "each says it of itself"
        );
        // A recording that adds to one made by hand makes it a recorded
        // one, and labels added by hand leave a recorded one recorded.
        save(
            &mut harness,
            reference("By hand", Some("by_hand"), "", READING),
        );
        save(
            &mut harness,
            reference("Recorded", Some("recorded"), LABEL, ""),
        );
        // Where one was imported from outlasts what is taught in it later.
        let mut file = saved(&mut harness, "example").file;
        let imported = OriginDef::Imported {
            file: "friend.zip".to_owned(),
        };
        file.references[1].origin = imported.clone();
        harness
            .ask(|owner| {
                owner
                    .stores()?
                    .apps
                    .save("example", &file, &[])
                    .map_err(|error| error.to_string())
            })
            .expect("saves");
        save(&mut harness, reference("Other", Some("other"), "", READING));
        assert_eq!(
            origins(&mut harness),
            [
                ("by_hand".to_owned(), OriginDef::Recording),
                ("other".to_owned(), imported),
                ("recorded".to_owned(), OriginDef::Recording),
            ]
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_label_on_a_screenshot_a_recording_of_looks_kept_counts_as_recorded() {
        let (mut harness, mut handler, root) = capturing_text("share-origin-looks");
        let region = serde_json::from_str(r#"{"x":6,"y":0,"width":2,"height":1}"#).expect("JSON");
        harness
            .ask(|owner| owner.start_look_recording(region, 0, 0))
            .expect("records");
        // The region is red here and gray on screenshot 0, so the
        // recording keeps this frame as screenshot 1. Its first stroke is
        // where screenshot 0 has it.
        let mut pixels = text_frame().pixels().to_vec();
        for pixel in pixels.iter_mut().skip(6).take(2) {
            *pixel = [0, 0, 255, 0];
        }
        let red = Image::new(text_frame().size(), pixels.concat()).expect("matching length");
        harness.deliver(&mut handler, Ok(&red));
        let label = r#"{"screenshot":1,"text":"1"}"#;
        harness
            .ask(|owner| owner.save_reference(&reference("Looks", None, label, "")))
            .expect("saves");
        assert_eq!(
            saved(&mut harness, "example").file.references[0].origin,
            OriginDef::Recording
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }

    /// An automation, turned on, named `name`, that watches the value
    /// `value` of the application `app` and runs `actions`.
    fn watching(name: &str, app: &str, value: &str, actions: Vec<ActionDef>) -> AutomationDef {
        use appytappy_config::automation_file::{TargetDef, WhenDef};
        use appytappy_config::rule::Comparison;
        AutomationDef {
            id: String::new(),
            name: name.to_owned(),
            enabled: true,
            when: WhenDef {
                app: app.to_owned(),
                value: value.to_owned(),
                is: Comparison::AtLeast,
                target: TargetDef::Number(50.0),
            },
            actions,
            undo: Vec::new(),
            cooldown_ms: 0,
            release_ms: 1000,
        }
    }

    /// A click in the application `app`, on the click picture `image`, or
    /// on a spot when there is none.
    fn click(app: &str, image: Option<&str>) -> ActionDef {
        use appytappy_config::app_file::{RegionDef, SizeDef};
        use appytappy_config::automation_file::{
            ClickAtDef, ClickButtonDef, ClickDeliveryDef, CornerDef, PointDef,
        };
        let at = image.map_or(
            ClickAtDef::Spot {
                corner: CornerDef::TopLeft,
                x: 1,
                y: 1,
            },
            |image| ClickAtDef::Picture {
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
        );
        ActionDef::Click {
            app: app.to_owned(),
            button: ClickButtonDef::Left,
            delivery: ClickDeliveryDef::Cursor,
            return_focus: true,
            at,
        }
    }

    fn automations_of(harness: &mut Harness) -> Vec<AutomationDef> {
        harness
            .ask(|owner| owner.list_automations())
            .expect("lists")
            .into_iter()
            .map(|summary| summary.automation)
            .collect()
    }

    fn preview(harness: &mut Harness, scope: ExportScope) -> ExportView {
        harness
            .ask(move |owner| owner.preview_export(&scope))
            .expect("previews")
    }

    /// The ID of the value named `name` of the saved application `app`.
    fn value_id(harness: &mut Harness, app: &str, name: &str) -> String {
        saved(harness, app)
            .file
            .values
            .into_iter()
            .find(|value| value.name == name)
            .expect("saved")
            .id
    }

    #[test]
    fn each_automation_names_the_applications_and_values_as_the_import_saved_them() {
        let targets = [
            Target::Into {
                app: "mine".to_owned(),
                values: BTreeMap::from([("bar".to_owned(), "bar_2".to_owned())]),
            },
            Target::New(0),
            Target::Into {
                app: "mine".to_owned(),
                values: BTreeMap::from([("bar".to_owned(), "bar_3".to_owned())]),
            },
        ];
        let created = ["new-app".to_owned()];
        let shared = vec![
            watching("First", "1", "bar", vec![click("2", None)]),
            watching("Second", "2", "bar", vec![click("1", None)]),
            watching("Third", "3", "bar", vec![click("3", None)]),
        ];
        let saved: Vec<(String, String, Vec<ActionDef>)> = relabel(shared, &targets, &created)
            .into_iter()
            .map(|automation| {
                (
                    automation.when.app,
                    automation.when.value,
                    automation.actions,
                )
            })
            .collect();
        assert_eq!(
            saved,
            [
                (
                    "mine".to_owned(),
                    "bar_2".to_owned(),
                    vec![click("new-app", None)]
                ),
                (
                    "new-app".to_owned(),
                    "bar".to_owned(),
                    vec![click("mine", None)]
                ),
                (
                    "mine".to_owned(),
                    "bar_3".to_owned(),
                    vec![click("mine", None)]
                ),
            ],
            "each folder's values take the IDs its own add gave them"
        );
    }

    #[test]
    fn automations_go_with_the_values_they_watch_and_arrive_turned_off() {
        let (mut harness, root) = with_values("share-automations");
        add_other_bar(&mut harness);
        harness
            .ask(|owner| owner.set_anti_cheat("example-2", AntiCheatClass::None))
            .expect("sets the class");
        let bar = value_id(&mut harness, "example", "Progress bar");
        let button = Image::new(
            appytappy_sources::screen::Size {
                width: 4,
                height: 4,
            },
            [9, 9, 9, 255].repeat(16),
        )
        .expect("fits")
        .encode_png()
        .expect("encodes");
        let picture = {
            let button = button.clone();
            harness
                .ask(move |owner| {
                    owner
                        .stores()?
                        .automations
                        .add_picture(&button)
                        .map_err(|error| error.to_string())
                })
                .expect("saves the picture")
        };
        let press = watching(
            "Press",
            "example",
            &bar,
            vec![
                ActionDef::Keys {
                    keys: "Ctrl+M".to_owned(),
                },
                click("example", Some(&picture)),
            ],
        );
        let elsewhere = watching("Elsewhere", "example", &bar, vec![click("example-2", None)]);
        let others = watching(
            "Others",
            "example-2",
            &bar,
            vec![ActionDef::Keys {
                keys: "Ctrl+N".to_owned(),
            }],
        );
        for automation in [press.clone(), elsewhere, others] {
            harness
                .ask(move |owner| owner.save_automation(None, automation))
                .expect("saves the automation");
        }
        // Saved last, since a save removes the click pictures no saved
        // automation names.
        let broken = {
            let button = button.clone();
            harness
                .ask(move |owner| {
                    owner
                        .stores()?
                        .automations
                        .add_picture(&button)
                        .map_err(|error| error.to_string())
                })
                .expect("saves the picture")
        };
        let gone = watching(
            "Gone",
            "example",
            &bar,
            vec![click("example", Some(&broken))],
        );
        harness
            .ask(move |owner| owner.save_automation(None, gone))
            .expect("saves the automation");
        let pictures = harness
            .ask(|owner| Ok::<_, String>(owner.stores()?.automations.pictures()))
            .expect("the folder");
        std::fs::remove_file(pictures.join(&broken)).expect("removes the picture");
        // In the words of the system the test runs on.
        let missing = std::fs::read(pictures.join(&broken)).expect_err("removed");
        let gone_why = format!("Its picture {broken} cannot be read: {missing}.");
        assert_eq!(
            preview(&mut harness, whole("example")),
            ExportView {
                automations: vec!["Press".to_owned()],
                left_out: vec![
                    LeftOut {
                        name: "Elsewhere".to_owned(),
                        why: "It clicks in Other App, which the file does not hold.".to_owned(),
                    },
                    LeftOut {
                        name: "Gone".to_owned(),
                        why: gone_why.clone(),
                    },
                ],
            }
        );
        let icon = value_id(&mut harness, "example", "Icon visible");
        assert_eq!(
            preview(
                &mut harness,
                ExportScope::Value {
                    app: "example".to_owned(),
                    value: icon,
                }
            ),
            ExportView {
                automations: Vec::new(),
                left_out: Vec::new(),
            },
            "an automation that watches another value is not the value's"
        );
        assert_eq!(
            preview(&mut harness, ExportScope::Everything),
            ExportView {
                automations: vec![
                    "Press".to_owned(),
                    "Elsewhere".to_owned(),
                    "Others".to_owned()
                ],
                left_out: vec![LeftOut {
                    name: "Gone".to_owned(),
                    why: gone_why,
                }],
            }
        );

        let bytes = harness.ask(export(whole("example"))).expect("exports");
        let mut shared = press.clone();
        shared.id = "press".to_owned();
        shared.enabled = false;
        "1".clone_into(&mut shared.when.app);
        shared.actions[1] = click("1", Some("click-1.png"));
        assert_eq!(
            harness.ask(read(&bytes)).expect("reads").automations,
            [shared]
        );

        let before = automations_of(&mut harness);
        let ids = harness
            .ask(import(
                &bytes,
                vec![as_new("Friend's app", AntiCheatClass::Unknown)],
            ))
            .expect("imports");
        let mut after = automations_of(&mut harness);
        let added = after.pop().expect("one more");
        assert_eq!(after, before, "the saved automations stay as they were");
        let [new] = <[String; 1]>::try_from(ids).expect("one application");
        let ActionDef::Click { at, .. } = &added.actions[1] else {
            panic!("a click");
        };
        let image = at.image().expect("a picture").to_owned();
        assert_ne!(
            image, picture,
            "the picture is saved under a name of its own"
        );
        let mut expected = press;
        expected.id = "press_2".to_owned();
        "Press 2".clone_into(&mut expected.name);
        expected.enabled = false;
        expected.when.app.clone_from(&new);
        expected.actions[1] = click(&new, Some(&image));
        assert_eq!(added, expected);
        let saved_picture = {
            harness
                .ask(move |owner| {
                    owner
                        .stores()?
                        .automations
                        .picture(&image)
                        .map_err(|error| error.to_string())
                })
                .expect("saved")
        };
        assert_eq!(saved_picture, button);
        assert!(
            harness
                .ask(|owner| owner.list_automations())
                .expect("lists")
                .last()
                .and_then(|summary| summary.problem.clone())
                .is_some_and(|problem| problem.contains("anti-cheat")),
            "it shows that it cannot press keys until the class is none"
        );

        harness
            .ask(import(
                &bytes,
                vec![AppImport::Into {
                    app: "example".to_owned(),
                }],
            ))
            .expect("imports");
        let added = automations_of(&mut harness).pop().expect("one more");
        assert_eq!(added.name, "Press 3");
        assert_eq!(
            (added.when.app.as_str(), added.when.value),
            (
                "example",
                value_id(&mut harness, "example", "Progress bar 2")
            ),
            "it watches the value as it was added"
        );

        // An automations file that does not read stops the import, and the
        // applications it saved go again.
        let file = harness
            .ask(|owner| Ok::<_, String>(owner.stores()?.locations.automations()))
            .expect("the file");
        std::fs::write(&file, "{").expect("breaks the file");
        let apps = |harness: &mut Harness| {
            harness
                .ask(|owner| {
                    owner
                        .stores()?
                        .apps
                        .load()
                        .map_err(|error| error.to_string())
                })
                .expect("lists")
                .into_iter()
                .map(|app| app.id)
                .collect::<Vec<_>>()
        };
        let listed = apps(&mut harness);
        assert!(
            harness
                .ask(import(
                    &bytes,
                    vec![as_new("Another", AntiCheatClass::Unknown)],
                ))
                .expect_err("refused")
                .starts_with("AppyTappy cannot import friend's.zip: it could not be saved (")
        );
        assert_eq!(apps(&mut harness), listed);
        let mine = saved(&mut harness, "example");
        assert!(
            harness
                .ask(import(
                    &bytes,
                    vec![AppImport::Into {
                        app: "example".to_owned(),
                    }],
                ))
                .is_err()
        );
        assert_eq!(
            saved(&mut harness, "example"),
            mine,
            "an application it added to is as it was"
        );
        std::fs::remove_dir_all(root).expect("clean up");
    }
}
