//! The Windows host services that the runtime and the setup app use: the
//! window events that drive app detection, the tray icon and its menu, the
//! single-instance guard, the reload requests the setup app sends, autostart
//! at sign-in, the local clock, and a background thread's priority.
//!
//! Each service turns Windows API calls into a typed value or an error and
//! makes no decisions of its own. The Windows adapter lives in `win`; other
//! platforms get services that fail with [`std::io::ErrorKind::Unsupported`], so
//! the portable code that uses them still builds and tests there. Both
//! adapters define the same items, which this crate exports under one name
//! each.
//!
//! See `wiki/Architecture.md` for this crate's boundaries.

use std::any::Any;
use std::collections::BTreeSet;
use std::time::Instant;

#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
use unsupported as host;
#[cfg(windows)]
use win as host;

mod autostart;
mod clock;
mod log;
mod tray;

pub use autostart::{autostart_enabled, disable_autostart, enable_autostart};
pub use clock::LocalTime;
pub use host::{
    InstanceGuard, ReloadWatch, Tray, WindowFollower, WindowWatch, lower_thread_priority,
    process_runs_in_session, request_reload,
};
pub use log::{LOG_LIMIT, Log};
pub use tray::{MenuItem, TrayEvent, TrayMenu};

/// What changed among the desktop's windows in one short stretch of time,
/// which [`WindowWatch`] reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowChanges {
    /// When the first of the changes came.
    pub since: Instant,
    /// The ID of each process that created a top-level window.
    pub creators: BTreeSet<u32>,
    /// Whether a window of a process that [`WindowFollower::follow`] named
    /// was destroyed, or may have been before the watch followed it. Windows
    /// cannot tell whether a destroyed window was top-level, so this covers
    /// child windows too.
    pub destroyed: bool,
}

/// A request to read the saved files again, which [`ReloadWatch`] reports
/// after each [`request_reload`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReloadRequest;

/// The message a panicking thread left, for the error that reports it.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "only the Windows adapter runs threads of its own")
)]
pub(crate) fn panic_reason(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("an unknown reason")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_reason_is_its_message() {
        let fixed: Box<dyn Any + Send> = Box::new("fixed");
        let formatted: Box<dyn Any + Send> = Box::new(format!("formatted {}", 1));
        let other: Box<dyn Any + Send> = Box::new(1_u8);
        let reasons =
            [fixed, formatted, other].map(|payload| panic_reason(payload.as_ref()).to_owned());
        assert_eq!(reasons, ["fixed", "formatted 1", "an unknown reason"]);
    }
}
