//! What key presses and clicks act on: the keyboard, the mouse, and the
//! windows that [`Input`] reads and sends to.

use std::io;
use std::time::{Duration, Instant};

use appytappy_config::action::Modifier;
use appytappy_config::process::ProcessId;

use crate::{MouseMessage, Press, Stroke};

/// The operating system's keyboard, mouse, and windows, as key presses and
/// clicks use them. Each method reads one thing or sends one thing, and
/// makes no choices.
///
/// The defaults are a platform's that AppyTappy does not support: every call
/// fails with [`io::ErrorKind::Unsupported`], except that [`Input::hold`]
/// does not wait and [`Input::now`] reads the clock.
#[mutants::skip] // Only tests and the build that is never shipped use a default.
#[expect(
    clippy::missing_errors_doc,
    reason = "every method returns the operating system's error"
)]
#[expect(unused_variables, reason = "the defaults ignore what they are given")]
pub trait Input {
    /// The process whose window has the keyboard focus, or `None` when no
    /// window has it.
    fn focused_process(&mut self) -> io::Result<Option<ProcessId>> {
        unsupported()
    }

    /// The modifiers the user is holding down now.
    fn held_modifiers(&mut self) -> io::Result<Vec<Modifier>> {
        unsupported()
    }

    /// Sends `strokes`, in order, to whichever window has the keyboard
    /// focus. Answers how many of them the operating system took, from the
    /// first; it takes fewer when another program blocks input.
    fn send_strokes(&mut self, strokes: &[Stroke]) -> io::Result<usize> {
        unsupported()
    }

    /// The window in front, the one with the keyboard focus, or `None` when
    /// no window has it.
    fn front_window(&mut self) -> io::Result<Option<u64>> {
        unsupported()
    }

    /// The top-level window that shows at (`x`, `y`) in screen pixels, the
    /// one a click there would land in, or `None` where none shows.
    fn window_at(&mut self, x: i32, y: i32) -> io::Result<Option<u64>> {
        unsupported()
    }

    /// Asks for `window` to come to the front with the keyboard focus.
    /// Returns whether it is in front after.
    fn bring_to_front(&mut self, window: u64) -> io::Result<bool> {
        unsupported()
    }

    /// Where the cursor is, in screen pixels.
    fn cursor(&mut self) -> io::Result<(i32, i32)> {
        unsupported()
    }

    /// Moves the cursor to (`x`, `y`) in screen pixels.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error, such as when another program
    /// blocks input.
    fn move_cursor(&mut self, x: i32, y: i32) -> io::Result<()> {
        unsupported()
    }

    /// Whether a mouse button is held down now.
    fn buttons_held(&mut self) -> io::Result<bool> {
        unsupported()
    }

    /// Sends `press` where the cursor is. Answers whether the operating
    /// system took it, which it does not when another program blocks input.
    fn send_press(&mut self, press: Press) -> io::Result<bool> {
        unsupported()
    }

    /// Waits for `time`, while pressed keys or buttons are held down.
    fn hold(&mut self, time: Duration) {}

    /// The time now, by a clock that never goes back.
    fn now(&mut self) -> Instant {
        Instant::now()
    }

    /// The screen place (`x`, `y`), in screen pixels, in the pixels that
    /// `window`'s program counts the screen in. They differ for a window
    /// that Windows stretches, because its program does not follow its
    /// monitor's scale. Every other place and size of a window here is in
    /// that window's own pixels. The place has to lie on the window.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error, including for a window that
    /// closed.
    fn own_place(&mut self, window: u64, x: i32, y: i32) -> io::Result<(i32, i32)> {
        unsupported()
    }

    /// The screen place (`x`, `y`), as [`Input::own_place`] answers it, from
    /// the top-left corner of `window`'s client area. A place outside the
    /// client area has a coordinate below zero or past the client area's
    /// size.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error, including for a window that
    /// closed.
    fn client_point(&mut self, window: u64, x: i32, y: i32) -> io::Result<(i32, i32)> {
        unsupported()
    }

    /// The width and height of `window`'s client area.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error, including for a window that
    /// closed.
    fn client_size(&mut self, window: u64) -> io::Result<(i32, i32)> {
        unsupported()
    }

    /// The topmost child window of `window`, or `None` when it has none.
    fn top_child(&mut self, window: u64) -> io::Result<Option<u64>> {
        unsupported()
    }

    /// The window just below `window` among the children of its parent, or
    /// `None` for the lowest.
    fn below(&mut self, window: u64) -> io::Result<Option<u64>> {
        unsupported()
    }

    /// `window`'s style bits, as Windows keeps them, which say whether it
    /// is visible and whether it is disabled. A window that closed has
    /// none.
    fn style(&mut self, window: u64) -> io::Result<u32> {
        unsupported()
    }

    /// `window`'s left, top, right, and bottom edges on the screen, borders
    /// included, as [`Input::own_place`] answers places.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error, including for a window that
    /// closed.
    fn bounds(&mut self, window: u64) -> io::Result<(i32, i32, i32, i32)> {
        unsupported()
    }

    /// What `window` answers when Windows asks where on it the screen place
    /// `at` is, as it does to route the mouse (`WM_NCHITTEST`). It waits
    /// for the window's answer, at most `wait`.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::TimedOut`] when the window did not answer
    /// within `wait`, [`io::ErrorKind::PermissionDenied`] when Windows
    /// blocks messages to the window, as [`Input::post`] does, and the
    /// operating system's error otherwise.
    fn hit_test(&mut self, window: u64, at: (i16, i16), wait: Duration) -> io::Result<usize> {
        unsupported()
    }

    /// The style bits of `window`'s class, as Windows keeps them, which say
    /// whether the window is told about double clicks. A window that closed
    /// has none.
    fn class_style(&mut self, window: u64) -> io::Result<u32> {
        unsupported()
    }

    /// Puts `message` in `window`'s message queue and returns without
    /// waiting for the window to read it.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::PermissionDenied`] when Windows blocks
    /// messages to the window, because its program runs with more rights
    /// than this one, as one started as administrator does, and the
    /// operating system's error otherwise, including for a window that
    /// closed.
    fn post(&mut self, window: u64, message: MouseMessage) -> io::Result<()> {
        unsupported()
    }
}

/// The input of a platform AppyTappy does not support, which keeps every
/// default of [`Input`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported;

impl Input for Unsupported {}

fn unsupported<T>() -> io::Result<T> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "AppyTappy presses keys and clicks on Windows only",
    ))
}
