//! The Windows adapter: each function turns one Windows API call into a typed
//! value or an error and makes no decisions of its own.
//!
//! Listing processes and windows, and reading a process's executable name
//! and build, never open a process.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::io;
use std::mem::size_of;
use std::ptr;

use appytappy_config::app_file::BuildDef;
use appytappy_config::process::ProcessId;
use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{CLR_INVALID, GetDC, GetPixel, ReleaseDC};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowInfo, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, WINDOWINFO,
};
use windows::core::BOOL;

use crate::screen::{Rgb, content_on_screen};
use crate::system::{
    Bounds, ProcessEntry, ScreenPixels, System, WindowEntry, WindowPlace, windows_of_processes,
};

mod build;
mod capture;

pub use capture::WindowsCaptureSession;

/// The Windows implementation of [`System`].
#[derive(Debug)]
pub struct WindowsSystem(());

impl WindowsSystem {
    /// Prepares the adapter. It makes the process aware of per-monitor DPI,
    /// so window bounds and screen pixels share physical pixel coordinates.
    #[must_use]
    pub fn new() -> Self {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a failure means a manifest already set the awareness, which stays in effect"
        )]
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: the call takes a predefined constant and no pointers.
        let _ =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        Self(())
    }
}

impl Default for WindowsSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// An owned kernel handle, closed on drop.
#[derive(Debug)]
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "closing a handle this value owns cannot be retried, and Drop has no caller to report to"
        )]
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: the handle came from a successful snapshot call and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn utf16_to_string(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(buffer.get(..end).unwrap_or_default())
}

fn struct_size<T>() -> io::Result<u32> {
    u32::try_from(size_of::<T>()).map_err(io::Error::other)
}

/// The window handle that `window`, a handle as a number, stands for.
fn window_handle(window: u64) -> io::Result<HWND> {
    Ok(HWND(ptr::without_provenance_mut(
        usize::try_from(window).map_err(io::Error::other)?,
    )))
}

/// The bounds of `window`'s frame as the screen shows it, without the
/// invisible borders around it: what a capture of it takes in.
fn frame_on_screen(window: HWND) -> io::Result<Bounds> {
    let mut rect = RECT::default();
    let size = struct_size::<RECT>()?;
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: `rect` is a live local of the size passed, which the call
    // writes; it fails without harm when the window is gone.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size,
        )
    }?;
    Ok(bounds_of(rect))
}

/// Where `window`'s client area lies on the screen, the part the
/// application draws in. The system gives it in screen pixels whole, so a
/// window that the system stretches because it does not follow the
/// monitor's scale, or that lays itself out right to left, still gets its
/// whole client area.
fn client_on_screen(window: HWND) -> io::Result<Bounds> {
    let mut info = WINDOWINFO {
        cbSize: struct_size::<WINDOWINFO>()?,
        ..WINDOWINFO::default()
    };
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: `info` is a live local whose `cbSize` gives its size, which
    // the call writes; it fails without harm when the window is gone.
    unsafe { GetWindowInfo(window, &raw mut info) }?;
    Ok(bounds_of(info.rcClient))
}

/// `rect` as bounds.
const fn bounds_of(rect: RECT) -> Bounds {
    Bounds {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

/// Takes a Toolhelp snapshot of every running process.
fn process_snapshot() -> io::Result<OwnedHandle> {
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the call takes flags and a process ID and returns a new handle.
    let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }?;
    Ok(OwnedHandle(handle))
}

/// Ends a Toolhelp walk: running out of entries is the normal end, and any
/// other failure is an error.
fn walk_end(result: windows::core::Result<()>) -> io::Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// The collector [`EnumWindows`] calls for each top-level window.
extern "system" fn collect_window(window: HWND, collected: LPARAM) -> BOOL {
    let handles = ptr::with_exposed_provenance_mut::<Vec<HWND>>(collected.0.cast_unsigned());
    #[expect(
        unsafe_code,
        reason = "dereferencing the pointer EnumWindows passes back"
    )]
    // SAFETY: `collected` is the `&mut Vec<HWND>` that `top_level_windows` passed to EnumWindows,
    // which calls back only while that borrow is alive and on the same thread.
    let handles = unsafe { &mut *handles };
    handles.push(window);
    BOOL::from(true)
}

