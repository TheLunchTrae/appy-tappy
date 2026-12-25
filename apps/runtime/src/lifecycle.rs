//! App detection: which watched apps are running, from window events and
//! process snapshots.
//!
//! A process snapshot decides which apps started and exited. It lists
//! executable names without opening any process, so detection is safe for
//! every anti-cheat class. It also takes milliseconds, so a window event,
//! which only says that something changed on the desktop, leads to one only
//! when it can matter, [`SETTLE`] after the first event of a burst:
//!
//! - A new top-level window, when its process runs an executable that fits a
//!   watched app and is not the one process that app's session follows
//!   already. A new window of any other process leads to one only [`STRAY`]
//!   after the last, which finds an app that never makes a window.
//! - A destroyed window of a process that a session follows, once the process
//!   owns no window any more, as when it exits.
//!
//! So nothing polls while no watched app runs. While one does, a backstop
//! snapshot runs every [`RESCAN`] in case it exits without an event, such as
//! a process that never made a window, and sooner for a while after a
//! process lost its last window ([`WINDOWLESS_RESCAN`]).
//!
//! When several running processes fit an app's executable pattern, such as
//! a launcher or helper beside the app itself, the session follows the one
//! that owns the window its reader reads, which both pick with
//! [`session_window`], and keeps a process whose window went away for
//! [`OWNER_GRACE`]. Detection lists the windows only then.
//!
//! Each started app's executable is then identified: which build of it runs,
//! read from the file without opening the process, so the log can say when
//! it is not the build its values were checked against.

use std::collections::BTreeMap;
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use appytappy_actions::Watched;
use appytappy_config::app_file::BuildDef;
use appytappy_config::process::ProcessId;
use appytappy_config::window_match::WindowMatch;
use appytappy_platform::WindowChanges;
use appytappy_sources::system::{Pick, ProcessEntry, System, WindowEntry, session_window, shows};

use crate::trace::{Detail, Record, Trace, What};

/// How long after the first window event of a burst the snapshot runs.
const SETTLE: Duration = Duration::from_millis(250);

/// How often a snapshot runs while an app runs or snapshots fail.
const RESCAN: Duration = Duration::from_secs(5);

/// How long after the snapshot that found a running app's process without
/// a window the next one runs, and each later one waits twice as long as the
/// one before, up to [`RESCAN`]. A process can take a while to exit after its
/// last window closed.
const WINDOWLESS_RESCAN: Duration = Duration::from_millis(500);

/// How long after the last snapshot a new window of a process that no
/// watched app fits leads to one.
const STRAY: Duration = Duration::from_secs(30);

/// How long a session keeps a process that owned one of the app's best
/// windows after it owns none, while another process does. An app that
/// goes full screen replaces its window, and the snapshot after the old
/// one closed may not list the new one yet. It is one [`RESCAN`], so the
/// grace lasts until the periodic snapshot that follows the one where the
/// process owned no window, and a change to how often snapshots run moves
/// it too.
const OWNER_GRACE: Duration = RESCAN;

/// The apps to watch: each app's ID and how to find its window, whose
/// executable pattern names its processes, such as `Example.exe` or
/// `Example*.exe`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Watchlist(BTreeMap<String, WindowMatch>);

/// Whether a process that fits `old` stays attached once its app's window
/// match is `new`: only while the executable pattern stays the same. A
/// changed pattern ends the attachment, in detection and in the model, and
/// detection confirms a process again.
pub(crate) fn keeps_process(old: &WindowMatch, new: &WindowMatch) -> bool {
    old.executable == new.executable
}

impl Watchlist {
    /// Watches `apps`, each an app's ID and its window match.
    pub(crate) fn new(apps: impl IntoIterator<Item = (String, WindowMatch)>) -> Self {
        Self(apps.into_iter().collect())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What reaches the lifecycle thread.
#[derive(Debug)]
pub(crate) enum Input {
    /// The desktop's windows changed.
    Windows(WindowChanges),
    /// The saved files changed, so these are the apps to watch now.
    Watch(Watchlist),
    /// Record each process snapshot to this trace from now on.
    Trace(Trace),
}

impl From<WindowChanges> for Input {
    fn from(changes: WindowChanges) -> Self {
        Self::Windows(changes)
    }
}

/// What detection found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    /// A watched app started; the session follows this process.
    Started {
        /// The app's ID.
        app: String,
        /// The process its session follows.
        process: ProcessId,
        /// The file name of the process's executable, such as `Example.exe`.
        executable: String,
    },
    /// The process an app's session followed exited, or the app is no longer
    /// watched.
    Exited {
        /// The app's ID.
        app: String,
        /// The process that exited.
        process: ProcessId,
    },
    /// Which build of its executable an app that just started runs, or why
    /// that cannot be read. It follows the app's [`Change::Started`].
    Identified {
        /// The app's ID.
        app: String,
        /// The build, or why it cannot be read.
        build: Result<BuildDef, String>,
    },
    /// A process snapshot failed, so detection cannot see starts and exits.
    ScanFailed(String),
    /// Snapshots work again after [`Change::ScanFailed`].
    ScanRestored,
}

/// Whose destroyed windows detection has to hear of. Each app's session
/// starts and stops following on its own, so two apps can follow the same
/// process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Follow {
    /// A session follows this process now.
    Start(ProcessId),
    /// A session no longer follows this process.
    Stop(ProcessId),
}

impl Follow {
    /// What `change` means for the processes to follow.
    const fn after(change: &Change) -> Option<Self> {
        match change {
            Change::Started { process, .. } => Some(Self::Start(*process)),
            Change::Exited { process, .. } => Some(Self::Stop(*process)),
            Change::Identified { .. } | Change::ScanFailed(_) | Change::ScanRestored => None,
        }
    }
}

