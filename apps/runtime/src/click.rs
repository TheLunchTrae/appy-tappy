//! Placing an automation's clicks on the screen.

use std::collections::BTreeMap;

use appytappy_actions::PlacedClick;
use appytappy_config::app_file::AppFile;
use appytappy_config::click::{Click, ClickAt, ClickPicture};
use appytappy_config::window_match::WindowMatch;
use appytappy_sources::screen::Capture;
use appytappy_sources::screen::click::ClickSearch;
use appytappy_sources::screen::place as on_screen;
use appytappy_sources::system::System;

#[derive(Debug, Default, PartialEq)]
pub(crate) struct ClickTargets {
    apps: BTreeMap<String, Target>,
    /// The search for each click picture, by the whole picture click, since
    /// two clicks may look for one picture with a different area, press, or
    /// tolerance.
    pictures: BTreeMap<ClickPicture, ClickSearch>,
}

/// An application a click clicks in.
#[derive(Debug)]
struct Target {
    name: String,
    window: WindowMatch,
}

// Display names do not change where a click lands or restart a session.
impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.window == other.window
    }
}

impl ClickTargets {
    /// Adds `apps`, the applications clicks click in, by ID, and
    /// `pictures`, the search for each picture they look for, as
    /// `appytappy_sources::automation::Runnable` makes them.
    pub(crate) fn add<'apps>(
        &mut self,
        apps: impl IntoIterator<Item = &'apps (&'apps str, &'apps AppFile)>,
        pictures: impl IntoIterator<Item = (ClickPicture, ClickSearch)>,
    ) {
        for (id, file) in apps {
            self.apps.insert(
                (*id).to_owned(),
                Target {
                    name: file.name.clone(),
                    window: file.window.to_match(),
                },
            );
        }
        self.pictures.extend(pictures);
    }
}

