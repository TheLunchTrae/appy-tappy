//! `setup.log`, beside the runtime's log: each command the page calls, how
//! long it took and why it failed. The setup app writes it only while it
//! shows debug details, and it rotates like the runtime's log. The owner
//! thread holds it and writes each line as a command's work ends there.

use std::path::PathBuf;
use std::time::Duration;

use appytappy_platform::{LOG_LIMIT, LocalTime, Log};

/// The commands the page calls again and again, on a timer or for each step
/// of a drag. A success of one of them that took less than [`SLOW`] is left
/// out, so the log keeps what the user did rather than the page's repeats.
pub(crate) const REPEATED: &[&str] = &[
    "debug_overview",
    "explain_reading",
    "explain_watched",
    "found_picture",
    "found_state",
    "list_apps",
    "list_automations",
    "list_drafts",
    "list_windows",
    "live_values",
    "look_recording_state",
    "match_pixels",
    "match_windows",
    "overlay_state",
    "preview",
    "read_log",
    "read_value",
    "recorded_reading",
    "recording_state",
    "runtime_runs",
    "screenshot",
    "sync_overlays",
    "trace_files",
    "trace_metrics",
    "trace_rows",
    "watched_reading",
    "window_size",
];

/// How long a repeated command takes before its success is logged.
const SLOW: Duration = Duration::from_millis(50);

/// The setup app's log, open only while it shows debug details.
#[derive(Debug)]
pub(crate) struct SetupLog {
    /// The folder the log goes in, or `None` when it is unknown.
    folder: Option<PathBuf>,
    /// The open file, while debug details show.
    open: Option<Log>,
}

impl SetupLog {
    /// A log in `folder`, which writes nothing until [`SetupLog::set`] turns
    /// it on.
    pub(crate) const fn new(folder: Option<PathBuf>) -> Self {
        Self { folder, open: None }
    }

    /// Starts writing, or stops and closes the file. A log that cannot open
    /// stays off; the setup app works the same without it.
    pub(crate) fn set(&mut self, on: bool) {
        if !on {
            self.open = None;
        } else if self.open.is_none()
            && let Some(folder) = &self.folder
        {
            self.open = Log::open(folder, "setup", LOG_LIMIT).ok();
        }
    }

    /// Records that `command` took `took`, and why it failed, if it did.
    pub(crate) fn record(&mut self, command: &str, took: Duration, failure: Option<&String>) {
        let (Some(log), Some(line)) = (self.open.as_mut(), line(command, took, failure)) else {
            return;
        };
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a line the log cannot take is lost; the command's answer goes to the page either way"
        )]
        let _ = log.write(LocalTime::now(), &line);
    }
}

/// The line for `command`, or `None` for a quick success of a repeated one.
fn line(command: &str, took: Duration, failure: Option<&String>) -> Option<String> {
    let ms = took.as_secs_f64() * 1000.0;
    match failure {
        Some(reason) => Some(format!("{command} failed after {ms:.1} ms: {reason}")),
        None if took < SLOW && REPEATED.contains(&command) => None,
        None => Some(format!("{command} took {ms:.1} ms")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_how_long_a_command_took_and_why_it_failed() {
        let quick = Duration::from_micros(1_250);
        assert_eq!(
            line("save_value", quick, None),
            Some("save_value took 1.2 ms".to_owned())
        );
        assert_eq!(
            line("save_value", quick, Some(&"Name it first.".to_owned())),
            Some("save_value failed after 1.2 ms: Name it first.".to_owned())
        );
    }

    #[test]
    fn a_repeated_command_is_logged_only_when_slow_or_failed() {
        assert_eq!(line("preview", Duration::from_millis(49), None), None);
        assert_eq!(
            line("preview", SLOW, None),
            Some("preview took 50.0 ms".to_owned())
        );
        assert!(line("preview", Duration::ZERO, Some(&"Gone.".to_owned())).is_some());
    }
}