/// Which watched apps run, and when the next snapshot is due.
#[derive(Debug)]
pub(crate) struct Lifecycle {
    watchlist: Watchlist,
    /// The process each running app's session follows, by app ID.
    running: BTreeMap<String, Watched>,
    /// For each app whose session's process owned one of the app's best
    /// windows, since when it owns none, or `None` while it owns one.
    owned: BTreeMap<String, Option<Instant>>,
    failing: bool,
    /// Whether several processes fitted one app in the last snapshot, so
    /// which windows they own decides whom its session follows.
    several: bool,
    /// When the last snapshot was taken, or detection started.
    scanned_at: Instant,
    /// When the snapshot that window events asked for runs.
    scan_at: Option<Instant>,
    /// When to check that the running apps' processes still own windows,
    /// since one of their windows was destroyed.
    check_at: Option<Instant>,
    /// When the backstop snapshot runs.
    rescan_at: Option<Instant>,
    /// How long after the next snapshot the backstop runs.
    rescan_after: Duration,
}

fn later(now: Instant, delay: Duration) -> Instant {
    now.checked_add(delay).unwrap_or(now)
}

/// Whether `app`'s session keeps its process at `now` by [`OWNER_GRACE`]:
/// the process owned one of the app's best windows, and owns one still or
/// has owned none for less than the grace.
fn in_grace(owned: &BTreeMap<String, Option<Instant>>, app: &str, now: Instant) -> bool {
    match owned.get(app) {
        Some(Some(since)) => now < later(*since, OWNER_GRACE),
        Some(None) => true,
        None => false,
    }
}

impl Lifecycle {
    /// Starts detection at `now`. The first snapshot is due at once, so an
    /// app that already runs is found.
    pub(crate) fn new(watchlist: Watchlist, now: Instant) -> Self {
        let scan_at = (!watchlist.is_empty()).then_some(now);
        Self {
            watchlist,
            running: BTreeMap::new(),
            owned: BTreeMap::new(),
            failing: false,
            several: false,
            scanned_at: now,
            scan_at,
            check_at: None,
            rescan_at: None,
            rescan_after: RESCAN,
        }
    }

    /// Notes what changed among the desktop's windows, which may make a
    /// snapshot due. `executable_name` gives the executable of a process, or
    /// `None` once it is gone.
    pub(crate) fn windows_changed(
        &mut self,
        changes: &WindowChanges,
        mut executable_name: impl FnMut(ProcessId) -> io::Result<Option<String>>,
    ) {
        let settled = later(changes.since, SETTLE);
        if changes.destroyed && !self.running.is_empty() {
            self.check_at.get_or_insert(settled);
        }
        if self.scan_at.is_none()
            && changes.creators.iter().any(|&process| {
                let process = ProcessId::new(process);
                self.new_window_matters(process, changes.since, &mut executable_name)
            })
        {
            self.scan_at = Some(settled);
        }
    }

    /// Whether a snapshot may find something new because `process` created a
    /// window at `now`.
    fn new_window_matters(
        &self,
        process: ProcessId,
        now: Instant,
        executable_name: &mut impl FnMut(ProcessId) -> io::Result<Option<String>>,
    ) -> bool {
        if self.watchlist.is_empty() {
            return false;
        }
        if now >= later(self.scanned_at, STRAY) {
            return true;
        }
        match executable_name(process) {
            Ok(Some(executable)) => self.watchlist.0.iter().any(|(app, window)| {
                let followed = self.running.get(app).map(|watched| watched.process);
                window.executable.matches(&executable)
                    && (self.several || followed != Some(process))
            }),
            Ok(None) => false,
            Err(_unnamed) => true,
        }
    }

    /// Whether a snapshot is due at `now`. After a window of a running app
    /// was destroyed, this is also where detection looks whether each
    /// running app's process still `owns_window`. One that does not makes a
    /// snapshot due, and so does any such event while several processes fit
    /// one app.
    pub(crate) fn scan_due(
        &mut self,
        now: Instant,
        mut owns_window: impl FnMut(ProcessId) -> io::Result<bool>,
    ) -> bool {
        if self.check_at.take_if(|at| *at <= now).is_some() {
            let all_own_windows = self
                .running
                .values()
                .all(|watched| owns_window(watched.process).unwrap_or(false));
            if !all_own_windows {
                self.rescan_after = WINDOWLESS_RESCAN;
            }
            if !all_own_windows || self.several {
                self.scan_at = Some(now);
            }
        }
        [self.scan_at, self.rescan_at]
            .into_iter()
            .flatten()
            .any(|at| at <= now)
    }

