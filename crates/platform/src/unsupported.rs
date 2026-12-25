//! The host services of a platform AppyTappy does not support: every call
//! fails with [`io::ErrorKind::Unsupported`], and no service value can be
//! made. The Windows adapter in `win` documents what each one does there.

#![forbid(unsafe_code)]
#![expect(
    missing_docs,
    reason = "the Windows adapter documents what each item does there"
)]
#![expect(
    clippy::missing_errors_doc,
    reason = "every call fails, as the module says"
)]

use std::convert::Infallible;
use std::ffi::OsStr;
use std::io;
use std::sync::mpsc::Sender;

use crate::{LocalTime, ReloadRequest, TrayEvent, TrayMenu, WindowChanges};

fn unsupported<T>() -> io::Result<T> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the AppyTappy runtime runs on Windows only",
    ))
}

#[derive(Debug)]
pub struct WindowWatch(Infallible);

impl WindowWatch {
    pub fn start<E>(_events: Sender<E>) -> io::Result<Self>
    where
        E: From<WindowChanges> + Send + 'static,
    {
        unsupported()
    }

    // `WindowWatch` holds `Infallible`, so no value exists and this body
    // never runs.
    #[must_use]
    #[mutants::skip]
    pub fn follower(&self) -> WindowFollower {
        match self.0 {}
    }

    // `WindowWatch` holds `Infallible`, so no value exists and this body
    // never runs. No test can call it, so mutating it cannot be caught.
    #[mutants::skip]
    pub fn stop(self) -> io::Result<()> {
        match self.0 {}
    }
}

#[derive(Debug)]
pub struct WindowFollower(Infallible);

impl WindowFollower {
    // `WindowFollower` holds `Infallible`, so no value exists and this body
    // never runs.
    #[mutants::skip]
    pub fn follow(&self, _process: u32) {
        match self.0 {}
    }

    // `WindowFollower` holds `Infallible`, so no value exists and this body
    // never runs.
    #[mutants::skip]
    pub fn unfollow(&self, _process: u32) {
        match self.0 {}
    }
}

#[derive(Debug)]
pub struct Tray(Infallible);

impl Tray {
    pub fn start<E>(_events: Sender<E>, _menu: TrayMenu) -> io::Result<Self>
    where
        E: From<TrayEvent> + Send + 'static,
    {
        unsupported()
    }

    // `Tray` holds `Infallible`, so no value exists and this body never runs.
    #[mutants::skip]
    pub fn show(&self, _menu: TrayMenu) -> io::Result<()> {
        match self.0 {}
    }

    // `Tray` holds `Infallible`, so no value exists and this body never runs.
    #[mutants::skip]
    pub fn stop(self) -> io::Result<()> {
        match self.0 {}
    }
}

pub fn process_runs_in_session(_executable: &str) -> io::Result<bool> {
    unsupported()
}

#[derive(Debug)]
pub struct InstanceGuard(Infallible);

impl InstanceGuard {
    pub fn acquire() -> io::Result<Option<Self>> {
        unsupported()
    }
}

pub fn watch_reload_requests<E>(_events: Sender<E>) -> io::Result<()>
where
    E: From<ReloadRequest> + Send + 'static,
{
    unsupported()
}

pub fn request_reload() -> io::Result<bool> {
    unsupported()
}

pub(crate) fn enable_autostart(_value: &str, _command: &OsStr) -> io::Result<()> {
    unsupported()
}

pub(crate) fn disable_autostart(_value: &str) -> io::Result<()> {
    unsupported()
}

pub(crate) fn autostart_registered(_value: &str) -> io::Result<bool> {
    unsupported()
}

pub(crate) fn startup_approval(_value: &str) -> io::Result<Option<Vec<u8>>> {
    unsupported()
}

pub fn lower_thread_priority() -> io::Result<()> {
    unsupported()
}

impl LocalTime {
    #[must_use]
    pub fn now() -> Option<Self> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn every_service_is_unsupported() {
        let (events, _received) = mpsc::channel::<WindowChanges>();
        let (tray_events, _tray_received) = mpsc::channel::<TrayEvent>();
        let (reloads, _reload_received) = mpsc::channel::<ReloadRequest>();
        let menu = TrayMenu {
            tooltip: "AppyTappy".to_owned(),
            items: Vec::new(),
        };
        let kinds = [
            WindowWatch::start(events).map(drop),
            Tray::start(tray_events, menu).map(drop),
            crate::process_runs_in_session("runtime.exe").map(drop),
            InstanceGuard::acquire().map(drop),
            crate::watch_reload_requests(reloads),
            crate::request_reload().map(drop),
            crate::enable_autostart(Path::new("runtime.exe")),
            crate::disable_autostart(),
            crate::autostart_state().map(drop),
            autostart_registered("AppyTappy").map(drop),
            startup_approval("AppyTappy").map(drop),
            crate::lower_thread_priority(),
        ]
        .map(|result| result.expect_err("unsupported").kind());
        assert_eq!(kinds, [io::ErrorKind::Unsupported; 12]);
        assert_eq!(LocalTime::now(), None);
    }
}