/// The handles of the desktop's top-level windows, front-most first.
fn top_level_windows() -> io::Result<Vec<HWND>> {
    let mut handles: Vec<HWND> = Vec::new();
    let collected = LPARAM(
        ptr::from_mut(&mut handles)
            .expose_provenance()
            .cast_signed(),
    );
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: `collect_window` reads `collected` only as the `handles` vector,
    // which outlives this call.
    unsafe { EnumWindows(Some(collect_window), collected) }?;
    Ok(handles)
}

/// The ID of the process that owns `window`, or `None` when the window is
/// gone.
fn window_owner(window: HWND) -> Option<u32> {
    let mut process = 0;
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the call takes a window handle by value and writes `process`,
    // a live local; a handle that names no window returns 0 and writes
    // nothing.
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    (thread != 0).then_some(process)
}

fn is_visible(window: HWND) -> bool {
    #[expect(unsafe_code, reason = "a Win32 call")]
    // SAFETY: the call takes a window handle by value, and one that names no
    // window is not visible.
    unsafe { IsWindowVisible(window) }.as_bool()
}

/// What the list of windows says about `window`, or `None` when its bounds
/// cannot be read: the window closed after [`EnumWindows`] named it, so it
/// is no longer there to list.
fn window_entry(window: HWND) -> Option<WindowEntry> {
    let mut process = 0;
    let mut title = [0_u16; 512];
    let mut class = [0_u16; 256];
    let mut rect = RECT::default();
    #[expect(unsafe_code, reason = "Win32 calls")]
    // SAFETY: `window` came from EnumWindows; every out-parameter is a live local
    // buffer, and the slice calls pass their own lengths.
    let (visible, rect_read) = unsafe {
        GetWindowThreadProcessId(window, Some(&raw mut process));
        GetWindowTextW(window, &mut title);
        GetClassNameW(window, &mut class);
        (
            IsWindowVisible(window).as_bool(),
            GetWindowRect(window, &raw mut rect).is_ok(),
        )
    };
    rect_read.then(|| WindowEntry {
        handle: window.0.addr() as u64,
        process: ProcessId::new(process),
        title: utf16_to_string(&title),
        class: utf16_to_string(&class),
        visible,
        bounds: bounds_of(rect),
    })
}

impl System for WindowsSystem {
    fn processes(&self) -> io::Result<Vec<ProcessEntry>> {
        let snapshot = process_snapshot()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: struct_size::<PROCESSENTRY32W>()?,
            ..Default::default()
        };
        let mut processes = Vec::new();
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: `entry` is a PROCESSENTRY32W whose dwSize is set, as the call requires.
        let mut found = walk_end(unsafe { Process32FirstW(snapshot.0, &raw mut entry) })?;
        while found {
            processes.push(ProcessEntry {
                id: ProcessId::new(entry.th32ProcessID),
                parent: ProcessId::new(entry.th32ParentProcessID),
                executable: utf16_to_string(&entry.szExeFile),
                threads: entry.cntThreads,
            });
            #[expect(unsafe_code, reason = "a Win32 call")]
            // SAFETY: as for Process32FirstW.
            let next = unsafe { Process32NextW(snapshot.0, &raw mut entry) };
            found = walk_end(next)?;
        }
        Ok(processes)
    }

    fn windows(&self) -> io::Result<Vec<WindowEntry>> {
        let handles = top_level_windows()?;
        Ok(handles.into_iter().filter_map(window_entry).collect())
    }

    fn windows_of(&self, fits: &dyn Fn(&str) -> bool) -> io::Result<Vec<(WindowEntry, String)>> {
        let mut executables: BTreeMap<u32, Option<String>> = BTreeMap::new();
        let mut found = Vec::new();
        for window in top_level_windows()?
            .into_iter()
            .filter(|&window| is_visible(window))
        {
            let Some(owner) = window_owner(window) else {
                continue;
            };
            let executable = match executables.entry(owner) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(unknown) => {
                    let Ok(name) = build::executable_name(ProcessId::new(owner)) else {
                        return Ok(windows_of_processes(
                            fits,
                            self.processes()?,
                            self.windows()?,
                        ));
                    };
                    unknown.insert(name.filter(|name| fits(name)))
                },
            };
            if let Some(executable) = executable
                && let Some(entry) = window_entry(window)
                    .filter(|entry| entry.visible && entry.process.raw() == owner)
            {
                found.push((entry, executable.clone()));
            }
        }
        Ok(found)
    }

    fn executable_name(&self, process: ProcessId) -> io::Result<Option<String>> {
        build::executable_name(process)
    }

    fn owns_window(&self, process: ProcessId) -> io::Result<bool> {
        Ok(top_level_windows()?
            .into_iter()
            .any(|window| window_owner(window) == Some(process.raw())))
    }

    fn window_place(&self, window: u64) -> io::Result<Option<WindowPlace>> {
        let handle = window_handle(window)?;
        let mut rect = RECT::default();
        #[expect(unsafe_code, reason = "Win32 calls")]
        // SAFETY: each call only reads the state of the window `handle` names,
        // and fails without harm when no such window exists; `rect` is a live
        // local the call writes.
        let (exists, visible, minimized, rect_read) = unsafe {
            (
                IsWindow(Some(handle)).as_bool(),
                IsWindowVisible(handle).as_bool(),
                IsIconic(handle).as_bool(),
                GetWindowRect(handle, &raw mut rect).is_ok(),
            )
        };
        if !exists || !rect_read {
            return Ok(None);
        }
        Ok(Some(WindowPlace {
            bounds: bounds_of(rect),
            shown: visible && !minimized,
        }))
    }

    fn content_bounds(&self, window: u64) -> io::Result<Option<Bounds>> {
        let Some(place) = self.window_place(window)? else {
            return Ok(None);
        };
        let handle = window_handle(window)?;
        // Without the desktop window manager's bounds, the window's own are
        // the best there is.
        let frame = frame_on_screen(handle).unwrap_or(place.bounds);
        Ok(Some(content_on_screen(
            frame,
            client_on_screen(handle).ok(),
        )))
    }

    fn executable_build(&self, process: ProcessId) -> io::Result<BuildDef> {
        build::executable_build(process)
    }
}