    /// When a snapshot or a check of the running apps' windows is due next,
    /// or `None` when only a window event can make one due.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        [self.scan_at, self.check_at, self.rescan_at]
            .into_iter()
            .flatten()
            .min()
    }

    /// Watches `watchlist` from `now` on. Each running app that it drops, or
    /// whose executable's pattern it changes, exits; a snapshot is due at once
    /// to find the apps it adds.
    pub(crate) fn watch(&mut self, watchlist: Watchlist, now: Instant) -> Vec<Change> {
        let mut changes = Vec::new();
        self.running.retain(|app, watched| {
            let kept = self
                .watchlist
                .0
                .get(app)
                .zip(watchlist.0.get(app))
                .is_some_and(|(old, new)| keeps_process(old, new));
            if !kept {
                changes.push(Change::Exited {
                    app: app.clone(),
                    process: watched.process,
                });
            }
            kept
        });
        self.owned.retain(|app, _| self.running.contains_key(app));
        self.watchlist = watchlist;
        if !self.watchlist.is_empty() {
            self.scan_at = Some(now);
        }
        if self.running.is_empty() && !self.failing {
            self.rescan_at = None;
        }
        changes
    }

    /// Applies a snapshot taken at `now` and returns what changed. `windows`
    /// lists the desktop's windows and `shown` says whether a window shows,
    /// which it asks only when several processes fit one app.
    pub(crate) fn scan(
        &mut self,
        snapshot: io::Result<Vec<ProcessEntry>>,
        windows: impl FnOnce() -> io::Result<Vec<WindowEntry>>,
        shown: impl FnMut(u64) -> bool,
        now: Instant,
    ) -> Vec<Change> {
        self.scanned_at = now;
        self.scan_at = None;
        let mut changes = Vec::new();
        match snapshot {
            Err(error) => {
                if !self.failing {
                    self.failing = true;
                    changes.push(Change::ScanFailed(error.to_string()));
                }
            },
            Ok(processes) => {
                if self.failing {
                    self.failing = false;
                    changes.push(Change::ScanRestored);
                }
                self.reconcile(&processes, windows, shown, now, &mut changes);
            },
        }
        self.rescan_at =
            (self.failing || !self.running.is_empty()).then(|| later(now, self.rescan_after));
        self.rescan_after = self.rescan_after.saturating_mul(2).min(RESCAN);
        changes
    }

    /// Ends the session of each app whose process is gone, then starts one
    /// for each app that runs without one. When several processes fit an
    /// app, its session follows the one that owns the window its reader
    /// reads, which [`session_window`] picks: one of the session's own
    /// process while it owns a window that fits best, so a second copy does
    /// not take over, and otherwise the first that shows. A process that
    /// owned such a window keeps the session for [`OWNER_GRACE`] after it
    /// owns none ([`Pick::Only`]), so a window it replaces does not hand the
    /// session to another copy. A helper started first, which never owned
    /// one, gives the session up to the process that opens the window at
    /// once. While no window fits, a session keeps its process, and a new one
    /// follows the process with the lowest ID.
    fn reconcile(
        &mut self,
        processes: &[ProcessEntry],
        windows: impl FnOnce() -> io::Result<Vec<WindowEntry>>,
        mut shown: impl FnMut(u64) -> bool,
        now: Instant,
        changes: &mut Vec<Change>,
    ) {
        let mut windows = Some(windows);
        // Listed once, on first need. Without the list, detection follows
        // processes alone, and the reader reports why it cannot find the
        // window.
        let mut listed: Option<Vec<WindowEntry>> = None;
        self.several = false;
        for (app, window) in &self.watchlist.0 {
            let fitting: Vec<&ProcessEntry> = processes
                .iter()
                .filter(|entry| window.executable.matches(&entry.executable))
                .collect();
            let previous = self.running.get(app);
            // A wildcard can match a different executable that reused the PID.
            let current = previous
                .filter(|watched| {
                    fitting.iter().any(|entry| {
                        entry.id == watched.process
                            && entry.executable.eq_ignore_ascii_case(&watched.executable)
                    })
                })
                .map(|watched| watched.process);
            let several = fitting.len() > 1;
            self.several |= several;
            let owner = if several {
                let all = listed.get_or_insert_with(|| {
                    windows
                        .take()
                        .and_then(|list| list().ok())
                        .unwrap_or_default()
                });
                let pick = match current {
                    Some(process) if in_grace(&self.owned, app, now) => Pick::Only {
                        process,
                        reading: None,
                    },
                    Some(process) => Pick::Prefer(process),
                    None => Pick::Any,
                };
                let candidates = fitting.iter().map(|&entry| entry.clone()).collect();
                session_window(window, pick, candidates, all.clone(), &mut shown)
                    .map(|picked| picked.entry.process)
            } else {
                None
            };
            let follow = owner
                .or(current)
                .or_else(|| fitting.iter().map(|entry| entry.id).min());
            let previous = previous.map(|watched| watched.process);
            let replaced = previous.is_some() && current.is_none();
            if previous != follow || replaced {
                if let Some(process) = previous {
                    self.running.remove(app);
                    self.owned.remove(app);
                    changes.push(Change::Exited {
                        app: app.clone(),
                        process,
                    });
                }
                if let Some(entry) =
                    follow.and_then(|id| fitting.iter().find(|entry| entry.id == id))
                {
                    self.running.insert(
                        app.clone(),
                        Watched {
                            process: entry.id,
                            executable: entry.executable.clone(),
                        },
                    );
                    changes.push(Change::Started {
                        app: app.clone(),
                        process: entry.id,
                        executable: entry.executable.clone(),
                    });
                }
            }
            if owner.is_some() {
                // The session follows the process that owns the window it
                // reads.
                self.owned.insert(app.clone(), None);
            } else if let Some(since) = self.owned.get_mut(app).filter(|_| several) {
                // The grace starts at the first snapshot where the session's
                // process owns none of the windows it would read.
                since.get_or_insert(now);
            }
        }
    }
}

/// Sends each of `found` with `send`, and after each [`Change::Started`] a
/// [`Change::Identified`] with the build `identify` reads. The build is read
/// only once the start is sent, so reading it never holds back a session.
/// False once `send` fails.
fn send_identified(
    found: Vec<Change>,
    identify: &mut impl FnMut(ProcessId) -> io::Result<BuildDef>,
    mut send: impl FnMut(Change) -> bool,
) -> bool {
    for change in found {
        let started = match &change {
            Change::Started { app, process, .. } => Some((app.clone(), *process)),
            Change::Exited { .. }
            | Change::Identified { .. }
            | Change::ScanFailed(_)
            | Change::ScanRestored => None,
        };
        if !send(change) {
            return false;
        }
        if let Some((app, process)) = started {
            let build = identify(process).map_err(|error| error.to_string());
            if !send(Change::Identified { app, build }) {
                return false;
            }
        }
    }
    true
}

