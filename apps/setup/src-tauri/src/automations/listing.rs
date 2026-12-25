//! The list of automations the page asks for again every few seconds, made
//! again only once something it was made from changed.

use std::collections::BTreeSet;
use std::fs;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io;

use appytappy_config::automation_file::AutomationsFile;
use appytappy_config::store::StoredApp;
use appytappy_sources::automation::AppReaders;

use crate::stores::Stores;

use super::problem::{apps, problem_with_pictures};
use super::{AutomationSummary, load};

/// A saved picture that what stops an automation from running depends on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Picture {
    /// One in an application's folder, by the application's ID and its file
    /// name.
    OfApp(String, String),
    /// One a click looks for, by its file name.
    OfClick(String),
}

impl Picture {
    /// Its file's bytes, as the runtime reads them.
    pub(super) fn read(&self, stores: &Stores) -> io::Result<Vec<u8>> {
        match self {
            Self::OfApp(app, name) => fs::read(stores.apps.folder(app).join(name)),
            Self::OfClick(name) => stores.automations.picture(name),
        }
    }
}

/// Pictures, each with the [`digest`] of what reading it gave. One that two
/// automations read and that changed in between is here twice.
type PicturesRead = BTreeSet<(Picture, u64)>;

/// Stands for what a read gave, its bytes or its error, without keeping the
/// bytes.
fn digest(read: &io::Result<Vec<u8>>) -> u64 {
    let mut hasher = DefaultHasher::new();
    read.as_ref().map_err(ToString::to_string).hash(&mut hasher);
    hasher.finish()
}

/// The last list, kept because making one learns every reference and decodes
/// every picture the automations use.
#[derive(Debug, Default)]
pub(crate) struct Listing(Option<Listed>);

/// A list, and all it was made from.
#[derive(Debug)]
struct Listed {
    file: AutomationsFile,
    apps: Vec<StoredApp>,
    pictures: PicturesRead,
    automations: Vec<AutomationSummary>,
}

impl Listing {
    /// Every automation, with what stops each one from running.
    ///
    /// The files are read each time and compared by what they hold, not by
    /// their dates, since a file can change and keep its date.
    pub(crate) fn list(&mut self, stores: &Stores) -> Result<Vec<AutomationSummary>, String> {
        let file = load(stores)?;
        let apps = apps(stores)?;
        if let Some(listed) = &self.0
            && listed.file == file
            && listed.apps == apps
            && listed
                .pictures
                .iter()
                .all(|(picture, was)| digest(&picture.read(stores)) == *was)
        {
            return Ok(listed.automations.clone());
        }
        let (automations, pictures) = summaries(stores, &file, &apps);
        self.0 = Some(Listed {
            file,
            apps,
            pictures,
            automations: automations.clone(),
        });
        Ok(automations)
    }
}

/// Every automation of `file` with what stops it from running, and the
/// pictures that took.
fn summaries(
    stores: &Stores,
    file: &AutomationsFile,
    apps: &[StoredApp],
) -> (Vec<AutomationSummary>, PicturesRead) {
    // One listing reads each reference once, for all its automations.
    let mut readers = AppReaders::new();
    let mut pictures = PicturesRead::new();
    let mut click_pictures = PicturesRead::new();
    let automations = file
        .automations
        .iter()
        .map(|automation| AutomationSummary {
            automation: automation.clone(),
            problem: problem_with_pictures(
                automation,
                apps,
                &mut readers,
                |app, name| {
                    let picture = Picture::OfApp(app.to_owned(), name.to_owned());
                    read_into(&mut pictures, stores, picture)
                },
                |name| {
                    read_into(
                        &mut click_pictures,
                        stores,
                        Picture::OfClick(name.to_owned()),
                    )
                },
            ),
        })
        .collect();
    pictures.append(&mut click_pictures);
    (automations, pictures)
}

