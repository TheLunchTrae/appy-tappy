//! The window event hooks, which report windows created on the desktop and
//! windows of followed processes destroyed.
//!
//! The hooks are out of context: Windows delivers each event to the thread
//! that installed the hook, when that thread looks for messages, and never
//! loads code into another process. The callback carries no pointer back to
//! the watch, so it posts a thread message to its own thread, and the
//! message loop forwards the event over the channel.
//!
//! Every control a program creates is an event too, and Windows cannot leave
//! those out, so a busy desktop has hundreds a second. A wake-up costs far
//! more than an event, so the thread sleeps for [`BATCH`] after each look and
//! takes what came meanwhile at once.

use std::collections::BTreeSet;
use std::io;
use std::sync::mpsc::{self, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WAIT_FAILED, WPARAM};
use windows::Win32::System::Threading::{GetCurrentThreadId, INFINITE};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, GA_ROOT, GetAncestor,
    GetWindowThreadProcessId, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, OBJID_WINDOW,
    PEEK_MESSAGE_REMOVE_TYPE, PM_NOREMOVE, PM_REMOVE, PeekMessageW, PostThreadMessageW,
    QS_ALLINPUT, WINEVENT_OUTOFCONTEXT, WM_APP, WM_QUIT,
};

use crate::WindowEvent;

use super::{join, wait_for_start};

/// The thread message the callback posts for a created top-level window,
/// with the ID of the process that created it.
const CREATED: u32 = WM_APP;

/// The thread message the callback posts for a destroyed window.
const DESTROYED: u32 = WM_APP + 1;

/// The thread message that asks for a process's destroyed windows.
const FOLLOW: u32 = WM_APP + 2;

/// The thread message that takes back one [`FOLLOW`] for the process.
const UNFOLLOW: u32 = WM_APP + 3;

/// How long events gather before the thread looks at them again, and so the
/// longest an event waits.
const BATCH: Duration = Duration::from_millis(100);

/// What [`SetWinEventHook`] takes for every process.
const EVERY_PROCESS: u32 = 0;

/// A thread that reports [`WindowEvent`]s: windows created by any process on
/// the desktop, and windows destroyed in the processes that
/// [`WindowWatch::follower`] names.
///
/// The hooks it installs never open a process, so it is safe for every
/// anti-cheat class. Its thread ends when [`WindowWatch::stop`] runs, or
/// when the next event arrives after the receiver was dropped.
#[derive(Debug)]
pub struct WindowWatch {
    thread_id: u32,
    thread: JoinHandle<io::Result<()>>,
}

impl WindowWatch {
    /// Installs the hook for created windows on a new thread and returns
    /// once it is in place.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the thread or the hook
    /// cannot start.
    pub fn start<E>(events: Sender<E>) -> io::Result<Self>
    where
        E: From<WindowEvent> + Send + 'static,
    {
        let (ready, started) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("window events".to_owned())
            .spawn(move || watch_windows(&events, &ready))?;
        let (thread_id, thread) = wait_for_start(&started, thread, "window events")?;
        Ok(Self { thread_id, thread })
    }

    /// What tells the watch whose destroyed windows to report.
    #[must_use]
    pub const fn follower(&self) -> WindowFollower {
        WindowFollower {
            thread_id: self.thread_id,
        }
    }

    /// Removes the hooks, ends the thread, and waits for it.
    ///
    /// # Errors
    ///
    /// Returns the error that ended the thread's message loop, if any.
    pub fn stop(self) -> io::Result<()> {
        // A failed post means the thread already ended; joining reports why.
        post(self.thread_id, WM_QUIT, 0);
        join(self.thread, "window events")
    }
}

/// Tells a [`WindowWatch`] whose destroyed windows to report. A request that
/// Windows cannot deliver or carry out is dropped, and the process's exit is
/// then seen only by whoever looks for it.
#[derive(Debug)]
pub struct WindowFollower {
    thread_id: u32,
}