/// The lifecycle thread: takes snapshots of `system` when they are due and
/// sends what changed, after telling `follow` which processes' destroyed
/// windows it has to hear of from now on. It ends when its input stops or
/// nobody receives changes.
pub(crate) fn run<S: System, E: From<Change>>(
    mut lifecycle: Lifecycle,
    inputs: &Receiver<Input>,
    changes: &Sender<E>,
    system: &S,
    mut follow: impl FnMut(Follow),
) {
    let mut identify = |process| system.executable_build(process);
    let mut send = |found: Vec<Change>| {
        send_identified(found, &mut identify, |change| {
            if let Some(process) = Follow::after(&change) {
                follow(process);
            }
            changes.send(E::from(change)).is_ok()
        })
    };
    let mut trace = Trace::OFF;
    loop {
        let now = Instant::now();
        let input = match lifecycle.deadline() {
            Some(due) if due <= now => {
                if !lifecycle.scan_due(now, |process| system.owns_window(process)) {
                    continue;
                }
                let processes = system.processes();
                if trace.wants(What::Snapshot.category()) {
                    let took = now.elapsed();
                    let count = processes.as_ref().map_or(0, Vec::len);
                    trace.record(What::Snapshot, |record| Record {
                        took: Some(took),
                        detail: Detail::Count(count),
                        ..record
                    });
                }
                let windows = || system.windows();
                let shown = |window| shows(system.window_place(window));
                if !send(lifecycle.scan(processes, windows, shown, now)) {
                    return;
                }
                continue;
            },
            Some(due) => match inputs.recv_timeout(due.saturating_duration_since(now)) {
                Ok(input) => input,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match inputs.recv() {
                Ok(input) => input,
                Err(_disconnected) => return,
            },
        };
        match input {
            Input::Windows(changes) => {
                lifecycle.windows_changed(&changes, |process| system.executable_name(process));
            },
            Input::Watch(watchlist) => {
                if !send(lifecycle.watch(watchlist, Instant::now())) {
                    return;
                }
            },
            Input::Trace(next) => trace = next,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::mpsc;
    use std::thread;

    use appytappy_config::settings_file::TraceCategory;
    use appytappy_config::window_match::{MustMatch, Pattern};
    use appytappy_sources::system::{Bounds, WindowPlace};

    use super::*;

    impl Lifecycle {
        /// Applies a snapshot that needs no window list.
        fn scan_unlisted(
            &mut self,
            snapshot: io::Result<Vec<ProcessEntry>>,
            now: Instant,
        ) -> Vec<Change> {
            self.scan(snapshot, unlisted, unasked, now)
        }
    }

    fn unlisted() -> io::Result<Vec<WindowEntry>> {
        panic!("one process fits each app, so no window list is needed")
    }

    fn unasked(_: u64) -> bool {
        panic!("one process fits each app, so no window is checked")
    }

    fn created_by(process: u32, since: Instant) -> WindowChanges {
        WindowChanges {
            since,
            creators: BTreeSet::from([process]),
            destroyed: false,
        }
    }

    fn destroyed(since: Instant) -> WindowChanges {
        WindowChanges {
            since,
            creators: BTreeSet::new(),
            destroyed: true,
        }
    }

    fn unnamed(_: ProcessId) -> io::Result<Option<String>> {
        panic!("no process's executable is needed")
    }

    /// A process that runs `executable`.
    fn named(executable: &str) -> impl Fn(ProcessId) -> io::Result<Option<String>> {
        move |_| Ok(Some(executable.to_owned()))
    }

    fn unlooked(_: ProcessId) -> io::Result<bool> {
        panic!("no window was destroyed, so no process's windows are looked for")
    }

    /// Every window shows.
    fn all_shown(_: u64) -> bool {
        true
    }

    /// Matches `executable`'s windows titled `Example App`.
    fn matching(executable: &str) -> WindowMatch {
        WindowMatch {
            title: Pattern::new("Example App"),
            class: Pattern::new("*"),
            executable: Pattern::new(executable),
            must_match: MustMatch {
                title: true,
                class: false,
            },
            fallback: false,
        }
    }

    fn window(handle: u64, process: u32, title: &str, visible: bool) -> WindowEntry {
        WindowEntry {
            handle,
            process: ProcessId::new(process),
            title: title.to_owned(),
            class: "ExampleWindow".to_owned(),
            visible,
            bounds: Bounds {
                left: 0,
                top: 0,
                right: 800,
                bottom: 600,
            },
        }
    }

    fn entry(id: u32, executable: &str) -> ProcessEntry {
        ProcessEntry {
            id: ProcessId::new(id),
            parent: ProcessId::new(0),
            executable: executable.to_owned(),
            threads: 1,
        }
    }

    fn watching(apps: &[(&str, &str)]) -> Watchlist {
        Watchlist::new(
            apps.iter()
                .map(|&(app, executable)| (app.to_owned(), matching(executable))),
        )
    }

    fn example_app() -> Watchlist {
        watching(&[(APP, "Example.exe")])
    }

    const APP: &str = "example";

    fn started_as(app: &str, id: u32, executable: &str) -> Change {
        Change::Started {
            app: app.to_owned(),
            process: ProcessId::new(id),
            executable: executable.to_owned(),
        }
    }

    fn started(id: u32) -> Change {
        started_as(APP, id, "Example.exe")
    }

    fn build() -> BuildDef {
        BuildDef {
            version: Some("1.4.2.0".to_owned()),
            size: 1_024,
            modified: 1_762_588_800,
        }
    }

    fn exited(id: u32) -> Change {
        Change::Exited {
            app: APP.to_owned(),
            process: ProcessId::new(id),
        }
    }

    #[test]
    fn the_first_snapshot_is_due_at_once_and_finds_a_running_app() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        assert_eq!(lifecycle.deadline(), Some(now));
        let changes = lifecycle.scan_unlisted(
            Ok(vec![entry(7, "explorer.exe"), entry(42, "example.EXE")]),
            now,
        );
        assert_eq!(changes, [started_as(APP, 42, "example.EXE")]);
    }

    #[test]
    fn an_empty_watchlist_never_scans() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(watching(&[]), now);
        lifecycle.windows_changed(&created_by(9, later(now, STRAY)), unnamed);
        assert_eq!(lifecycle.deadline(), None);
    }

    /// Detection of `Example.exe` after a snapshot at `now` that found the
    /// processes `running` with that executable, with no window listed.
    fn after_a_snapshot(running: &[u32], now: Instant) -> Lifecycle {
        let mut lifecycle = Lifecycle::new(example_app(), now);
        let processes = running.iter().map(|&id| entry(id, "Example.exe")).collect();
        lifecycle.scan(Ok(processes), || Ok(Vec::new()), unasked, now);
        lifecycle
    }

    #[test]
    fn while_idle_only_a_new_window_of_a_watched_app_makes_a_snapshot_due() {
        let now = Instant::now();
        let mut lifecycle = after_a_snapshot(&[], now);
        assert_eq!(lifecycle.deadline(), None, "idle detection does not poll");
        lifecycle.windows_changed(&destroyed(now), unnamed);
        lifecycle.windows_changed(&created_by(9, now), named("Other.exe"));
        lifecycle.windows_changed(&created_by(9, now), |_gone| Ok(None));
        assert_eq!(lifecycle.deadline(), None);
        lifecycle.windows_changed(&created_by(9, now), named("example.EXE"));
        assert_eq!(lifecycle.deadline(), Some(later(now, SETTLE)));
        let mut lifecycle = after_a_snapshot(&[], now);
        let unreadable = |_| Err(io::Error::other("denied"));
        lifecycle.windows_changed(&created_by(9, now), unreadable);
        assert_eq!(
            lifecycle.deadline(),
            Some(later(now, SETTLE)),
            "a process that cannot be named may be the app"
        );
    }

    #[test]
    fn any_new_window_makes_a_snapshot_due_long_after_the_last() {
        let now = Instant::now();
        let mut lifecycle = after_a_snapshot(&[], now);
        let almost = later(now, STRAY.saturating_sub(Duration::from_millis(1)));
        lifecycle.windows_changed(&created_by(9, almost), named("Other.exe"));
        assert_eq!(lifecycle.deadline(), None);
        let long_after = later(now, STRAY);
        lifecycle.windows_changed(&created_by(9, long_after), unnamed);
        assert_eq!(lifecycle.deadline(), Some(later(long_after, SETTLE)));
        let scanned = later(long_after, SETTLE);
        assert!(lifecycle.scan_due(scanned, unlooked));
        lifecycle.scan_unlisted(Ok(Vec::new()), scanned);
        lifecycle.windows_changed(&created_by(9, scanned), named("Other.exe"));
        assert_eq!(lifecycle.deadline(), None, "the wait starts again");
    }

    #[test]
    fn a_burst_of_events_keeps_the_first_events_deadline() {
        let now = Instant::now();
        let soon = later(now, Duration::from_millis(100));
        let mut lifecycle = after_a_snapshot(&[], now);
        lifecycle.windows_changed(&created_by(9, now), named("Example.exe"));
        lifecycle.windows_changed(&created_by(9, soon), unnamed);
        assert_eq!(lifecycle.deadline(), Some(later(now, SETTLE)));
        let mut lifecycle = after_a_snapshot(&[42], now);
        lifecycle.windows_changed(&destroyed(now), unnamed);
        lifecycle.windows_changed(&destroyed(soon), unnamed);
        assert_eq!(lifecycle.deadline(), Some(later(now, SETTLE)));
    }

    #[test]
    fn a_new_window_of_the_followed_process_changes_nothing_unless_another_copy_runs() {
        let now = Instant::now();
        let due = |running: &[u32], creator| {
            let mut lifecycle = after_a_snapshot(running, now);
            lifecycle.windows_changed(&created_by(creator, now), named("Example.exe"));
            lifecycle.deadline()
        };
        assert_eq!(due(&[42], 42), Some(later(now, RESCAN)));
        assert_eq!(due(&[42], 50), Some(later(now, SETTLE)), "a second copy");
        assert_eq!(due(&[42, 50], 42), Some(later(now, SETTLE)));
    }

    #[test]
    fn a_running_app_is_looked_for_again_once_it_owns_no_window_and_by_the_backstop() {
        let now = Instant::now();
        let settled = later(now, SETTLE);
        let backstop = later(now, RESCAN);
        let mut lifecycle = after_a_snapshot(&[42], now);
        assert_eq!(lifecycle.deadline(), Some(backstop));
        lifecycle.windows_changed(&destroyed(now), unnamed);
        assert_eq!(lifecycle.deadline(), Some(settled));
        assert!(!lifecycle.scan_due(now, unlooked), "not before it settled");
        assert!(!lifecycle.scan_due(settled, |process| Ok(process == ProcessId::new(42))));
        assert_eq!(lifecycle.deadline(), Some(backstop), "it owns another");
        assert!(lifecycle.scan_due(backstop, unlooked));

        for no_window in [Ok(false), Err(io::Error::other("denied"))] {
            let mut lifecycle = after_a_snapshot(&[42], now);
            lifecycle.windows_changed(&destroyed(now), unnamed);
            let mut answer = Some(no_window);
            assert!(lifecycle.scan_due(settled, |_| answer.take().expect("asked once")));
            lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), settled);
            let mut last = settled;
            for wait in [500, 1_000, 2_000, 4_000, 5_000, 5_000] {
                let next = later(last, Duration::from_millis(wait));
                assert_eq!(lifecycle.deadline(), Some(next), "it may still exit");
                lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), next);
                last = next;
            }
        }
    }

    #[test]
    fn a_destroyed_window_of_one_of_several_copies_makes_a_snapshot_due() {
        let now = Instant::now();
        let mut lifecycle = after_a_snapshot(&[42, 50], now);
        let owns = |_| Ok(true);
        lifecycle.windows_changed(&destroyed(now), unnamed);
        assert!(lifecycle.scan_due(later(now, SETTLE), owns));
        lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), now);
        assert_eq!(lifecycle.deadline(), Some(later(now, RESCAN)));
        lifecycle.windows_changed(&destroyed(now), unnamed);
        assert!(!lifecycle.scan_due(later(now, SETTLE), owns), "one is left");
    }

    #[test]
    fn an_app_whose_process_is_gone_exits_once() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), now);
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), now),
            []
        );
        assert_eq!(lifecycle.scan_unlisted(Ok(Vec::new()), now), [exited(42)]);
        assert_eq!(lifecycle.scan_unlisted(Ok(Vec::new()), now), []);
        assert_eq!(lifecycle.deadline(), None, "detection is idle again");
    }

    #[test]
    fn a_reused_process_id_ends_the_session() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), now);
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(42, "Other.exe")]), now),
            [exited(42)]
        );
    }

    #[test]
    fn a_reused_pid_under_a_wildcard_starts_a_fresh_session() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(watching(&[(APP, "Example*.exe")]), now);
        lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), now);
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(42, "ExampleOther.exe")]), now),
            [exited(42), started_as(APP, 42, "ExampleOther.exe")]
        );
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(42, "exampleOTHER.EXE")]), now),
            []
        );
    }

    #[test]
    fn a_second_copy_takes_over_when_the_first_exits() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        let both = vec![entry(50, "Example.exe"), entry(42, "Example.exe")];
        assert_eq!(
            lifecycle.scan(Ok(both), || Ok(Vec::new()), unasked, now),
            [started(42)]
        );
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(50, "Example.exe")]), now),
            [exited(42), started(50)]
        );
    }

    #[test]
    fn wildcards_detect_an_app_and_apps_are_independent() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(watching(&[("a", "a*.exe"), ("b", "b.exe")]), now);
        let changes =
            lifecycle.scan_unlisted(Ok(vec![entry(1, "b.exe"), entry(2, "A64.exe")]), now);
        assert_eq!(
            changes,
            [started_as("a", 2, "A64.exe"), started_as("b", 1, "b.exe")]
        );
    }

    #[test]
    fn a_new_watchlist_ends_dropped_apps_and_scans_for_new_ones() {
        let now = Instant::now();
        let both = watching(&[("a", "a.exe"), ("b", "b.exe")]);
        let mut lifecycle = Lifecycle::new(both, now);
        lifecycle.scan_unlisted(Ok(vec![entry(1, "a.exe"), entry(2, "b.exe")]), now);
        let later_on = later(now, Duration::from_secs(1));
        let changes = lifecycle.watch(watching(&[("a", "a.exe"), ("b", "b2.exe")]), later_on);
        assert_eq!(
            changes,
            [Change::Exited {
                app: "b".to_owned(),
                process: ProcessId::new(2)
            }],
            "a keeps its session; b's pattern changed"
        );
        assert_eq!(
            lifecycle.deadline(),
            Some(later_on),
            "a snapshot is due at once"
        );
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(1, "a.exe"), entry(3, "b2.exe")]), later_on),
            [started_as("b", 3, "b2.exe")]
        );
        let none = lifecycle.watch(watching(&[]), later_on);
        assert_eq!(none.len(), 2, "{none:?}");
        assert_eq!(lifecycle.deadline(), None, "nothing is left to watch");
    }

    #[test]
    fn a_failing_snapshot_is_reported_once_and_retried() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        let failure = || Err(io::Error::other("snapshot failed"));
        assert_eq!(
            lifecycle.scan_unlisted(failure(), now),
            [Change::ScanFailed("snapshot failed".to_owned())]
        );
        assert_eq!(lifecycle.deadline(), Some(later(now, RESCAN)));
        assert_eq!(lifecycle.scan_unlisted(failure(), now), []);
        lifecycle.watch(watching(&[]), now);
        assert_eq!(
            lifecycle.deadline(),
            Some(later(now, RESCAN)),
            "a failing scan keeps retrying"
        );
        lifecycle.watch(example_app(), now);
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), now),
            [Change::ScanRestored, started(42)]
        );
    }

    /// A system that gives the next of its snapshots each time, and whose
    /// processes own no windows.
    struct Snapshots(Receiver<Vec<ProcessEntry>>);

    impl System for Snapshots {
        fn processes(&self) -> io::Result<Vec<ProcessEntry>> {
            Ok(self.0.try_recv().unwrap_or_default())
        }

        fn windows(&self) -> io::Result<Vec<WindowEntry>> {
            Ok(Vec::new())
        }

        fn window_place(&self, window: u64) -> io::Result<Option<WindowPlace>> {
            panic!("no window {window} is listed")
        }

        fn executable_name(&self, process: ProcessId) -> io::Result<Option<String>> {
            Ok((process == ProcessId::new(42)).then(|| "Example.exe".to_owned()))
        }

        fn executable_build(&self, process: ProcessId) -> io::Result<BuildDef> {
            if process == ProcessId::new(42) {
                Ok(build())
            } else {
                Err(io::Error::other("unreadable"))
            }
        }
    }

    #[test]
    fn the_thread_follows_window_events_and_new_watchlists() {
        let (inputs, received) = mpsc::channel();
        let (sender, changes) = mpsc::channel::<Change>();
        let (snapshots, system) = mpsc::channel();
        for processes in [
            vec![entry(42, "Example.exe")],
            Vec::new(),
            vec![entry(42, "Example.exe")],
            vec![entry(43, "Other.exe")],
        ] {
            snapshots.send(processes).expect("send");
        }
        let (follows, followed) = mpsc::channel();
        let lifecycle = Lifecycle::new(example_app(), Instant::now());
        let thread = thread::spawn(move || {
            run(
                lifecycle,
                &received,
                &sender,
                &Snapshots(system),
                |follow| {
                    follows.send(follow).expect("the test listens");
                },
            );
        });
        let wait = Duration::from_secs(5);
        assert_eq!(changes.recv_timeout(wait).expect("start"), started(42));
        assert_eq!(
            changes.recv_timeout(wait).expect("identified"),
            Change::Identified {
                app: APP.to_owned(),
                build: Ok(build()),
            }
        );
        let (trace, entries) = Trace::for_test(1, &[TraceCategory::Lifecycle]);
        inputs.send(Input::Trace(trace)).expect("send");
        let destroyed_at = Instant::now();
        inputs
            .send(Input::from(destroyed(destroyed_at)))
            .expect("send");
        assert_eq!(changes.recv_timeout(wait).expect("exit"), exited(42));
        let Ok(crate::trace::writer::Entry::Record(snapshot)) = entries.try_recv() else {
            panic!("the snapshot after the trace started is recorded");
        };
        assert_eq!(
            (snapshot.what, snapshot.detail),
            (What::Snapshot, Detail::Count(0))
        );
        assert!(snapshot.took.is_some());
        assert!(
            destroyed_at.elapsed() >= SETTLE,
            "the snapshot waited for the burst to settle"
        );
        inputs
            .send(Input::from(created_by(42, Instant::now())))
            .expect("send");
        assert_eq!(changes.recv_timeout(wait).expect("start"), started(42));
        assert!(matches!(
            changes.recv_timeout(wait),
            Ok(Change::Identified { .. })
        ));
        inputs
            .send(Input::Watch(watching(&[("other", "Other.exe")])))
            .expect("send");
        assert_eq!(changes.recv_timeout(wait).expect("exit"), exited(42));
        assert_eq!(
            changes.recv_timeout(wait).expect("start"),
            started_as("other", 43, "Other.exe")
        );
        assert_eq!(
            changes.recv_timeout(wait).expect("identified"),
            Change::Identified {
                app: "other".to_owned(),
                build: Err("unreadable".to_owned()),
            }
        );
        drop(inputs);
        thread.join().expect("the thread ends when its input stops");
        let [first, other] = [42, 43].map(ProcessId::new);
        assert_eq!(
            followed.try_iter().collect::<Vec<_>>(),
            [
                Follow::Start(first),
                Follow::Stop(first),
                Follow::Start(first),
                Follow::Stop(first),
                Follow::Start(other),
            ]
        );
    }

    #[test]
    fn the_session_follows_the_process_that_owns_the_best_window() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(watching(&[(APP, "Example*.exe")]), now);
        let helper_and_app = || vec![entry(40, "ExampleHelper.exe"), entry(42, "Example.exe")];
        let app_window = || Ok(vec![window(5, 42, "Example App", true)]);
        let app = || started_as(APP, 42, "Example.exe");
        assert_eq!(
            lifecycle.scan(Ok(helper_and_app()), app_window, all_shown, now),
            [app()],
            "the helper has the lowest ID and no window"
        );
        let mut lifecycle = Lifecycle::new(watching(&[(APP, "Example*.exe")]), now);
        let hidden = || Ok(vec![window(5, 42, "Example App", false)]);
        assert_eq!(
            lifecycle.scan(Ok(helper_and_app()), hidden, all_shown, now),
            [started_as(APP, 40, "ExampleHelper.exe")],
            "while no window fits, the lowest ID"
        );
        assert_eq!(
            lifecycle.scan(Ok(helper_and_app()), app_window, all_shown, now),
            [
                Change::Exited {
                    app: APP.to_owned(),
                    process: ProcessId::new(40)
                },
                app()
            ],
            "the session moves to the process whose window opened"
        );
        let failing = || Err(io::Error::other("denied"));
        assert_eq!(
            lifecycle.scan(Ok(helper_and_app()), hidden, all_shown, now),
            [],
            "a session keeps its process while no window fits"
        );
        assert_eq!(
            lifecycle.scan(Ok(helper_and_app()), failing, all_shown, now),
            []
        );
    }

    #[test]
    fn a_build_is_read_after_its_start_is_sent_and_not_once_sending_fails() {
        #[derive(Debug, PartialEq)]
        enum Step {
            Sent(Change),
            Read(ProcessId),
        }
        let started = |app: &str, process| Change::Started {
            app: app.to_owned(),
            process: ProcessId::new(process),
            executable: "Example.exe".to_owned(),
        };
        let exited = || Change::Exited {
            app: "two".to_owned(),
            process: ProcessId::new(2),
        };
        let found = || vec![started("one", 1), exited(), started("three", 3)];
        let build = || BuildDef {
            version: Some("1.0.0.0".to_owned()),
            size: 6,
            modified: 1,
        };
        let (log, steps) = mpsc::channel();
        let reads = log.clone();
        let mut identify = |process: ProcessId| {
            reads.send(Step::Read(process)).expect("log");
            if process == ProcessId::new(1) {
                Ok(build())
            } else {
                Err(io::Error::other("unreadable"))
            }
        };
        assert!(send_identified(found(), &mut identify, |change| {
            log.send(Step::Sent(change)).is_ok()
        }));
        let identified = |app: &str, build| {
            Step::Sent(Change::Identified {
                app: app.to_owned(),
                build,
            })
        };
        assert_eq!(
            steps.try_iter().collect::<Vec<_>>(),
            [
                Step::Sent(started("one", 1)),
                Step::Read(ProcessId::new(1)),
                identified("one", Ok(build())),
                Step::Sent(exited()),
                Step::Sent(started("three", 3)),
                Step::Read(ProcessId::new(3)),
                identified("three", Err("unreadable".to_owned())),
            ]
        );

        // Once nobody receives, nothing more is read or sent.
        assert!(!send_identified(found(), &mut identify, |_| false));
        assert_eq!(steps.try_iter().count(), 0);
        let mut count = 0;
        assert!(!send_identified(found(), &mut identify, |_| {
            count += 1;
            count < 2
        }));
        assert_eq!(
            steps.try_iter().collect::<Vec<_>>(),
            [Step::Read(ProcessId::new(1))]
        );
        assert_eq!(count, 2, "the build of the first start was the last send");
    }

    #[test]
    fn a_minimized_copy_with_the_lower_id_gives_way_to_the_one_that_shows() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        let copies = || vec![entry(40, "Example.exe"), entry(42, "Example.exe")];
        // Copy 40's window is listed first but minimized; copy 42's shows.
        let windows = || {
            Ok(vec![
                window(5, 40, "Example App", true),
                window(6, 42, "Example App", true),
            ])
        };
        let shown = |handle| handle != 5;
        assert_eq!(
            lifecycle.scan(Ok(copies()), windows, shown, now),
            [started(42)],
            "the copy whose window the reader reads"
        );
        assert_eq!(
            lifecycle.scan(Ok(copies()), windows, all_shown, now),
            [],
            "copy 40's window showing again does not take the session"
        );
        assert_eq!(
            lifecycle.scan(Ok(copies()), windows, |handle| handle != 6, now),
            [],
            "nor does copy 42's window being minimized"
        );
    }

    #[test]
    fn a_second_copy_takes_over_only_when_the_first_exits() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(42, "Example.exe")]), now),
            [started(42)]
        );
        // The second copy got a lower, reused ID, and its window is in front.
        let both = || vec![entry(40, "Example.exe"), entry(42, "Example.exe")];
        let windows = || {
            Ok(vec![
                window(5, 40, "Example App", true),
                window(6, 42, "Example App", true),
            ])
        };
        assert_eq!(lifecycle.scan(Ok(both()), windows, all_shown, now), []);
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(40, "Example.exe")]), now),
            [exited(42), started(40)]
        );
    }

    #[test]
    fn a_copy_whose_window_is_replaced_keeps_the_session_for_a_while() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        let copies = || Ok(vec![entry(40, "Example.exe"), entry(42, "Example.exe")]);
        let both = || {
            Ok(vec![
                window(5, 40, "Example App", true),
                window(6, 42, "Example App", true),
            ])
        };
        // Copy 40 goes full screen: its old window closed, and the new one is
        // not listed yet.
        let only_42 = || Ok(vec![window(6, 42, "Example App", true)]);
        assert_eq!(
            lifecycle.scan(copies(), both, all_shown, now),
            [started(40)]
        );
        let gap = later(now, SETTLE);
        assert_eq!(
            lifecycle.scan(copies(), only_42, all_shown, gap),
            [],
            "one snapshot without its window does not hand the session over"
        );
        let back = later(gap, RESCAN);
        assert_eq!(lifecycle.scan(copies(), both, all_shown, back), []);
        let gone = later(back, SETTLE);
        assert_eq!(
            lifecycle.scan(copies(), only_42, all_shown, gone),
            [],
            "its window came back, so the wait starts again"
        );
        assert_eq!(
            lifecycle.scan(copies(), only_42, all_shown, later(gone, OWNER_GRACE)),
            [exited(40), started(42)],
            "after the grace, the copy that owns the window takes over"
        );
    }

    #[test]
    fn a_session_keeps_its_process_until_the_grace_ends() {
        let since = Instant::now();
        let owned = BTreeMap::from([("gone".to_owned(), Some(since)), ("owns".to_owned(), None)]);
        let ends = later(since, OWNER_GRACE);
        assert!(
            in_grace(&owned, "gone", since),
            "the grace starts when the window goes"
        );
        assert!(!in_grace(&owned, "gone", ends), "and ends after the grace");
        assert!(
            in_grace(&owned, "owns", ends),
            "a process that owns a window keeps it"
        );
        assert!(
            !in_grace(&owned, "none", since),
            "a process that owned none has no grace"
        );
    }

    #[test]
    fn the_grace_starts_only_while_another_copy_runs() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        let copies = || Ok(vec![entry(40, "Example.exe"), entry(42, "Example.exe")]);
        let both = || {
            Ok(vec![
                window(5, 40, "Example App", true),
                window(6, 42, "Example App", true),
            ])
        };
        let only_42 = || Ok(vec![window(6, 42, "Example App", true)]);
        assert_eq!(
            lifecycle.scan(copies(), both, all_shown, now),
            [started(40)]
        );
        // Copy 42 exits for a while, so no window is listed.
        let alone = later(now, RESCAN);
        assert_eq!(
            lifecycle.scan_unlisted(Ok(vec![entry(40, "Example.exe")]), alone),
            []
        );
        let back = later(alone, OWNER_GRACE);
        assert_eq!(
            lifecycle.scan(copies(), only_42, all_shown, back),
            [],
            "the grace starts when copy 42 is back and owns the only window"
        );
    }

    #[test]
    fn an_app_watched_again_forgets_which_process_owned_its_window() {
        let now = Instant::now();
        let mut lifecycle = Lifecycle::new(example_app(), now);
        let both = || Ok(vec![entry(40, "Example.exe"), entry(42, "Example.exe")]);
        let app_window = || Ok(vec![window(6, 42, "Example App", true)]);
        let hidden = || Ok(vec![window(6, 42, "Example App", false)]);
        assert_eq!(
            lifecycle.scan(both(), app_window, all_shown, now),
            [started(42)]
        );
        assert_eq!(lifecycle.watch(watching(&[]), now), [exited(42)]);
        lifecycle.watch(example_app(), now);
        assert_eq!(
            lifecycle.scan(both(), hidden, all_shown, now),
            [started(40)],
            "while no window fits, the lowest ID"
        );
        assert_eq!(
            lifecycle.scan(both(), app_window, all_shown, now),
            [exited(40), started(42)],
            "process 40 never owned the window, so it gets no grace"
        );
    }
}
