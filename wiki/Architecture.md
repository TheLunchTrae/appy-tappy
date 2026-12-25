# Architecture

AppyTappy has two programs that share a set of library crates:

- The **setup app** runs when the user wants to change something. It finds
  the application's window, lets the user draw values on it, and saves
  automations that act on those values.
- The **runtime** runs in the background all the time. It reads what the
  setup app saved, watches the applications it names, and runs an
  automation's actions when it fires.

The setup app runs rarely, so it can afford a heavier UI. The runtime is always
on, so it must use little memory and next to no CPU. Every design choice below
follows from that split.
[`CONTEXT.md`](https://github.com/TheLunchTrae/appy-tappy/blob/main/CONTEXT.md)
defines the domain terms.

## Components and data flow

```text
                setup app (Tauri, runs on demand)
  ┌─────────────────────────────────────────────────────────┐
  │ React UI ── Tauri commands ── owner thread              │
  │             windows, capture, values, automations       │
  └───────────────┬──────────────────────────┬──────────────┘
    reads, writes │                          │ sets after saves the runtime uses
     saved files  ▼                          ▼
   applications, automations, settings Reload event
                  │ read at start          │
                  │ and on each reload     │
                  ▼                        ▼
                runtime (plain Rust, always on)
  ┌─────────────────────────────────────────────────────────┐
  │ reload watch ─ reload ──────────┐                       │
  │ lifecycle ─ started, exited ────┤                       │
  │ readers ─ frames, problems  ────┼─► owner thread:       │
  │ action thread ─ notes, can run ─┤   model + engine      │
  │ tray ─ enable, disable, quit ───┘           │           │
  │ ◄── actions, undos, readers started, stopped┘           │
  └─────────────────────────────────────────────────────────┘
```

1. The setup app saves each application, with the values drawn on its
   window, each automation, and the settings as files.
   [Setup app](Setup-app.md#saved-files) describes them.
2. After each save that changes what the runtime runs, it sets the named event
   `Local\AppyTappy.Reload`, as [Files and handoff](#files-and-handoff) lists.
   To run one automation's actions once, it leaves a request file and sets
   the same event, as [Running once](#running-once) describes.
3. The runtime reads the saved files when it starts and again on each reload,
   checks them, and logs any automation that cannot run. The rest run.
4. The runtime writes its log to `%LOCALAPPDATA%\AppyTappy\logs\`, and
   keeps the tray's last Enabled choice in
   `%LOCALAPPDATA%\AppyTappy\enabled.txt`.

Apart from that one event, the two programs share only files: no sockets,
pipes, or shared memory. The runtime reads the same files the setup app saves;
[Files and handoff](#files-and-handoff) describes how each side writes and
reads them.

## Workspace layout

The repository is one Cargo workspace. `apps/` holds the two programs and
`crates/` holds the libraries they share.

```text
Cargo.toml       workspace root; hosts the standards policy tests
apps/
  runtime/       appytappy-runtime: the always-on binary
  setup/         the Tauri setup app; its Rust side is in src-tauri/
crates/
  config/        appytappy-config: formats, validation, saved files, paths
  engine/        appytappy-engine: the rule evaluator
  sources/       appytappy-sources: Windows source primitives, and whether an automation can run
  actions/       appytappy-actions: Windows actions
  platform/      appytappy-platform: Windows host services for the runtime and the setup app
```

`config` owns what a condition means, so the setup app and the runtime agree on
it, and `appytappy_sources::automation` owns the one answer to whether an
automation can run, `Runnable::new`, which adds the value check and the click
pictures to the file's rules. `engine` owns the state of each game session. The
Cargo manifests own each crate's dependencies and say why each exists.

`appytappy-sources` holds what both programs read with, so a change to it
rebuilds the runtime. Code that only the setup app needs and that stands by
itself lives in the setup app, such as selecting the thing a state check
looks for (`apps/setup/src-tauri/src/selection/select.rs`). A setup-only
item stays in `sources` when it is the other half of something the runtime
uses: writing the PNG files the runtime decodes, and the shapes and ink a
number read decides with.

The design uses the [`windows`](https://github.com/microsoft/windows-rs) crate
rather than `windows-sys`. Media sessions and Core Audio are WinRT and COM
APIs, which only `windows` covers; `windows-sys` covers plain Win32 functions.
Link-time optimization drops the bindings the runtime does not call, so the
crate's cost shows in the runtime's binary size, which [Footprint](#footprint)
bounds.

### Portable core, thin Windows adapters

`config` and `engine` contain no Windows calls, so the Linux `quality` job
lints and tests them in full, and the Linux `mutants` jobs mutation-test every
change to them.
`sources`, `actions`, `platform`, and the runtime wrap Windows APIs. Their
Windows code sits behind `#[cfg(windows)]` and their Windows-only dependencies
under `[target.'cfg(windows)'.dependencies]`, so those crates still build on
Linux, where they are nearly empty. The `windows` CI job lints and documents
them on Windows. Their Windows code can run only there, so that job also runs
the member crates' tests.

Logic that can be wrong belongs in `config` or `engine`. A Windows adapter turns
one API call into one typed value or error and holds no decisions of its own.
Mutation testing cannot check adapter code: the Linux gate compiles it out, and
cargo-mutants reports its mutants as missed. So each crate keeps its Windows
code in `win.rs` modules (not `windows.rs`, whose name would clash with the
`windows` crate), and `.cargo/mutants.toml` excludes those files with the
owner's approval. Any configuration exclusion needs that approval.

## The runtime

The runtime is one process for all applications. It uses no async runtime and no
webview, and it keeps its dependencies few. It is built as a Windows GUI
program (`#![windows_subsystem = "windows"]`), so no console window opens. It
has no console output, so it logs only to `%LOCALAPPDATA%\AppyTappy\logs\`.
[Footprint](#footprint) states how little memory and CPU it may use.

It follows the standards' ownership rule: one thread owns all state, and other
threads send it events over channels instead of sharing state behind locks.
Each thread below is a plain `std::thread`, and each channel is a
`std::sync::mpsc` channel.

- **Owner thread.** Holds the root model: the saved automations it runs, which
  applications are attached, and one engine session per attached application
  that has automations, which holds its signal values and rule state. It applies
  each event as a `(state, event) -> (state, effects)` transition. Effects are
  action requests and orders to start or stop a worker. It also wakes when a
  cooldown that held back a rule ends, as [Evaluation](Rules.md#evaluation)
  describes.
- **Lifecycle.** Reports when a watched application starts and exits. It matches
  processes to applications by the executable name in a process snapshot
  (`CreateToolhelp32Snapshot`), which does not open any process, so it is safe
  for every anti-cheat class. It never waits on a process handle.
  [Lifecycle](#lifecycle) describes when it takes a snapshot.
- **Readers.** One per attached application that has automations. Each finds
  the application's window with its [window match](Setup-app.md#window-matching),
  copies only the regions of the values that read at the window's current
  size, packed one under another, and reads each value from its place in
  that packed image. A `Layout` in `appytappy-sources::screen` says where each
  region goes, and copies the one rectangle around them instead when that is
  smaller, such as for values that overlap. Where each value reads at a size is
  resolved once each time the window settles at the size
  ([Window sizes](Screen-regions.md#window-sizes)). A reader sends only changed
  readings, and reads less often while nothing changes.

  A reader also keeps the pixels each value last showed, so on a frame that
  shows the same ones it keeps the reading and runs no check. One changing
  value then costs one check a frame, not a check of every value. It keeps at
  most 1 MB a value (`LARGEST_KEPT`), checks a larger region on every frame,
  and frees the pixels when its capture ends.

  When the window closes or changes size, the reader sends `Unseen`, and the
  owner forgets the application's values, so no rule acts on a value nobody can
  see. Each rule stays as it was, run or not, until the values read next
  decide its condition. A capture that cannot go on, such as after the graphics
  device was lost or the capture's own code panicked, also ends in `Unseen` and
  a new search for the window, with a growing wait so a capture that keeps
  failing does not spin; the reader logs why once until the reason changes.
  A window that the system refuses to capture is asked for again with the same
  growing wait, at most half a minute, while another window is asked for at
  once.
  A reader also checks on a timer that its window still shows and that no
  other window fits better, such as the main window opening after a launcher's.
  It looks only at visible windows and asks for the executable name of each
  one's process, so a look does not list every process.
  It reads only a window of the process the session follows, picked as
  [Lifecycle](#lifecycle) describes. The timers are constants in
  `apps/runtime/src/workers/reader.rs`.

- **Action worker.** Runs action requests and undos in order and sends
  back what failed. An undo runs its steps in order: putting back, or an
  action whose change stays. It makes the media and audio controls on its own thread,
  because Windows ties them to the thread that made them. It keeps the restore
  journal: the state each rule whose undo puts back
  changed, such as the volume before a change, so a release can put it back
  even when several rules changed the same thing. A restore that fails is
  tried again, and controls that cannot be made are made again when a later
  automation fires (see [Actions](Actions.md#when-the-controls-cannot-start)).
  It places each click just before it runs, finding the target's window and,
  for a picture, grabbing one frame of its area (see
  [Actions](Actions.md#clicks)).
- **Reload watch.** Waits on the named event `Local\AppyTappy.Reload`, which
  the setup app sets after each save that changes what the runtime runs, and
  sends `Reload`. Nothing stops this worker: it ends with the program.
  The owner reads the settings, then the saved applications and automations,
  again. An application starts over, undoing what its
  automations changed first, only when what it runs changed: its window
  match, its values' checks or its automations' rules. Renaming the
  application, a value or an automation, or marking its values as checked,
  restarts nothing, and the log, the tray and the [trace](Trace.md) show the
  new names at once. A new read interval restarts each reader the new plan
  keeps, in its session, so automations keep their state and nothing is
  undone.

  Settings that cannot be read are logged, and the runtime keeps the ones it
  has. An automation that cannot run is logged, and the rest run. When the
  applications' folder or the automations' file cannot be read as a whole,
  such as while another program holds the file, the runtime keeps running the
  plan it has and reads them again a few times
  (`apps/runtime/src/owner/reload.rs`) before it waits for the next save.
  [Files and handoff](#files-and-handoff) describes what it reads.

- **Trace writer.** Only while the [runtime trace](Trace.md) records. Owns
  the trace files and turns the records the other threads send it into CSV
  rows, at the lowest thread priority. The owner starts and stops it as the
  settings say.
- **Tray thread.** Owns the hidden window behind the tray icon, runs its
  Windows message loop, and sends the user's menu picks, Windows' requests
  to close, and its own early end to the owner.
  [Tray](#tray) describes what it shows.

Shared flags are banned, so a worker learns to stop from its channel. Each
worker owns a control `Receiver` and waits on it with `recv_timeout`, using the
poll interval as its tick. A stop message ends the worker, and the owner sends
one to each worker it started when it stops. A worker that holds no sender of
its own channel also ends when the owner drops the `Sender`; a reader holds one
to restart itself when its window closes, so only a stop message ends it. A
push source must also be able to cancel its blocking read, for example with
`CancelIoEx`, so that it does not hang on a quiet file.

Some Windows callbacks, such as the hook that reports window events, carry no
pointer back to the code that registered them. The usual way out is a static
or a thread-local, and the standards ban both. Instead, the callback posts a
message to its own thread with `PostThreadMessageW`. That thread's message loop
owns the `Sender` and forwards the event over the channel. The window events
hook runs on its own thread, separate from the tray's message thread. A modal
loop, such as the one an open tray menu runs, drops thread messages, so a
thread that receives them must never show UI.

### Lifecycle

The runtime is idle, attached, or degraded. Attached means a watched application
runs, and idle means none does. Idle still watches: the window event hook
runs, and a new top-level window of a process whose executable a watched
application matches leads to a snapshot. [Footprint](#footprint) measures idle
CPU on a CI desktop, where few windows open. Degraded means process snapshots
fail; it overrides the other two states until a snapshot works again. A value
that cannot be read is logged instead, because the other applications still run.

Detection runs on two threads. The window events thread, in
`appytappy-platform`, holds an out-of-context `SetWinEventHook` for windows
created anywhere on the desktop, and one for windows destroyed in each process
that a session follows. Its callback keeps a created window only when it is
top-level; Windows cannot say whether a destroyed window was. Every control in
a new window is an event of its own, and waking up costs more than an event does.
So once an event wakes the thread, it sleeps for a fifth of a second and then
takes all that came at once. That delays no snapshot, because each waits a
little longer than that for a burst of events to settle, counted from when the
first of them happened. But a window that opens and closes within that time is
never asked about. The lifecycle thread, in the runtime, turns those events into
snapshots:

- A snapshot takes milliseconds, so a new window leads to one only when its
  process runs an executable that a watched application matches, or cannot be
  named. A new window of any other process leads to one only half a minute or
  more after the last, which finds an application that opens no window.
- A destroyed window leads to one only once the process the session follows owns
  no window any more, or while several processes fit one application.
- Bursts of events become one snapshot, so a busy desktop does not cost one
  snapshot per window.
- While an application runs or snapshots fail, a backstop snapshot finds an
  application that exits without an event, such as a process that never made a
  window, so an exit can take a few seconds to notice. A process can take a
  while to exit after its last window closed, so the first ones after that come
  sooner.
- The first snapshot runs at startup, so an application that already runs is
  found.

Each snapshot ends the session of an application whose process is gone, then
starts one for an application that runs without one. When several running
processes fit the application's executable pattern, such as two copies or a
helper beside the application, the snapshot also lists the windows and
checks which show, and the session follows the process that owns the window
the reader reads. One function picks that window, `session_window` in
`crates/sources/src/system.rs`, for detection, the reader, a click, and the
setup app, so the values, the session, and the check that a key press goes to
the application in front all agree on one process.

When the session's process owns no such window and another does, such as the
application opening its window after a helper started first, the session ends
and starts again on that process. A process that owned such a window keeps
the session for a grace period (`OWNER_GRACE` in
`apps/runtime/src/lifecycle.rs`) after it owns none, because an application
that switches to full screen replaces its window, and the snapshot after the
old one closed may not list the new one yet. So a second copy of an
application starts no second session, and it takes over only when the first
exits or has shown no window that fits for that long.

A process ID that Windows reused for another executable ends the session,
even when both executable names fit the same wildcard. An application
relaunched within a backstop interval that gets its old process ID back keeps
its session, because a snapshot cannot tell the two processes apart. A crashed
application is the same as one that exits: its windows are destroyed and its
process leaves the snapshot. Nothing holds a handle to an application, so
detaching leaves nothing to clean up.

The runtime watches the saved applications that have at least one automation
that can run, and matches each by its window match's executable pattern, such
as `Example.exe`, against the file names in the snapshot. A reload changes the
list at once. The model starts a session only while the attached executable
still matches the plan, so a reload that changes the executable pattern drops
its attachment and waits for detection before starting another session,
including while automations are disabled.

#### Build detection

When a session starts, the lifecycle thread sends the `Started` change, then
reads which build of the application's executable runs and sends it as an
`Identified` change, so reading the file never holds back the session. A build is the executable's file version, its
size, and when it was written
(`crates/sources/src/build.rs`). The Windows adapter
(`crates/sources/src/win/build.rs`) finds the process's executable path by its
process ID without opening a process handle, so it is allowed for every
anti-cheat class, then reads the file from disk. A file that cannot be read,
such as one another program holds locked, makes the build unreadable rather
than one without a version.

The owner logs a line when the build differs from the one the application's
values were checked against, the `checked` that its file records, or when it
cannot be read. Either way the values are still read: the line tells the user to
check them in the setup app, whose Values page shows the same warning from the
build of the process behind the best window its match finds. The setup app
reads the build the same way, once for each process it sees, and records it as
described in [Saved files](Setup-app.md#saved-files).

The path is the one the process started from, so an updater that renames the
running executable and writes the new build in its place makes both programs
read the new file until the application restarts. When two copies of different
builds run, the setup app reads the copy whose window a new session would read
and the runtime the one its session follows, which differ when the session
started on the other copy.

A named mutex, `Local\AppyTappy.Runtime`, is the single-instance guard. A
second copy that finds it logs that and exits at once. The setup app learns
whether the runtime runs by listing the processes in Setup's Windows session
(`Desktop::runtime_runs`), so checking status leaves the single-instance guard
free for a runtime starting at the same time.

Autostart is the `AppyTappy` value under the user's
`HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` key,
which starts the runtime at sign-in without elevation. A scheduled task can
also do that, but it takes more setup for no gain here.
The runtime's `--autostart on` and `--autostart off` options write and remove
the value, then exit without starting the runtime. The [installer](Installer.md)
runs `--autostart on` at a first install, and its uninstaller removes the value
itself; the runtime never turns autostart on by itself. The setup app's
Settings page turns the same value on and off. Turning AppyTappy off in Task
Manager or Windows Settings leaves that value alone and records the choice
under `Explorer\StartupApproved\Run` beside it. The Settings page reads that
record to show the switch off, and never writes it, because it is Windows' own.
Autostart is not in the settings file, because Windows reads the registry and
the uninstaller cleans it up.

The runtime's log is its only output, so when rotating or opening the file
fails, such as while another program holds it open, it keeps writing to the
file it has and tries again with the next line. When the log cannot be opened
as the runtime starts, the runtime works without one. Only the copy that holds the
single-instance guard rotates it. `Log` in `appytappy-platform` writes and
rotates both programs' logs; the setup app writes `setup.log` only while
**Show debug details** is on.

### Tray

[The tray icon](The-tray-icon.md) in the user guide describes the tray
as the user sees it. The runtime shows an icon in the taskbar's notification area, with a menu to
turn automations on and off, list the active automations, and quit.
`apps/runtime/src/tray.rs` decides what the tooltip and menu say. Turning
automations off stops the readers and undoes what the automations changed, but
detection keeps running, so turning them back on finds the applications already
attached.

When Windows asks the program to close, as when the session ends or a tool
sends it a close message, the runtime logs it and quits the same way as from
the menu. Either way it undoes what the running automations changed before it
exits: the owner queues the undo, waits for the action thread to finish it, and
only then stops the tray.

The tray thread makes a hidden top-level window, which, unlike a message-only
window, hears when Explorer restarts, so it adds the icon again. While a menu
is open, Windows runs its own loop, which drops posted messages, so the tray
loop refreshes the icon each time the menu closes. A close request and the end
of the session cannot wait for the tray loop, so the window procedure sends
`CloseRequested` to the owner itself. A close request never destroys the
window, so the icon cannot outlive its menu.

Windows may end the process as soon as every program returns from
`WM_ENDSESSION`. So when the session ends, the procedure does not return
until `Tray::stop` drops the sender it waits on, or 10 seconds pass. Windows
ends a program with no visible window that takes more than 5 seconds there,
unless the program gave a shutdown block reason. The procedure therefore
calls `ShutdownBlockReasonCreate` on `WM_QUERYENDSESSION` and agrees at once,
since the undo runs only once the session really ends; Windows then treats
the hidden window like a visible one, which after 5 seconds can show the
reason and let the user end the session anyway. `WM_ENDSESSION` takes the
reason back with `ShutdownBlockReasonDestroy`, also when Windows calls the
session's end off, so a later end that something else holds does not name the
runtime. A critical shutdown, or a user who ends the session anyway, can still
end the runtime before the wait is over. The restore journal lives only in memory: a forced
end, a crash, or a wait that runs out loses what it had not undone.
Without the tray window, such as when it cannot be made or another program
ends its message loop, nothing hears the end of the session, and Windows ends
the runtime without an undo.

The Enabled item names what a pick does, enable or disable, rather than
flipping the current setting, so a pick from a menu that was out of date
does what the menu showed. When the runtime cannot make the tray, or the tray
stops on its own, the runtime logs why and keeps running without it.

### Footprint

The runtime runs all day beside games, so it has to use little memory and next
to no CPU. Its file size matters far less, by the project owner's decision:
the binary size target only catches runaway growth.
[`scripts/footprint.ps1`](https://github.com/TheLunchTrae/appy-tappy/blob/main/scripts/footprint.ps1),
which `mise run rust:footprint` and the `footprint` CI job run on Windows,
owns the targets, the phases, and how long each settles and samples.

Besides the targets, the script runs a settle check and a handle check that
measure nothing but have to pass. The settle check fails if the runtime never
reads a value change that the capture's frame interval could swallow. The
handle check fails if the runtime keeps handles after the application detaches
repeatedly, which catches a capture that leaves its handles behind. The trace
phase has no targets and reports what recording costs, as
[Overhead](Trace.md#overhead) describes.

No value in the script's application reads with a reference that
[guesses](Screen-regions.md#guessing), so the memory and CPU targets hold
for a runtime that guesses nothing. The text reader's model is outside
them while it is loaded; the binary size target counts its code.

## Sources, rules, and actions

These three parts stay separate so that each one can grow without the others
changing.

- A **source primitive** reads one kind of state: a screen region, a log
  file, a local API, or process and window events. It knows
  nothing about rules. The runtime ships a fixed set; an application is data,
  never code. [Screen
  regions](Screen-regions.md) describes the screen region source: its checks are
  portable Rust, and only capture calls Windows.
- A **signal** is a named, typed value an application exposes, such as
  `progress`. An app definition binds each signal to a source primitive
  per application version. The runtime and
  the setup app tell which build of an application runs, as [Build
  detection](#build-detection) describes.
- A **rule** says when to act: a condition on signals that fires it when it
  starts to hold, actions, a cooldown, and an undo that runs once the condition
  has stopped holding. The engine
  evaluates rules as a pure function with no I/O, so its tests need no
  application and no Windows.
  [Rules](Rules.md) describes the model.
- An **action** is a side effect from a fixed set, such as pausing media or
  setting an app's volume. The engine emits action requests; only the action
  worker performs them. [Actions](Actions.md) describes the actions.

## Files and handoff

- **Locations.** `Locations` in `crates/config/src/paths.rs` resolves every
  path, and both programs use it. The setup app does not use Tauri's path
  resolver, which names folders after the app's bundle identifier.
  - `%APPDATA%\AppyTappy\` holds the saved files, which are small and can
    roam with the user's profile. Each application has a folder in `apps\`,
    named by its ID, that holds its `app.json` and the pictures its references
    learned from and its state checks compare against. Every automation is in
    one file, `automations.json`, with the pictures its clicks look for in
    `clicks\` beside it, and the settings in `settings.json`.
    [Setup app](Setup-app.md#saved-files) describes each file, and
    [Pictures kept](Setup-app.md#pictures-kept) what each picture holds, when
    it is removed, and that a file holds only the region the user drew.
  - `%LOCALAPPDATA%\AppyTappy\` holds what belongs to this machine, such as
    the installed programs, as [Installer](Installer.md#what-it-does)
    describes, the runtime's log in `logs\`, the
    [runtime trace](Trace.md)'s files in `traces\`, `enabled.txt`,
    `run-once.txt`, and the
    setup app's [drafts](Setup-app.md#drafts) in `drafts\`, which the
    runtime never reads.
- **Writing.** Only the setup app writes the saved files, through
  `crates/config/src/store.rs`, each as a temporary file renamed over the old
  one, so the runtime never reads half a file. In an application's folder the
  pictures are written before `app.json`, so `app.json` never names a picture
  that is not there yet. The runtime writes one file of its own, `enabled.txt`,
  the way the setup app writes the others; `EnabledStore` documents it.
- **Reloading.** After each save of an application, a value, a reference, an
  anti-cheat class, a checked build, an automation, or the settings that
  works, the setup app sets the named event `Local\AppyTappy.Reload`, and the
  runtime reads `settings.json`, every `app.json`, and `automations.json`
  again, as the [reload watch](#the-runtime) describes. A save of an
  application's file goes through `Owner::update_app` in
  `apps/setup/src-tauri/src/owner.rs`, and a save of the automations or the
  settings through `Owner::update_runtime`, each with what it changed; both
  set the event only when the save worked. Turning picture in picture on or
  off and moving its panel also write `app.json`, but they do not set the
  event, because the runtime does not use the panel. A runtime
  that is not running reads the files when it starts, so the setup app ignores
  a failure to set the event.
- **Reading.** The runtime reads the files with the same `config` code the setup
  app uses, and checks everything again before use, because the files are
  outside its control and a person can edit them by hand. Saving a value or an
  automation in the setup app runs the same checks, so what saves is what runs.
  `apps/runtime/src/plan.rs` turns what passes into the plan the runtime runs,
  in memory. An automation or a value that fails a check is logged and left
  out, and the rest run.

  Each reload reads every file again, but learns only from the pictures that
  changed. `LearnedPictures` in `crates/sources/src/screen/saved.rs` keeps what
  the last reload learned from each application's pictures, under a digest of
  their bytes and labels, so a file rewritten with the same name and date is
  still noticed. What a reload does not use is dropped, so this does not grow
  however many saves follow each other.

- **Format.** Each saved file carries a `format` number, and neither program
  converts another version. An `app.json` with another version counts as
  unreadable, so its application's automations do not run. An
  `automations.json` with another version cannot be read as a whole: the
  runtime keeps running what it ran, and the setup app saves no automations and
  cannot remove an application or delete a value, because it checks the file to
  see whether an automation still uses them.
- **Application versions.** A saved value has one binding for every version of
  its application. `app.json` records the build its values were checked
  against, and both programs warn when another build runs, as [Build
  detection](#build-detection) describes.

### Running once

The shared automation file parser gives invalid or repeated IDs distinct,
valid replacements deterministically. The setup app and runtime address the
same automation after a hand edit; the next save writes those IDs.

**Run actions now** in the automation editor asks the runtime to run one saved
automation's actions once, as if its condition had just become true
([Automations](Automations.md#run-the-actions-now) describes what the user
sees). Only the runtime runs actions: the setup app has no code path that
performs one, apart from [trying a click](Actions.md#trying-a-click).

- **The request.** The reload event carries no data, so the automation's ID
  travels in a file. `Owner::run_automation_once` in
  `apps/setup/src-tauri/src/owner/automations.rs` writes the ID to
  `%LOCALAPPDATA%\AppyTappy\run-once.txt` through `RunOnceStore` in
  `crates/config/src/store.rs`, the way every saved file is written, and then
  sets the reload event. Setting the event tells the setup app whether a
  runtime waits on it; when none does, the setup app takes the file away again
  and says that nothing ran.
- **What the setup app checks first.** The automation is saved, is turned on,
  and can run as saved, with the same check that marks it on the Automations
  page, so one that [anti-cheat](#anti-cheat-enforcement) blocks is refused
  with its reason before anything is asked. The editor offers the button only
  while it shows the automation as saved, because the runtime runs the saved
  one.
- **What the runtime does.** The owner reads the saved files again, as for
  any reload, and then takes the request: `RunOnceStore::take` renames the
  file to a name of its own, reads that copy and removes it, so a request the
  setup app leaves meanwhile is a file of its own and none is taken twice. A
  reload that no request came with finds no file. The owner drops the request
  when that read of the saved applications and automations failed, because
  the plan may then be older than what the setup app checked, and when
  `Model::run_once` finds no running application with that automation or
  automations are disabled from the tray. Otherwise the model answers with
  the `Order::Run` that a fired rule sends, with the session's watched window,
  so every guard on the action thread applies: keys and cursor clicks only
  while the watched application is in front, and the anti-cheat classes, which
  already kept a blocked automation out of the plan.
- **No undo, no rule state.** No release follows a run that no condition
  started, so its undo never runs. The run therefore leaves the
  restore journal as it is (`Keeps::Untouched` in
  `crates/actions/src/journal.rs`): it records no change, and it forgets
  none, so a rule that fired earlier still puts back what it found when it is
  released. The rule's state and its cooldown do not change, because the
  engine never hears of the run.
- **A request left over.** The owner takes a request only after a reload in
  this run, and removes any that waits when it starts, before the reload
  event exists. A request that the setup app could not take away, or that a
  runtime heard and never answered, therefore never runs later.
- **The outcome.** The request's path brings nothing back, and the setup app
  learns only that a runtime heard the event. The runtime logs each request:
  that it was asked, before the automation's own line, or why nothing runs,
  and an action that fails logs as it does for a fired rule. The editor
  points to that log. The [trace](Trace.md) records the run as it records a
  rule that fired.

## Anti-cheat enforcement

AppyTappy must never get a user banned. For any application
whose anti-cheat class is not `none`, input-injection actions are blocked;
screen, log, local API, and process and window event sources stay allowed. The
design enforces the block in three places:

1. The setup app refuses to save or turn on an automation whose actions the
   application's class blocks. The one blocked item the saved files can hold
   is a key press action, which `AutomationDef::compile` refuses unless the
   class is `none`.
2. The runtime runs the same check each time it reads the saved files, so an
   automation that a hand edit or a later change to the application's class
   made blocked does not run.
3. For rules and actions, parsing and validation produce different types.
   Reading `automations.json` gives `AutomationDef` and `ActionDef`, which the
   engine and the action worker do not accept; only `AutomationDef::compile`
   and `ActionDef::to_action` in `config` turn them into a `Rule` and its
   `Action`s, and `compile` reads the rule's actions to find one that sends
   input, which `Action::input_sent` names.
   `Rule` has private
   fields, an action's checked values such as a key chord or a volume level
   are types that only their checked constructors make, and neither has
   `Deserialize` or `Default`, so code that skips validation does not compile.
   A type with nothing to check, such as a comparison, a media command, or an
   anti-cheat class, derives serde with the file's spelling and has no copy
   of its own for the file. The screen
   source has no such split: `saved::build` in `appytappy-sources` takes the
   raw `ScreenDef` from `app.json` and builds the check it reads with. It
   takes the application's `saved::Readers` too, which learn each
   `ReferenceDef` the first time a value reads with it, so loading an
   application decodes a reference's pictures once however many values read
   with it. `CheckDef::check` in `config` owns how many states a state
   check has, that each name passes `StateName::new` and no two are alike,
   that a bar's two colors differ, and that a number check told which
   characters to read reads at least one, so a file that breaks one does
   not load; `saved::build` and the setup app's check editor report its
   error, with the state's position for a bad name. A value that breaks a
   rule that `saved::build` checks itself, such as a region that fits or a
   picture of the region's size, stops only itself.

The setup app can also send one click itself, when the user asks for it on
the click target screen. No automation is compiled for that click, so the
setup app's owner checks the classes of the application it clicks in and of
the watched one before it sends it ([Actions](Actions.md#trying-a-click)).

Nothing in AppyTappy opens another application's process. [Build
detection](#build-detection) reads only the executable file. Detection reads a
snapshot of all processes, and it and the readers ask the system for the
executable names of processes that open or show windows.

## The setup app

The setup app is a Tauri v2 app with a React and TypeScript frontend, in
`apps/setup/`. The owner chose Tauri over egui, Slint, and WinUI.

Its Rust side exposes Tauri commands and holds no logic of its own: discovery,
capture, preview, saving, and the click it sends on request come from the
shared crates. It follows the
same ownership rule as the runtime. One owner thread holds the setup app's
state, and Tauri keeps only that thread's `Sender`, never state behind a
`Mutex`. Each command is `async`: it sends the owner thread a `Run`, a
closure that calls one of the owner's methods, with a `tokio::sync::oneshot`
reply channel, and awaits the reply, so a slow capture or save never freezes
the window. A new command is a method on the owner, a command in `commands.rs`
that calls it, and its row in the command table, `commands/table.rs`, which
registers it with Tauri and from which the setup app generates the UI's call
in `api.ts` and its types
([Page types](Setup-app.md#page-types)).

Tauri uses the WebView2 runtime that Windows 11 ships, so the app is a few
megabytes on disk and far lighter than Electron. While it is open, WebView2
runs its own browser, renderer, and GPU processes, which typically use 100 MB or
more of memory. egui and Slint use less and need no webview, but a rich rule
editor takes more work in either, and egui looks less like a Windows app. WinUI
through `windows-rs` has immature Rust support and tooling that assumes C# or
C++. The webview's cost lands only while the user has the setup app open, and
the always-on runtime has no UI framework at all. In return, Tauri gets React,
which is the quickest of these to build a rich rule editor in.

Tauri brought gate changes, each with the owner's approval. The Linux CI job
installs the webview's development packages, so the workspace still lints and
tests there. `deny.toml` checks only the `x86_64-pc-windows-msvc` graph,
because some Linux-only dependencies are unmaintained and never ship. The
setup app's entry point and commands, which only forward to the owner thread,
are left out of mutation testing. The UI has its own Bun lockfile and `ui:`
mise tasks, which the gate runs first because the Rust side embeds the built
UI. The [user guide](Home.md#user-guide) describes the screens, and
[Setup app](Setup-app.md) how they work.

Picture in picture is more windows of the setup app, one panel for each application whose
picture in picture is on, so nothing is hooked or injected into the
application and nothing draws over its window. Each window loads the same UI,
which renders only the readings when its label names an application. The
owner thread keeps one capture for each panel, which copies the values that
read at the window's current size with the same `Layout` and the same
`SavedValue::at` as a reader, and the capture thread reads them from each
frame, so only the readings cross to the owner. A panel is built without the
focus and shown as it is built, since Tauri's window library activates a
window it shows afterwards. The windows are matched to the panels that are on
when the main window opens, after a panel is turned on or off and after an
application is removed; a window that cannot open or close is reported and
does not stop the others, and a removal or change that worked is not undone
by such a report. With no monitors listed, a panel opens where it was left.
Each panel reports where it was moved, and the owner saves that once the
panel stops moving, or at once when that application's panel reads its file
again or its window closes. Other panels still wait to stop moving, and every
panel's place is saved when the setup app shuts down.

## Unsafe code

The standards deny `unsafe` code. Win32 and COM calls through the `windows`
crate are `unsafe`, because Rust cannot check what Windows does with the
pointers it receives. That covers Core Audio, window hooks, the tray icon,
directory watching, and the Direct3D interop that screen capture needs. WinRT
calls, such as media sessions and the screen capture API itself, are safe Rust
methods. A `win.rs` module's
submodules, such as screen capture in `sources/src/win/capture.rs` and the
tray in `platform/src/win/tray.rs`, follow the same rules.

The owner approved changing the workspace lint from `forbid` to `deny` with the
first `unsafe` Windows call, in `sources`. `unsafe` may appear only in the
`win.rs` modules of `sources`, `actions`, and `platform`, and widening that
scope needs the owner's approval. Each block carries a reasoned expectation and
a `SAFETY` comment. The library and binary roots of every other package,
including `config`, `engine`, the runtime, and the setup app, keep
`#![forbid(unsafe_code)]`.