impl WindowFollower {
    /// Reports the destroyed windows of `process` until
    /// [`WindowFollower::unfollow`] was called as often as this. It reports
    /// one [`WindowEvent::Destroyed`] at once, for a window that was
    /// destroyed before.
    pub fn follow(&self, process: u32) {
        post(self.thread_id, FOLLOW, process);
    }

    /// Takes back one [`WindowFollower::follow`] of `process`.
    pub fn unfollow(&self, process: u32) {
        post(self.thread_id, UNFOLLOW, process);
    }
}

/// Posts `message` about `process` to a thread's message queue.
fn post(thread_id: u32, message: u32, process: u32) {
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the call takes a thread ID and plain integers, and posting to a
    // thread that has already ended fails without effect.
    let posted =
        unsafe { PostThreadMessageW(thread_id, message, WPARAM(process as usize), LPARAM(0)) };
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a full queue or an ended thread drops one event; the lifecycle's rescan covers it"
    )]
    let _ = posted;
}

/// An installed hook, removed on drop on the thread that installed it.
struct Hook(HWINEVENTHOOK);

impl Hook {
    /// Has this thread told of each `event` in `process`.
    fn install(event: u32, process: u32) -> io::Result<Self> {
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: the callback is a plain function that lives for the whole program,
        // and the out-of-context flag runs it on this thread only.
        let hook = unsafe {
            SetWinEventHook(
                event,
                event,
                None,
                Some(on_window_event),
                process,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            return Err(io::Error::other(
                "SetWinEventHook could not install the window event hook",
            ));
        }
        Ok(Self(hook))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: the hook came from a successful SetWinEventHook and is removed once.
        let removed = unsafe { UnhookWinEvent(self.0) };
        #[expect(
            clippy::let_underscore_must_use,
            reason = "removing a hook this value owns cannot be retried, and Drop has no caller to report to"
        )]
        let _ = removed;
    }
}

/// The next message in this thread's queue, or `None` when it is empty. The
/// hooks' callbacks run inside this call.
fn next_message(remove: PEEK_MESSAGE_REMOVE_TYPE) -> Option<MSG> {
    let mut message = MSG::default();
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: `message` is a writable MSG.
    let found = unsafe { PeekMessageW(&raw mut message, None, 0, 0, remove) };
    found.as_bool().then_some(message)
}