/// Reads `picture` and adds it to `pictures`.
fn read_into(
    pictures: &mut PicturesRead,
    stores: &Stores,
    picture: Picture,
) -> io::Result<Vec<u8>> {
    let read = picture.read(stores);
    pictures.insert((picture, digest(&read)));
    read
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use appytappy_config::app_file::{CheckDef, StateDef};
    use appytappy_config::automation_file::TargetDef;

    use crate::automations::save;
    use crate::automations::test_support::{clicking, draft, png, stores};

    use super::*;

    /// Stores with an automation that clicks on a picture and one that
    /// watches a state check, and the paths of the click's picture and of a
    /// state's.
    fn stores_with_pictures(name: &str) -> (Stores, [PathBuf; 2], PathBuf) {
        let (stores, folder) = stores(name);
        let clicked = stores.automations.add_picture(&png(1)).expect("adds");
        save(&stores, None, clicking(&stores, "Click", &clicked)).expect("saves");
        let mut app = stores.app("example").expect("saved").file;
        let mut status = app.values.first().expect("has values").clone();
        "status".clone_into(&mut status.id);
        "Status".clone_into(&mut status.name);
        status.screen.region.width = 4;
        status.screen.region.height = 4;
        let pictures = [
            ("status-1.png".to_owned(), png(10)),
            ("status-2.png".to_owned(), png(200)),
        ];
        status.screen.check = CheckDef::State {
            tolerance: 10,
            states: pictures
                .iter()
                .zip(["Dark", "Light"])
                .map(|((image, _bytes), name)| StateDef {
                    name: name.to_owned(),
                    image: image.clone(),
                })
                .collect(),
        };
        app.values.push(status);
        stores.apps.save("example", &app, &pictures).expect("saves");
        let mut watching = draft("Watch");
        "status".clone_into(&mut watching.when.value);
        watching.when.target = TargetDef::State("Dark".to_owned());
        save(&stores, None, watching).expect("saves");
        let paths = [
            stores.automations.pictures().join(clicked),
            stores.apps.folder("example").join("status-1.png"),
        ];
        (stores, paths, folder)
    }

    /// Whether `listing` answers with the list it kept rather than with a
    /// new one, which must then be the one a fresh [`Listing`] answers.
    fn keeps(listing: &mut Listing, stores: &Stores) -> bool {
        let mark = Some("The list this listing kept".to_owned());
        let kept = listing.0.as_mut().expect("listed before");
        kept.automations
            .first_mut()
            .expect("has automations")
            .problem
            .clone_from(&mark);
        let listed = listing.list(stores).expect("lists");
        if listed.first().expect("has automations").problem == mark {
            // The next change is compared with an unmarked list.
            *listing = Listing::default();
            listing.list(stores).expect("lists");
            return true;
        }
        assert_eq!(Ok(listed), Listing::default().list(stores));
        false
    }

    /// Writes `bytes` over the file at `path` and gives it back the date it
    /// had.
    fn replace_keeping_the_date(path: &Path, bytes: &[u8]) {
        let date = fs::metadata(path)
            .and_then(|found| found.modified())
            .expect("dated");
        fs::write(path, bytes).expect("writes");
        fs::File::options()
            .write(true)
            .open(path)
            .and_then(|file| file.set_modified(date))
            .expect("dates");
    }

    #[test]
    fn a_list_is_kept_until_a_file_it_was_made_from_reads_differently() {
        let (stores, pictures, folder) = stores_with_pictures("listing");
        let mut listing = Listing::default();
        let good = listing.list(&stores).expect("lists");
        assert!(good.iter().all(|summary| summary.problem.is_none()));
        assert!(keeps(&mut listing, &stores), "nothing changed");
        for path in pictures {
            let was = fs::read(&path).expect("reads");
            let broken = vec![0; was.len()];
            replace_keeping_the_date(&path, &broken);
            assert!(!keeps(&mut listing, &stores), "as large and as old");
            assert_ne!(listing.list(&stores).as_ref(), Ok(&good));
            fs::remove_file(&path).expect("removes");
            assert!(!keeps(&mut listing, &stores), "gone");
            assert!(keeps(&mut listing, &stores), "still gone");
            fs::write(&path, was).expect("puts back");
            assert!(!keeps(&mut listing, &stores), "back");
            assert_eq!(listing.list(&stores).as_ref(), Ok(&good));
        }
        for path in [
            stores
                .automations
                .pictures()
                .with_file_name("automations.json"),
            stores.apps.folder("example").join("app.json"),
        ] {
            let was = fs::read_to_string(&path).expect("reads");
            replace_keeping_the_date(&path, was.replace("status", "statue").as_bytes());
            assert!(!keeps(&mut listing, &stores), "names another value");
            assert_ne!(listing.list(&stores).as_ref(), Ok(&good));
            fs::write(&path, was).expect("puts back");
            assert!(!keeps(&mut listing, &stores), "back");
        }
        fs::remove_dir_all(folder).expect("clean up");
    }
}