/// Where `click` lands on the screen now, from `targets`, or why it does
/// not land anywhere.
pub(crate) fn place<S: System + Capture>(
    screen: &S,
    click: &Click,
    targets: &ClickTargets,
) -> Result<PlacedClick, String> {
    let target = targets
        .apps
        .get(&click.app)
        .ok_or_else(|| format!("the application {} it clicks in was not loaded", click.app))?;
    let looked = match &click.at {
        ClickAt::Spot(spot) => on_screen::Target::Spot(*spot),
        ClickAt::Picture(wanted) => on_screen::Target::Picture(
            targets
                .pictures
                .get(wanted)
                .ok_or_else(|| format!("its picture {} was not loaded", wanted.image))?,
        ),
    };
    let placed = on_screen::place(screen, &target.name, &target.window, looked)?;
    Ok(PlacedClick {
        window: placed.window,
        process: placed.process,
        app: target.name.clone(),
        at: placed.at,
        button: click.button,
        delivery: click.delivery,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use appytappy_config::anti_cheat::AntiCheatClass;
    use appytappy_config::app_file::RegionDef;
    use appytappy_config::app_file::{BuildDef, FORMAT, FallbackDef, SizeChangesDef, WindowDef};
    use appytappy_config::click::{ClickButton, ClickDelivery, Corner, Spot};
    use appytappy_config::process::ProcessId;
    use appytappy_config::window_match::MustMatch;
    use appytappy_sources::screen::{Crop, FrameHandler, Image, Size};
    use appytappy_sources::system::{Bounds, ProcessEntry, Unsupported, WindowEntry, WindowPlace};
    use std::io;
    use std::time::Duration;

    use super::*;

    fn app_file(name: &str) -> AppFile {
        AppFile {
            format: FORMAT,
            name: name.to_owned(),
            window: WindowDef {
                title: "*".to_owned(),
                class: "*".to_owned(),
                executable: "Target.exe".to_owned(),
                must_match: MustMatch {
                    title: false,
                    class: false,
                },
                fallback: FallbackDef::None,
            },
            anti_cheat: AntiCheatClass::None,
            overlay: None,
            checked: None,
            values: Vec::new(),
            references: Vec::new(),
            size_changes: SizeChangesDef::Often,
        }
    }

    /// The target's window, handle 9 of process 8, at (1000, 500) on the
    /// screen, 200 by 100.
    pub(crate) struct Screen;

    impl System for Screen {
        fn processes(&self) -> io::Result<Vec<ProcessEntry>> {
            Ok(vec![ProcessEntry {
                id: ProcessId::new(8),
                parent: ProcessId::new(1),
                executable: "Target.exe".to_owned(),
                threads: 1,
            }])
        }

        fn windows(&self) -> io::Result<Vec<WindowEntry>> {
            Ok(vec![WindowEntry {
                handle: 9,
                process: ProcessId::new(8),
                title: "Target".to_owned(),
                class: "Window".to_owned(),
                visible: true,
                bounds: CONTENT,
            }])
        }

        fn window_place(&self, _window: u64) -> io::Result<Option<WindowPlace>> {
            Ok(Some(WindowPlace {
                bounds: CONTENT,
                shown: true,
            }))
        }

        fn executable_build(&self, process: ProcessId) -> io::Result<BuildDef> {
            Unsupported.executable_build(process)
        }
    }

    const CONTENT: Bounds = Bounds {
        left: 1000,
        top: 500,
        right: 1200,
        bottom: 600,
    };

    impl Capture for Screen {
        type Session = <Unsupported as Capture>::Session;

        fn start(
            &self,
            window: u64,
            crop: Crop,
            throttle: Duration,
            handler: FrameHandler,
        ) -> io::Result<Self::Session> {
            Unsupported.start(window, crop, throttle, handler)
        }
    }

    fn spot(corner: Corner, x: u32, y: u32) -> Click {
        Click::new(
            "target",
            ClickButton::Right,
            ClickDelivery::Cursor {
                return_focus: false,
            },
            ClickAt::Spot(Spot::new(corner, x, y).unwrap()),
        )
        .unwrap()
    }

    fn picture(search_from: u32) -> ClickPicture {
        let search = RegionDef {
            x: search_from,
            y: 40,
            width: 100,
            height: 60,
        };
        ClickPicture::new("patch-1.png", (200, 100), search, (3, 1), 0).unwrap()
    }

    fn picture_click(picture: ClickPicture) -> Click {
        Click::new(
            "target",
            ClickButton::Double,
            ClickDelivery::Message,
            ClickAt::Picture(picture),
        )
        .unwrap()
    }

    /// What placing `clicks` in `Target App` needs, each picture 4 by 2 of one
    /// gray.
    pub(crate) fn targets(clicks: &[Click]) -> ClickTargets {
        let file = app_file("Target App");
        let size = Size {
            width: 4,
            height: 2,
        };
        let png = Image::new(size, vec![90; 32])
            .unwrap()
            .encode_png()
            .unwrap();
        let pictures = clicks.iter().filter_map(|click| match &click.at {
            ClickAt::Picture(wanted) => {
                Some((wanted.clone(), ClickSearch::new(wanted, &png).unwrap()))
            },
            ClickAt::Spot(_) => None,
        });
        let mut targets = ClickTargets::default();
        targets.add(&[("target", &file)], pictures);
        targets
    }

    #[test]
    fn a_click_is_placed_in_its_application_s_window_and_keeps_how_it_clicks() {
        let click = spot(Corner::BottomRight, 10, 5);
        let targets = targets(std::slice::from_ref(&click));
        let placed = place(&Screen, &click, &targets).unwrap();
        assert_eq!(
            placed,
            PlacedClick {
                window: 9,
                process: ProcessId::new(8),
                app: "Target App".to_owned(),
                at: (1189, 594),
                button: ClickButton::Right,
                delivery: ClickDelivery::Cursor {
                    return_focus: false,
                },
            }
        );
    }

    #[test]
    fn a_click_is_not_placed_without_what_the_plan_loaded_for_it() {
        let click = picture_click(picture(100));
        let targets = targets(std::slice::from_ref(&click));
        assert_eq!(
            place(&Screen, &picture_click(picture(0)), &targets),
            Err("its picture patch-1.png was not loaded".to_owned())
        );
        let other = Click {
            app: "other".to_owned(),
            ..click
        };
        assert_eq!(
            place(&Screen, &other, &targets),
            Err("the application other it clicks in was not loaded".to_owned())
        );
    }

    #[test]
    fn clicks_that_look_for_one_picture_differently_each_keep_their_search() {
        let near = picture(100);
        let loose = ClickPicture {
            tolerance: 30,
            ..near.clone()
        };
        let corner = ClickPicture {
            press: (0, 0),
            ..near.clone()
        };
        let clicks = [near, picture(0), loose, corner].map(picture_click);
        assert_eq!(targets(&clicks).pictures.len(), 4);
    }

    #[test]
    fn only_a_target_s_window_makes_click_targets_differ() {
        let made = |name: &str, executable: &str| {
            let mut file = app_file(name);
            executable.clone_into(&mut file.window.executable);
            let mut targets = ClickTargets::default();
            targets.add(&[("target", &file)], []);
            targets
        };
        let target = made("Target App", "Target.exe");
        assert_eq!(target, made("Renamed", "Target.exe"));
        assert_ne!(target, made("Target App", "Other.exe"));
    }
}
