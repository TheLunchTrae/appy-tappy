//! Starting the runtime when the user signs in.

use std::ffi::OsString;
use std::io;
use std::path::Path;

use crate::host;

/// The value under the user's `Run` registry key that starts the runtime at
/// sign-in.
///
/// It is the installer's product name too, because Tauri's uninstaller
/// removes the `Run` value named for the product.
const AUTOSTART_VALUE: &str = "AppyTappy";

/// Makes Windows run the runtime at `runtime` when the user signs in. It
/// replaces the command any earlier call wrote.
///
/// # Errors
///
/// Returns the operating system's error.
pub fn enable_autostart(runtime: &Path) -> io::Result<()> {
    host::enable_autostart(AUTOSTART_VALUE, &command(runtime))
}

/// Stops Windows running the runtime when the user signs in. Autostart that
/// is already off is not an error.
///
/// # Errors
///
/// Returns the operating system's error.
pub fn disable_autostart() -> io::Result<()> {
    host::disable_autostart(AUTOSTART_VALUE)
}

/// Whether Windows runs the runtime when the user signs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Autostart {
    /// It does not run.
    Off,
    /// It runs.
    On,
    /// It would run, but the user turned it off in Windows itself, which
    /// only they can take back there.
    TurnedOffInWindows,
}

/// Whether Windows runs the runtime when the user signs in.
///
/// # Errors
///
/// Returns the operating system's error.
pub fn autostart_state() -> io::Result<Autostart> {
    let registered = host::autostart_registered(AUTOSTART_VALUE)?;
    let approval = host::startup_approval(AUTOSTART_VALUE)?;
    Ok(state(registered, approval.as_deref()))
}

/// What Windows does at sign-in with a program that is `registered` to
/// start or not, given `approval`, its record of the user's choice in Task
/// Manager or Windows Settings: an odd first byte turns the program off.
/// There is no record until the user makes a choice there.
fn state(registered: bool, approval: Option<&[u8]>) -> Autostart {
    if !registered {
        return Autostart::Off;
    }
    match approval.and_then(<[u8]>::first) {
        Some(first) if first % 2 == 1 => Autostart::TurnedOffInWindows,
        _ => Autostart::On,
    }
}

/// The command line Windows runs at sign-in: the program, quoted because a
/// path with spaces would otherwise run its first word.
fn command(runtime: &Path) -> OsString {
    let mut command = OsString::from("\"");
    command.push(runtime);
    command.push("\"");
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_odd_first_byte_of_the_record_means_turned_off_in_windows() {
        for (approval, expected) in [
            (None, Autostart::On),
            (Some(&[][..]), Autostart::On),
            (Some(&[2, 0, 0, 0, 1]), Autostart::On),
            (Some(&[6, 0, 0, 0]), Autostart::On),
            (Some(&[3, 0, 0, 0]), Autostart::TurnedOffInWindows),
            (Some(&[7, 0, 0, 0]), Autostart::TurnedOffInWindows),
        ] {
            assert_eq!(state(true, approval), expected, "{approval:?}");
            assert_eq!(state(false, approval), Autostart::Off, "{approval:?}");
        }
    }

    #[test]
    fn autostart_runs_the_quoted_program() {
        let command = command(Path::new(
            "C:/Program Files/AppyTappy/appytappy-runtime.exe",
        ));
        assert_eq!(
            command,
            OsString::from(r#""C:/Program Files/AppyTappy/appytappy-runtime.exe""#)
        );
    }
}