impl ScreenPixels for WindowsSystem {
    fn screen_pixel(&self, x: i32, y: i32) -> io::Result<Rgb> {
        #[expect(unsafe_code, reason = "Win32 calls")]
        // SAFETY: the screen device context is released before the block ends and
        // used for nothing else.
        let color = unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return Err(io::Error::other("cannot get the screen's device context"));
            }
            let color = GetPixel(screen, x, y);
            ReleaseDC(None, screen);
            color
        };
        if color.0 == CLR_INVALID {
            return Err(io::Error::other(format!(
                "pixel ({x}, {y}) is outside the screen"
            )));
        }
        let [red, green, blue, _] = color.0.to_le_bytes();
        Ok(Rgb { red, green, blue })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP, WS_VISIBLE,
    };
    use windows::core::w;

    use super::*;

    #[test]
    fn lists_this_process_without_opening_it() {
        let system = WindowsSystem::new();
        let own = ProcessId::new(std::process::id());
        let entry = system
            .processes()
            .unwrap()
            .into_iter()
            .find(|entry| entry.id == own)
            .expect("the snapshot lists this process");
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy();
        assert!(
            entry.executable.eq_ignore_ascii_case(&name),
            "{} is not {name}",
            entry.executable
        );
        assert_ne!(entry.parent, own, "a process is not its own parent");
        assert!(entry.threads > 0, "a running process has a thread");
    }

    #[test]
    fn names_a_process_without_opening_it() {
        let own = std::env::current_exe().unwrap();
        let name = own.file_name().unwrap().to_str().unwrap();
        assert_eq!(
            build::executable_name(ProcessId::new(std::process::id())).unwrap(),
            Some(name.to_owned())
        );
        // Every process ID is a multiple of four.
        let nobody = build::executable_name(ProcessId::new(0x7FFF_FFFE));
        assert_eq!(nobody.unwrap(), None);
    }

    /// Compares the look for one executable's windows with the full lists
    /// for every executable that runs, this test's with a window of its own
    /// among them. Other processes open and close windows meanwhile, so it
    /// tries each a few times.
    #[test]
    fn one_executable_s_windows_are_those_the_full_lists_give() {
        let system = WindowsSystem::new();
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: the class is a system class, the title is a static wide
        // string, and the window has no parent, menu, or creation data.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("AppyTappy test"),
                WS_POPUP | WS_VISIBLE,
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
        .unwrap();
        let running: BTreeSet<String> = system
            .processes()
            .unwrap()
            .into_iter()
            .map(|process| process.executable)
            .collect();
        for executable in &running {
            let fits = |name: &str| name == executable;
            let same = (0..20).any(|_| {
                let processes = system.processes().unwrap();
                let full = windows_of_processes(&fits, processes, system.windows().unwrap());
                system.windows_of(&fits).unwrap() == full
            });
            assert!(same, "{executable}");
        }
        let own = std::env::current_exe().unwrap();
        let own = own.file_name().unwrap().to_str().unwrap();
        let handles: Vec<u64> = system
            .windows_of(&|name| name == own)
            .unwrap()
            .into_iter()
            .map(|(entry, _)| entry.handle)
            .collect();
        assert!(handles.contains(&(window.0.addr() as u64)), "{handles:?}");
        let process = ProcessId::new(std::process::id());
        assert!(system.owns_window(process).unwrap());
        assert!(!system.owns_window(ProcessId::new(0x7FFF_FFFE)).unwrap());
        #[expect(unsafe_code, reason = "a Win32 call")]
        // SAFETY: this thread created the window and destroys it once.
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn enumerates_windows_and_reads_screen_pixels() {
        let system = WindowsSystem::new();
        system.windows().unwrap();
        system.screen_pixel(0, 0).unwrap();
        assert!(system.screen_pixel(-1_000_000, -1_000_000).is_err());
    }

    #[test]
    #[ignore = "a measurement"]
    fn measured_look() {
        let system = WindowsSystem::new();
        let time = |name: &str, work: &mut dyn FnMut() -> usize| {
            let mut count = 0;
            let mut took: Vec<_> = (0..201)
                .map(|_| {
                    let started = std::time::Instant::now();
                    count = work();
                    started.elapsed()
                })
                .collect();
            took.sort_unstable();
            println!("{name}: median {:?}, p99 {:?}, {count} entries", took[100], took[198]);
        };
        let own = std::env::current_exe().unwrap();
        let own = own.file_name().unwrap().to_string_lossy().into_owned();
        time("processes", &mut || system.processes().unwrap().len());
        time("windows", &mut || system.windows().unwrap().len());
        time("windows_of", &mut || system.windows_of(&|name| name == own).unwrap().len());
        time("windows_of explorer", &mut || system.windows_of(&|name| name == "explorer.exe").unwrap().len());
        let process = ProcessId::new(std::process::id());
        time("executable_name", &mut || usize::from(system.executable_name(process).unwrap().is_some()));
        time("owns_window", &mut || usize::from(system.owns_window(ProcessId::new(0x7FFF_FFFE)).unwrap()));
        time("two owns_window through the full list", &mut || usize::from(system.windows().unwrap().iter().any(|w| w.process == process)));
    }

    #[test]
    #[ignore = "a measurement"]
    fn measured_names() {
        let system = WindowsSystem::new();
        let (mut same, mut other) = (0, Vec::new());
        for entry in system.processes().unwrap() {
            match system.executable_name(entry.id) {
                Ok(Some(name)) if name == entry.executable => same += 1,
                name => other.push(format!("{} {}: {name:?}", entry.id.raw(), entry.executable)),
            }
        }
        println!("{same} names alike; others: {other:#?}");
        let owners: BTreeSet<u32> = system.windows().unwrap().into_iter().filter(|w| w.visible).map(|w| w.process.raw()).collect();
        println!("visible windows' owners: {:?}", owners.into_iter().map(|id| (id, system.executable_name(ProcessId::new(id)))).collect::<Vec<_>>());
    }

    /// Whether a process that ended, but that another program still holds a
    /// handle to, is still named or listed.
    #[test]
    #[ignore = "a measurement"]
    fn measured_ended_but_held() {
        let system = WindowsSystem::new();
        let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let id = ProcessId::new(child.id());
        let look = |when: &str| println!("{when}: listed {}, named {:?}", system.processes().unwrap().iter().any(|p| p.id == id), system.executable_name(id));
        look("runs");
        child.kill().unwrap();
        child.wait().unwrap();
        look("ended and held");
        drop(child);
        std::thread::sleep(std::time::Duration::from_millis(200));
        look("ended and let go");
    }
}
