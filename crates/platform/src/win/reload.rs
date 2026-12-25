//! Reload requests: a named event that the setup app sets and the runtime's
//! reload thread waits on.

use std::io;
use std::sync::mpsc::{self, Sender, SyncSender};
use std::thread;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
};
use windows::core::{HSTRING, Owned};

use crate::ReloadRequest;

use super::wait_for_start;

/// The name of the event the runtime waits on for reload requests. The
/// setup app sets it after each save that changes what the runtime runs, so
/// the runtime reads the saved files again.
const RELOAD: &str = r"Local\AppyTappy.Reload";

/// Starts a thread that sends a [`ReloadRequest`] each time another program
/// calls [`request_reload`], and returns once it waits. It sleeps between
/// requests and runs until the program ends.
///
/// Requests that arrive while one waits to be sent become one request.
///
/// # Errors
///
/// Returns the operating system's error when the thread or its event cannot
/// start.
pub fn watch_reload_requests<E>(events: Sender<E>) -> io::Result<()>
where
    E: From<ReloadRequest> + Send + 'static,
{
    watch_named(RELOAD, events)
}

fn watch_named<E>(name: &str, events: Sender<E>) -> io::Result<()>
where
    E: From<ReloadRequest> + Send + 'static,
{
    let name = HSTRING::from(name);
    let (ready, started) = mpsc::sync_channel(1);
    let thread = thread::Builder::new()
        .name("reload requests".to_owned())
        .spawn(move || wait_for_requests(&name, &events, &ready))?;
    wait_for_start(&started, thread, "reload requests").map(drop)
}

fn wait_for_requests<E: From<ReloadRequest>>(
    name: &HSTRING,
    events: &Sender<E>,
    ready: &SyncSender<io::Result<()>>,
) -> io::Result<()> {
    // An auto-reset event: each wait that returns it clears it, so a burst
    // of requests while one is handled becomes one more request.
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: `name` is a null-terminated wide string that outlives the call, the
    // default security attributes need no pointer, and nothing else closes the
    // handle.
    let created =
        unsafe { CreateEventW(None, false, false, name).map(|handle| Owned::new(handle)) };
    let reload = match created {
        Ok(reload) => reload,
        Err(error) => return ready.send(Err(error.into())).map_err(io::Error::other),
    };
    ready.send(Ok(())).map_err(io::Error::other)?;
    loop {
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: the handle is this thread's own and stays open until it returns.
        let woken = unsafe { WaitForSingleObject(*reload, INFINITE) };
        if woken != WAIT_OBJECT_0 {
            return Err(io::Error::last_os_error());
        }
        if events.send(E::from(ReloadRequest)).is_err() {
            return Ok(());
        }
    }
}

/// Asks the runtime to read the saved files again. Returns whether a
/// runtime was waiting; when none is, nothing happens.
///
/// # Errors
///
/// Returns the operating system's error.
pub fn request_reload() -> io::Result<bool> {
    request_named(RELOAD)
}

fn request_named(name: &str) -> io::Result<bool> {
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the name is a null-terminated wide string that outlives the call,
    // and nothing else closes the handle.
    let opened = unsafe {
        OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(name)).map(|event| Owned::new(event))
    };
    match opened {
        Ok(event) => {
            #[expect(unsafe_code, reason = "a Win32 call")]
            // SAFETY: the handle is open and may set the event.
            unsafe { SetEvent(*event) }?;
            Ok(true)
        },
        Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use std::process;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_reload_request_reaches_the_watch() {
        let name = format!(r"Local\AppyTappy.Test.Reload.{}", process::id());
        assert!(!request_named(&name).expect("ask"), "nobody waits yet");
        let (sender, requests) = mpsc::channel::<ReloadRequest>();
        watch_named(&name, sender).expect("start");
        for _ in 0..2 {
            assert!(request_named(&name).expect("ask"), "the watch waits");
            assert_eq!(
                requests.recv_timeout(Duration::from_secs(10)),
                Ok(ReloadRequest)
            );
        }
    }
}
