//! The Windows adapter: each function turns Windows API calls into a typed
//! value or an error and makes no decisions of its own.
//!
//! Each host service has its own module here. The services that run a thread
//! of their own start it with [`wait_for_start`]. The tray and the window watch
//! end theirs with [`join`]; the reload thread runs until the program ends.

use std::io;
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
};

mod autostart;
mod clock;
mod instance;
mod reload;
mod tray;
mod window_watch;

pub(crate) use autostart::{
    autostart_registered, disable_autostart, enable_autostart, startup_approval,
};
pub use instance::{InstanceGuard, process_runs_in_session};
pub use reload::{request_reload, watch_reload_requests};
pub use tray::Tray;
pub use window_watch::{WindowFollower, WindowWatch};

/// Waits for a new thread to report that it started and returns what it
/// sent. When it could not start, waits for it to end and returns why.
fn wait_for_start<T>(
    started: &Receiver<io::Result<T>>,
    thread: JoinHandle<io::Result<()>>,
    name: &str,
) -> io::Result<(T, JoinHandle<io::Result<()>>)> {
    match started.recv() {
        Ok(Ok(value)) => Ok((value, thread)),
        Ok(Err(error)) => {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the thread's own result is Ok once it reported the start error, which is returned instead"
            )]
            let _ = thread.join();
            Err(error)
        },
        Err(_closed) => Err(join(thread, name).err().unwrap_or_else(|| {
            io::Error::other(format!("the {name} thread ended before it started"))
        })),
    }
}

/// Waits for a thread and returns its result, or an error that names it
/// when it panicked.
fn join(thread: JoinHandle<io::Result<()>>, name: &str) -> io::Result<()> {
    thread.join().unwrap_or_else(|payload| {
        Err(io::Error::other(format!(
            "the {name} thread panicked: {}",
            crate::panic_reason(payload.as_ref())
        )))
    })
}

/// Lowers the calling thread's priority as far as it goes, for work that
/// must never take time from the rest of the program, such as writing the
/// runtime trace.
///
/// # Errors
///
/// Returns the operating system's error.
pub fn lower_thread_priority() -> io::Result<()> {
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the pseudo handle of the current thread is always valid, and the
    // priority is one of the documented levels.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) }
        .map_err(io::Error::from)
}
