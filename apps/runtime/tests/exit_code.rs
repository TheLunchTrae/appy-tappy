//! What the built program answers whoever starts it.

use std::process::Command;
use std::{env, fs, process};

#[test]
fn a_refused_command_line_ends_as_a_failure() {
    let folder = env::temp_dir().join(format!("appytappy-exit-code-{}", process::id()));
    fs::create_dir_all(&folder).expect("make");
    let status = Command::new(env!("CARGO_BIN_EXE_appytappy-runtime"))
        .arg("--unknown")
        .env("LOCALAPPDATA", &folder)
        .status()
        .expect("the runtime starts");
    assert_eq!(status.code(), Some(1));
    fs::remove_dir_all(folder).expect("clean up");
}
