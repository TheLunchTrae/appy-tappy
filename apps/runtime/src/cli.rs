//! The runtime's command line.
//!
//! With no arguments the runtime runs in the background, watching the
//! applications that have automations saved in the setup app.
//! `--autostart on` makes Windows start it that way at sign-in, and
//! `--autostart off` stops that; both exit at once.

use std::ffi::OsString;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Run,
    Autostart(bool),
}

/// Reads the arguments after the program name, or says why they make no
/// sense.
pub(crate) fn parse(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<Command, &'static str> {
    let arguments: Vec<String> = arguments
        .into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        [] => Ok(Command::Run),
        ["--autostart", "on"] => Ok(Command::Autostart(true)),
        ["--autostart", "off"] => Ok(Command::Autostart(false)),
        ["--autostart"] | ["--autostart", _] => Err("--autostart takes on or off"),
        _ => Err("the runtime takes no options other than --autostart on or --autostart off"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(arguments: &[&str]) -> Result<Command, &'static str> {
        parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_run_the_runtime() {
        assert_eq!(parse_strs(&[]), Ok(Command::Run));
    }

    #[test]
    fn autostart_takes_on_or_off() {
        assert_eq!(
            parse_strs(&["--autostart", "on"]),
            Ok(Command::Autostart(true))
        );
        assert_eq!(
            parse_strs(&["--autostart", "off"]),
            Ok(Command::Autostart(false))
        );
    }

    #[test]
    fn malformed_command_lines_are_refused() {
        let other = "the runtime takes no options other than --autostart on or --autostart off";
        for (arguments, problem) in [
            (&["--autostart"][..], "--autostart takes on or off"),
            (&["--autostart", "maybe"], "--autostart takes on or off"),
            (&["--autostart", "on", "--autostart", "off"], other),
            (&["--watch", "Example.exe"], other),
            (&["--verbose"], other),
        ] {
            assert_eq!(parse_strs(arguments), Err(problem), "{arguments:?}");
        }
    }
}
