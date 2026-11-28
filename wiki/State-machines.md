# State machines

AppyTappy has few `enum State` types, but much of its behavior is still a set of
state machines. This page names each one, draws it, and says which events move
it. It also says where a machine can reach a state it never leaves, or a state
that does the wrong thing. Each of those has an issue, linked under
**Open problems** at the end of its section.

Read [Architecture](Architecture.md) first: it describes the threads that these
machines run on.

## How to read this page

An _implicit_ state machine is state that is spread over a few fields, flags,
or `Option`s, plus the code that changes them. No type lists its states, so
this page does. For example, the runtime has no type for an application's run
state; whether it runs follows from three maps and a flag on the owner thread.

The diagrams are [Mermaid](https://mermaid.js.org/) state diagrams. GitHub
draws them. A box is a state, and an arrow is a transition labeled with the
event that causes it. `[*]` is where the machine starts or ends.

Many messages travel between threads, so a message can arrive after the state
it was about has gone. These guards reject stale state and messages:

- **Detected executable.** A reload that changes an executable pattern drops
  the old attachment. The runtime refuses a queued start whose executable
  does not match its current plan and waits for detection to attach it again.
- **Capture page lifetime.** A failed screenshot request after its page closes
  releases no screenshot in the next capture. A state selection is canceled
  when the check changes kind, so its late answer cannot move another check.
- **Recording editor lifetime.** Closing the reference editor invalidates
  pending commands and reads. A late start is stopped by its own ticket;
  neither it nor a late stop opens review or starts polling again. One
  command runs at a time, so two pending resumes cannot stop their shared
  recording ticket. Starting and finishing a command invalidate pending state
  reads, so a poll begun during a stop cannot replace its final state.
- **Screenshot shortcut.** A key press goes only to the capture screen
  whose shortcut registration still belongs to its active effect
  (`useScreenshotShortcut`). Cleanup stops accepting key presses before it
  queues the native unregister.
- **Values page polls.** `useLiveValues` shows an answer only for the list
  it requested and while that poll still belongs to the page. A list change
  or page exit skips unsent polls and cancels the callback of a poll that
  already reached the owner. The next poll waits for the old one to finish.
- **Session IDs.** The runtime gives each reader session a new `SessionId`
  (`apps/runtime/src/model.rs`). The owner drops a reading whose session no
  longer runs.
- **Guess answers.** A value takes the text reader's answer only while it
  waits for one, and only when the answer carries the time of the value's
  last question (`Asking::Asked` and `Ask::since` in
  `apps/runtime/src/workers/reader/guesses.rs`). Each frame handler has its
  own answers, so none comes from the capture before it.
- **Reader numbers.** A session numbers its readers with a `ReaderNumber`,
  which each reader sends with each batch of changed readings, when its values
  can no longer be seen, and when it ends. The owner drops each of those unless it
  carries the number of the session's newest reader and that reader has not
  ended (`Model::read_by`): what a reader that the session replaced still
  sent, and what the capture of a reader that panicked still read.
- **Tickets.** The setup app's owner thread hands each capture, each
  recording, of readings or of looks, and each search for text like a
  reference's box a new `Ticket` from one counter, `Tickets`
  (`apps/setup/src-tauri/src/ticket.rs`). Every message a capture's handler,
  the text reader, or a [window look](#window-look) sends the owner is a
  `Message::Sent` that carries the ticket of the work it is for, and
  `Owner::is_current` drops it unless the work its event is about holds
  that ticket still. A frame-ready notification reads the matching preview
  or watch stream. Other events belong to the recording of
  readings for text or a look, the search for its text, and the named
  application's overlay capture for an overlay's reading. So what a stopped
  or replaced capture still sends is dropped, and so is text for a recording
  or a search that was discarded or replaced. A ticket's number names its
  work to the UI: a stop that carries the number of another capture than
  the picked window's is dropped (`Owner::stop_capture`), and so is a stop
  that carries the number of another recording than the one the capture
  records (`Owner::stop_recording`). The page sends the screens' picks one
  at a time and drops a pick whose screen went before its turn
  (`screenCaptures` in `apps/setup/src/lib/capture.ts`), so a closed
  screen's late pick never takes the slot from the next screen's pick. A
  pick that continues a capture keeps that capture's session only while the
  slot still holds it (`Owner::pick_again`), and the
  [window search](#window-search) drops the end of a capture of another
  window than the one that runs. The
  automation editor's watch takes the slot outside that line
  (`Owner::watch`), so such a pick can still replace a watch; the owner then
  refuses the watch, and the editor watches again. The owner answers nothing
  for a picture asked of another search than the one it holds
  (`apps/setup/src-tauri/src/owner/found.rs`). The page
  drops pictures fetched for a replaced or dismissed search, or after its
  editor closes (`ask` in `useFound`).
  An ask about another watch than the one the owner holds is refused. A reading's
  picture is asked for with its recording's number: the owner answers
  nothing for a recording that was discarded or replaced (`recorded_pixels`
  in `apps/setup/src-tauri/src/owner/recording.rs`), and the page drops a
  picture that arrives for another recording than the newest it asked for
  (`withCrop` in `apps/setup/src/lib/review.ts`) and ignores a failed ask
  for another recording's picture, which asks for nothing again
  (`cropAskFailed`). Within one recording, the look's gate drops the answer
  to a look from before **Record more** or from before a frame showed the
  window at another size than the recording is placed at
  (`Gate::Abandoned`). The [character check](#character-check) remembers
  the readings it left out under their recording's number, and keeps none
  again for another recording (`leftOutOf` in
  `apps/setup/src/lib/useCharacterCheck.ts`). It remembers the places that
  joined a closed check under the numbers of their search and their
  recording, and counts a find of another search, or a reading of another
  recording, as one that never joined and was never left out
  (`earlierOf`), and forgets a box that joined once the box is deleted,
  so a box drawn with its ID is not taken for it.
- **Pick numbers.** A capture screen that picks its window with the picker
  numbers each pick (`pickedWindowStep` in
  `apps/setup/src/lib/windowSearch.ts`). The owner's answer that the capture
  ended carries the number of the pick it was asked under, and one for an
  older pick is dropped, so an answer still on its way at
  **Change window** never says that the window picked since has closed.
- **Detection keys.** The capture screen keys a bar detection by its region,
  the screenshot the region was drawn on, and the indexes of the screenshots
  there are. An answer for any other key than the request under way is dropped. What two
  colors read is kept under those and the colors, and shows only while they
  are the same.
- **Box character keys.** The [character check](#character-check) asks
  which characters each box of the reference shows under a key made of the
  box's screenshot and region
  (`boxCharactersKey` in `apps/setup/src/lib/useBoxCharacters.ts`). An
  answer for a key that no box has anymore, such as where a box was before
  it moved, is dropped (`arrived`).
- **Unlearned sample keys.** The
  [saved pictures a reference can't learn](#saved-pictures-a-reference-cant-learn)
  are asked for under a key made of the saved reference, the pictures left
  out, and its saved
  pictures' file names (`unlearnedKey` in
  `apps/setup/src/lib/useUnlearned.ts`). An answer under another key than
  the editor asks under now is not shown (`unlearnedArrived`), and a
  picture fetched for one is dropped when it arrives (`cropArrived`).
- **Reading risk keys.** The [reading risks](#reading-risks)
  of a reference being taught are asked for under a key made of its whole
  spec: the region and the samples
  (`riskKey` in `apps/setup/src/lib/useReadingRisks.ts`). An answer under
  another key than the reference asks under now is not shown
  (`risksArrived`), and neither is a failure under one. A change of key
  clears the answer, so one for a reference saved again under the same ID
  never shows.
- **Saved reference mark keys.** The
  [mark of a saved reference](#saved-reference-marks) on the References page
  is asked for under a key made of its application's ID, the reference as
  the application's file has it, and the characters the values that read
  with it need (`useSavedRiskMark` in
  `apps/setup/src/lib/useReadingRisks.ts`). A change of key cancels the ask
  before it, so its answer is dropped, and a mark shows only under the key
  it was asked under.
- **Pointer IDs.** A region drag keeps the ID of the pointer that started it
  (`apps/setup/src/lib/drag.ts`). A move, a release, a cancel, or a failed
  capture of any other pointer is dropped, and so is every event but a press
  once the drag is over.
- **Removed screenshots.** The capture screen remembers the screenshots the
  user removed (`apps/setup/src/lib/useScreenshots.ts`), and drops pixels
  that arrive afterward for one taken or recorded. A load of a draft's
  screenshot that ends after the screenshot left the list changes nothing
  (`loadEnded`). So a removed screenshot is never listed again, its pixels
  are not kept, and a failure to load them shows no error.
- **Press numbers.** A drag over the live window numbers each press, which
  starts taking a screenshot (`apps/setup/src/lib/liveDraw.ts`). A screenshot
  that arrives with another press's number is dropped.
- **Check numbers.** The capture screen gives each check or saved value's
  edit it tries on the live window a number, which is in force from when the
  owner took it until the draft changes or it is tried again. An answer to a
  read asked under another number, or under none, is dropped (`afterRead`
  in `apps/setup/src/lib/liveCheck.ts`).
- **Request numbers.** The capture screen numbers each request of its
  matching pixels preview (`apps/setup/src/lib/matchPreview.ts`). An answer
  or a failure that carries another number than the request in flight's, such
  as one sent before the preview was turned off, is dropped.
- **Attempt numbers.** The click target screen numbers each **Find it now**
  and **Click it now**, and drops an answer whose number is not that of the
  try under way.
- **The open flow.** A save's answer closes the setup app's flow only while
  the flow that saved is still the one open (`afterFlow` in
  `apps/setup/src/lib/flow.ts`), so a save that finishes after the user moved
  on leaves the next flow alone. The draft saves of leaving with
  **Save as draft** carry the flow they are for in the same way, and
  `keepStep` drops an answer for any other flow than the open one.
- **List reads.** The setup app numbers each read of the saved applications,
  automations, and drafts, and of whether the runtime runs, as it starts. An
  answer older than the newest one taken is dropped (`supersedes` in `apps/setup/src/lib/reads.ts`), so a read that
  started before a save and answers late never puts older lists back.
- **Newest asks.** Every other answer the setup app's screens wait for goes
  through `apps/setup/src/lib/request.ts`. `ask` is what an effect returns:
  it sends a request, after a delay where a run of changes should ask once,
  and drops the answer once what it asked about changed or its component
  went. `useNewest` is for asks an event starts: each `begin` makes the
  asks before it stale, and a poll that `join`s the newest ask is dropped
  once any command begins another, as a recording's or a search's state
  read before a start, stop, or discard is. `drop` makes them stale
  without asking: the click target drops a selection still asked for when
  the user draws a box by hand or shows another screenshot.

Source files are named as code text rather than linked, so a file that moves
leaves no broken link.

## Runtime

### Owner thread start and stop

`owner::watch` in `apps/runtime/src/owner.rs` starts every thread, runs the
event loop, and stops every thread in a fixed order.

```mermaid
stateDiagram-v2
    [*] --> Starting
    Starting --> Running: threads started, first plan carried out
    Starting --> [*]: the window events hook, detection, or the action thread cannot start
    Running --> Running: Carry orders, Reload, Due, or a read of the saved files again, which also answers a request to run once
    Running --> Running: a send to the action thread fails, so it starts again
    Running --> Undoing: Quit, CloseRequested, DetectionEnded, or a send to detection fails
    Undoing --> Undoing: an undo cannot reach the action thread, so it starts again
    Undoing --> Stopping: the action thread ran the queued undos and ended
    Stopping --> [*]: every thread joined
```

- **Starting.** The window events hook starts first, and the runtime exits if
  it cannot. Then the tray and the reload watch start, and the saved files are
  read. The tray gets a fresh menu after that read, so its check mark shows
  whether automations start enabled. The reload watch and the tray are
  optional: the runtime logs why it cannot make one and runs without it. A
  pick from the tray during the first read waits for the owner and applies
  after it. Then the lifecycle and action threads start. If either cannot
  start, the runtime stops what it started and exits with the error. A first
  read that fails starts with an empty plan and reads again, as
  [Reload watch](#reload-watch) describes. A request to
  [run once](#run-once) that an earlier run left is removed before the reload
  watch starts.
- **Running.** Each event becomes a `Step`: `Carry` some orders, `Picked`
  when the user picked Enable or Disable from the tray, which carries its
  orders too and sets `picked` (see [Reload watch](#reload-watch)), `Due`
  when a timer passed, `Reload` the saved files, `TraceFailed`, or `Stop`.
  `carry` traces each order as `records` in `apps/runtime/src/owner.rs`
  says, before it carries it out and after, and `Crew::read` traces a
  reader once its thread starts. The owner waits for its next
  event until the first deadline from `wake`: a held rule, a reader restart,
  a retry of the saved files, or the trace's end. When the deadline passes,
  `OwnerTimer` puts one `Due` after the events already queued. A pending
  frame can invalidate a held rule, and later events go after the timer.
  Taking `Due` clears the queued flag. It rechecks the held rules and reader
  restarts, and reads the saved files again when their retry is due, for the
  deadlines that had passed when it entered the queue, and a later deadline
  gets its own turn after the events already waiting then. The trace's end is
  checked after every event.
  With no deadline or queued timer, the owner waits with no limit. After
  each step the tray gets a fresh menu if it changed.
- **A worker that ended.** Every send to the action thread and to detection
  goes through `Crew::act` and `Crew::detect`. Each of those threads ends
  only after the owner, or when it panics, so a send that fails means it
  panicked. For the action thread, the owner joins it and logs its panic,
  starts a new one, and sends it the owner's trace and then what the old one
  could not take. The jobs the old thread had not run are dropped, and what
  it changed is not undone, because its journal ended with it. If the new
  thread cannot start, or ends before it takes the send, the log says so, the
  send is dropped, and the next send tries again. This also happens while
  **Undoing**, when the thread panicked since the last job. Detection sends
  `DetectionEnded` however it ends, a panic included (`workers::tell_end`),
  and a send to detection that fails has the owner send itself the same
  event, so the owner stops either way; the join at the end reports the
  panic. A reader also tells the owner when it ends, and the owner starts
  another in the same session, as
  [Per-application run state](#per-application-run-state) describes.
- **Undoing.** `model.set_enabled(false)` stops every running application and
  queues the undo of what its automations changed. The owner then drops the
  job sender and joins the action thread, which runs the queued undos before
  it ends.
- **Stopping.** The tray stops only after the undo, because at the end of the
  session it holds Windows back until `Tray::stop` (see
  [Tray thread](#tray-thread)). Then the reload watch and the window watch
  stop, and dropping the inputs ends detection. Each reader is stopped, and
  every thread is joined.

#### Open problems

- [#297](https://github.com/TheLunchTrae/appy-tappy/issues/297): after the
  action thread starts again, what the old thread changed stays changed, and
  later restores of that target put back the wrong state.

### Runtime state

`model::State` is the runtime's one named state, which the log and the tray
show. It is derived each time from the model rather than stored:

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Attached: a watched application starts
    Attached --> Idle: the last watched application exits
    Idle --> Degraded: a process snapshot fails
    Attached --> Degraded: a process snapshot fails
    Degraded --> Idle: a snapshot works, nothing watched runs
    Degraded --> Attached: a snapshot works, a watched application runs
```

Degraded wins over the other two while `problem` is set.
[Lifecycle](Architecture.md#lifecycle) explains each state.

### Detection timers

The lifecycle thread (`apps/runtime/src/lifecycle.rs`) decides when to take a
process snapshot. Its state is two optional deadlines, `scan_at` and
`rescan_at`, plus whether any watched application runs and whether the last
snapshot failed.

```mermaid
stateDiagram-v2
    [*] --> Due: start with a non-empty watchlist
    [*] --> Quiet: start with nothing to watch
    Quiet --> Settling: a relevant window event
    Settling --> Due: 250 ms after the first event
    Due --> Quiet: snapshot, nothing runs and it worked
    Due --> Backstop: snapshot, an application runs or it failed
    Backstop --> Settling: a relevant window event
    Backstop --> Due: 5 seconds pass
    Quiet --> Due: the watchlist changes and is not empty
    Settling --> Due: the watchlist changes and is not empty
    Backstop --> Due: the watchlist changes and is not empty
    Backstop --> Quiet: the watchlist becomes empty while snapshots work
```

A created top-level window is relevant while anything is watched. A destroyed
window is relevant only while a watched application runs. More events while
**Settling** do not move the deadline, so a burst becomes one snapshot. The
two delays are `SETTLE` and `RESCAN`.

Each snapshot ends the session of an application whose process is gone, and
starts one for an application that runs without one. When several processes
fit one application, the session follows the process that owns the window its
reader reads, and a process that owned one keeps the session for
`OWNER_GRACE` after it owns none; [Lifecycle](Architecture.md#lifecycle) gives
the rule. Each start is followed by an `Identified` change with the build of
the executable that runs, which changes no state: the owner only logs it, as
[Build detection](Architecture.md#build-detection) describes. A new watchlist
ends the session of each application it drops or whose executable pattern it
changes, and forgets which process owned its window. A PID whose executable
name changes ends its session even when both names fit a wildcard.

#### Open problems

- [Ownership before ambiguity](https://github.com/TheLunchTrae/appy-tappy/issues/493):
  a process first detected alone has no recorded window ownership when another
  matching process appears during a window replacement.

### Per-application run state

The model (`apps/runtime/src/model.rs`) has no run state type. An application's
automations run while all of these hold:

- It is in `attached` and the reported executable matches the current plan.
- `enabled` is true: automations are on in the tray. It starts true, or as
  the tray last left it when the settings remember that, as
  [Files and handoff](Architecture.md#files-and-handoff) describes.
- The plan has automations for it.

When they all hold, the application has an entry in `running`, keyed by its
reader's `SessionId`, with its engine session and its newest plan. The entry
also says whether a reader reads the application's values: `read_again` is
empty while the reader with the entry's `ReaderNumber` reads, and holds the
time the next reader starts while the last one ended. The model
holds no channel and no trace: each change returns `Order`s, the model's own
type, and the owner turns each into a message for a reader or the action
thread.

```mermaid
stateDiagram-v2
    [*] --> Detached
    Detached --> Running: Started, while enabled and planned
    Detached --> Attached: Started, while disabled or not planned
    Attached --> Running: enabled, or a reload plans it
    Running --> Attached: disabled
    Running --> Detached: a reload drops it or changes its executable pattern
    Attached --> Detached: a reload drops it or changes its executable pattern
    Running --> Running: a reload changes what it runs, so it stops and starts again
    Running --> Running: a reload changes only its names, which it takes as it runs
    Running --> Running: its reader ends, and after a wait the next one starts
    Running --> Detached: Exited
    Attached --> Detached: Exited
```

- **Running to Attached or Detached.** The engine session is stopped,
  which releases every rule that restores. Restores are queued before stopping
  the reader, so a slow capture close does not delay their dispatch.
- **A reload that changes what it runs.** `replan` compares each plan's
  `Runs`: its window match, its values' checks and its rules, but not the
  automations' names or click targets' display names. When they differ, the
  application stops, which undoes what its automations changed, and starts
  again in a new session. A changed executable pattern instead drops its
  attachment and waits for detection, including while automations are disabled.
- **A reload that changes only names.** When only display names change, including a click target's, or
  the build its values were checked against, the session keeps running and
  takes the new plan, so the log and the tray use the new names. The reader
  sends each value and each value's problem by its position, and the owner
  logs a problem with the value's newest name.
- **Unseen.** When the reader says the values can no longer be seen, the owner
  calls `forget_values`. The rules keep their state, so a rule that fired stays
  fired until new readings decide its condition.
- **A new read interval.** `restart_readers` stops each running
  application's reader that reads at another interval and starts it again in
  the same session, and calls `forget_values` first, as for `Unseen`, because
  the new reader sends its first readings whether or not they changed. What
  the old reader sent just before it stopped carries its number, so it is
  dropped. A new trace restarts nothing: it reaches each reader as a
  message, as [Runtime trace](#runtime-trace) describes.
- **A reader that ended.** A reader thread sends `Reading::Ended` with its
  `ReaderNumber` as the last thing it does, however it ends
  (`workers::tell_end`). When the number is that of the session's newest
  reader, nothing stopped the reader, such as when it panicked:
  `reader_ended` calls `forget_values`, as for `Unseen`, and sets
  `read_again`, and the owner logs that the application's reader ended and
  joins the thread, which logs its panic. The session keeps running, with
  its rule state, and reads nothing until `read_again`: a panic drops the
  reader's capture without waiting for it, so the capture can still send
  what it read, which is dropped like a replaced reader's. Then the owner
  wakes with `Due`, and `recheck` starts the session's next reader, with the
  next number. The wait is 1 second (`READ_AGAIN`) the first time and
  doubles each time a reader of the session ends, up to 30 seconds
  (`READ_AGAIN_MAX`), so a reader that panics each time it starts costs one
  thread and three log lines for each wait. A reader that ends after it ran
  for `READ_AGAIN_MAX` waits 1 second again; that time counts from when the
  session started that reader, after a wait or for a new read interval. A
  new read interval while the session waits starts no reader: the next one
  reads at it. An `Ended` with any other number, or for a session that no
  longer runs, comes from a reader that the session stopped, and is dropped.
- **A reader that cannot start.** When the reader's thread cannot start, the
  owner logs it and sends itself that reader's `Ended`, so the session
  starts its next reader after the same wait.

### Reader thread

Each running application has a reader thread (`read` in
`apps/runtime/src/workers/reader.rs`). The thread's position in its loop is its
state, along with `Recovery`: why the last capture ended and how long to wait
before the next one, and the trace it records to.

```mermaid
stateDiagram-v2
    [*] --> Finding
    Finding --> Waiting: no window of the session's process fits best, it is minimized, or windows cannot be listed
    Finding --> Waiting: the capture cannot start
    Waiting --> Finding: FIND_AGAIN passes
    Finding --> Capturing: the capture starts
    Capturing --> Capturing: Recovered, the backoff resets
    Capturing --> Capturing: Trace, handed on to the frame handler
    Capturing --> Capturing: Resizing, the size settles again from then
    Capturing --> Capturing: a size where no value reads settles, why each is not read
    Capturing --> Closing: Lost, Failing, or Panicked from the frame handler
    Capturing --> Closing: a size where a value reads settles, Resized
    Capturing --> Closing: every CHECK_AGAIN, the window is hidden or session_window picks another
    Closing --> Finding: Resized, or the check, after Unseen
    Closing --> Backoff: Lost, Failing, or Panicked
    Backoff --> Finding: the backoff wait passes
    Capturing --> Closing: Stop
    Closing --> [*]: Stop, during the capture or while it closes
    Waiting --> [*]: Stop
    Backoff --> [*]: Stop
```

The thread can also panic in any state, which ends it.

- **Finding.** `find_window` lists the processes and windows and takes the one
  `session_window` picks among the session's process's (`Job::watched`), as
  detection does: of its windows that fit best, the one the last capture
  read while it shows, such as after a resize, then the first that shows.
  When the process owns none of the windows that fit best, such as while
  another process's window fits better, it waits, and detection follows the
  other process or keeps this one for its grace. Before the capture starts,
  `framed_at` asks `System::content_bounds` for the size the window's frames
  will have, the size of its
  [content](Screen-regions.md#window-content), and places the values there
  when some value reads there, so a window that is not at the first value's
  drawn size is not captured twice at each start.
  The size is a guess: frames of another size are followed as below, and
  after a capture ended with `Resized`, the next one starts at the size its
  frames settled at, without guessing again. The first capture otherwise
  starts at the first value's drawn size.
- **Capturing.** `watch` waits on `control` until the next `CHECK_AGAIN` or
  until a new size settles, whichever comes first. The capture's frame handler
  runs on another thread and sends `Lost`, `Resizing`, `Failing`,
  `Panicked`, or `Recovered` back to this one. A panic in the capture's
  frame loop outside the handler arrives as `Lost`, as
  [Frame handler](#frame-handler) describes. A `Trace` from the owner goes
  on to the frame handler over its own channel, and the capture goes on.
  Each `CHECK_AGAIN`, `moved_on` checks that the window still shows and that
  `session_window` still picks it, which it does while the window shows and
  fits as well as any, because a hidden window sends no frames and no close.
- **Settling.** `Resizing` names the size frames show now, and a `Settle`
  (`crates/sources/src/screen/settle.rs`) waits for it to hold for `SETTLE`,
  250 ms, starting again at each other size. The wait runs on this thread's
  timer, so a window that stops drawing once it is dragged still settles.
  The settled size is resolved once, as a `Placed`
  (`crates/sources/src/screen/placed.rs`). When a value reads
  there, the capture ends with `Resized`, which carries where each value reads,
  and starts again at those regions, once for each settled size. When none
  does, the capture goes on and this thread says why each value is not read
  there (`say_unread`), at once, even when the window draws no more frames.
  The problems said for each value since it was last read move between the
  two threads over channels: the handler keeps them while frames show the
  capture's size, hands them to this thread in its first `Resizing` for
  another size, and takes them back, with what this thread said, on the
  first frame of its own size again. Nothing moves for
  each frame. A capture started for a new size starts from those problems,
  and one started after a capture ended any other way starts from none. A
  size that settles back at the capture's own size changes nothing. Windows
  can recreate the frame pool at a new size in place, and `capture.rs`
  already does, but the capture's crop and packing are fixed when it starts,
  so a new layout needs a new capture.
- **Closing.** The thread closes the capture first, then drops what the closed
  capture sent after the message that ended it, still counting a `Stop` and a
  `Recovered`. A `Lost`, `Failing`, or `Panicked` among them, after
  `Resized` or the check ended the capture, is dropped too: that capture is
  closed already, and the next one starts at once, without a backoff. When
  the 2 second check ended the capture, it then sends `Unseen`, so no
  reading from the old capture can follow it.
- **Backoff.** After `Lost`, `Failing`, or `Panicked`, the thread waits
  before it looks again: a `Backoff` of 1 second at first, doubling up to
  `RESTART_WAIT_MAX` while each new capture ends before it reads a frame. It
  logs the reason once until the reason changes. A restarted capture that
  reads a frame sends `Recovered`, which resets both. A frame whose reading
  panicked was not read, so a capture that panics on its first frame waits
  twice as long as the last and logs nothing new.
- **A new trace.** `Trace` from the owner reaches the thread in any state.
  While it waits or closes a capture, the thread keeps it for its next
  capture, which starts with it; while it captures, it hands it on too. No
  state changes for it.
- Each problem, such as no window fitting yet, is sent once until a different
  problem or a working capture replaces it.
- **Ending.** `Reader::start` runs the thread inside `workers::tell_end`, so
  the last thing the thread sends is `Reading::Ended`, with its session and
  its `ReaderNumber`, whether a `Stop` ended it or a panic. A panic drops the
  capture, which stops it without waiting. The thread does not start itself
  again: the owner starts the session's next reader after a wait, as
  [Per-application run state](#per-application-run-state) describes, and a
  reader that the session stopped has its `Ended` dropped there.

### Frame handler

`FrameReader::handle`, in `apps/runtime/src/workers/reader/frames.rs`, runs once
per frame and acts on what the frame means,
which `Placed::meaning` decides for every reader of saved values, as
[Window sizes](Screen-regions.md#window-sizes) describes: the window at the
capture's size, at another size, or at the capture's size with a region
outside it. Its state is `placed` (the window size whose values it reads,
and where each value reads at it, resolved once), `told` (the other size it last told
the reader frames show), `last` (each value's last reading), `problems`
(the problems said for each value since it was last read, handed to the reader while frames show
another size), `heard` (where the reader gives it back), `seen` (whether
it sent a reading since it last sent `Unseen`), `failures` (frames in a
row that failed), `restart` (whether the reader started this capture
again after the last one ended, and whether a frame came since), `trace` (what it
records to, the newest that the reader handed it before the frame), and
`guesses` (each value's [guess](#guesses-at-unlearned-characters) at the
characters its reference has not learned).

```mermaid
stateDiagram-v2
    [*] --> Reading
    Reading --> Reading: frame read, one batch of changed or lost readings
    Reading --> Reading: frame error, logged once and counted
    Reading --> Reading: another size, Unseen, and Resizing once for each size
    Reading --> Reading: its own size again, Resizing
    Reading --> Ended: the capture ended, Unseen and Lost
    Reading --> Ended: RESTART_AFTER frame errors in a row, Unseen and Failing
    Reading --> Ended: handling the frame panics, Unseen and Panicked
    Ended --> [*]: the reader closes the capture
```

- A `Frame` goes to the owner when a value changes, stops reading, or becomes
  readable again. The batch carries all of those changes from that frame.
  The owner applies them together before evaluating any rule.
- A frame error is logged once until another problem or a good frame replaces
  it. A good frame starts the count again. A region that lies outside a window
  of the capture's own size does not count, because a new capture would fail
  the same way.
- The capture ends, as when the window closes, the graphics device is lost, or
  the frame pool cannot follow the window to a new size, with a
  `NotConnected` error. A panic in the capture's frame loop outside `handle`
  ends it the same way: `run_capture` (`crates/sources/src/screen/capture.rs`)
  runs the capture's [frame loop](#capture-frame-loop), catches the panic, and hands the
  handler a `NotConnected` error with the panic's message, so the reader
  logs it, sends `Unseen`, and captures again after the backoff. Unwound,
  the panic would end the capture's thread, and the reader would hear of it
  only once it closed the capture. A panic in `handle` itself never reaches
  `run_capture`, since `handle` catches its own.
- After a restart, the first good frame sends `Recovered` to the reader
  thread once it is handled without a panic, so a capture that panics on it
  has not recovered.
- `handle` runs on the capture's thread, so it catches a panic while it acts
  on a frame, sends `Unseen` as when the capture ends, and sends `Panicked`
  with the panic's message. Unwound, the panic would end the capture's
  thread, and the reader would hear of it only once it closed the capture.
  `seen` turns true only once a reading was sent and false only once
  `Unseen` was, so a panic between them cannot leave it wrong, and a
  capture that panicked before it sent a reading sends no `Unseen`.
- **Ended.** The handler returns `NextFrame::Never`, so the
  [frame loop](#capture-frame-loop) ends and hands it nothing more before
  the reader closes the capture, and nothing it sends follows `Unseen`.
- A frame at another size sends `Unseen` and reads nothing, and the handler
  tells the reader the size with `Resizing` once, not for each frame, so
  nothing is resolved for each frame. Only the reader resolves a size, once
  it settled.
- A settled size at which no value reads keeps the capture, because a
  restart would find the same size. The reader says once why each value is
  not read there, and the handler reads nothing until frames show its own
  size again.
- A value that does not read at the capture's own size, such as one whose
  scaled region reaches outside the window, says why once and is not
  copied.
- A value whose check fails on a frame becomes unknown and the handler says
  why. The first reading after the failure goes to the owner even if it
  matches the reading from before the failure. The handler keeps every
  problem it said for the value since the value was
  last read, and says each once: a good read forgets them. A number's check
  fails one way for each stage of its read, such as a character its
  reference has not learned, whatever the characters are, so a counter that
  stays unreadable while it counts is said once, with what its first failed
  read showed, and a region that flickers between two stages is said twice,
  not once for each frame
  ([Why a number is not read](Screen-regions.md#why-a-number-is-not-read)).
  At a size the value was not drawn at, the problem says its region is
  scaled there and to fix the value at that size if the region is off,
  which makes it another problem than the same stage at a drawn size.
- A region outside a window of the capture's own size keeps each value's
  last reading and sends no `Unseen`, as any one failed frame does. A
  `Placed` holds only regions that fit its size, so only a frame whose
  content the capture could not place says so, and the next frame reads.
- Each value's problems leave the window size out and are carried into the
  capture started for a new size, so the log says why once for each reason,
  not once for each size or each restart.

### Guesses at unlearned characters

A number whose reference guesses asks the text reader what its region says
when it shows a shape the reference has not learned
([Guessing](Screen-regions.md#guessing)). `Guesses`, in
`apps/runtime/src/workers/reader/guesses.rs`, belongs to the
[frame handler](#frame-handler) and keeps one `Asking` for each value, and
the value's reader with the shapes guessed so far once a guess was taken.
The text reader runs on a thread of its own, `answer` in the same file,
because it takes tens of milliseconds for a line; the handler sends it an
`Ask` and takes its `Answer`s at the start of each frame.

```mermaid
stateDiagram-v2
    [*] --> Ready
    Ready --> Asked: a read meets an unlearned shape, Ask sent
    Ready --> Waiting: the text reader's thread cannot start
    Asked --> Ready: the guess is taken, the shape is learned
    Asked --> Waiting: the guess is refused, or the text reader failed
    Asked --> Asked: no answer for ANSWER_WITHIN, Ask sent again
    Asked --> Waiting: no answer for ANSWER_WITHIN, and the thread cannot start
    Waiting --> Asked: the wait is over and a read meets an unlearned shape, Ask sent
    Waiting --> Waiting: the wait is over, and the thread cannot start
```

- **Ready.** The value may ask. A value whose reference does not guess, and
  a region with no ink, asks nothing and stays here.
- **Asked.** One question is out, so a counter that changes each frame does
  not queue a question for each. An answer is taken only in this state, and
  only the answer to the value's last question, which carries the time the
  value asked (`Ask::since`): any other is dropped. While any value is in
  this state, or has a thread that cannot start to tell of, the handler returns `NextFrame::Again`, so the
  [frame loop](#capture-frame-loop) hands it its frame once more when the
  window shows nothing new, and the answer is taken though the window
  holds still.
- **Waiting.** The value could not take its last answer and asks nothing
  until its wait is over. The wait starts at `FIRST_WAIT`, one second, and
  doubles with each answer in a row that the value cannot take, up to
  `LONGEST_WAIT`, a minute, so a region the text reader reads wrong does not
  keep it reading for every frame. A guess that is taken starts the wait
  over.
- The text reader's thread starts with the first question and loads its
  model then. It ends once it has had no question for 30 seconds, and the
  model goes with it; the next question starts another. A question sent as
  the thread ends is lost, which is why an **Asked** value asks again after
  `ANSWER_WITHIN`, 30 seconds.
- **Failures.** A model that cannot load, a read that fails, and a panic in
  either are each an answer that says why, so the value waits and the
  handler says the problem once as the value's, as it says a failed check.
  A thread that cannot start makes the value wait the same way, and the
  handler asks for its frame again to say so. The value
  stays unread, as it is without guessing, and asks again after its wait.
  A value whose guess is refused each time asks once a minute, and the
  thread, which ends after 30 seconds, loads the model again for each.
- A guessed shape lasts as long as its frame handler: a capture started
  again, such as for another window size, reads with the reference as it
  is saved and guesses again. Each frame handler has its own text reader
  thread and its own answers, so an answer never reaches the handler of
  another capture.

### Capture frame loop

`run_frames` in `crates/sources/src/screen/frames.rs` runs on each capture's
own thread, for the runtime's readers and the setup app's captures alike. The
Windows capture (`crates/sources/src/win/capture.rs`) is its `FrameSource`: it
waits for the thread's next event and makes each system call the loop asks
for. The loop's state is the frame it holds, when the handler's last wait
ends (`next_read`), when it last checked the window and the device
(`checked`), the size the system makes frames at (`frames`), the interval
it last asked the system for (`asked`), and, for a handler that asked for
its frame again, when that is due (`again`) and the window size of the frame
its buffer still holds (`shown`).

```mermaid
stateDiagram-v2
    [*] --> Empty
    Empty --> Holding: a frame arrives during the wait
    Holding --> Holding: a newer frame arrives, the older is given back
    Empty --> Empty: a frame arrives after the wait and is read
    Holding --> Empty: the wait ends, the frame is read
    Empty --> Empty: the wait ends for a handler that asked for its frame again, the copy is handed over
    Empty --> [*]: the copy is handed over again, and the handler wants no more frames
    Empty --> Ended: the check finds the window closed or the device lost
    Holding --> Ended: the check finds the window closed or the device lost
    Empty --> Ended: a read cannot follow the window's size, or the device is lost
    Holding --> Ended: a read cannot follow the window's size, or the device is lost
    Empty --> [*]: Stop
    Holding --> [*]: Stop, the frame is given back
    Holding --> [*]: the frame is read, and the handler wants no more frames
    Empty --> [*]: a frame arrives after the wait and is read, and the handler wants no more frames
    Ended --> [*]
```

- **Empty.** The loop holds no frame and waits for the next event, the next
  check, or the end of the wait of a handler that asked for its frame
  again, whichever comes first.
- **Holding.** The loop holds the newest frame until the handler's wait ends,
  and gives every older one back to the system unread. It waits until the read
  or the next check, whichever comes first.
- **Reading.** The loop reads a held frame once the wait has ended. A frame of
  another size than the system's frames is dropped: the loop has the system
  make its frames at that size and reads the next frame at once. Otherwise it
  finds the [window's content](Screen-regions.md#window-content) in the
  frame, has the crop's regions copied, hands the copy to the handler, and
  takes the handler's wait. A wait of 64 ms or more also sets how often the
  system is asked for frames, as [Capture](Screen-regions.md#capture)
  describes. A handler that returns `NextFrame::Never`, as a one-frame grab's
  does once it has its frame, ends the loop, which gives back any frame it
  holds and returns. The handler hears nothing more, not even a panic in
  the loop after it. The capture's thread then ends; on Windows it stops the
  system capture first, and closing the session waits for that thread.
- **The frame again.** A handler that returns `NextFrame::Again` waits as
  for `NextFrame::After`, and when the wait ends with no newer frame held,
  the loop hands it the copy still in its buffer once more, received then,
  without a system call. A newer frame is read in its place. A frame that
  failed, or was dropped for its size, left no whole copy, so nothing is
  handed over again. The runtime's [frame handler](#frame-handler) asks for
  this while a value waits for a
  [guess](#guesses-at-unlearned-characters), since a window that holds
  still makes no frames. Each hand-over asks anew, so it stops once the
  handler returns `After`.
- **A frame that fails.** A region that lies outside the window's content, or
  a copy the system fails, reaches the handler as that frame's error, and the
  loop goes on with the wait the handler returns, or ends if the handler wants
  no more frames, as the runtime's does after frames keep failing. The
  [frame handler](#frame-handler) counts such frames.
- **Ended.** Every `HEALTH_CHECK`, 2 seconds, whatever arrives meanwhile, the
  loop asks whether the window is gone and whether the graphics device is
  lost. Either ends the capture, and so does a read that fails while the
  device is lost and a system that cannot make frames at the window's new
  size. The handler receives one `NotConnected` error that says why, and the
  loop gives back any frame it holds and returns. The capture's owner recovers: the runtime's
  [reader thread](#reader-thread) captures again after its backoff.
- **Stop.** Closing or dropping the session wakes the loop, which gives back
  the frame it holds and returns.

### Read schedule

`ReadSchedule` in `crates/sources/src/schedule.rs` sets the wait before the next
frame is read. Its only state is the current wait.

```mermaid
stateDiagram-v2
    [*] --> Fast
    Fast --> Backing: a steady read doubles the wait
    Backing --> Backing: a steady read doubles the wait
    Backing --> Slow: the wait reaches the maximum
    Backing --> Fast: a value changed
    Slow --> Fast: a value changed
```

**Fast** and **Slow** are the fastest and slowest reads from the settings,
16 ms and 500 ms by default. The reader's job carries them, so a new read
interval stops the reader and starts it again in the same session, after the
owner forgets the session's values.
After a read that waits 64 ms or more, the capture asks Windows for frames no
more often than the wait, never below the minimum, so a window whose values
hold still is copied into the frame pool about twice a second rather than every
time it repaints. A shorter wait keeps the minimum.

### Number text

The number check reads characters left to right, and `NumberText::push` in
`crates/sources/src/screen/digits.rs` keeps which part of a number it is in.

```mermaid
stateDiagram-v2
    [*] --> Empty
    Empty --> Sign: minus
    Empty --> Whole: digit
    Empty --> Lead: point
    Empty --> Empty: any other character
    Sign --> Whole: digit
    Sign --> Lead: point
    Sign --> Empty: any other character, the sign is dropped
    Lead --> Fraction: digit, read as 0 and the point
    Lead --> Ended: digit for a whole number, read as 0
    Lead --> Empty: any other character, the point is dropped
    Whole --> Whole: digit, or a comma between groups of three
    Whole --> Fraction: the first point
    Fraction --> Fraction: digit
    Whole --> Ended: any other character, or a point for a whole number
    Fraction --> Ended: any other character
    Ended --> Ended: anything
```

Before a digit, a character that does not fit starts the number over. After a
digit, it ends the number, and the rest of the region is ignored, so `12/50`
reads as 12 once `/` is learned. A character the value leaves out is "any
other character" whatever it is, a `-`, a `.`, or a `,` included
(`NumberText::push_text`), and a letter left out still counts as a letter
before a point. A read runs a second `NumberText` that takes each left-out
character as itself, and fails with `ReadError::LeftOut` when the two end
with different numbers. A `,` is skipped when it separates groups of
three digits before the point, so `1,234` reads as 1234. When the digits after
a `,` are not a group of three, as in `12,5`, the number ends at the `,` and
reads as 12. A `.` before any digit reads as `0.`, so `.5` reads as 0.5 (or 0 for
a whole number) and `-.5` as -0.5, unless a letter came before it, as in `Lv.5`. A value set to **Whole number only**
ends the number at its point, so `87.5%` reads as 87. A region with more than
24 characters (`MAX_CHARACTERS`) is a read error.

### Rule state

Each rule in an engine session (`crates/engine/src/lib.rs`) has a `RuleState`
of three fields: `armed`, `active`, and `last_fired`.

```mermaid
stateDiagram-v2
    [*] --> Armed
    Armed --> Fired: the condition holds and the cooldown passed
    Armed --> Held: the condition holds during the cooldown
    Held --> Fired: the cooldown ends while the condition still holds, sample or not
    Held --> Armed: the condition is false or unknown
    Fired --> Armed: the condition is false, and a restoring rule is released
    Fired --> Fired: the condition is unknown after a value or window stops reading
```

- **Fired** means `armed` is false. A rule that restores is also `active` until
  it is released.
- **Held** is not a field: it is a rule that is `armed`, whose condition holds
  on the values the session has, and whose cooldown from `last_fired` has not
  passed.
- In one frame, releases run before fires, so a restore never undoes a change
  another rule makes on the same value.
- A session that stops, because the application exited or its automations
  stop running, releases every active rule.
- The engine runs once after applying all changes in a frame, and at the end
  of a held rule's cooldown. A steady frame sends no changes, so
  `Session::next_due` gives the earliest time a held rule's cooldown ends.
  The owner's `Due` event rechecks after earlier events, and
  `Session::recheck` fires each held rule whose condition still holds.

### Action thread and restore journal

The action thread (`apps/runtime/src/workers/act.rs`) makes the media and audio
controls when it starts, then runs each job in order. Its loop is a `Worker`
whose `actions` field holds the restore journal (`Actions`) once the controls
are made, or the last error and a `Backoff` while they cannot be: a
`Retrying` from `crates/actions/src/backoff.rs`, which the Windows controls
also use for the media session manager.

```mermaid
stateDiagram-v2
    [*] --> Making
    Making --> Ready: the controls are made
    Making --> Missing: the controls cannot be made
    Missing --> Missing: a job during the wait, or making them fails again and the wait doubles
    Missing --> Ready: the wait ends or a job comes after it, and the controls are made
    Ready --> Ready: Run or Undo job, or a pending restore is due
    Ready --> LastTry: the job channel closes
    LastTry --> [*]: each pending restore tried once more
    Missing --> [*]: the job channel closes
```

- **Missing.** A `Run` job logs that its actions did not run, and an `Undo` job
  has nothing to undo. When the wait ends, or the first job after it comes,
  the worker makes the controls again. The wait starts at 1 second and doubles
  after each failure, up to a minute. The log says when actions can run again.
- **Telling the owner.** `act::run` sends `ActionReport::CanRun` once when it
  starts, then `CanRun(false)` when the worker reaches **Missing** and
  `CanRun(true)` when it leaves it. A thread that the owner starts again
  after a panic thereby replaces what the old one said. The owner takes it
  that actions can run until the first report, keeps the last report in the
  model's `actions_can_run`, and the tray shows it.
- **Ready.** After each job, the worker retries the pending restores: every
  volume restore, and each media restore whose wait is over. While any
  restore is pending, it waits for the next job only until
  `Actions::next_retry`, when the journal says the next one is due.
- **LastTry.** `last_try` tries every pending restore once, due or not, and
  forgets them.

The journal in `crates/actions/src/journal.rs` holds one entry per change that
a restoring rule made, in the order they were made. For each target, such as
one audio session's volume, the entries form a stack:

- **Perform, restoring.** A pause holds every target media session, even
  one that another rule already paused while other sessions still play.
  The change is pushed with the state before it. If a
  restore of that target is pending, the change takes it over, so its own
  release puts back the state from before the first change.
- **Perform, not restoring.** Every entry for that target is removed, so no
  release undoes the permanent change. A pending restore of that target is
  dropped too.
- **Perform, leaving the journal untouched.** A [run once](#run-once) records
  nothing and removes nothing (`Keeps::Untouched`), because no release
  follows it. An entry or a pending restore of the same target stays, so the
  rule that made it still puts back the state from before its own change.
- **Release.** The rule's entries are taken newest first. If a later entry on
  the same target exists, it inherits the older state. Otherwise the change is
  undone. A pending restore of the same target came from a newer rule, so the
  undo takes it in and puts back the older state. Each entry leaves the
  journal before its undo runs.
- **Failed undo.** The change moves to `pending` instead of being dropped. A
  volume restore is tried again until it works, and is dropped only once its
  audio session is gone. It is tried after each later job, and is due again
  10 seconds after each failed try (`VOLUME_RETRY`). A failed media restore
  gets one more try 2 seconds after the player reports the failure
  (`MEDIA_RETRY`).

The journal and pending restores release their COM session keys before the
controls leave their COM apartment. The journal lives only in memory, so a
forced end, a crash, or an end-of-session wait that runs out loses what it
had not undone.

#### Open problems

- [Pending action backlog](https://github.com/TheLunchTrae/appy-tappy/issues/492):
  slow actions can accumulate unbounded work, including runs whose sessions
  ended. Disabling and quitting can wait behind that work.

### Opener

The Windows controls open a program, file, or link on a thread of its own and
wait at most 2 seconds for the shell to answer. `OneOpen` in
`crates/actions/src/controls.rs` holds which open may still be running.

- **Idle.** No open is waiting. An open starts; one that answers in time, or
  whose thread stops, is joined and leaves the opener idle.
- **Waiting.** An open timed out, and its thread may still wait on the shell.
  Each new open is skipped with a `WouldBlock` error, which the action logs.
  The first open after that thread finishes joins it and starts, so a target
  that never answers leaves one waiting thread rather than one for each try.

### Tray thread

The tray thread (`crates/platform/src/win/tray.rs`) runs a message loop. Its
state is whether the menu is open, and whether the window's procedure is
holding the end of the session.

```mermaid
stateDiagram-v2
    [*] --> Shown
    Shown --> MenuOpen: right-click or the keyboard
    MenuOpen --> Shown: a pick or a dismiss, then the icon is refreshed
    Shown --> Shown: a close request is sent to the owner
    MenuOpen --> MenuOpen: a close request is sent to the owner
    Shown --> Holding: the session ends, CloseRequested is sent
    MenuOpen --> Holding: the session ends, CloseRequested is sent
    Holding --> [*]: stop, after the owner ran the undo
    Holding --> Shown: 10 seconds pass, and Windows may end the runtime
    Holding --> MenuOpen: 10 seconds pass with the menu open
    Shown --> [*]: stop
    MenuOpen --> [*]: stop closes the menu first
```

The window's procedure sends a close request and the end of the session to
the owner itself. Windows's menu loop drops what is posted to the tray loop
while the menu is open, but it still calls the procedure, so neither is lost.
[Tray](Architecture.md#tray) explains the posts.

- **Holding.** Windows asks first whether the session may end
  (`WM_QUERYENDSESSION`). The procedure gives a shutdown block reason and
  agrees. When the session really ends (`WM_ENDSESSION`), the procedure does
  not return until `Tray::stop` drops the sender it waits on, or 10 seconds
  (`END_SESSION_WAIT`) pass. Then it takes the reason back, as it also does
  when Windows calls the end off. If the wait runs out, the tray goes on as it
  was, and Windows may end the runtime. A critical shutdown, or a user who
  ends the session anyway, can also end the runtime before the wait is over.
- With no tray window, nothing hears the end of the session, and Windows ends
  the runtime without an undo.

### Reload watch

The reload watch waits on the auto-reset named event `Local\AppyTappy.Reload`
and sends `Reload` each time the setup app sets it. Several saves before the
reload watch wakes become one reload. `read_saved` in
`apps/runtime/src/owner.rs` reads the files that the reload names, and
`Reloads::reloaded` in `apps/runtime/src/owner/reload.rs` decides what the
read means, reading only the tray's last state, and only when the first
settings say to remember it: the log lines, and the orders from
`Model::reload`, which takes the settings' read interval first, so the
readers that a new plan starts read at it, then the plan, then starts over
the readers the plan kept running at the old interval, so no reader starts
twice. The owner then writes the lines, starts, keeps, or stops the trace as
[Runtime trace](#runtime-trace) describes, and sends detection the new
watchlist when the plan read. Last, the trace writer gets each running
session's newest plan, for its names. When either read fails, such as while
another program holds a file, the owner keeps what it has (the plan, or the
settings, or the defaults when they never read) and reads the files that
failed again, and only those. Its state is `Reloads`: `retry`, an optional
`Retry` with a time and the tries left; `failing`, which files the try reads;
`had` and `had_settings`, whether each read has worked yet; and `picked`,
whether the user picked Enable or Disable from the tray in this run.

A plan that changes an application's executable pattern ends its process's
attachment in the model and in detection, as `lifecycle::keeps_process`
decides for both: the session stops, nothing starts on the old process, and
detection finds a process for the new pattern.

The first settings read that works, even on a retry late in the run, applies
the remembered state when `rememberEnabled` is on: automations become enabled
or disabled as the tray last left them, as `enabled.txt` keeps it. That read
applies nothing once the user picked from the tray in this run, so it never
reverses a pick. Settings read after the first that worked apply no remembered
state either, whatever `rememberEnabled` says.

```mermaid
stateDiagram-v2
    [*] --> Current: the first read works and applies any remembered state
    [*] --> Retrying: the first read fails, so nothing runs, or the settings are the defaults
    Current --> Current: a save, and the read works
    Current --> Retrying: a save, and the read fails, so the plan keeps running
    Retrying --> Current: a save or a try reads; a pick beats remembered state
    Retrying --> Retrying: a try fails with tries left, or a save starts the tries over
    Retrying --> Waiting: the fifth try fails
    Waiting --> Current: a save, and the read works
    Waiting --> Retrying: a save, and the read fails
```

A try comes 2 seconds (`RETRY_WAIT`) after the read before it failed, and at
most 5 tries (`RETRIES`) follow one failed read. A try runs with the `Due`
that the owner wakes with at its time. One automation that
cannot run, such as one that breaks a rule after a hand edit, does not fail
the read: it is logged and left out of the plan.

### Run once

The setup app's **Run actions now** writes the automation's ID to
`run-once.txt` and sets the reload event
([Running once](Architecture.md#running-once)). The request is a file that is
there or not. After each read of the saved files in its loop, the owner takes
it (`RunOnceStore::take` in `crates/config/src/store.rs`) and answers it:
`run_once` and `answer_once` in `apps/runtime/src/owner.rs` decide, and
`Model::run_once` is the pure part, which reads the model and changes nothing
in it.

```mermaid
stateDiagram-v2
    [*] --> None
    None --> Waiting: the setup app writes the file and sets the reload event
    Waiting --> Waiting: the setup app asks again, and the newer request replaces the file
    Waiting --> None: the owner reloads, takes the file, and its actions run once
    Waiting --> None: the owner reloads, takes the file, and drops the request
    Waiting --> None: no runtime heard the event, so the setup app takes the file away
    Waiting --> None: a runtime starts and removes the file
    None --> None: a reload finds no file
```

- **Taking.** The owner renames the file to `run-once.txt.taken` in one step,
  reads that copy and removes it, whether or not it reads. A request that the
  setup app writes meanwhile is a new file, which the reload it comes with
  takes, so a take never removes a request it did not read, and none is taken
  twice. A copy that could not be removed is replaced by the next take.
- **Runs.** The owner sends the action thread one `Run` job for the
  automation, with the session's watched window, `Keeps::Untouched` and no
  cause. The rule's state, its cooldown and the session do not change, so the
  rule still fires when its condition becomes true. Nothing releases the run,
  and the journal stays as it is
  ([Action thread and restore journal](#action-thread-and-restore-journal)).
- **Dropped.** Each drop logs its reason and runs nothing:
  - The file cannot be renamed, read or removed, or is not text.
  - That read of the saved applications and automations failed
    (`Reloads::failing`), so the plan may be older than what the setup app
    checked. The [reload](#reload-watch) tries go on; the user asks again.
  - The model refuses (`Refused`): automations are disabled from the tray, or
    no running application has an automation with that ID, because the
    application is not running or the automation was deleted, is turned off
    or cannot run as saved. A file that names no automation ends here too.
- **Asked twice.** Two asks before the owner wakes leave one file, the newer,
  and one reload, which answers it. Two asks around a reload are two runs.
- **A runtime that is not there.** The reload event exists only while a
  runtime waits on it. The setup app's signal says when none does, and the
  setup app takes its file away.
- **Left over.** A file stays when the setup app cannot take it away, or when
  a runtime heard the event and ended before it took the file. The owner
  removes any file as it starts, before the reload event exists, so a request
  sent while it starts hears no runtime and the setup app takes it away. It
  takes a request only after a reload in its loop, so a file left over never
  runs with a later save.

The outcome goes to the log only. The request's path brings nothing back to
the setup app.

### Runtime trace

The owner's `Switch` in `apps/runtime/src/trace/switch.rs` holds the trace
that runs, if any: its number, its writer, the options it writes with, and
its end time. [Trace](Trace.md) describes what it records.

```mermaid
stateDiagram-v2
    [*] --> Off
    Off --> Recording: settings turn it on, with an end time to come or none
    Recording --> Recording: a new end time
    Recording --> Recording: other options, so a new trace starts in a new file
    Recording --> Off: settings turn it off, or its end time passed
    Recording --> Off: its time is up
    Recording --> Off: the writer cannot write
    Recording --> Off: the runtime quits
```

- **Starting.** Each start takes the next trace number, so a failure the old
  writer reports late (`TraceReport::Failed`) stops only the trace with its
  number. A trace whose writer cannot start, such as when the folder cannot be
  made, is logged and leaves the trace off.
- **A new trace.** Whenever the trace changes, `Crew::set_trace` sends the new
  handle to the action thread, detection, and each reader, and the owner
  starts later readers with it. A reader keeps its capture and its values,
  and hands the handle to its frame handler, which records to it from its
  next frame. Two handles are equal when they record the same categories of
  the same trace, so the same settings change nothing.
- **Names.** The writer retains each session's application, value, and
  automation labels for late rows. It does not retain compiled readers or
  decoded pictures after their session ends.
- **Its time is up.** The owner wakes at the end time (`wake`) and stops the
  trace. The settings still say `on`; the setup app shows the trace stopped,
  and turning it on again sets a new end time.
- **Stopping.** A stopped trace's writer writes what its buffer held and ends
  on its own time; the owner tells it to stop and never waits for it, and
  checks on it at its next settings read or wake (`Switch::reap`). Only
  quitting waits for every writer.
- **Writer failure.** The writer tells the owner why and ends, and the owner
  logs it and stops the trace. Each handle that sends to the writer after that
  turns itself off.
- **Quitting.** The trace stops after every other thread, so it holds what
  they did up to their end.

### Log rotation

`Log` in `crates/platform/src/log.rs` appends to `runtime.log`, and in the setup
app to `setup.log`. A line that would take it past 512 KiB (`LOG_LIMIT`) first
renames it to `runtime.old.log` (or `setup.old.log`) and opens a new file.
Rotating never fails a write (`rotate`).

```mermaid
stateDiagram-v2
    [*] --> Appending
    Appending --> Rotating: the next line passes 512 KiB
    Rotating --> Appending: renamed and reopened
    Rotating --> Overflowing: the rename fails, or the new file cannot open
    Overflowing --> Rotating: the next line
```

In **Overflowing** the line goes to the file the log has, past the limit, so
no line is lost. After a rename whose open failed, that file is
the `.old.log`. The next try finds no log to rename, so it only
opens one, and nothing is renamed twice. The new file replaces the old one
only once it opens.

## Setup app

### Pages and flows

The React side (`apps/setup/src/App.tsx`) has two pieces of state: `page`, the
tab shown, and `flow`, the value, reference, automation, or application being
made or edited. A flow covers the page while it is open. A flow can open
another flow for itself; it then waits under that one as its `opener` and
shows again when that one ends. `Flow` in `apps/setup/src/lib/flow.ts` names
the flows, and the transitions between them are pure functions there.

```mermaid
stateDiagram-v2
    [*] --> Page
    Page --> Open: New or Edit opens a flow with none waiting
    Page --> Open: Finish or Finish draft opens the draft's flow where it left off, with none waiting
    Open --> Open: the open flow opens another and waits under it
    Open --> Open: Discard or Cancel, with nothing unsaved in the open flow and a flow waiting, shows that flow as it was left
    Open --> Page: Discard or Cancel, with nothing unsaved in the open flow and none waiting
    Open --> Discarding: Discard or Cancel while the open flow holds unsaved work
    Discarding --> Open: Stay
    Discarding --> Open: Discard, or Save as draft once the draft is saved, with a flow waiting, which shows again as it was left
    Discarding --> Page: Discard, or Save as draft once the draft is saved, with none waiting
    Discarding --> Discarding: the draft save fails, the question shows why
    Open --> Saving: Save
    Saving --> Open: the save fails, the flow shows why
    Saving --> Open: saved with a flow waiting, which shows again with what was made
    Saving --> Page: saved with none waiting, the page that lists it opens
    Saving --> Open: a reference made for a value's draft is saved, that draft opens on its check with it picked
    Open --> SavingDraft: Next: make a reference in a new value opened from its page
    SavingDraft --> Open: the reference's draft and the value's are saved, the reference flow opens on the first
    Saving --> Saving: the tabs, Cancel, Leave, and closing the window wait until the save ends
    Open --> SavingDraft: Save as draft in the open flow
    SavingDraft --> Open: the draft save fails, the flow shows why
    SavingDraft --> Open: saved with a flow waiting, which shows again as it was left
    SavingDraft --> Page: saved with none waiting, the page that lists the draft opens
    Open --> DeletingDraft: Delete draft, confirmed, in a flow that finishes a draft
    DeletingDraft --> Page: the draft is deleted, the page that lists it opens
    DeletingDraft --> Open: the delete fails, the flow shows why
    Open --> Page: a tab is pressed and no flow holds unsaved work
    Open --> Asking: a tab is pressed, or the window is closed, and the open flow or a waiting one holds unsaved work
    Asking --> Page: Leave drops every flow, or closes the window when that was asked
    Asking --> Open: Stay
    Asking --> KeepingHere: Save as draft, and the open flow holds work a draft keeps
    Asking --> KeepingUnder: Save as draft, and only an automation that waits holds work
    KeepingHere --> KeepingUnder: the open flow's draft is saved, and an automation waits with work
    KeepingHere --> Page: the open flow's draft is saved and nothing waits with work, the asked page opens or the window closes
    KeepingHere --> Asking: the save fails, the question shows why
    KeepingUnder --> Page: the automation's draft is saved, the asked page opens or the window closes
    KeepingUnder --> Asking: the save fails, the question shows why
```

**Open** is one flow on screen with up to two waiting under it. The types
allow only these stacks, the flow on screen last; a fix or an edit of a saved
value is a value flow that no automation opens, and a flow that finishes a
draft opens from its page with none waiting:

| Stack                            | How it comes about                                                                             |
| -------------------------------- | ---------------------------------------------------------------------------------------------- |
| automation                       | **New automation** or **Edit**                                                                 |
| automation, application          | **Add application** in the automation editor                                                   |
| automation, value                | **New value** in the automation editor                                                         |
| automation, value, application   | **Add application** or **Change how it's found** in that value's [picker](#picker)             |
| value, application               | **Add application** or **Change how it's found** in the picker of a value from the Values page |
| reference, application           | The same in a reference's picker                                                               |
| value, reference, or application | **New** or **Edit** on its own page, with none waiting                                         |

- **Opening.** `valueFor` and `applicationFor` make the flow to open, with
  its opener in it. The opener keeps the application it showed chosen, so it
  shows again as the user left it. The automation editor also hands over its
  draft (`waiting`), because the opener unmounts while the other flow shows.
  The value and reference flows open the application flow only from their
  picker, before a capture holds anything, so they wait with nothing but that
  application.
- **Save and Cancel.** `afterFlow` decides what follows a flow that ended. A
  save shows the opener with what the save answered: the application's ID to
  a value or reference flow, whose picker starts with it, and the
  application's ID with the value's ID from `save_value` to the automation
  flow, with the number of the newest read of the saved lists started before
  the save was heard. **Cancel** shows the opener as it was left. With none waiting, a save
  opens the page that lists what was saved and **Cancel** the page under the
  flow. **Next: make a reference** saves a reference's draft and the new
  value's draft beside it (`saveBeside`, which deletes the reference's draft
  again when the value's fails), then opens the reference flow on that draft
  with the value's draft as `forValue`. That flow's save opens the value flow
  on the value's draft, on **Characters** with the saved reference picked
  (`finishedWith`), whatever the reference has learned so far, so the check
  shows what it still can't read; its draft and **Cancel** end as any
  reference flow's, and the value stays a draft. Whether **New reference** is
  picked is the Characters step's own state (`newReference` in `Capture`): it
  starts unpicked when the capture mounts and clears when a saved reference
  is picked.
- **Tab.** What leaving loses is what the open flow reports
  (`apps/setup/src/lib/unsaved.ts`) together with the draft of an automation
  that waits (`heldInAll`). A fix and an edit start from the screenshot the
  capture takes when they open, so that screenshot is not unsaved work, and a
  flow that finishes a draft starts from what the draft kept (`startOf` for
  an automation), so an unchanged draft is not unsaved work either. With
  nothing unsaved the tab's page opens. With unsaved work the question asks
  first, and `leaveQuestion` names what the open flow loses, the automation's
  unsaved changes, and what **Save as draft** keeps of them. **Leave** drops
  every flow, and **Stay** keeps the stack as it is. While a save runs, the
  tabs and the question's answers wait. Closing the window asks the same
  question (`onCloseRequested` in `App.tsx`), and **Leave** then closes it.
  A close while a save runs, including the drafts that **Save as draft** in
  the question saves, waits for it (`onClose` in `unsaved.ts`, `closeWaits`
  in `App.tsx`): the window then closes, or asks when a flow still holds
  unsaved work. The question shows in a modal dialog.
- **Discard and Cancel.** They end the open flow alone, so they ask only when
  the open flow reports unsaved work: `discardQuestion` names what it loses
  and offers **Save as draft**, which saves the open flow's draft and ends it
  as its own **Save as draft** does. A flow that waits under it shows again
  as it was left.
- **A saved draft is what a flow holds, written down.** A flow's unsaved work
  and its draft are one thing: an automation's draft keeps the
  `AutomationSetup` its flow carries while it waits, the editor's draft and
  the application chosen, and a value, fix, or reference keeps its capture's
  setup with the screenshots ([Drafts](Setup-app.md#drafts)). Each open flow
  reports how to save its draft to `App.tsx` (`useDraft` in
  `apps/setup/src/lib/drafts.ts`). An edit of a saved value reports none: it
  is never a draft, and its question says so.
- **Save as draft in a flow.** The flow saves its draft and ends as
  `drafted`. `afterFlow` then shows the page that lists the draft, or, with a
  flow waiting, that flow as it was left with nothing handed to it: a value
  kept as a draft is not a saved value, so the automation that waits still
  has none to watch. Saving a draft counts as a save, so the tabs and the
  question's answers wait for it, and so does **Change window**.
- **Save as draft in the question.** Each flow of the stack that holds work
  becomes a draft of its own, and nothing links them: first the open flow's,
  when it reported work and can be a draft, then that of an automation that
  waits with changes (`draftUnder`), saved over the draft that automation
  finishes when it finishes one. The question offers the answer whenever one
  of the two would be kept, and its text names exactly those, so nothing a
  draft keeps is called lost for good. The automation's draft is finished
  later from the Automations page, without the value or application flow it
  had opened, and the value's from the Values page, where saving it no longer
  returns to the automation. `keepStep` is the transition: it takes the
  state (`Keeping`: idle, the open flow's draft saving, or the waiting
  automation's saving) and the press or a save's answer, and gives the state
  that follows with what `App.tsx` does next: send a save, show a failure, or
  leave. A draft save that fails returns to the question, which shows why,
  with the stack as it was. When the open flow's draft is saved, the flow
  comes to know it (`resumed`), so when the automation's save fails after it,
  a second try saves over that draft, and saving the flow's item later
  deletes it. The automation's draft is the last save, and its success
  leaves, so no automation flow shows again without knowing a draft that was
  written for it. While either save runs, the tabs and the question's answers
  wait and the open flow is inert, so nothing in it can end or save it. An
  answer for a flow that is no longer the open one, or for a save that is not
  the one under way, is dropped.
- **An application opened from a picker.** **Change how it's found** opens
  the application flow for the picker's flow (`applicationFor`). When the
  application has a draft of changes, the flow finishes that draft, and the
  button says **Finish draft**, as the Applications page does, so there is one
  way to change an application that has a draft.
- **Finishing a draft.** **Finish** or **Finish draft** opens the flow
  `resumedFlow` makes from the draft, on the saved item it changes when that
  is still saved. A flow that finishes a draft deletes the draft once its
  item is saved, and its **Delete draft** deletes it without saving the item
  and ends the flow as `drafted`. A draft that stays because the delete after
  a save failed shows on its page, where it can be finished and deleted. A
  saved automation, application, or reference with a draft of changes offers
  **Finish draft** in place of **Edit**, so the saved item and its draft
  never change apart. A value, fix, or reference flow that finishes a draft
  starts with the [picker](#picker) and
  brings the draft's screenshots back only after its window is picked, since
  picking a window clears the session's. **Change window** after that asks
  first, then starts the capture over without what the draft kept; a draft
  saved then still replaces the same draft, and leaving without one keeps it
  as it was.
- **A save that finishes after the user moved on.** `App.tsx` tells
  `afterFlow` whether the flow that saved is still the one open, by identity,
  and `afterFlow` changes nothing when it is not. The tabs and **Cancel** are
  disabled while a save runs, so this guards a save whose flow was replaced
  some other way.

- **Pictures.** Leaving a value or reference flow unmounts it and stops its
  capture, which clears its screenshots, recording, and found text, and
  **Change window**
  stops the capture too, before the picker shows, so nothing holds them
  while the user picks. A click picture taken for an automation's draft
  stays while the automation's flow is open or waits under a flow it opened,
  since the draft that names it waits with it. Once no automation flow is
  left, on a save, **Save as draft**, **Cancel**, or **Leave**, the window
  removes the click pictures that neither a saved automation nor a saved
  draft names (`holdsAutomation`,
  [Pictures kept](Setup-app.md#pictures-kept)). Deleting an automation's
  draft from the Automations page does the same, so its pictures go with it.
  A saved draft is the one thing that keeps pictures past its flow: its
  screenshots are copied into its folder when it is saved, and the capture's
  own still go when the flow closes.

No flow waits for the saved files to be read again before it closes. Each
save starts that read, and whatever shows next copes with lists that lack
what was just saved: a picker makes its own look, and the automation editor
waits for it, as the next section describes. A save that fails leaves its
flow open with the reason, and changes nothing that waits.

### What an automation watches

The **When** card of the automation editor
(`apps/setup/src/pages/AutomationEditor.tsx`) chooses the application, then
one of its values. Its state is the draft's watched value, the application
chosen before a value is picked, what a flow just handed over (`Handed` in
`apps/setup/src/lib/flow.ts`), and the saved applications and values as the
newest read of the pages' lists has them, with that read's number.
`watchStep` in `apps/setup/src/lib/watch.ts` names where those stand as one
`WatchStep`.

```mermaid
stateDiagram-v2
    [*] --> NoApplications: no saved application reads
    [*] --> Choosing: several are saved and none is chosen
    [*] --> Value: the only or chosen application has no value
    [*] --> Pick: it has values and none is picked
    [*] --> Ready: a saved automation's value is saved
    [*] --> Missing: a saved automation's application cannot be read
    [*] --> Arriving: a flow the editor opened saved an application or a value
    NoApplications --> [*]: Add application
    Choosing --> Value: an application without values is chosen
    Choosing --> Pick: an application with values is chosen
    Value --> [*]: New value
    Value --> Pick: another application, with values, is chosen
    Pick --> Value: another application, without values, is chosen
    Pick --> Ready: a value is picked
    Pick --> [*]: New value
    Ready --> Pick: another application is chosen
    Ready --> Value: another application, without values, is chosen
    Ready --> Missing: a read no longer lists the application
    Ready --> [*]: New value, Add application, or Save automation
    Missing --> Pick: another application is chosen, or a read lists the application again
    Missing --> Value: another application, without values, is chosen
    Missing --> [*]: Add application
    Arriving --> Value: the lists show the saved application
    Arriving --> Ready: the lists show the saved value, and the draft picks it
    Arriving --> Missing: a read newer than the save answers without the application
    Arriving --> Pick: a read newer than the save answers without the value, or another application is chosen
    Arriving --> Value: a read newer than the save answers without the value, and the application has none
    Arriving --> Arriving: a read fails, the card says why
    Arriving --> [*]: Add application
```

- **NoApplications**, **Choosing**, **Value**, and **Pick** say which step
  comes next, and **NoApplications** and **Value** make the flow that takes
  it the main button. **NoApplications** says so when applications are saved
  but none of their files reads. **Add application** is offered in every
  state, and **New value** in each that has an application the lists know.
- **Ready** has a value to compare, which the editor reads live.
- **Arriving** is exactly this: a flow handed something over, and no read of
  the saved lists that started after the hand-over has answered. `App.tsx`
  numbers the reads, the hand-over carries the number of the newest read
  started before it, and `watchStep` compares that with the number of the
  read the lists are from. Each save starts a read, and the lists are read
  again every three seconds while the editor is open, so a read that failed
  is tried again; meanwhile the card says why it failed. A value handed over
  takes the place of the draft's watched value at once (`returned`), so until
  it is picked the draft has no value: **Save automation** is off, and the
  foot of the editor says that what was saved is being read (`readiness`).
  When the lists show the value, the draft picks it (`arrived`) in the same
  render, with a comparison that suits it, and the card names it.
- A read newer than the hand-over that answers without what was handed over
  ends **Arriving**: nothing is on its way any more. A missing application
  is **Missing**. A missing value is **Pick**, or **Value** when the
  application has no other, and both say that the saved value is gone.
- **Missing** is a chosen application that the saved lists do not have with a
  readable file: the watched value's, one chosen by hand whose file broke
  since, or one a flow just saved. It says which, and the draft stays while
  the user chooses another application or adds it again.
- Every state can be left with the draft kept: by a choice in the card, or by
  **Add application**, which is offered in all of them.
- Opening **Add application** or **New value** ends the editor, and a new
  one opens when that flow ends, with the draft and what the flow saved, as
  [Pages and flows](#pages-and-flows) describes. Opening one while
  **Arriving** drops what the editor waited for. Nothing is lost by that,
  since the draft holds no value meanwhile: the saved value is in the list to
  pick once the editor shows again.

When the editor shows again after a flow it opened, the focus moves to the
control the step is taken with (`editorLanding` in
`apps/setup/src/lib/landing.ts`): **Add application**, the application list,
**New value**, the value list, or the comparison once a value is picked.
While **Arriving** it waits for the step to be known. It lands only while
nothing holds the focus, and it is dropped for good once the user puts the
focus anywhere themselves, such as in **Name** while the lists are read, so
it never takes the focus from what they are doing (`settle`). The card's
guide is a status region that stays mounted and describes those controls, so
a screen reader hears the step, that what was saved is being read, and the
value once it is picked. The [picker](#picker) does the same when it shows
after another flow (`pickerLanding`), by the same rule: the focus moves to
**Capture this window** once there is a window, and otherwise to the way
forward.

### Picker

The first step of a flow that makes a value or a reference, or finishes a
draft of one, (`apps/setup/src/components/Picker.tsx`) chooses the
application and finds the window to capture. A flow that changes a saved
value or reference has no such step: its editor makes the
[window search](#window-search). Its state is the chosen application, the window picked
among several, the capture it asked for (`Start`), and the newest look at the
saved applications and the open windows (`Look`, from
`apps/setup/src/lib/useAppWindows.ts`). `pickerStep` in
`apps/setup/src/lib/picker.ts` names where those stand as one `PickerStep`.

```mermaid
stateDiagram-v2
    [*] --> Looking: the picker opens and the first look starts
    Looking --> NoApplications: the look finds no saved application
    Looking --> Choosing: it finds several, and none is chosen
    Looking --> Missing: the chosen application is not among them
    Looking --> One: the chosen application, or the only one, has one window that fits best
    Looking --> Several: it has several that fit equally well
    Looking --> None: it has no window to capture
    Looking --> LookFailed: the look fails
    LookFailed --> Looking: Refresh, before any look answered
    LookFailed --> Resolving: Refresh, after one answered
    NoApplications --> [*]: Add application
    Choosing --> [*]: Add application
    Choosing --> Resolving: an application is chosen
    Missing --> Missing: Refresh, until the look answers
    Missing --> Resolving: the look finds the application again, or another application is chosen
    Missing --> LookFailed: the look fails
    Resolving --> One: the look finds one window that fits best
    Resolving --> Several: the look finds several that fit equally well
    Resolving --> None: the look finds no window to capture
    Resolving --> LookFailed: the look fails
    Resolving --> Missing: the look no longer finds the application
    One --> Resolving: Refresh, or another application is chosen
    Several --> Resolving: Refresh, or another application is chosen
    None --> Resolving: Refresh, or another application is chosen
    Several --> Several: a window is picked
    Several --> [*]: Change how it's found
    None --> [*]: Change how it's found
    One --> Starting: Capture this window
    Several --> Starting: Capture this window, with a window picked
    Starting --> [*]: the capture starts, and the flow moves on with the application and the window
    Starting --> One: the capture is refused, the picker shows why
    Starting --> Several: the capture is refused, the picker shows why
```

- A look is one `list_app_windows` command, so its applications, windows,
  and fits come from one listing of the desktop. One starts when the picker
  opens and on **Refresh**. An answer is dropped once another look replaced
  it. What the last look that answered found stays on show while the next
  one is made.
- **Looking** is before any look answered: not even the applications are
  known.
- **LookFailed** is a look that could not read the saved applications or list
  the windows. It shows the reason, whatever application is chosen, and
  **Refresh** looks again.
- **NoApplications** and **Choosing** show the list of saved applications
  with **Add application** in it. With one saved application there is no
  choice, and the picker resolves that one. A flow that finishes the draft
  of a fix or of a reference's changes has its application already, so it
  shows no list and never reaches them.
- **Missing** is a chosen application that the look does not find: the flow's
  own, one handed over by the application flow, or the last choice. The
  picker says so instead of asking for a choice as if none had been made.
  **Refresh** keeps it until the new look answers, since the last answer
  still lacks the application, and leaves it only if that look finds the
  application again. Choosing another application or **Add application**
  leaves it too; a flow with its own application has neither, so apart from
  such a look only **Cancel** leaves it.
- **Resolving** resolves the chosen application's window: at once from a
  look that has answered, and otherwise when the look under way answers.
  While a look is under way after one answered, a picker with no application
  chosen stays in **Choosing** or **NoApplications**.
- **One** has the window to capture. **Several** has one once the user picks
  it among the windows that fit equally well; a look that no longer lists the
  picked window leaves none picked. Both say when the windows are only the
  application's fallback.
- **None** is no window to capture: nothing fits, or a session reads a window
  the list of open windows leaves out, such as one with no title. Only
  **Refresh**, another application, or **Change how it's found** leaves it.
- **Starting** disables every control but **Cancel** until `pick_window`
  answers. A refusal, such as a window that closed since the look, shows in
  the step it came from, and the next choice or look clears it.
- **Add application** and **Change how it's found** end the picker: the
  application flow opens for the picker's flow, and a new picker opens when
  it ends, as [Pages and flows](#pages-and-flows) describes. **Change window**
  in the capture opens a new picker with the same application, and with the
  same window picked when several fit.

### Window search

**Fix at this size** and **Edit** on a value, and **Edit** on a reference
that has no draft, open the capture screen at once
(`SavedCapture` in `apps/setup/src/pages/CaptureFlow.tsx`), which gets its
window while it shows. Its state is the newest look at the saved
applications and the open windows, as the [picker](#picker) makes them and
resolved by `pickerStep` for the flow's application, and the capture it
asked for, a `WindowCapture`. `searchStep` in
`apps/setup/src/lib/windowSearch.ts` is the capture's transition, and
`windowAbsence` names what the stage shows in place of the window.

```mermaid
stateDiagram-v2
    [*] --> None: the editor opens and the first look starts
    None --> Starting: a look finds one window that fits best
    None --> Starting: the user picks one of several that fit equally well
    Starting --> Running: pick_window answers
    Starting --> Refused: pick_window fails
    Refused --> None: Refresh
    Refused --> Starting: the user picks one of several
    Running --> None: Change window, which stops the capture and looks again
    Running --> None: the window closes, and a new look starts
```

- **None** shows a panel on the stage in place of the window
  (`components/capture/WindowAbsent.tsx`) that says where the look stands:
  under way, the application isn't open, several windows fit and are listed
  to pick from, the look failed, or the application can't be read anymore.
  **Refresh** makes a new look, and each look that finds exactly one window
  starts its capture, so nothing else is pressed. Where the window cannot be
  told from the application's match, the panel offers
  **Change how it's found**, which opens the application flow as the picker
  does; it is off while the editor holds unsaved work, which leaving would
  drop.
- **Starting** sends one `pick_window`, through the screens' one line of
  picks ([Capture slot](#capture-slot)). The pick continues the capture the
  editor still holds, which is one whose window closed, so the owner keeps
  the session's screenshots, recording, and found text under the new
  capture (`Owner::pick_again`). **Refresh** and the listed windows wait for
  its answer. An answer that arrives while no capture is starting is
  dropped.
- **Refused** shows why, such as a window that closed since the look. A look
  does not start the capture again by itself, so a window that cannot be
  captured is not asked for over and over: **Refresh** returns to **None**
  with a new look, and picking a listed window starts that one.
- **Running** shows the live window, and the look is not consulted again.
  When the window was taken only as the fallback, the editor says so above
  the stage and offers **Change how it's found** there. **Change window**
  stops the capture and opens a new editor on a new look, after asking
  about unsaved work.
- **The window closes.** Three signs ask the owner whether the capture
  slot is **Ended** (`capture_ended`): each failure of the live view, a
  screenshot that is refused, and a recording that stops with a problem or
  cannot start (`showsNewCloseSign`), so a close is noticed while a
  screenshot shows too. `endedAsks` sends one ask at a time and at most one
  a second, since a live view that fails without ending fails with every
  frame. A sign that arrives during an ask or inside that second is kept:
  one ask follows when the second is over. When the slot is ended, the capture returns to **None** and a new
  look starts, so the panel shows again with **Refresh**, in place of
  whatever screenshot showed, and the window is captured again once a look
  finds it. The editor is the same one: its draft, its
  screenshots, and what it recorded stay, and the screenshots still show
  while the panel takes the live window's place. The end carries the
  window's handle, and `searchStep` drops one for another window than the
  capture that runs, such as an answer that arrives after **Change window**
  captured another. A failure that does not end the capture changes
  nothing here: the stage shows it until a good frame.
- When the editor shows again after **Change how it's found**, the focus
  lands on the way forward (`windowLanding`): the first listed window,
  **Change how it's found**, or **Refresh**, and **Take screenshot** once
  the window is captured. It waits while a look or a capture's start is
  under way.
- While the capture is not **Running**, the editor works on everything that
  needs no window. **Take screenshot**, recording, and bar detection are
  off with the reason, the screenshot shortcut is not registered, the
  strip's first tile reads **No window**, and the live reading says why it
  reads nothing. A value's trial tried then is judged against the saved
  files but not kept to read with (`Owner::go_live`), so it is tried again
  once the capture runs. A saved reference with no box and no recording
  saves its name with its samples
  as they are but for the ones left out (`save_reference_settings`), which
  needs no screenshot;
  teaching it more needs a box on a screenshot.

### Click target tries

The click target screen (`apps/setup/src/components/ClickTarget.tsx`) tries a
target with **Find it now** and **Click it now**. `Try` in
`apps/setup/src/lib/clickTry.ts` names the states, and `tryStep` there is the
transition.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Finding: Find it now
    Idle --> Clicking: Click it now
    Answered --> Finding: Find it now
    Answered --> Clicking: Click it now
    Failed --> Finding: Find it now
    Failed --> Clicking: Click it now
    Finding --> Answered: where the click would land
    Finding --> Failed: why it lands nowhere
    Clicking --> Answered: the click was sent, and to which window
    Clicking --> Failed: why it was not sent
    Finding --> Idle: the target changes
    Answered --> Idle: the target changes
    Failed --> Idle: the target changes
```

- **Finding** and **Clicking.** The try starts with the press and keeps its
  attempt number. A drawn picture is kept first, then the owner thread is
  asked, and the screen's buttons wait meanwhile. Every way the try can end
  answers it, a target that is not set up included, so none stays under way.
  Both commands end by themselves. The owner waits at most a second for a
  picture's frame. For a click sent to the window it then waits at most half
  a second for the windows' answers to where the place is on them, and for a
  click with the cursor about a tenth of a second while the buttons are held.
- **Clicking locks the target.** A click that is being sent is a real click,
  so from the press until its answer the button, **How to click**, where it
  clicks, and the application cannot change. A click that was sent therefore
  always shows its answer. `tryStep` also keeps **Clicking** through a change
  that reaches it all the same.
- **Answered.** **Find it now** answers where the click would land, which the
  live view marks. **Click it now** answers that the click was sent and names
  the window. When that is another window than the one the screen shows, the
  screen offers **Look again**.
- **Failed.** The screen shows why, such as a picture that is not found or a
  window that refused the click. The next try or a change of the target
  leaves the state.
- **The target changes.** A change of where the click lands goes back to
  **Idle** from every state but **Clicking**. A change of the button or of
  **How to click** does too, except that it keeps where **Find it now** said
  the click would land, since neither moves that place.
- **A late answer.** The settings stay enabled while **Find it now** looks,
  which clicks nothing. An answer whose attempt number is not that of the
  try under way is dropped, so where an earlier target would land never
  shows for the target as it is set up now.

### Run actions now

The automation editor's **Run actions now** asks the runtime to run the saved
automation's actions once (`apps/setup/src/pages/AutomationEditor.tsx`).
`RunAsk` in `apps/setup/src/lib/runNow.ts` names the states of an ask,
`runStep` there is the transition, and `runNowView` decides whether the button
can be pressed and what the note under it says.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Asking: Run actions now
    Asked --> Asking: Run actions now
    Failed --> Asking: Run actions now
    Asking --> Asked: the runtime heard the request
    Asking --> Failed: why nothing was asked
```

- **When the button can be pressed.** Only while the editor shows the
  automation as it is saved, the automation is turned on, the
  [runtime warning](#runtime-warning) is not **Stopped**, at least one action
  would run, and no ask or save is under way. Otherwise the button is disabled
  and the note says which of these holds, in that order. A key press and a
  click with the cursor run only while the watched application is in front,
  which it is not while the user presses the button, so an automation with
  only such actions has nothing to run (`frontOf`). A change in the editor is
  not saved first, because **Save automation** closes the editor.
- **Asking.** The button waits. The command ends by itself: the owner thread
  checks the saved automation, writes the request and sets the reload event,
  and waits for nothing from the runtime. One ask is under way at a time, so
  no number tells asks apart, and `runStep` ends only an ask that is under
  way.
- **Asked.** The runtime heard the request. Whether the actions ran is in its
  log, which the note names: [Run once](#run-once) lists why the runtime
  drops a request.
- **Failed.** The note warns why nothing was asked: the automation is no
  longer saved, is turned off or cannot run as saved, such as under the
  application's anti-cheat setting; the request cannot be written; or no
  runtime heard it, which the setup app learns here even while the
  [runtime warning](#runtime-warning) is **Unknown** or still says **Runs**.
  The next press leaves the state.
- **Leaving the editor.** The state lives in the editor, so closing it
  forgets the ask. The request goes on to the runtime all the same.

### Update notice

The update notice at the end of the tabs (`apps/setup/src/lib/update.ts`,
drawn by `apps/setup/src/components/UpdateNotice.tsx`) offers a newer release.
It checks once, when the main window mounts, and shows nothing until a check
finds one. The owner thread keeps the downloaded installer until the install
takes it.

```mermaid
stateDiagram-v2
    [*] --> None
    None --> Offered: the check finds a newer release
    None --> [*]: the check finds none or fails
    Offered --> Downloading: Update or Try again
    Downloading --> Ready: the download and its signature check finish
    Downloading --> Offered: the check, the download, or its signature check fails, the notice shows why
    Ready --> Asking: Install
    Asking --> Ready: Not now, Escape, or work starts in a flow
    Asking --> Installing: Install
    Installing --> Offered: the installer does not start, the notice shows why
    Installing --> [*]: the installer starts and AppyTappy Setup exits
```

The download names the release it downloaded, so a release that came out
after the offer waits in **Ready** under its own version, and the question
names that version. A connection that sends nothing for 30 seconds fails the
check or the download. **Install** is disabled while a flow holds unsaved work
or saves, since the install closes AppyTappy Setup. Before the installer ends
the process, the owner saves where each panel is and stops the capture, as the
app's own end would. While the question to leave a flow has the nav's place,
the notice is hidden and keeps its state. An event that does not fit the
state, such as a late check during the download, changes nothing.

### Runtime warning

The Automations page and the automation editor warn while the runtime does
not run (`apps/setup/src/components/RuntimeWarning.tsx`). `App.tsx` holds
`runtime`, which the [list reads](#how-to-read-this-page) refresh with the
saved lists: on the `REFRESH_MS` timer while no screen holds the capture, and after
each save. The owner lists processes in its own Windows session
(`Owner::runtime_runs`), the check the Debug page shows too, which opens
nothing the runtime needs to start.

```mermaid
stateDiagram-v2
    [*] --> Unknown
    Unknown --> Runs: a read finds the runtime's program running
    Unknown --> Stopped: a read finds it not running
    Runs --> Stopped: a read finds it not running
    Stopped --> Runs: a read finds it running
    Runs --> Unknown: the check or the command fails
    Stopped --> Unknown: the check or the command fails
```

Only **Stopped** shows the warning, so a check that fails warns of nothing,
and the next read that works leaves **Unknown** (`runtimeAfter` in
`apps/setup/src/lib/runtime.ts`). The reload signal after a save does not
feed this state: the refresh that follows the save checks the processes
itself, and a runtime that missed the signal reads the saved files
when it starts.

### Application import

**Import** on the Applications page (`apps/setup/src/lib/sharing.ts`, drawn by
`apps/setup/src/components/ImportApp.tsx`) reads a
[shared file](Setup-app.md#sharing) and saves it as a new application. Its
dialog is modal, so the page under it waits. The owner thread keeps nothing
between the read and the import: the dialog holds the file's bytes and sends
them with both.

```mermaid
stateDiagram-v2
    [*] --> Closed
    Closed --> Reading: the user picks a file
    Closed --> Refused: the picked file is larger than an import reads
    Reading --> Asking: the file was read, the dialog shows what it holds
    Reading --> Refused: the file cannot be imported, the dialog shows why
    Asking --> Asking: the name or the anti-cheat class changes
    Asking --> Importing: Import
    Importing --> Closed: the application is saved and listed
    Importing --> Asking: the save fails, the dialog shows why
    Asking --> Closed: Cancel or Escape
    Refused --> Closed: Close or Escape
```

**Asking** starts on the name the read offers and on the file's anti-cheat
class, or on not set when the file says none (`classToConfirm`). **Reading**
and **Importing** are busy: Cancel, Escape, the name, and the class wait
until the answer comes, so no answer can arrive for a dialog that was closed
or changed. A failed read ends in **Refused**, which only closes, and picking
the file again reads it again. A failed save, such as for a name that is
taken, goes back to **Asking** with what the user entered and the reason, and
**Import** tries again. An event that does not fit the state, such as a late
read while the dialog asks, changes nothing.

The export dialog (`ExportApp.tsx`) and the debug bundle dialog
(`ExportBundle.tsx`) have no states beyond busy while the file is made and
saved. Each asks where to save first, then makes the file and writes it
(`saveZip`): the click lets the page open the picker for only about 5
seconds, and a slow build would otherwise never reach it. The picker makes
the file it picks, or empties one that was there, so the old content is gone
from the pick on. A file that fails to be made or written is removed: a
failure leaves no file there, not even the one the user picked to replace,
shows in the dialog, and **Save file** or **Save bundle** tries again. Closing
the picker makes nothing.

### Capture slot

The setup app's owner thread (`apps/setup/src-tauri/src/owner.rs`) has one
capture slot, `capture`, shared by the value preview and the automation
editor's watch. It is a `Capture` (`owner/capture.rs`), which names who has
the slot and holds everything that belongs to them, so starting one stops
the other and drops what it kept:

- `Idle`: nothing captures.
- `Picked`: the window the user picked, with its running capture, `latest`
  (the newest frame), `failure`, `screenshots`, `check`, `recording` (what
  the capture records, if anything: readings or looks), and `found` (the
  search of [Found text](#found-text), if any).
- `Watching`: the saved value the automation editor watches, with its
  capture, a `WatchCapture`: `Running`, or `Lost` with why it stopped.

In the diagram, Previewing, Failed, and Ended are `Picked`, and Watching and
WatchFailed are `Watching` with a capture that is `Running` and `Lost`.

```mermaid
stateDiagram-v2
    [*] --> Closed
    Closed --> Previewing: a window is picked
    Closed --> Watching: the automation editor watches a value
    Previewing --> Failed: the capture reports an error
    Failed --> Previewing: a good frame
    Previewing --> Ended: the window closes
    Failed --> Ended: the window closes
    Previewing --> Closed: stop
    Failed --> Closed: stop
    Ended --> Closed: stop
    Watching --> Closed: stop
    Previewing --> Previewing: another window is picked, which stops and starts again
    Failed --> Previewing: another window is picked
    Ended --> Previewing: another window is picked
    Ended --> Previewing: the window is picked again, which keeps the session
    Previewing --> Watching: the automation editor watches a value
    Watching --> Previewing: a window is picked
    Watching --> Watching: the window settles at another size, which starts the capture again at the value's region there
    Watching --> WatchFailed: the watch reports an error
    Watching --> WatchFailed: the capture cannot start again at the value's region there
    WatchFailed --> Closed: stop
    WatchFailed --> Watching: the editor watches again
    WatchFailed --> Previewing: a window is picked
```

- **Stop** closes the capture and leaves the slot `Idle`, so no frame,
  screenshot, recorded reading, or find outlives the capture, and the
  [ticket](#how-to-read-this-page) of the closed capture drops what it
  still sends. Saving a draft copies the screenshots to the draft's folder
  first, with which of them a recording of looks kept; a flow that finishes
  that draft puts them back into `screenshots` after its window is picked
  (`restore_draft_screenshots`), each under the index it had and with that
  mark, and changes no other field. With no window picked, it is refused.
  A screen that previews a window says that it holds the capture
  (`useCapture` in `apps/setup/src/lib/capture.ts`): a value or reference
  flow, and a click's target screen. The capture stops when that screen
  goes, on **Change window**, and when a click's target screen looks for
  its window again. The screen stops the capture it started, by the number
  its pick answered (`ownTicket` in `apps/setup/src/lib/ticket.ts`), and the
  owner drops the stop when another capture took that one's place
  (`Owner::stop_capture`): a stop sent as a screen goes can arrive after the
  next screen's pick or the automation editor's watch started. The owner
  takes what the page sends in no set order, so the screens' picks wait in
  one line (`screenCaptures`): each is sent once the picks before it
  answered, and a pick whose screen went by its turn is not sent. Otherwise
  a pick that a closed screen sent could take the slot after the next
  screen's, and the closed screen's stop of it would leave the next screen
  with no capture. A pick can name the capture it continues
  (`Owner::pick_again`): while the slot still holds that capture, the new
  one takes its place and the session's screenshots, check, recording, and
  found text stay, and when another capture took its place the pick starts
  a session like any other. The [window search](#window-search) picks this
  way after its window closed. While one holds it, the pages' lists are read only after
  a save.
- The automation editor's watch (`liveWatchStep` in
  `apps/setup/src/lib/liveWatch.ts`) holds the owner's watch number, the
  time before which it starts no new watch, and why its last reading was
  refused, if nothing was read since. A watch that reads **Lost**, or that
  cannot start, shows why and starts again a second later. The owner
  refuses to read a watch that another capture replaced: the editor then
  watches again at once and says nothing. When the watch that follows is
  refused too, with no reading between, the refusal is a failure: the
  editor shows it and tries again each second.
- The preview and the automation editor's watch each queue one frame.
  The capture thread waits for room while the owner is busy. Stopping the
  capture closes the frame receiver before joining the thread. A queued
  notification carries the capture ticket, so it reaches only its own stream.
- **Failed** sets `failure`, a `CaptureFailure`. Preview, live readings,
  and debug details report the error, a screenshot is refused, and a recording stops with the error as its
  problem. The next good frame clears it.
- **Ended** is a failure whose `ended` flag is set, for a `NotConnected`
  error: a closed window, a lost graphics device, or a capture panic. Frames
  after it are dropped, and a screenshot, a new recording, and **Record
  more** are refused with the failure's error. `capture_ended` answers
  whether the slot is in it, and each screen says its own way back: a new
  value's or reference's capture screen says to select **Change window**
  (`PickedCapture`), which drops an answer asked under an older
  [pick number](#how-to-read-this-page), and the [window search](#window-search) shows its
  panel. Only a stop or another pick leaves it.
- **WatchFailed** closes the capture and keeps the watch's error for the editor
  to show. Nothing starts the capture again, at any window size: the
  editor watches the value again.
- **Watching** keeps `reads`, the window size its capture reads the value at
  and where the value reads there, and each poll asks `FrameMeaning::of`
  what the newest frame means, as the runtime's frame handler does. A frame at that
  size is read. At another size the watch waits for the size to settle, as
  the runtime's reader does: frames show it, and no other, for `SETTLE`,
  250 ms. Until then the editor's poll answers that it waits for a reading.
  Each frame and each poll checks the wait against `Host::now`, so a window
  that stops drawing still settles at the next poll. Once the size settles,
  the watch places the value there with `SavedValue::at`, once. When the
  value reads there, `reads` is that size, and when its region there differs
  from the one copied, the capture starts again under the same watch number,
  so the editor's poll goes on. When the capture cannot start there, the
  watch shows why, like any other lost watch. A size at which the value does
  not read keeps the capture and `reads`, and is kept as `unread` until the
  value is placed at another size: the poll answers why while frames show
  that size, and reads again with the first frame that shows the capture's
  size.
- The screenshot shortcut is on while the capture view shows, except while the
  user is choosing a new shortcut. Choosing ends with a new shortcut, Esc, a
  second click, or when focus leaves **Change shortcut**. The capture screens
  share the shortcut registration queue. Leaving the view or starting to
  choose ends its key handler, then releases any registration that succeeded.
  The next screen registers only after that cleanup. A refused registration
  shows the shortcut error and leaves nothing to release. If releasing a
  shortcut fails, the next registration tries the release again before
  asking for its shortcut. The old handler stays inactive.

### Live check

The capture screen tries a trial on the live window (`useLiveCheck` in
`apps/setup/src/lib/useLiveCheck.ts`): the check being set up, with
`set_check`, a reference being taught, with `set_characters`, or a saved
value's edit, with `try_edit`, as [Value edit](#value-edit) describes. Each
way the owner reads the window with what it took, a value in its saved
form (`LiveCheck` in `owner/live.rs`), so they share this machine and its
one guard. Each read asks `FrameMeaning::of` what the newest frame means,
as the runtime's frame handler does, and the capture copies the whole
window, so it goes on at every size. A frame at the size the value is placed
at is read, or answers why the value is not read there. At another size
nothing is read until the size settles, as for the runtime's reader: frames
show it, and no other, for `SETTLE`, 250 ms, which each frame and each read
checks, so a window that stops drawing still settles. The owner then places
the value there with `SavedValue::at`, once. A value placed where it reads
stays placed there when it does not read at the settled size, which the
owner keeps as `unread`: a read answers why while frames show that size,
and reads again with the first frame of the size the value is placed at.
Settling at a size where the value reads places it there and forgets
`unread`. Each new trial places its value at the newest frame's size at
once, so an edit that the page tries again on a size change reads there
without waiting for the size to settle.
A capture failure makes both the live reading and its debug details answer
that failure, without reading the frame from before it. A good frame clears
the failure and readings resume; an ended capture stays failed until another
window is picked.

Its state is `state`, a `CheckState`; `reads`, the reading or the problem
shown, which is kept outside the capture screen's own state (`liveReads` in
`apps/setup/src/lib/liveCheck.ts`) so that a new reading renders only the
parts that show it, and a read that answers what shows already renders
nothing;
`preview`, what saving an edit would do; `tried`, the number of the newest
trial; and `inForce`, the number of the trial the owner reads with, or none.
Below, a check stands for any of the three.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Setting: the draft makes a check
    Setting --> Set: the owner took the check
    Setting --> Failed: the owner refused the check
    Set --> Set: a read answers
    Setting --> Setting: the check changes
    Set --> Setting: the check changes
    Failed --> Setting: the check changes
    Setting --> Idle: the draft no longer makes a check
    Set --> Idle: the draft no longer makes a check
    Failed --> Idle: the draft no longer makes a check
```

- **Idle.** The draft lacks something, and the box says what. Nothing is
  shown as read.
- **Setting** (`pending`). The check waits 250 ms for the draft to hold
  still, then goes to the owner. A check is the same check while what it
  sends is the same (`key` of `trialOf` in `useLiveCheck.ts`), so a change
  of the draft that sends nothing new, such as an empty box added or moved
  in the reference editor, changes no check. Each change of the check, and
  each time the same edit is tried again, as when the window's size changes,
  takes the next number, starts the wait again, and leaves no number in
  force, and the owner's answer for a check the draft has left is ignored.
  The box says it is trying the check. The last reading is kept, to show
  until the first read with the new check answers, and a problem is cleared.
- **Set.** The owner took the check, and its number is in force. The window
  is read every 120 ms with `read_value`, each read after the last answered.
  An answer replaces what the box shows: a reading, no reading while the
  window's size settles, why the frame cannot be read, or that the value is
  not read at the window's size now, such as
  `Can't read at 1280 × 720, the window's size now: …`. The check stays set
  through that answer, an edit's included, so frames of a size the value is
  read at answer a reading with no new trial.
- **Failed** (`error`). The owner refused the check, such as a label its
  reference cannot learn, and the box says why. The owner keeps the check it
  had, and nothing is read until the check changes. A change of the draft
  that sends the same check does not try it again: the owner judges what the
  check sends, the saved files, and the session's screenshots and
  recording, and such a change leaves them all as they were.
- A read notes the number in force when it is asked, and its answer is taken
  only while that number is still in force. So an answer under an older
  check is dropped, reading or problem, and so is one asked between a change
  of the check and the owner taking the new one, which the owner read with
  the check before (`afterRead`).

### Matching pixels preview

The capture screen's matching pixels preview
(`apps/setup/src/lib/matchPreview.ts`, run by `useMatchPreview.ts`) tints the
pixels of the screenshot shown that a color setting takes. Its state is on
the page only: which settings' switches are on, the request in flight and
its number, the newest request wanted since, the newest answer, and the
newest failure. The owner thread keeps nothing for it; each request is one
`match_pixels` command.

```mermaid
stateDiagram-v2
    state "In flight" as InFlight
    state "In flight, one queued" as Queued
    [*] --> Off
    Off --> Blocked: the switch is turned on with nothing to ask
    Off --> InFlight: the switch is turned on, which sends a request
    Blocked --> InFlight: what was missing arrives, which sends a request
    InFlight --> Idle: the request is answered or fails
    InFlight --> Queued: what to ask changes
    Queued --> Queued: what to ask changes again, which replaces the queued request
    Queued --> InFlight: the request in flight is answered or fails, which sends the queued one
    Queued --> InFlight: what to ask goes back to what the request in flight asks
    Idle --> InFlight: what to ask changes, which sends a request
    InFlight --> Blocked: what to ask goes missing
    Queued --> Blocked: what to ask goes missing
    Idle --> Blocked: what to ask goes missing
    Blocked --> Off: the switch is turned off, or its setting leaves the inspector
    InFlight --> Off: the switch is turned off, or its setting leaves the inspector
    Queued --> Off: the switch is turned off, or its setting leaves the inspector
    Idle --> Off: the switch is turned off, or its setting leaves the inspector
```

- **What to ask** (`plan`) is the screenshot shown, a rectangle of it, and the
  rule: a bar's or a color check's colors in the region.
- **In flight** awaits one request's answer. The transition (`step`) sends a
  request at once while none is awaited and gives it the next number. One
  request counts at a time, so the tint follows a dragged slider as fast as
  the owner answers, and a drag never piles requests up.
- **In flight, one queued** also remembers the newest request wanted since.
  A newer one replaces it, so a burst of changes sends the first and the
  last. The queued request goes out when the one in flight is answered or
  fails.
- **Idle** shows the last request's answer, or why it failed, such as a
  screenshot that is gone or a region that reaches past the window. A failure
  tints nothing, and the next change to what is asked leaves it.
- **Blocked** has nothing to ask and says why under the switch: the live view
  shows instead of a screenshot, a color is not picked, the region is not
  drawn, or an edited value's region belongs to screenshots of another size
  than the one shown. Like **Off**, it forgets the request in flight, the queued request,
  and the answer, so nothing more is sent and an answer still on its way is
  dropped. Neither waits for that request, so turning the switch on again
  sends a new one while the forgotten one may still be with the owner: two
  can be there then, and only the newer one's answer counts. The capture
  screen clears the preview when it closes.
- **Off** shows the plain screenshot in the same render that turns the switch
  off. Each setting has its own switch, which stays as the user left it
  until the capture screen closes: going back a step and returning, or
  changing the kind of check and changing it back, shows the tint again
  without another press. A setting whose fields are not in the inspector
  shows no tint.
- An answer counts only under the number of the request in flight
  (`step`). `previewDriver` gives each answer the number its own request was
  sent with, so an answer to a request sent before **Off** or **Blocked** is
  not taken for the answer to a later one.
- While a request is in flight, the tint of the last answer stays if it is
  for the same rectangle of the same screenshot (`tinted`), and its counts
  dim and say that they are updating (`awaited`). An answer for another
  screenshot or rectangle stops showing at once.

**Show selected pixels**, under **Color match**, has no requests of its own.
It is a switch that stays as the user left it until the capture screen
closes, and it tints the selection the capture screen last made on the
screenshot shown (`selectedPixels`). While the selection for a new color
match is awaited, the last one for the same steps stays, and its count says
that it is updating. When that selection cannot be made, nothing is awaited:
the tint goes, and the line under the switch says so beside the error.

### Recording

The picked window's `recording` field is `None` or one `Recorder`
(`apps/setup/src-tauri/src/recording.rs`): a recording of readings or
[a recording of looks](#recording-looks). The type holds one of them, so the
two never run together, and starting one replaces the other. Both hold a
`Lifecycle` (`recording/lifecycle.rs`), whose `stopped` field says whether it
still records, and whose `problem` says why it skips frames or why it stopped
by itself.

A start answers the recording's number, which **Record more** keeps, and the
component that started the recording stops it by that number, on **Stop**
and when it goes (`useRecorder` in `apps/setup/src/lib/useRecorder.ts`). The
owner drops a stop that carries another recording's number
(`Owner::stop_recording`), one of the
[stale-message guards](#how-to-read-this-page): a stop sent as one
component goes can arrive after the recording that took its place started,
as when the next flow's recording starts first. After a start the page reads the recording's state until a read
answers (`keepsReading` in `apps/setup/src/lib/useRecorder.ts`), so a
recording whose first read failed still shows with **Stop** and **Discard**,
and then reads it while it still changes. That first read's failure is a
failed read, as a poll's is, not a failed start: it shows until the next
read that answers clears it (`learn`).

A recording of readings keeps a reading for each shape a region shows, for
the user to review. A start and **Record more** each record the newest
frame of the window at once (`Owner::record_newest`): a window sends a frame
only when what it shows changes, so a recording started on a still screen
reads what that screen shows. Its `Sightings` hold `full`, which says why it takes no
more once a frame did not fit. A reading's picture is answered only for its
own recording's ticket, one of the
[stale-message guards](#how-to-read-this-page). The page asks for each
reading's picture once (`cropsToAsk` in `apps/setup/src/lib/review.ts`). An
ask that fails is taken back (`cropAskFailed`), and the reading is asked for
again a second later, up to `CROP_TRIES`, five asks in all, so a page whose
asks cannot reach the owner stops asking. A reading whose asks all failed,
or whose answer was none because its recording was replaced, stays without
a picture in review.

```mermaid
stateDiagram-v2
    [*] --> None
    None --> Recording: Record
    Recording --> Full: a frame shows more shapes or readings than fit
    Recording --> Stopped: Stop
    Recording --> Stopped: the capture fails, with the failure as its problem
    Full --> Stopped: Stop
    Full --> Stopped: the capture fails, with the failure as its problem
    Stopped --> Recording: Record more, with the same settings
    Stopped --> Full: Record more, when it was full
    Stopped --> Recording: Record with other settings starts a new recording
    Recording --> Ended: the window closes
    Full --> Ended: the window closes
    Stopped --> Ended: the window closes
    Recording --> None: Discard, Change window, a window is picked, or the flow closes
    Full --> None: Discard, Change window, a window is picked, or the flow closes
    Stopped --> None: Discard, Change window, a window is picked, or the flow closes
    Ended --> None: Discard, Change window, a window is picked, or the flow closes
```

- A recording looks in its region alone or over the whole window
  (`Looking`), chosen when it starts and kept for its life. Over the whole
  window it sends frames to the [window look](#window-look) and keeps or
  counts each run of text the answer holds as a place's crop is. A frame
  the recording is not placed at ([below](#where-a-recording-is-placed))
  clears the places the last look found and is not sent, whenever it
  arrives. Stopping forgets those places, and so does **Record more**, after
  a stop that a failure made.
- A recording of the whole window holds the sizes of text it looks for
  (`Sizes` in `recording/find.rs`): the height of the text its region shows
  on its screenshot, and the height of the text in each of the reference's
  boxes that differs from the ones held
  ([Recording](Setup-app.md#recording)). The set is never empty and only
  grows: a new recording measures them, and **Record more** measures the
  boxes again and adds the sizes of the ones drawn since
  (`Recording::look_for`). No event removes a size; **Discard** and a new
  recording start the set again. The sizes are in pixels of the window the
  region was drawn on. Each look carries them scaled to the window size the
  recording is placed at when its frame goes out. A kept reading holds the
  size its text was taken for, as it was drawn, and a shape that shows at
  two sizes is one shape, kept and counted once.
- Each frame the recording is placed at is cropped to the region as it lies
  at that size. A crop the reader cannot read sets the recording's `problem`
  and is skipped while it goes on recording. A crop with no ink is skipped
  and clears the problem, as does a crop that reads. A capture failure stops
  the recording, and its problem says why.
- A crop that shows a shape no kept reading has is kept and sent to the text
  reader, and so is the first crop to carry cleanly a shape that no kept
  reading carries so ([Recording](Setup-app.md#recording)). Any other crop
  is counted and not kept.
- **Full** is a recording that still records but takes no more. A frame with
  more new shapes than fit in `MAX_SHAPES`, or with one more different
  reading than `MAX_READINGS`, is not counted and makes it full
  (`Sightings::count`). Each frame still sets or clears the problem, but
  nothing is kept or counted, and its view says why in `full`. A full
  recording stays full when it stops and when **Record more** goes on with
  it: **Stop** and review what it found, or **Discard** it to start a new
  one.
- **Record more** needs the same region, window size, and
  choice of where to look, and clears the problem. The window size is that
  of the screenshot the region was drawn on, whatever size the window has
  since. The boxes may differ, since they only add sizes to look for, and so
  may the side the region stays at and the application's answer on its
  window's size, which **Record more** takes as they are
  (`Recording::resume`). The page sends the
  stopped recording's own choice of where to look, so only the others can
  differ. When any of them differs (`settingsDiffer`), **Use its
  settings** shows. A reference reads at a box, and the
  [Reference boxes](#reference-boxes) machine keeps the ID of the box each
  new recording starts at (`recorded`). **Use its settings**
  puts that box back where the recording read, first in the list
  ([Reference boxes](#reference-boxes)), on its own screenshot when that has
  the recording's size or else on the newest that has (`recordedPlace`). It
  never sets the draft's `region`.
- **Ended** is a stopped recording whose capture slot is **Ended**
  (`Recording::end`). Its problem says to change window, and **Record more**
  and a new **Record** are refused. Its readings stay for review, so a
  reference can still be saved from them.
- Starting a recording of looks replaces a recording of readings, as a
  discard would. The UI offers it only in the value flow.
- A value saves the window size of the screenshot its region was drawn on
  (`drawnOn` in the UI). A number value reads with one of the application's
  references, and saving a reference teaches it from its boxes and the
  recording. A save or a try with a box's screenshot, a recording, or a
  compared screenshot of another window size is refused, and the error names
  which one (`check_spec::drawn_size`).

Closing the reference editor stops its recording by ticket even before its
first state read answers. A start still pending at close stops its returned
ticket as soon as it answers. Pending state reads and failures are dropped,
and opening the editor again starts with no recording view. A stop awaiting
its final state becomes stale on close too, and does not open review.
`useRecorder` permits one start, stop, or discard at a time: repeated
**Record more** clicks never compete for the same recording ticket. Starting
and finishing each command invalidates outstanding state reads, including a
poll started while the command was pending, so it cannot overwrite the
command's final state.

#### Where a recording is placed

A recording of readings is drawn on a screenshot, so its region and the
sizes of text it looks for are in the pixels of one window size. It holds
`placed`, the window size it records at and where its region lies there, and
a `Settle` that says when frames have kept a new size. `Follows`
(`recording/follow.rs`) is the one rule for what the region and a text size
are at another window size. It asks the application's answer on how often
its window changes size: **Often** scales them as a saved value scales
([Window sizes](Screen-regions.md#window-sizes)), with the region staying at
the side it is nearest, and **Rarely** records only at the size the
region was drawn at. A recording of the region alone records the scaled
region's pixels, so the region must lie inside the window
(`Follows::region`). A recording of the whole window only looks near the
region, so there a region that scales outside the window is moved and cut
to lie inside it (`Follows::near`). A recording of looks does not follow
its window ([Recording looks](#recording-looks)).

A size settles on the frame that finds it kept for `SETTLE`, or, when the
window stops drawing at its new size and sends no such frame, when the page
next asks for the recording (`Owner::recording_state`, which calls
`Recording::settled`). The owner then records the newest frame, which shows
that size, once.

```mermaid
stateDiagram-v2
    [*] --> Placed: Record, placed at the size the region was drawn at
    Placed --> Settling: a frame of another window size
    Settling --> Placed: a frame of the size it is placed at, when the rule places it there
    Settling --> Unplaced: a frame of the size it is placed at, when the rule places it nowhere there
    Settling --> Settling: a frame of yet another size, which starts the wait again
    Settling --> Placed: a frame or the page's poll finds one size kept for SETTLE, and the rule places the recording there
    Settling --> Unplaced: a frame or the page's poll finds one size kept for SETTLE, and the rule places the recording nowhere
    Settling --> Placed: Record more, which forgets the size that had yet to settle
    Settling --> Unplaced: Record more, which forgets the size that had yet to settle
    Unplaced --> Settling: a frame of another window size
    Unplaced --> Placed: Record more, when the rule places the recording at that size as the user has it now
    Placed --> Unplaced: Record more, when the rule places the recording nowhere at that size
    Placed --> Unplaced: another example adds a text size, when the rule places the recording nowhere at that size
```

- **Placed** records each frame of its size: it crops the region as it lies
  there, or sends the frame to the [window look](#window-look) with the text
  sizes scaled to it. Each frame means what it means to every reader of a
  place on the window (`FrameMeaning`).
- **Settling** records nothing and changes no problem. A drag across many
  sizes stays here and records none of them. It clears the places the last
  look found and abandons a look that is out, since both are of the window
  as it was.
- **Unplaced** records nothing. The settle, **Record more**, or new text
  size that places it nowhere, and each frame of its size, sets the
  recording's `problem` to the reason (`follow::Unplaced`), so a window that
  draws no new frame still says why:
  - The recording does not follow the window to that size.
  - The scaled region reaches outside the window, for a recording of the
    region alone.
  - Scaling down made the text shorter than `MIN_TEXT_HEIGHT`, 5 pixels,
    too few rows to tell one character from another: one of the text sizes
    a recording of the whole window looks for, or the whole region of a
    recording of the region alone. Text the user drew that short is not
    refused at the size drawn or a larger one.

  The first two say to resize the window, and the last to make it larger.
  It leaves when frames keep a size the rule places the recording at, such
  as the size the region was drawn at.

- The recording stays what it was through all three: it still counts its
  time, and **Stop**, **Record more**, and **Discard** work as in
  **Placed**. A stopped recording takes no frames and is placed nowhere
  new, also when the page asks for it.
- **Record more** places the recording again at the size it is placed at,
  as the application's answer and the examples are by then, so an example
  that is too small at that size makes it **Unplaced**. It forgets a size
  that had yet to settle at the stop, since the window may have had any
  size since: the first frame after it starts the wait at whatever size the
  window has then.

### Region drag

The region surface (`apps/setup/src/components/RegionSurface.tsx`) draws,
moves, and resizes the region on a screenshot, on the capture screen and on the
click target screen. In the reference editor the region is the selected box,
and the surface outlines the screenshot's other boxes beside it. Its drag is a pure machine, `step` in
`apps/setup/src/lib/drag.ts`. The surface turns pointer events into the
machine's events and carries out the effects it answers with: capture the
pointer, free it, hand over a region, or hand over the snap tool's rough box.
A region is handed over with how the drag made it, `made`: `drawn` anew, or
`adjusted` by a move or a resize.
Every point is in the screenshot's own pixels, so the zoom and the size of the
window never reach the machine.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Drawing: press off the region, or with the snap tool
    Idle --> Moving: press inside the region with the box tool
    Idle --> Resizing: press on a corner's handle with the box tool
    Drawing --> Drawing: move, or the screenshot shifts under the pointer
    Moving --> Moving: move, or the screenshot shifts under the pointer
    Resizing --> Resizing: move, or the screenshot shifts under the pointer
    Drawing --> Idle: release, or a move with the button up, hands over the box drawn
    Moving --> Idle: release, or a move with the button up, hands over the moved region
    Resizing --> Idle: release, or a move with the button up, hands over the resized region
    Drawing --> Idle: cancel, lost or failed capture, or the surface changes
    Moving --> Idle: cancel, lost or failed capture, or the surface changes
    Resizing --> Idle: cancel, lost or failed capture, or the surface changes
```

- **Idle.** Only a press of the main button with the box or the snap tool
  starts a drag, and it captures the pointer. A click that picks a color or
  selects with the click tool never enters the machine.
- **Other boxes.** A press with the box tool on another box, away from the
  region and its corners, selects that box before the machine hears of the
  press, and the surface gives the machine that box as the region. The press
  therefore starts **Moving** that box, and a press away from every box
  starts **Drawing**.
- **Slop.** In every state, nothing changes until the pointer has traveled 3
  pixels of the view from the press. A click therefore draws, moves, and
  resizes nothing, so it leaves a region typed to the exact pixel as it is.
  Past the slop the drag follows the pointer's whole travel, also back to the
  press.
- **Drawing.** The box is the part of the screenshot between the press and the
  pointer. The press can be in the empty space around the screenshot, and a
  box that holds none of the screenshot is no box. With the box tool the box
  becomes the region. With the snap tool it is the rough box, and the region
  stays as it is.
- **Moving.** The region as it was at the press moves by the pointer's travel
  and stops at the screenshot's edges.
- **Resizing.** The pressed corner moves by the pointer's travel from where it
  was at the press, so a press that is off the corner's tip does not make it
  jump. The corner across from it stays where it was at the press, also after
  the dragged corner passes it. A drag that would leave no box keeps the last
  one.
- **Shift.** A scroll or a zoom moves the screenshot under a pointer that
  stays still, and no pointer event tells of it. The surface then says where
  on the screenshot the pointer is, and the drag follows as for a move.
- **Release** carries where the pointer was let go, which the last move may
  not have reached. The drag follows to there, ends, frees the pointer, and
  hands over what it made: the region, or the rough box. **Drawing** hands
  its region over as `drawn`, and **Moving** and **Resizing** as `adjusted`.
  The reference editor changes the selected box for an adjusted region and
  adds a box, which it selects, for a drawn one (`useBoxes` in
  `apps/setup/src/lib/useBoxes.ts`); every other surface takes either as the
  region. A drag that drew no box, or left the region where it was, hands
  over nothing.
- **A move with the main button up** ends the drag the same way, but with the
  box as it last was. No release event follows a button that comes up while
  another is held, and where it came up is not known.
- **Failures.** A drag is interrupted when the browser cancels the pointer,
  when the surface loses the pointer's capture, or when the surface changes:
  another screenshot or another size shows, the tool changes, or a click
  starts to pick a color. Each ends the drag in **Idle** with the pointer
  freed and hands over nothing. A capture that cannot be taken, because the
  pointer is gone already, ends the drag the same way with nothing to free:
  without it no release would reach the surface. Only letting go changes the
  region, so the region is as it was before the drag, and the next press
  starts a new one.
- A press of the pointer that already drags means its release never arrived:
  the old drag is dropped without handing anything over, and a new one
  starts. Events of any other pointer change nothing.
- Dragging on the view selects no text, and the view refuses the browser's own
  drag of a selection, which would cancel the pointer in the middle of a drag.

The zoom of the view (`apps/setup/src/components/ZoomView.tsx`) is one number
kept beside the machine: 1 shows the whole screenshot. It goes back to 1 when
the live view shows or a screenshot of another size does. It changes only the
size the screenshot shows at, so a drag goes on through a zoom or a scroll.
A drag with the right or the middle button pans instead (`panStart`,
`panMove`, and `panEnd` in `apps/setup/src/lib/zoom.ts`): the view holds that
pointer, so the surface never hears its press or its moves, and moves of any
other pointer change nothing. The pan ends when its pointer is let go,
cancelled, or loses the hold, and when a move comes with neither the right
nor the middle button down, which is how a button let go while another stays
down shows. A pan with the right button turns off the next context menu,
wherever it opens, until the next press.

### Draft screenshot pixels

The capture screen's screenshots (`apps/setup/src/lib/useScreenshots.ts`)
list a screenshot taken or recorded this session only once its thumbnail and
its own pixels arrive, so its tile is never blank. A screenshot that a draft
brings back is listed from the start, under the index the draft refers to
it by, and its tile (`Thumb`) has its own states:

```mermaid
stateDiagram-v2
    [*] --> Loading: the draft's screenshots come back
    Loading --> Loaded: its thumbnail and pixels arrive
    Loading --> Failed: either does not arrive, or the fetch fails
    Failed --> Loading: it is shown
    Loading --> [*]: the user removes it
    Loaded --> [*]: the user removes it
    Failed --> [*]: the user removes it
```

- **Loading** shows an empty tile. **Loaded** shows the thumbnail, and the
  screenshot can be drawn on. `loadEnded` is the pure transition out of
  **Loading**.
- **Failed** says **Not loaded. Select to load again.** in its tile, and the
  screenshots' error says why. Showing it, by selecting its tile or by any
  step that shows it, loads it again (`loadsAgain`). The hook remembers the
  screenshots it is loading, so showing one again before the strip shows it
  loading starts no second load, whose late failure could mark a loaded tile
  failed. It stays listed, so the draft's states, boxes, and region keep the
  screenshot they refer to.
- **Removed.** A screenshot the user removes leaves the list from any state.
  A load that ends for it afterward changes neither the list, the pixels
  kept, nor the error (`loadEnded`), as the
  [guard](#how-to-read-this-page) for removed screenshots says.

### Live draw

While the live view shows, the capture screen's first step, and a
reference's capture, lay a region surface over the live window, so the user
can drag where the value shows, or a reference's box, without taking a
screenshot first. The press takes the screenshot the region
goes on. For a value the box drawn replaces any region already placed, and
for a reference it adds a box. `liveDraw` in
`apps/setup/src/lib/liveDraw.ts` is the pure `(state, event)` transition,
and `useLiveDraw` there holds the state, numbers the presses, and takes the
screenshot.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Pressed: press, which starts taking a screenshot
    Pressed --> Pressed: the drag draws a box
    Pressed --> Pressed: release, while the screenshot is still being taken
    Pressed --> Pressed: the screenshot arrives or fails, before the release, and shows once it has arrived
    Pressed --> Idle: the release and the screenshot have both come, which places the region
```

- **Idle.** The live window plays. A press of the main button on the surface
  moves to **Pressed** with a new press number and asks for a screenshot,
  which is listed but not shown, so the live view stays under the drag.
- **Pressed.** The live view holds still (`frozen`). The state keeps the box
  the [region drag](#region-drag) hands over, in the pixels of the live
  frame, whether the pointer was let go, and the screenshot: being taken,
  arrived, or failed. A box that arrives after the release is ignored. A
  second press changes nothing. `liveShown` says what the stage shows of it:
  - A screenshot that arrives before the release shows in place of the frame
    held still, once its pixels are there, and the drag goes on over it. A
    failed one leaves the frame.
  - From the release until the screenshot arrives, the box drawn stays
    outlined, and the surface takes no new drag.
  - A live frame asked for before the press can arrive after it. Its size is
    not taken while the view holds still (`liveSizeAfter`), since the box is
    measured in the size held.
- **Placed.** Once the pointer is let go and the screenshot has arrived or
  failed, in either order, the machine returns to **Idle** and emits what the
  press placed: the screenshot and the box. The capture screen then shows the
  screenshot and puts the box on it, scaled from the live frame's size to
  the screenshot's (`scaleRect`).
- **A click, or a drag that drew no box,** places the screenshot with no box.
  The screenshot shows, and the user draws on it.
- **Failures.** A screenshot that cannot be taken, or whose pixels do not
  arrive, arrives as none; the strip never lists it. The
  machine still returns to **Idle** on the release, nothing is placed, and
  the screenshots' own error says why. A drag the region surface interrupts
  hands over no box. The surface reports the pointer as let go when it is
  released, when the browser cancels it, and when the surface loses its
  capture. If none of those reaches the surface, the press stays under way
  with the live view held, and the next release on the surface ends it.
- **Stale guard.** A screenshot carries the number of the press that took
  it. One that arrives for another press than the one under way is dropped,
  and so is one that arrives once its press already has a screenshot.

The surface shows only while the first step sets the value's place or a
reference is taught, the live view shows, no recording runs, neither review
nor the character check is open, and no color is being picked
(`liveDrawFrame` in `apps/setup/src/lib/liveDraw.ts`). The live frame is the
window shrunk to the stage's width, so its size alone doesn't tell the
window's. A placed region shows over it, scaled, while the frame is one of a
window of the size the region is drawn at (`regionOverFrame`), until a press.
The box goes on the screenshot its press takes, except that an edited saved
value's goes only on a screenshot of the window size it was drawn at
(`regionFromLiveBox`). A press that places nothing takes a screenshot like
**Take screenshot**, except that a region placed at another size stays where
it is and that screenshot is removed again. In a reference's capture the box
becomes a new box on that screenshot (`draw` in `useBoxes`), and its text
takes focus, unless the screenshot has another size than the one the
reference reads at, which places no box and keeps the screenshot.

### Value steps

The capture screen sets a value up in steps, one field `step` of
`CaptureSetup` (`apps/setup/src/lib/captureDraft.ts`): `where` and `how`.
`stepTabs` in `apps/setup/src/components/capture/Stepper.tsx` names them.

```mermaid
stateDiagram-v2
    [*] --> Where
    Where --> How: Next, or the step's tab
    How --> Where: Back, or the step's tab
```

- **Where** (**Where to read**) names the value, picks its check, and sets
  its place on one screenshot, by a [live draw](#live-draw) or on a
  screenshot the user takes. The strip lists only that screenshot, and
  entering the step shows it (`shownOnStep`), whichever screenshot a later
  step showed. A new screenshot becomes the one the place is on: the region
  moves onto it when it has the size the region is drawn at, and is cleared
  when it has another (`onPicture` in `apps/setup/src/lib/check.ts`). An edit
  keeps its saved region and drawing instead, so a resize loses no edit. While
  either size is unknown, such as a screenshot whose pixels did not arrive,
  the region stays as it is. This step records nothing.
- **How** is **Characters** for a number that is not a fix: it picks the
  characters the value needs and one of the application's saved references.
  It makes, edits, and records for no reference: a reference is set up only
  in a reference's own capture, from the References page. For every
  other value it is **How to read it**: the check's fields. Either way the
  step holds the reading on the live window and the save; a number's
  reading shows first, above its reference.
- A tab is ticked once its step has what it sets: a name and a region for
  **Where**, and a reference for **Characters**. No step blocks the next;
  the save button waits until the whole value can be saved.
- A draft keeps `step`, so finishing a draft opens on the step it was saved
  on.

### Reference boxes

A reference being taught learns from `Draft.boxes`
(`apps/setup/src/lib/boxes.ts`): each box has an ID no other box of the draft
has, the screenshot it is on, its region, and its text. A box added from a
find whose text nobody typed is also `guessed`: its text is the text
reader's guess until someone types it, by hand or with an answer of the
[character check](#character-check), and a retype clears the mark even when
it types the same text. `boxStep` there is the
pure `(state, event)` transition over the boxes and the ID of the selected
box, and `useBoxes` in `apps/setup/src/lib/useBoxes.ts` holds that ID and
sends each event to the draft's boxes.

```mermaid
stateDiagram-v2
    [*] --> NoneSelected
    NoneSelected --> Selected: draw a box, press a box, or select one in the list
    Selected --> Selected: select another box, or move, resize, or retype this one
    Selected --> NoneSelected: delete the selected box
    NoneSelected --> Selected: Use its settings puts the reading box back
    Selected --> Selected: Use its settings puts the reading box back
```

- **Selected.** The stage draws the selected box as the region surface's
  region while the screenshot shown is the one the box is on, and the other
  boxes there as outlines. Selecting a box in the list shows its screenshot.
  **Find more like it** samples the selected box.
- **A drag** on the screenshot shown hands over a region as drawn or
  adjusted ([Region drag](#region-drag)). A drawn one adds a box there and
  selects it, and focus moves to its text in the list. An adjusted one
  changes the selected box when that is on the screenshot shown, and no
  other box.
- **A selected box on another screenshot** than the one shown stays
  selected, but the stage has no region: a drag there adds a new box, an
  adjusted one too.
- **A new box's ID** is one past the highest ID among the boxes the event is
  applied to, so two events before a render each go on from the boxes the
  last one left, and a deleted box's ID is not used again while a higher one
  is in use.
- **Delete** in a box's row, or the Delete key on the stage while the box is
  selected there, removes it. Deleting the selected box selects none.
- **A deleted box's ID** selects nothing (`boxOf`), so a selection that
  outlives its box reads as **NoneSelected**.
- A box with no text teaches nothing (`boxLabels`). Added
  [found text](#found-text) becomes boxes with text.
- The reference reads, and records, at its first box (`readingOf` in
  `apps/setup/src/lib/check.ts`), which the note under the list names as box 1.
  Every box must be on a screenshot of that one's size; on a screenshot of
  another size the stage refuses a new box and says which size they go on
  (`boxBlocked`). Nothing in the editor changes the draft's `region`.
- **A new recording** of a reference sends `recorded` with
  the ID of the box it reads at. Deleting that box clears the ID, because a
  box drawn later can take a deleted box's ID.
- **Use its settings** after a [recording](#recording) of a reference sends
  `restore`: the recorded box moves back to where it read and
  to the top of the list, and is selected. When that box was deleted, a new
  box with no text takes its place, which reads there and teaches nothing,
  and becomes the recorded box.
- A reference's capture opens with no boxes (`EMPTY_DRAFT`), and a draft
  of a reference keeps them.

### Recording looks

A recording of looks (`apps/setup/src-tauri/src/recording/looks.rs`, started in
`owner/looks.rs`) keeps a screenshot each time a value's region shows a look
that no screenshot shows yet. It has no review and nothing to go on with: a
stopped one only says what it kept and why it stopped, and **Start recording**
always starts a new one.

```mermaid
stateDiagram-v2
    [*] --> None
    None --> Recording: Start recording
    Recording --> Resting: a frame is compared, whether or not it is kept
    Resting --> Recording: four times as long as that frame took has passed
    Recording --> Paused: a frame of another window size
    Paused --> Recording: a frame of the size the region was drawn at
    Recording --> Stopped: Stop recording
    Paused --> Stopped: Stop recording
    Recording --> Stopped: the capture fails, with the failure as its problem
    Paused --> Stopped: the capture fails, with the failure as its problem
    Recording --> Stopped: it kept 16 screenshots, with the limit as its problem
    Stopped --> Recording: Start recording starts a new recording
    Recording --> Ended: the window closes
    Paused --> Ended: the window closes
    Stopped --> Ended: the window closes
    Recording --> None: a window is picked, or the flow closes
    Paused --> None: a window is picked, or the flow closes
    Stopped --> None: a window is picked, or the flow closes
    Ended --> None: a window is picked, or the flow closes
```

- **Recording** crops each frame to the region and compares the crop with
  every look it knows: the region on each screenshot of the same window size
  that the session held when it started, and on each frame it kept. A crop
  within the tolerance of one of them changes nothing. Any other is a new look:
  the window's whole content goes to the screenshot store, and the recording's `kept` list
  gets its index.
- **Resting** is a recording whose `rests_until` is still to come. After each
  comparison it is set to four times as long as the frame took from arriving
  to compared (`REST`), counted from the end of the comparison. A frame that
  the owner handles before then is not compared: it changes nothing in the
  recording, and a look it shows is kept when a later frame shows it.
  Comparing so takes at most a fifth of the owner thread's time, whatever the
  region's size. The time a frame waited for the owner counts toward what it
  took, so a recording rests longer after the owner was busy, and the UI
  shows it as recording all the while. **Resting** leaves by every arrow that
  leaves **Recording**.
- **Paused** is a recording whose `problem` says the window has another size
  than the screenshot the region was drawn on. It keeps nothing, and the next
  frame of the right size clears the problem and records.
- **Stopped** keeps its `kept` list and its problem for the UI to show. A
  capture failure stops it as it stops a recording of readings, and its
  problem names **Start recording** as the way on, where a recording of
  readings names **Record more** (`Recorder::after_failure`); frames that come
  again do not restart it. The limit, `MAX_LOOKS`, stops it when it keeps
  its 16th screenshot. The user recovers from either with **Start recording**,
  which starts a new recording with a new ID that knows the looks of every
  screenshot still held.
- **Ended** is a stopped recording whose capture slot is **Ended**. Its
  problem says to change window, and a new recording is refused. The
  screenshots stay until the capture stops.
- Leaving a recording, by any arrow to **None**, keeps the screenshots it
  kept: they belong to the capture slot's `screenshots`, which only a removal
  or a stop of the capture releases. While it records, rests, or is paused,
  the owner refuses to remove any screenshot, so the looks it knows and the
  screenshots that show them stay in step.
- Only a value's capture records looks, and only a reference's capture
  records readings, so the two never share a capture. The owner still
  replaces a recording of looks when a recording of readings starts.

### Value edit

**Edit** on the Values page opens the capture screen on a saved value
(`apps/setup/src/components/Capture.tsx`, with the edit's own logic in
`apps/setup/src/lib/edit.ts` and `useValueEdit.ts`). No type names the
edit's states: they follow from the draft's region, the screenshot it was
drawn on (`drawnOn`), and its states, compared with the saved value.

```mermaid
stateDiagram-v2
    [*] --> Unplaced: Edit, and the window is captured
    Unplaced --> Placed: a screenshot has the window size the value was drawn at
    Placed --> Moved: the region is drawn, moved, or typed on a screenshot of that size
    Moved --> Placed: the region is put back where it was saved
    Unplaced --> [*]: Save changes, Discard, or the flow is left
    Placed --> [*]: Save changes, Discard, or the flow is left
    Moved --> [*]: Save changes, Discard, or the flow is left
```

- **Unplaced.** The region is where it was saved, on no screenshot, because
  none has the window size the value was drawn at. The region shows on no
  screenshot and cannot be drawn or typed, and the editor says which size
  the value was drawn at and which the screenshot has. The edit is a `kept`
  drawing, which needs no screenshot, so the name, the pin, the check's kind
  and its settings still save. A window that never takes that size never
  leaves this state; the editor points to **Fix at this size** for it.
- **Placed.** A screenshot of another size keeps the region and its current
  `drawnOn`, so returning to its size can continue the edit. `drawnOn` is the
  newest screenshot of that size, and the region
  shows on every screenshot of that size. The edit is still a `kept` drawing
  while the region equals the saved one.
- **Moved.** The region differs from the saved one, so the edit is a `drawn`
  drawing on `drawnOn`.

A saved state check has a second machine beside it, which says where each
state's picture comes from:

```mermaid
stateDiagram-v2
    [*] --> SavedPictures: the saved check is a state check
    SavedPictures --> NeedsScreenshots: the region moves
    NeedsScreenshots --> SavedPictures: the region is put back where it was saved
    SavedPictures --> TakenAgain: Take the states again, or a selection on a screenshot
    NeedsScreenshots --> TakenAgain: a state is added from a screenshot
    TakenAgain --> SavedPictures: every taken state is removed, with the region where it was saved
    TakenAgain --> NeedsScreenshots: every taken state is removed, with the region moved
```

- **SavedPictures.** The draft has no state of its own and the region is the
  saved one (`keepsStates`). The edit names the saved pictures in their
  order, and the names in `stateNames` and the tolerance can change.
- **NeedsScreenshots.** The saved pictures no longer fit the region, so the
  edit is not built and **Save changes** waits; the editor says each state
  needs a new screenshot.
- **TakenAgain.** Every state comes from a screenshot of the size the value
  was drawn at, as for a new value, and takes the next saved name.

Each change to the edit is tried on the owner thread after a quarter of a
second (`try_edit`, through `useLiveCheck`). The same edit is tried again
when the window's size changes, which the page asks the owner for twice a
second (`window_size`), and after a save the owner refused. The owner makes
the edited value its `check`, placed where the value reads at the newest
frame's size, and answers what a save would do. At a size the value is not
read at, the check stays set and the answer says why. The owner clears
`check` only when the edit cannot be tried. An answer for an
edit that has changed since is dropped, as a late check's is.

- **The edit cannot be built or read back.** The reading box says why, such
  as a name another value has or a state's screenshot of another size, and
  **Save changes** waits. The next change tries again.
- **An automation refuses it.** The answer names the automations, the editor
  shows them, and **Save changes** waits until a change no longer breaks
  them. `edit_value` refuses the same edit, so a file that changed since the
  answer cannot let one through.
- **It removes fixes.** The answer lists their window sizes, and **Save
  changes** waits until the user turns on **Remove its fix**. The agreement
  holds the sizes agreed to, and counts only while the answer lists exactly
  those, so an edit that later removes other fixes asks again. The save
  carries those sizes, and `edit_value` refuses it unless they are exactly
  the fixes the edit removes when it runs.
- **The save fails.** The editor shows why and stays open with the draft, the
  saved value is as it was, and the edit is tried again, so the answer shows
  what the saved files say now.

### Pin choice

The pin of a new value, and of a saved value being edited, is picked in the
capture screen's first step
(`apps/setup/src/components/Capture.tsx`, shown by `PinPicker.tsx`). The
choice is one `PinChoice`, automatic or by hand with a pin
(`apps/setup/src/lib/pin.ts`). It lives on the capture's draft beside the
region, so one update changes both. What the control shows, `PinView`,
follows from the choice and the region, so no pin is kept beside the region
it came from.

```mermaid
stateDiagram-v2
    [*] --> Automatic: a new value, or an edit of a value whose pin is the side its region is nearest
    [*] --> ByHand: an edit of a value saved with another side
    Automatic --> Automatic: the region is drawn, moved, resized, or typed, and the pin follows it
    Automatic --> ByHand: a side is picked on the grid
    ByHand --> ByHand: another side is picked
    ByHand --> ByHand: the region is moved, resized, or typed, and the pin stays
    ByHand --> Automatic: Back to automatic
    ByHand --> Automatic: a new region is drawn
```

- **Automatic** shows as `waiting` until a region is drawn on a screenshot,
  and nothing can be picked by hand before then. After that, the pin is the
  third of the window the region's center is in (`guessPin`), worked out
  again each time the control draws. **Change** opens the grid without
  leaving **Automatic**.
- **ByHand** keeps its pin wherever the region goes. While the region is
  nearest another side, the control says so and names both
  (`pinNotice`), next to **Back to automatic**, so a pin chosen for one place
  never governs another unseen.
- A region set on the screenshot is new when it keeps neither the size nor a
  corner of the one before (`pinChoiceAfterRegion`): a move keeps the size
  and a corner drag keeps a corner, even when it flips the region over. A
  region drawn on a larger screenshot can reach past the one shown, where a
  corner drag keeps its still corner inside the picture, so the corners of
  the region before are compared as kept inside it. The typed fields only
  move or resize. A State check's selection fits the region without this
  check, so it keeps a pin chosen by hand and the control says when the two
  disagree.
- A reference's capture draws boxes, not a value's region, so a box leaves
  the choice alone.
- A fix has no choice: it reads at its own region, and its value keeps its
  pin.
- **Back to automatic** moves the focus to **Change**, which takes its
  place. The notice is a live region that stays in the page while it has
  nothing to say.

### Reading area

**This content may move**, in the same step, is one flag, `mayMove`. With the
check's kind it comes to one of three (`movingContent` in
`apps/setup/src/lib/moving.ts`):

- **Fixed**, while the flag is off: the region is drawn around the value.
- **Area**, for a Number or a Bar fill check: the region is a reading area,
  drawn dashed and named so on the screenshot, with what else it would read.
- **Unsupported**, for a Color or a State check: the region stays a plain
  region, and the step says why and what to do instead.

Changing the check's kind moves between **Area** and **Unsupported**, and the
flag moves to and from **Fixed**. Saving sends `readingArea` only in
**Area** (`isReadingArea`), so a value whose check cannot read a reading
area saves without one while the switch stays on. The owner refuses a save
that names one for such a check, with the rule of `AppFile::check`.

A fix has no switch. It starts in **Area** when its value saved a reading
area and in **Fixed** otherwise, and stays there, since a fix keeps its
value's kind of check. [Content that moves](Screen-regions.md#content-that-moves)
says what the saved flag is for.

An edit has the switch. It starts in **Area** when its value saved a reading
area and in **Fixed** otherwise, and moves as a new value does; the owner
refuses an edit that names a reading area for a Color or a State check.

### Window look

A recording of the whole window has its frames looked over on a thread of
its own (`apps/setup/src-tauri/src/recording/look.rs`), so the owner thread
answers commands while a look runs. The recording holds a gate (`Gate` in
`recording.rs`) that lets one frame out at a time.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Out: a start or Record more sends the newest frame
    Idle --> Out: a frame the recording is placed at arrives, SCAN_EVERY or more after the last one sent
    Out --> Idle: the look answers
    Out --> Idle: the look fails, which stops the recording
    Idle --> Idle: the look thread is gone, which stops the recording
    Out --> Abandoned: Record more after a stop, or a frame the recording is not placed at arrives
    Abandoned --> Out: the look answers or fails, its answer is dropped, and the newest frame goes out
    Abandoned --> Idle: the look answers or fails while the recording is not placed at the newest frame's size
```

- **Idle** holds when the last frame that went out arrived. A frame less
  than `SCAN_EVERY` after it is skipped and not counted. A start and
  **Record more** send the window's newest frame at once
  (`Owner::record_newest`), so a still window is looked over too.
- **Out** skips every frame, so the owner holds one frame for the look and
  no queue of them. A look that takes longer than `SCAN_EVERY` makes the
  looks rarer: the next frame goes out when the answer comes.
- **Abandoned** is a look that is out and whose answer no longer counts. It
  skips every frame like **Out**. When the answer comes it is dropped and
  the window's newest frame goes out at once, since a still window sends no
  next frame, unless the recording is not placed at that frame's size yet.
- The answer (`Event::Looked`) carries the recording's ticket and when its
  frame arrived. The owner drops one for a recording that was discarded or
  replaced. The recording counts and keeps the runs it holds, and sends each
  new reading to the [text reader](#text-reader).
- **An answer after a stop.** The gate opens and what the look saw is
  dropped, since a stopped recording keeps no more. **Record more** sends
  the newest frame. When **Record more** comes before the answer, the look is
  **Abandoned**: its frame is from before the stop, so its answer is dropped
  too.
- **An answer after a resize.** A frame the recording is not placed at
  ([Where a recording is placed](#where-a-recording-is-placed)) is not
  looked over. A look that is out then is **Abandoned**, because the places
  it found text are not where the window shows it now. That holds from the
  first frame of another size, before the size settles, and when the window
  returns to the size before the answer comes.
- **Failures.** A look that panics answers that it failed, and a look
  thread that ended refuses the frame. Either stops the recording with
  "Recording stopped: the window could not be looked over. Record more to
  try again.", opens the gate, and forgets the places the last look found.
  A start or **Record more** sends the newest frame at once, so when the
  thread is gone the recording stops during the start itself, and the first
  read of its state shows the problem.
- A look takes the 32 runs nearest the recording's region as it lies at the
  frame's size (`MAX_LINES`), of all the sizes together, so the text around the value is counted before
  other text in the window.
- A job carries the sizes of text to look for, as the recording held them
  when the frame went out, scaled to the frame's window size, and the answer
  says which of them each run has. Two sizes that scale to one are looked
  for once, and a run of that size is of the smaller.
  **Record more** can add a size while a look is out; that look is then
  **Abandoned**, and the next frame goes out with the sizes as they are.

### Text reader

The setup app's text reader (`apps/setup/src-tauri/src/recording/ocr.rs`) runs on its own thread.
The runtime's is [another machine](#guesses-at-unlearned-characters). It
loads its model on the first line it gets, then reads each recorded reading and
each find of a search, and sends the text back with the recording's or the
search's ticket and the line's index (`ocr::Source`).
It skips a queued job of a recording or search older than the newest of its
kind. The owner drops text
for a recording or search that is gone. If the thread has stopped, the owner
marks the reading or find as failed and asks the user to type it.

### Found text

A search for text like the selected box of a reference
(`apps/setup/src-tauri/src/owner/found.rs`) is `None` or a `Found` with its ID,
the screenshot it searched, and each find's region, its pixels with one
pixel around them, and its text.

```mermaid
stateDiagram-v2
    [*] --> None
    None --> Found: Find more like it finds ink in the box
    Found --> Found: Find more like it again replaces it, with a new ID
    Found --> None: Find more like it fails, such as for a box with no ink
    Found --> None: Add or Not these
    Found --> None: Change window, a window is picked, the editor closes, or the flow closes
```

Each find's text is a machine of its own:

```mermaid
stateDiagram-v2
    [*] --> Pending: the find's ink goes to the text reader
    [*] --> Failed: the find has no ink, or the text reader has stopped
    Pending --> Read: the text reader answers for the search's ticket
    Pending --> Failed: the text reader answers that it could not read it
```

- Each find starts `Pending` and turns `Read` or `Failed` when the text
  reader answers for the search's ticket. The UI polls only while one is pending.
  Reads queued for a forgotten search still run; the owner drops their text,
  and a newer search's jobs make the reader skip the rest.
- The UI keeps each find's tick, its text, and whether the user typed it
  (`useFound`) until a new search or a dismissal.
  **Add** and **Not these** also pass over the finds not added, ticked or
  not and listed or not: the UI keeps their regions by screenshot
  (`passOver`), and each later search on that
  screenshot sends them, so the owner
  leaves out a find at exactly such a region and the list reaches finds it
  hasn't offered. The owner counts the finds it left out that way
  (`passed`), and **Show them again** forgets the screenshot's and searches
  again from the box the shown search started from (`searchSkipped`).
  Leaving the reference's capture forgets them all. A find starts
  unticked. It is listed when its text may show only characters the
  reference reads, a lookalike digit counted as its digit (`fitsNeeds` with
  `Editing.reads`), or while it is being read or the user typed it. Answers to a search the user
  moved on from are ignored by the UI's turn. Picture callbacks end when
  the search is replaced or dismissed, or its editor closes, through the
  cleanup of their effect (`ask` in `useFound`); a late picture cannot
  replace the current search's pictures.
- The UI's `searching` flag (`useFound`) says a search is under way, and
  the editor shows it. **Find more like it** and **Show them again** set
  it. The newest search's answer or failure clears it, and so does a
  dismissal: **Add**, **Not these**, or the editor closing. An answer to a
  search the user moved on from leaves it as the newer search set it, by
  the UI's turn.
- A ticked find is flagged without asking the owner when it has no text, or
  when the reader's guess has a letter while the reference has learned none
  (`foundRows`), and otherwise when the reference cannot learn it after the
  draft's own boxes (`found_problems`). **Add** waits until no ticked find is
  pending or flagged and the owner has answered for the current text.
- **Deselect flagged** unticks every flagged find (`withoutFlagged`), which
  leaves **Add** the rest. It shows while a ticked find is flagged.
- The screenshot outlines the finds the list holds (`listed`), each under
  its number in the search, so a skipped find leaves a gap in the numbers.
  A find ticked while it was being read is skipped like any other once its
  text shows characters the reference does not need, and the note that
  counts the skipped finds says so.
- **Add** appends the ticked finds to the draft's boxes
  ([Reference boxes](#reference-boxes)), each with its own region and text,
  and forgets the search. A later search of the same screenshot is given the
  regions of the boxes there, and the finder leaves out runs that meet them
  before it caps the list, so it offers the rest.
- **Failures.** A search that fails forgets the search before it and says
  why. A failed check of which finds the reference can learn flags
  none, since the save learns the text again.

### Delete question

A saved value's, reference's, or automation's row
(`apps/setup/src/components/DeleteActions.tsx`) shows its buttons, asks,
deletes, or says why it cannot be deleted. The page holds which row asks
(`confirming`) and why an item in use cannot be deleted (`blocked`), and the
row holds whether its delete is on its way (`deleting`) and why the delete
failed (`refused`).

```mermaid
stateDiagram-v2
    [*] --> Buttons
    Buttons --> Asking: Delete
    Buttons --> Telling: Delete on an item in use
    Asking --> Buttons: Keep, Escape, or Delete on another row
    Asking --> Telling: something starts to use the item
    Asking --> Deleting: the answer that deletes
    Deleting --> [*]: the item is deleted and the page has read its files again
    Deleting --> Telling: the delete fails
    Deleting --> Buttons: Delete on another row, while the delete carries on
    Buttons --> Telling: a delete that carried on fails
    Telling --> Buttons: OK or Escape, and for an item in use Delete on another row
```

- The question takes the buttons' place (`Question`), and focus moves to
  **Keep**. **Keep** and Escape put focus back on **Delete**.
- `Telling` shows in the same place, with the reason and **OK** alone, which
  takes the focus. The page knows a reference is in use from the values that
  read with it (`keptByReaders`), and a value from the automations that
  watch it (`keptByAutomations`), once the automations are read. The owner
  refuses the same deletes, and any delete that fails shows what the owner
  answered, after **Can't delete** and the item's name. **OK** and Escape
  put focus back on **Delete**, and a refusal goes with them, so **Delete**
  asks again.
- A delete carries on when **Delete** on another row moves the question
  there. The row shows its buttons meanwhile, and its answers stay disabled
  if **Delete** asks again before the delete settles. When that delete
  fails, the row says why in its buttons' place, whichever row the page asks
  about by then, and stays `Telling` until **OK** or Escape: the refusal is
  the row's own (`refused`), so the other row's question keeps its place.
- A refusal takes focus to **OK** only while focus is still in the question
  or nothing holds it, as after the locked answer that held it. Focus the
  user moved during the delete, as to another row's question, stays there
  (`focusIsFree` in `apps/setup/src/lib/focus.ts`).
- A delete that works moves focus to the page's heading once the row is
  gone, when the row's buttons held the focus (`useRowGone`). Focus that is
  elsewhere by then, as in another row's question, stays there. It also
  clears what the page said about an earlier failure, such as a draft that
  could not be deleted.

### Duplicate button

A saved value's or automation's **Duplicate**
(`apps/setup/src/components/DuplicateButton.tsx`) is `Idle` or `Copying`. The
page holds the items whose copy is on its way (`useCopies`: `copying`, with
`inFlight` read when a press arrives, since a second press can come before the
first one's render), because the delete question takes a row's buttons away
and gives them back.

- `Idle` goes to `Copying` on a press, which asks the owner for the copy.
- `Copying` takes no press: the button stays focusable, with `aria-busy` and
  `aria-disabled`, and keeps its label. It goes back to `Idle` once the copy
  is saved and the page has read its files again, or once the copy fails, when
  the page says why above the list.
- A copy on its way carries on while the delete question shows, and
  **Duplicate** comes back `Copying` until it settles.

### Remove fix question

A value's cell for the window's size now (`NowCellView` in
`apps/setup/src/pages/ValuesPage.tsx`) shows **Remove fix** while the value
reads from a fix at that size. The cell holds whether it asks (`asking`) and
whether the removal is on its way (`removing`), and its row gives it a key
of the window's size, so the cell and what it holds start again when the
window takes another size.

```mermaid
stateDiagram-v2
    [*] --> Button
    Button --> Asking: Remove fix
    Asking --> Button: Keep or Escape
    Asking --> Removing: the answer that removes
    Removing --> [*]: the fix is removed and the page has read its files again
    Removing --> Button: the removal fails, and the page says why
    Asking --> [*]: the window takes a size the value has no fix at
    Asking --> Button: the window takes another size the value has a fix at
    Removing --> [*]: the window takes a size the value has no fix at
    Removing --> Button: the window takes another size the value has a fix at
```

`[*]` is the cell without **Remove fix**, which shows again as `Button` when
the value reads from a fix.

- The question is about the fix at the size it was asked at. A window that
  takes another size closes it, also when the value has a fix at the new
  size: **Remove fix** there asks about that fix.
- A size change during the removal closes the question too. The removal it
  sent carries on for the size it was asked at: when it fails, the page
  says why, and when it works, the fix is gone the next time the window has
  that size. The focus the question held is not moved.

- The question takes the place of **Remove fix** (`Question`), and focus
  moves to **Keep**. **Keep** and Escape put focus back on **Remove fix**.
- While `Removing`, the answers are disabled, so one answer sends one
  removal. The question stays until the page has read the files again.
- A removal that works takes **Remove fix** with it, so focus moves to
  **Fix at this size** in the same cell, unless the user has put it
  elsewhere meanwhile. A removal that fails puts focus back on
  **Remove fix**.

### Discard recording question

Each button that discards a [recording](#recording) of readings
(`DiscardRecording` in `apps/setup/src/components/Recording.tsx`) is
**Discard** in the recording part, while it records and once it stopped, and
**Discard recording** in review's bar. The button holds whether it asks
(`asking`) and whether the discard is on its way (`discarding`).

```mermaid
stateDiagram-v2
    [*] --> Button
    Button --> [*]: Discard, and the recording has no readings
    Button --> Asking: Discard, and the recording has readings
    Asking --> Button: Keep recording or Escape
    Asking --> Discarding: Discard recording
    Discarding --> [*]: the recording is discarded
    Discarding --> Button: the discard fails, and the recording part says why
```

- A recording with no readings has nothing to lose: review's edits and the
  kept readings are of its readings. It discards at once.
- The question takes the button's place (`Question`), and focus moves to
  **Keep recording**, which leaves a recording that is under way recording.
  **Keep recording** and Escape put focus back on the button.
- While `Discarding`, the answers are disabled, so one answer sends one
  discard. A discard that works moves focus to the recording part's title
  (`discarded` in `apps/setup/src/lib/useReview.ts`), and one that fails
  puts it back on the button.
- The answer that deletes ignores the later clicks of a double-click, since
  the question may show under the pointer where **Delete** was pressed. Key
  presses and single clicks answer.
- While `Deleting`, the answers are disabled, so one answer sends one
  delete. The question stays until the page has read the files again and
  the row is gone.

### Character check

The check of a reference's characters one at a time
(`apps/setup/src/lib/confirm.ts`, held by `useCharacterCheck.ts`) is closed, or
a `Guide`: the answers given so far, by shape, which of them an earlier
check gave (`earlier`), the places it left out, the places that have joined
it, and a cursor. Beside it the hook holds `past`, what the checks closed
since the reference's editor opened leave the next one, and `leftOut`, the
readings the checks took from the draft. `turn` is its
pure `(state, event)` transition for what the user does, and `join` is the
one for places that show under an open check. Each answers with the next
guide and the edits of the places' texts and ticks. `heldStep` in
`useCharacterCheck.ts` is the transition over what the hook holds: the guide
or none, `past`, and `leftOut`.

```mermaid
stateDiagram-v2
    [*] --> Closed
    Closed --> Character: Check characters, and a step still asks
    Closed --> Unfitted: Check characters, and only text that fits no step is left
    Closed --> Done: Check characters, and nothing is left to ask
    Character --> Character: Yes, Skip, or Back to another step
    Character --> Character: a shape is retyped, and the step has shapes left
    Character --> Character: Not a character, or It is a character
    Character --> Character: a retyped shape was the step's last, and a step follows
    Character --> Unfitted: Yes, Skip, or the last shape retyped on the last step, while text fits no step
    Character --> Done: Yes, Skip, or the last shape retyped on the last step
    Unfitted --> Character: Back
    Unfitted --> Done: Next
    Done --> Unfitted: Back, while text fits no step
    Done --> Character: Back
    Done --> Character: Check all again
    Character --> Character: a place joins
    Unfitted --> Unfitted: a place joins
    Done --> Done: a place joins
    Character --> Closed: Back to the screenshot, Back to review, or Escape
    Unfitted --> Closed: Back to the screenshot, Back to review, or Escape
    Done --> Closed: Done, or Escape
    Character --> Closed: the reference's editor closes
    Unfitted --> Closed: the reference's editor closes
    Done --> Closed: the reference's editor closes
```

- The places are every [box](#reference-boxes) of the reference, every
  [found text](#found-text) the list holds, ticked or not, and every
  [recording](#recording) reading (`checkPlaces`). The check asks about the
  boxes, the finds, the readings that review keeps, and the readings a
  save would learn next (`savedReadings`): while review is open, the ones
  its **Keep** would put on the draft, and otherwise the ones the draft
  keeps, which review may have left out since without **Keep**. Such a
  reading counts as kept though review's tick for it is clear, so the
  check leaves it out of the draft like any kept place. Any other reading
  that review leaves out joins no step and never changes its keep; it gets
  the answers, so its text does not disagree with the kept ones. A box has
  no tick (`ticks`): it gets the answers in its text, gets its whole text
  from them when it has none, and is never left out, so the tile of a
  shape that is no character names the boxes that still teach it. A box's
  characters come from `box_characters`, asked once for each place
  (`useBoxCharacters.ts`); until they arrive the box
  waits like text still being read, and joins when they do. A box that
  shows no characters is asked nothing: no text fits it, and it has no tick
  to leave it out with, so it is never on the `Unfitted` stop. Each place
  carries where its characters are in its picture and a name for each one's
  shape (`recording/character.rs`), which is the same for the same shape in
  a find and in a reading.
- The steps follow from the places' texts and the answers (`steps`); the
  guide holds neither. A place whose text has one character for each of its
  shapes gives each shape that character. A shape goes with its answer, or
  else with the character most places give it. The characters the reference
  needs come first.
- **Yes** answers each unanswered shape of the step with the step's
  character and goes on. A character typed under a shape, and committed with
  Enter or by leaving the field, answers that shape with it and stays on the
  step while it has shapes left; when it was the last, the check goes to the
  stop that follows. **Not a character** answers that a shape is none, and
  the kept places that show it are left out and remembered in `left`. The
  shape stays in its step, where **It is a character** takes the answer back
  and keeps those places again, unless another of their shapes is no
  character. **Skip** and **Back** move without answering and stop at the
  ends.
- Each answer edits the places through the same edits the list of finds and
  review make (`changes`), in the turn that gives it and only for the shapes
  that turn answers: every place that shows one gets the answer at that
  shape's character, and the rest of its text stays. A place the check asks
  about is ticked or kept once all its shapes have answers, and left out
  when one is no character. A tick the user changes afterward stays.
- **A place joins once its text is read.** The guide names the places that
  have joined in `seen`, each with the shapes it shows (`joinKey`): the ones
  whose text was read when the check opened, and each one since. A place
  that first shows under an open check, or whose text the reader sends
  then, gets every answer that stands for its shapes, as the turn that gave
  the answer would have written it (`join`, which `useCharacterCheck.ts` runs
  after each render). Its text takes the
  answered characters, it is left out and remembered in `left` for a shape
  that is no character, and it is ticked or kept once all its shapes have
  answers. A reading that nothing would learn, since review leaves it out
  and the draft does not keep it, gets the text and keeps its keep. A place
  whose text the user typed keeps that text and is only left out. A place
  joins once, so a text or a tick the user changes afterward stays. One
  that is gone, or being read again, leaves `seen` and joins anew, and so
  does one that shows other shapes than it joined with: a box drawn after
  another was deleted, which can have that box's ID, or a find that was
  read again as other ink.
- **Text that fits no step.** A place whose text has another number of
  characters than its picture has shapes joins no step. Once every one of
  its shapes has an answer, the answers are its text. One still left is the
  `Unfitted` stop, where the user types its text or leaves it out. The stop
  names its places when the check comes to it and lists those until it
  leaves, so a text that fits by now stays while the user types it. **Next**
  takes each listed text that fits as the answer for its shapes that had
  none, and goes to `Done`.
- Escape closes the check, or review when the check is not open over it:
  one listener on the window decides for both (`escapeCloses` in
  `useCharacterCheck.ts`), so review never closes underneath the check. It
  hears the key after whatever has focus, and skips one that a question, a
  hint, or a shortcut being chosen took and marked with `preventDefault`.
- A character typed under a shape commits when the field loses focus, which
  pressing a button causes, and can move the check to its next stop before
  the button is let go. Each step has its own buttons
  (`CharacterCheck.tsx`), so that click lands on no button and answers for
  nothing.
- **A check after an earlier one goes on from it.** Closing keeps the
  answers, the places left out (`left`), and the places that joined in
  `past`, with the numbers of the
  search and the recording those places were finds and readings of. The
  next check opens with those answers (`openGuide`, from `earlierOf`). A
  place that was part of no earlier check joins as it opens and gets the
  answers, so a find of a search made since has the answered characters in
  its text, and is ticked when the answers cover all of it. A find of
  another search than the closed check's, or a reading of another
  recording, counts as one that never joined and was never left out, since
  only its index is the same. A box that is deleted while the check is
  closed leaves the places that joined (`boxes` in `heldStep`), so a box
  drawn later joins anew though it has the deleted box's ID and shows the
  same shapes. A place that did join stays as the user has it since. The
  guide names the shapes the earlier answers cover in `earlier`, and such a
  shape joins no step while its answer holds, so the steps ask only about shapes
  nobody has answered for: the ones a new find or reading shows, the ones a
  step the user skipped left, and the ones whose answer a text typed since
  disagrees with. An answer the open check gives takes its shape out of
  `earlier`, so the shape stays in its step for **Back**. `Done` says how
  many characters have no step for that reason (`checkedEarlier`), and
  **Check all again** there empties `earlier` and goes to the first step:
  every character has its step again, with its answers standing, so the
  user can change one or take back **Not a character**, which keeps the
  places an earlier check left out for it again.
- **A reading the draft keeps already** takes the check's edit on the draft
  too, so that saving learns what the check wrote (`editedReading`). Its
  kept text gets only the characters the edit changed, and the draft keeps
  it or not as before unless the edit changes its keep, so what review
  changed without **Keep**, a text or a cleared tick, stays review's:
  review's tick follows the edit only when the edit changes the keep
  (`reviewTick`), so an answer that rewrites the text of a reading the
  draft keeps does not tick it in review again. A draft text of another
  length than review's does not line up with the edit and stays as it is.
  A reading left out goes from the draft, whether or not review has it
  ticked, and `leftOut` remembers the text the draft kept it with and
  review's tick; **It is a character**, or its tick on the `Unfitted` stop,
  puts it back with that text and that tick. A reading the draft never
  kept stays off it. Closing the check
  keeps `leftOut` for the next one, and a reading of another recording
  than the one `leftOut` names is not in it.
- The answers that stand, the open check's or else the ones in `past`
  (`answersOf`), also say what the user has confirmed. The characters
  nobody has confirmed (`unconfirmed`) are the
  ones a reference saved next would learn from a text reader's guess, a box
  that is still `guessed` or one of the same `savedReadings` with the
  reader's text, for a
  shape that neither a standing answer nor a text the user typed
  gives that character. A guessed box that shows no characters counts for
  none, since no answer could confirm it. While there are any, the editor
  offers **Check characters** under **Not confirmed yet**, above
  **Save reference** (`CheckOffer.tsx`). The offer is no state: saving
  never waits for it. It says "confirmed" because
  [review](#recording) counts a reading as checked once the user keeps it,
  which confirms none of its characters.
- **The reference's editor closes** on **Discard** or a save, which leave
  the reference's capture. Its check, `past`, and `leftOut` go with it, so
  no answer reaches the next reference's offer.

The check has no failure state of its own, and every turn is an edit the
list of boxes, the list of finds, or review takes. Its one request asks
which characters a box shows; a box whose request fails shows none, so the
check leaves it to the list of boxes instead of waiting for it. What goes
wrong is that the places change under an open check, and each case recovers
on the next render (`settle`) or the next answer:

- **A text disagrees with an answer.** The user types over a text by hand.
  The text stays as it is. The shape counts as unanswered again, so its
  step shows the other character the text has and asks once more, and the
  next answer writes every place that shows the shape.
- **A place is still being read.** It has no text, so it joins no step and
  is not on the `Unfitted` stop. `Done` says how many are not checked yet.
  When its text arrives it joins: it gets the answers that stand, and its
  other shapes join the steps. The cursor stays where it is: the user
  reaches a step that asks again with **Back**, or by opening the check
  again, which starts at the first step that still asks.
- **The step under the cursor is gone.** An edit by hand leaves no place
  that gives a shape the step's character, or a search or a recording is
  replaced or forgotten. The cursor moves to the first step that still
  asks, or to `Unfitted` or `Done`. The same holds for an `Unfitted` stop
  none of whose places is left.
- **No places at all.** The check is `Done` and says there is nothing to
  check.

### Reading risks

The reference editor warns about what may keep the reference from reading
as its samples do: two learned characters it can't tell apart, as
[Setup app](Setup-app.md#look-alike-characters) describes
(`apps/setup/src/lib/useReadingRisks.ts`, used by
`useReferenceTeaching.ts`). Its state is the key the reference asks under
now (`riskKey`), or none, and the last answer with the key it was asked
under. The owner keeps nothing for it; each request is one `reading_risks`
command, which teaches the reference and compares its shapes. For a
reference that can't learn one of its lessons, a box, a kept
reading, or a saved picture, the command answers no risks rather than
failing.

```mermaid
stateDiagram-v2
    [*] --> Resting
    Resting --> Asking: the reference builds, and a quarter of a second passes
    Asking --> Shown: the answer arrives under the key asked
    Asking --> Asking: a sample or the region changes
    Asking --> Unanswered: the request fails
    Shown --> Asking: a sample or the region changes
    Unanswered --> Asking: a sample or the region changes
    Asking --> Resting: the reference stops building, or the editor closes
    Shown --> Resting: the reference stops building, or the editor closes
    Unanswered --> Resting: the reference stops building, or the editor closes
```

- **Resting** asks nothing and warns about nothing: no reference is taught,
  or what it is taught from does not build, which the boxes and the save
  say.
- **Asking** waits a quarter of a second under the key and then has a
  request out for it. It shows no warning: each change of the key drops the
  last answer (`risksArrived`, and the effect's cleanup clears it), so the
  warning goes while a label is typed and comes back once the answer for the
  new text arrives. A closed editor that opens again on the same key asks
  afresh, since a reference saved again keeps its ID and so its key.
- **Shown** warns about the pairs of the answer with a character the
  reference reads (`neededPairs`). A reference that reads every character it
  learns takes the characters that the values reading with it need between
  them (`readersNeed`), and every pair when one of them needs none or none
  reads with it. It warns about no pair when none is left. The answer for a reference that
  can't learn a lesson warns about nothing (`risksAnswered`): it has no
  shapes to compare, and the reading of its
  [live check](#live-check) says which lesson it can't learn and why, so the
  editor says it once.
- **Unanswered** is a failed request, such as one for a screenshot that is
  gone. The failure is logged, and the editor says that it can't check for
  characters that look alike, and why (`risksFailed`), in place of the
  warning, so a failed check does not look like a check that found nothing.
  The failure is kept under the key it was asked under, like an answer, so
  it goes when the key changes.

### Saved reference marks

The References page marks each saved reference that may not read as its
samples do, for the reason its editor warns about under
[Reading risks](#reading-risks) (`RiskMark` in
`apps/setup/src/components/RiskMark.tsx`, `useSavedRiskMark` in
`apps/setup/src/lib/useReadingRisks.ts`). Each row has its own state: the key
it asks under now, and the last mark with the key it was asked under. The
owner keeps nothing for it; each request is one `saved_reading_risks`
command, which learns the reference from its saved pictures.

```mermaid
stateDiagram-v2
    [*] --> Asking: the row shows
    Asking --> Marked: the answer names a risk for what its values need
    Asking --> Unmarked: the answer names none, or the request fails
    Marked --> Asking: the reference or what its values need changes
    Unmarked --> Asking: the reference or what its values need changes
    Asking --> Asking: the reference or what its values need changes
    Asking --> [*]: the row goes
    Marked --> [*]: the row goes
    Unmarked --> [*]: the row goes
```

- **Asking** has a request out and shows no mark. The page shows before the
  first request is sent, since the effect that sends it runs after the row
  is drawn, and the rows ask one after another on the owner's thread.
- **Marked** shows **May misread** and a **?** that says the reason to the
  pointer and the keyboard (`Hint`, `riskMark`): a pair of
  characters with one that the values reading with the reference need, or
  any pair when one of them needs none or none reads with it.
- **Unmarked** shows nothing: the reference has no such pair, or the request
  failed. A failure is logged and is not a state of its own, since a
  reference that can't learn its saved pictures says so in its editor and on
  each value that reads with it.
- A change to the reference in its application's file, such as a save from
  its editor, or to what its values need, changes the key. The ask under the
  old key is canceled (`ask`), so an answer for the reference as it was is
  dropped, and the mark goes until the new answer arrives.

### Saved pictures a reference can't learn

The reference editor lists the saved samples that the reference can't
learn, as
[Setup app](Setup-app.md#saved-pictures-a-reference-cant-learn) describes
(`apps/setup/src/lib/useUnlearned.ts`, used by `useReferenceTeaching.ts`).
Its state is the key the editor asks under now (`unlearnedKey`), or none,
the last answer with the key it was asked under, and the pictures fetched
for that key. The draft holds the samples the user left out (`dropped`).
The owner keeps nothing for it; each request is one `unlearned_samples`
command, and one `sample_picture` command for each sample it names.

```mermaid
stateDiagram-v2
    [*] --> Resting
    Resting --> Asking: a saved reference builds, and a quarter of a second passes
    Asking --> Shown: the answer arrives under the key asked
    Asking --> Asking: the pictures left out change
    Asking --> Unanswered: the request fails
    Shown --> Asking: the pictures left out change
    Unanswered --> Asking: the pictures left out change
    Asking --> Resting: the reference no longer builds or the editor closes
    Shown --> Resting: the reference no longer builds or the editor closes
    Unanswered --> Resting: the reference no longer builds or the editor closes
```

- **Resting** asks nothing and lists nothing: no editor is open, the
  reference is new, or what it saves does not build.
- **Asking** waits a quarter of a second under the key and then has a
  request out for it. An answer shows only
  under the key it was asked under (`unlearnedArrived`), so the list is
  empty while a new key asks. The boxes and readings the draft adds are not
  in the key: the reference learns its saved samples before them, so typing
  a label keeps the list.
- **Shown** lists the samples of the answer, each with its picture once it
  arrives, or nothing when the reference learns every saved sample. With a
  sample listed, the trial fails and names it, and **Save reference** waits
  with a note (`referenceSave`). A picture that arrives for a key the
  editor no longer asks under is dropped (`cropArrived`), so it never
  replaces the pictures of the rows that show.
  **Remove** adds it to the draft's `dropped`, which changes the key and
  asks again; the owner then judges the samples that are left. **Put back**
  empties `dropped`.
- **Unanswered** is a failed request, such as for a reference that was
  deleted. The failure is logged and nothing is listed; the trial and the
  save say what is wrong, and a learn error on a saved sample says where
  the picture is removed.
- The samples left out end with the reference's capture: a new capture
  starts with `dropped` empty, and a save writes the reference without them
  and leaves the capture. A
  [draft](Setup-app.md#drafts) reopens the saved pictures for review
  (`restoreSetup`), since even the same file name and label can now refer
  to different pixels.

### Bar detection

Detecting a bar's colors (`apps/setup/src/lib/detect.ts`, driven by
`useBarSetup.ts`) is a request to the owner thread and its answer. Its state
is `Detecting`, and `detectStep` is its `(state, event)` transition, which
also says which colors go into the draft.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Detecting: Detect the bar
    Detecting --> Found: colors are proposed, and the draft has none or has these
    Detecting --> Asking: colors are proposed, and the draft has a color picked by hand
    Detecting --> Declined: no colors are proposed, or the request fails
    Asking --> Found: Use detected colors
    Asking --> Idle: Keep my colors
    Found --> Detecting: Detect the bar
    Declined --> Detecting: Detect the bar
    Detecting --> Idle: the region or the screenshots change
    Found --> Idle: the region or the screenshots change
    Asking --> Idle: the region or the screenshots change
    Declined --> Idle: the region or the screenshots change
```

- **Found** and **Asking** are one `found` state whose `asking` flag says
  whether the user has yet to answer. Entering **Found** from **Detecting**
  puts the colors in a draft that has none, and **Use detected colors** puts
  them over the ones picked by hand. No other transition changes the draft.
- **Declined** holds the sentence to show: why no bar is proposed, or the
  failed command's message. It is left by detecting again or by a change of
  the region or the screenshots.
- A detection is keyed by the region, the screenshot it was drawn on, and
  the indexes of the screenshots there are, so taking, recording, or
  removing one changes the key. An answer or a failure is taken only in
  **Detecting** and only for that request's key, so one for a region or
  screenshots that changed since is dropped, as is one that arrives after
  the user detected again.
- The note that says how the colors were found shows while the draft holds
  the proposal's two colors, either way around, so **Swap colors** keeps it
  and picking another color by hand hides it.

What the colors measure is not a machine: the newest answer is kept with
the key it was asked under, and `measuredFor` shows it only under that key.
A request whose inputs changed before it answered is ignored.

### Overlays

Each application whose overlay is on has an entry on the owner thread
(`apps/setup/src-tauri/src/overlay.rs`) and a window of the setup app's own
(`apps/setup/src-tauri/src/overlay/window.rs`). The window shows as an overlay
over the application or as a panel.

```mermaid
stateDiagram-v2
    [*] --> Off
    Off --> Opening: the overlay is turned on
    Opening --> Reading: the file and the window are found
    Opening --> Retrying: no window fits, or the file cannot be read
    Retrying --> Opening: 5 polls pass (RETRY_POLLS)
    Reading --> Retrying: the capture reports an error, such as a closed window
    Reading --> Reading: the window settles at another size
    Reading --> Opening: a save that works changes its values, references, application, or overlay
    Retrying --> Opening: a save that works changes its values, references, application, or overlay
    Reading --> Off: the overlay is turned off, or its application is removed
    Retrying --> Off: the overlay is turned off, or its application is removed
```

The Values page keeps a second set of entries, `live`, for the running
applications it shows. They move through the same states and have no overlay
window. The page sends one poll with the application IDs it wants to read.
The owner stops the captures and clears the retry state for IDs the poll
leaves out. An empty poll, when the last window closes or the page goes away,
stops all Values page captures. Each value's reading carries its ID, so the
page matches it to its row.

The page sends its polls in order, including the final empty poll on
unmount. A reopened page's first poll follows the old page's final poll.
While a poll is pending, the page discards its answer if the application
list changes or the page unmounts, and hides the readings of the earlier
list. A failed poll for the current list shows its error and the next poll
tries again.

Each frame means to an entry what `Placed::meaning` says, as it does to the
runtime's frame handler. At another window size, an entry reads nothing
until the size settles for `SETTLE`, which the poll checks against `Host::now`, so a window that stops
drawing still settles. Until then each value shows no reading. Once the size
settles, the entry places its values there with `SavedValue::at`, once. When
some value reads there, the capture starts again at their regions, and the
state pictures are drawn again, once for each settled size. When none does,
the capture goes on and each value shows why it is not read there, such as
that its region is too small, as `NotRead`.

A save that works for one application closes that application's entry in
both sets (`Overlays::reopen`, from `Owner::tell`), so its next poll opens
it from the saved file again. The other applications' entries and captures
go on as they were. An overlay window that closes drops its entry and the
size of its card (`Overlays::window_closed`). App shutdown closes both
sets (`Overlays::close_all`).

`overlay::window::sync` opens a window for each overlay that is on and closes
each that is not. The owner thread runs it through its host: when the main
window mounts, and from `Owner::write_app` after each overlay change and after
an application is removed, so a removed application's overlay or panel
closes. It tries every window, and a window that cannot open or close does not
stop the others. `set_overlay` and `remove_app` then answer with a message
that names each such window, and the change they saved stays saved.

### Saved files and copies

Only one copy of the setup app runs. `tauri-plugin-single-instance` hands a
second copy over to the first, which brings its window forward
(`bring_forward`), and the second copy exits before it shows a window.

Every write in `crates/config/src/store.rs` goes to a temporary file, is synced,
and is renamed over the saved file, so a reader sees the old file or the new
one. Each save reads the file, changes it, and writes it back. A save of an
existing application's file goes to `Owner::write_app`: an edit of one of
its values, references, overlay, anti-cheat class or checked build, goes through
`Owner::update_app`, which loads the file and changes it first, and a save
from the application editor hands its file straight over. A new application,
saved in the editor or imported, goes through `AppStore::create`, which removes the
application's whole folder when its save fails, so a failed new application
leaves nothing behind. A save of the automations
or the settings goes through `Owner::update_runtime`. After a save that works,
they tell who reads what it changed, as its `Changed` kind says:

- **The runtime and the overlays:** an application, its values, or the
  references they read with, and an imported application.
- **The runtime only:** the automations, the settings, an application's
  anti-cheat class, and the build its values were checked against.
- **The overlays and their windows:** turning an overlay on or off and
  changing its mode.
- **The runtime, the overlays and their windows:** removing an application.

A save that failed changed nothing anyone reads, so it tells neither, and an
overlay that was reading goes on reading. A delete tells them once it has
written the application's file, and removing an application tells them even
when the removal fails partway. Each save of an application's file that
starts writing, whether it works or fails, ends with `AppStore::save`
removing the pictures in the application's folder that the file on disk does
not name, of those AppyTappy named. When a failed save leaves no file the
store can read, it removes nothing. So a save that fails after it wrote some
pictures takes them back, and pictures that a save left when the program
ended in the middle of it go with the application's next save. A save that
the store refuses before it writes anything, such as one with a bad picture
name, removes nothing. The removal is best effort: one that fails does not
fail the save, and the next save tries again. Deleting a reference that is
already gone saves nothing and tells no one; pictures an earlier delete left
behind go with the next save. An edit that leaves a value as it was saved
writes nothing and tells no one. Moving a panel writes the application's
file without telling anyone.

The owner keeps one saved reference in memory, `kept_reference`: the one the
reference editor's characters add to, with its samples' pictures, as
`Owner::keep_reference` read it when the editor first asked about those
characters (`apps/setup/src-tauri/src/owner/references.rs`). It has two
states. **Empty** reads the application's file and the pictures for each
ask. **Kept** answers every ask about that reference from memory, a few for
each edit in the editor. A reference is kept only when every sample's
picture could be read, so one that is missing a picture is read again on
each ask and learned once the picture is back. It keeps the pictures, not a
reader learned from them: the samples the editor left out decide what
the rest teach, so each ask learns them again. `Owner::write_app` empties
it before any existing application is written or removed, whether that works
or fails, and keeping another reference replaces it. A new application, saved
in the editor or imported, has no reference kept, since its ID is new. A file
changed outside the setup app while a reference is kept is not seen until
then.

Value saves, redraws, size fixes, and reference edits reserve every picture
name the application's saved file uses, including samples marked for removal.
A first drawing uses a numbered set when its usual names belong to another
saved item. Pictures are written before the application's file is replaced,
so a failed save cannot overwrite a picture the saved file still names.

A click's picture is written to the `clicks` folder when its target is set
up, before its automation is saved. Each save of the automations removes the
click pictures that neither they nor a draft names, and so does the end of
the automation's flow, so a target set up for an automation that was neither
saved nor kept as a draft leaves no file. While the drafts cannot be listed,
none is removed.
[Pictures kept](Setup-app.md#pictures-kept) lists what each folder holds.

A fix draft whose color or state tolerance differs from its saved value is
outdated, as one whose colors or states differ is: it cannot preview settings
that saving the fix would discard.

Drafts are files of the setup app alone, in their own folder, and saving or
deleting one tells no one. Each draft's folder is in one of three states: in
place, being written beside it in a `.saving` folder, or moved aside to an
`.old` folder while the new one takes its place. A save that stops between
them leaves the old draft, or the next listing puts it back, as
[Drafts](Setup-app.md#drafts) describes.

The debug bundle reads the saved files without recovering drafts or changing
their staging folders. It chooses pictures from the same bytes it packs for
each file, so a concurrent save cannot authorize unrelated pictures.

A temporary file is named `<file>.<process ID>-<time>.tmp`. After a save,
`remove_leftovers` deletes the temporary files in the same folder that another
run left and that have not changed for ten minutes, such as one a crash left
between the write and the rename. Those in the `clicks` folder go when the
click pictures are removed. A failed delete does not fail the save, and
the next save tries again.

### Setup log

`SetupLog` in `apps/setup/src-tauri/src/debug/log.rs` writes `setup.log` while
debug details show. The owner thread holds it and sets it from **Show debug
details** each time it loads or saves the settings.

```mermaid
stateDiagram-v2
    [*] --> Off
    Off --> Open: debug details show and the log opens
    Off --> Off: debug details show but the log cannot open, or no files folder is known
    Open --> Off: debug details hide
    Open --> Open: a command ends and its line is written
```

A log that cannot open stays **Off** until the next settings load or save
tries again; the page works the same without it. A line the log cannot take is
lost, and the command's answer reaches the page either way. While open, it
rotates as **Log rotation** says.

### Trace rows reader

`RowReader` in `apps/setup/src-tauri/src/debug/trace_file.rs` reads a trace
file's rows from where its last read stopped. The overview's trace tail and
the metrics' trace view each hold one. It reads in one of two ways: **Skip**
for the tail, which follows what happens now, and **CatchUp** for the view,
which reads every row in the end.

```mermaid
stateDiagram-v2
    [*] --> HeaderUnknown
    HeaderUnknown --> HeaderUnknown: the header is not all written yet
    HeaderUnknown --> Reading: the header matches this version
    HeaderUnknown --> OtherVersion: the header is another version's
    Reading --> Reading: a read takes the rows added since the last one
    Reading --> Cut: Skip, and more was added than one read takes
    Reading --> Cut: no row ends within one read's worth
    Cut --> Reading: the next line break
    Reading --> HeaderUnknown: the file shrank, so it was replaced
    Cut --> HeaderUnknown: the file shrank, so it was replaced
    OtherVersion --> HeaderUnknown: the file shrank, so it was replaced
```

A read takes at most 4 MiB. In **Cut**, the reader drops everything up to the
next line break, so it never reads half a row, and says it skipped rows. A row
ends at a line break outside quotes; a cut that lands inside a quoted line
break can read the quotes the wrong way round, and the next whole read's worth
with no row end puts it back in **Cut**, so the buffer stays bounded. In
**CatchUp**, only that misread leads to **Cut**. **OtherVersion** reads no
rows: it passes over the file and shows why. A file that shrank is read again
from its start in the same read, and the read says so, so its holder lets go
of the rows it had.

### Trace tail

`TraceTail` in `apps/setup/src-tauri/src/debug/trace_file.rs` keeps the Debug
overview's place in the newest trace file, with a
[trace rows reader](#trace-rows-reader) that skips. The owner thread holds one
and keeps it while the newest file stays the same; a newer file gets a new
tail. When its reader says the file was replaced, it drops its timings and
rows and counts the new file's. The summary says when it read only the newest
rows. The timings keep the newest 10,000 of each kind, so memory stays fixed
however long the trace runs.

### Trace view

`owner.trace_view` in `apps/setup/src-tauri/src/owner/debug.rs` holds a
`TraceView` from `debug/trace_view.rs` for the Debug page's **Metrics** and
**Trace rows** tabs, with a [trace rows reader](#trace-rows-reader) that
catches up.

```mermaid
stateDiagram-v2
    [*] --> None
    None --> Viewing: the page asks for a trace file's metrics or rows
    Viewing --> Viewing: another ask for the same file reads on, at most two reads
    Viewing --> Viewing: another file is asked for, so the view starts again on it
    Viewing --> Viewing: the file shrank, so the view lets go of what it read
    Viewing --> None: the page leaves both trace tabs
```

A name that is not a bare `trace-*.csv` file in the trace folder is refused
before any view changes. Only one file is viewed at a time. The view keeps
each count for the whole file and by the second for the last 10 minutes, the
newest 20,000 times of each kind and the newest 100,000 rows, so it holds
about the same amount however long the trace, more only for each value and
automation it names. A file from another version shows why and holds no rows.
On the page, each read it starts makes the reads before it stale, and a
stale read stops between its steps and shows nothing, so a read that
outlasts the page never builds a view again after `close_trace`.