/// Waits until this thread has a message or a hook's event to look at.
fn wait_for_message() -> io::Result<()> {
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the call takes no handles and plain integers.
    let woken =
        unsafe { MsgWaitForMultipleObjectsEx(None, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    if woken == WAIT_FAILED {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The window events thread: installs the hook for created windows, reports
/// the start, and forwards events until `WM_QUIT` arrives or nobody receives
/// them.
fn watch_windows<E: From<WindowEvent>>(
    events: &Sender<E>,
    ready: &SyncSender<io::Result<u32>>,
) -> io::Result<()> {
    // Peeking makes sure this thread has a message queue before its ID is
    // published for `stop` to post to.
    next_message(PM_NOREMOVE);
    let _created = match Hook::install(EVENT_OBJECT_CREATE, EVERY_PROCESS) {
        Ok(hook) => hook,
        Err(error) => return ready.send(Err(error)).map_err(io::Error::other),
    };
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the call takes no arguments.
    let thread_id = unsafe { GetCurrentThreadId() };
    ready.send(Ok(thread_id)).map_err(io::Error::other)?;
    let mut followed: Vec<(u32, Hook)> = Vec::new();
    loop {
        wait_for_message()?;
        let mut creators = BTreeSet::new();
        let mut destroyed = false;
        while let Some(message) = next_message(PM_REMOVE) {
            let process = u32::try_from(message.wParam.0).unwrap_or_default();
            match message.message {
                WM_QUIT => return Ok(()),
                CREATED => {
                    creators.insert(process);
                },
                DESTROYED => destroyed = true,
                FOLLOW => {
                    if let Ok(hook) = Hook::install(EVENT_OBJECT_DESTROY, process) {
                        followed.push((process, hook));
                    }
                    destroyed = true;
                },
                UNFOLLOW => {
                    if let Some(at) = followed.iter().position(|(other, _)| *other == process) {
                        followed.swap_remove(at);
                    }
                },
                _ => {},
            }
        }
        let created = creators.into_iter().map(WindowEvent::Created);
        for event in created.chain(destroyed.then_some(WindowEvent::Destroyed)) {
            if events.send(E::from(event)).is_err() {
                return Ok(());
            }
        }
        thread::sleep(BATCH);
    }
}

/// The hooks' callback. It keeps only events about a window itself, keeps a
/// created window only when it is top-level, and posts the event to this
/// thread's message loop. It never panics, because it runs inside a Windows
/// call.
extern "system" fn on_window_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _event_thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || u32::try_from(child) != Ok(CHILDID_SELF) {
        return;
    }
    let (message, process) = match event {
        EVENT_OBJECT_CREATE => {
            let Some(process) = top_level_window_owner(window) else {
                return;
            };
            (CREATED, process)
        },
        EVENT_OBJECT_DESTROY => (DESTROYED, 0),
        _ => return,
    };
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the call takes no arguments.
    let this_thread = unsafe { GetCurrentThreadId() };
    post(this_thread, message, process);
}

/// The ID of the process that owns `window`, or `None` when it is not
/// top-level or is already gone.
fn top_level_window_owner(window: HWND) -> Option<u32> {
    let mut process = 0;
    #[expect(unsafe_code, reason = "Win32 calls")]
    // SAFETY: both calls take a window handle by value, and one that is no
    // longer valid gives a null root and a thread ID of zero; `process` is a
    // live local the call writes.
    let owned = unsafe {
        GetAncestor(window, GA_ROOT) == window
            && GetWindowThreadProcessId(window, Some(&raw mut process)) != 0
    };
    owned.then_some(process)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPED,
    };
    use windows::core::w;

    use super::*;

    /// Longer than events take to arrive, [`BATCH`] included.
    const QUIET: Duration = Duration::from_millis(500);

    fn next_event(events: &mpsc::Receiver<WindowEvent>, wanted: WindowEvent) {
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(10))
            .expect("a near deadline");
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match events.recv_timeout(left) {
                Ok(event) if event == wanted => return,
                Ok(_) => {},
                Err(error) => panic!("no {wanted:?} event: {error}"),
            }
        }
    }

    /// Opens a top-level window of this process, sees its creation, and
    /// closes it. The callback checks a created window's root after the
    /// fact, so the window stays until its creation is seen.
    fn open_and_close_a_window(events: &mpsc::Receiver<WindowEvent>) {
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: the class is a system class, the title is a static wide
        // string, and the window has no parent, menu, or creation data.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("AppyTappy test"),
                WS_OVERLAPPED,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create a window");
        next_event(events, WindowEvent::Created(std::process::id()));
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: this thread created the window and destroys it once.
        let destroyed = unsafe { DestroyWindow(window) };
        destroyed.expect("destroy the window");
    }

    fn reports_a_destroyed_window_soon(events: &mpsc::Receiver<WindowEvent>) -> bool {
        thread::sleep(QUIET);
        events
            .try_iter()
            .any(|event| event == WindowEvent::Destroyed)
    }

    #[test]
    fn the_watch_reports_created_windows_and_the_destroyed_ones_of_followed_processes() {
        let (sender, events) = mpsc::channel();
        let watch = WindowWatch::start(sender).expect("start");
        let follower = watch.follower();
        open_and_close_a_window(&events);
        assert!(!reports_a_destroyed_window_soon(&events), "not followed");
        follower.follow(std::process::id());
        follower.follow(std::process::id());
        next_event(&events, WindowEvent::Destroyed);
        assert!(!reports_a_destroyed_window_soon(&events), "said once");
        follower.unfollow(std::process::id());
        open_and_close_a_window(&events);
        next_event(&events, WindowEvent::Destroyed);
        follower.unfollow(std::process::id());
        assert!(!reports_a_destroyed_window_soon(&events));
        open_and_close_a_window(&events);
        assert!(!reports_a_destroyed_window_soon(&events), "let go twice");
        watch.stop().expect("stop");
    }
}
