//! The saved files' formats, rules, their validation, and where the files live and how they are
//! written.
//!
//! See `wiki/Architecture.md` for this crate's boundaries.

#![forbid(unsafe_code)]

pub mod action;
pub mod anti_cheat;
pub mod app_file;
pub mod automation_file;
pub mod click;
#[cfg(any(test, feature = "examples"))]
pub mod examples;
pub mod names;
pub mod paths;
pub mod process;
pub mod rule;
pub mod settings_file;
pub mod signal;
pub mod store;
pub mod window_match;

/// `file` as pretty JSON, ending with a newline.
fn pretty_json(file: &impl serde::Serialize) -> String {
    // Serializing fails only for a map whose keys are not text, and no saved
    // file holds one.
    let mut json = serde_json::to_string_pretty(file).unwrap_or_else(|_error| "{}".to_owned());
    json.push('\n');
    json
}
