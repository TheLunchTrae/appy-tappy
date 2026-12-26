//! An example application and value, which tests in every crate start from.

use crate::anti_cheat::AntiCheatClass;
use crate::app_file::{
    AppFile, CheckDef, FORMAT, OriginDef, RegionDef, ScreenDef, SizeChangesDef, SizeDef, ValueDef,
    WindowDef,
};
use crate::window_match::WindowFacts;

/// The application `Example App`, with no values.
#[must_use]
pub fn app() -> AppFile {
    AppFile {
        format: FORMAT,
        name: "Example App".to_owned(),
        window: WindowDef::exact(WindowFacts {
            title: "Example App",
            class: "ExampleWindow",
            executable: "Example.exe",
        }),
        size_changes: SizeChangesDef::Often,
        anti_cheat: AntiCheatClass::Unknown,
        overlay: None,
        checked: None,
        values: Vec::new(),
        references: Vec::new(),
    }
}

/// The value `id`, which `check` reads in the top-left corner of a window
/// of 100 by 50 pixels.
#[must_use]
pub fn value(id: &str, check: CheckDef) -> ValueDef {
    ValueDef {
        id: id.to_owned(),
        name: format!("The {id}"),
        origin: OriginDef::ByHand,
        screen: ScreenDef {
            window_size: SizeDef {
                width: 100,
                height: 50,
            },
            region: RegionDef {
                x: 0,
                y: 0,
                width: 10,
                height: 10,
            },
            check,
            pin: None,
            reading_area: false,
            fixes: Vec::new(),
        },
    }
}
