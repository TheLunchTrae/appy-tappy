# Trace

The runtime trace records what the runtime reads and does, with timings, to a
CSV file. It is for benchmarking: how long a check takes, how long a changed
value takes to reach the rules, and how long an automation's actions take to
run. It is off unless the user turns it on under **Runtime trace** on the
Settings page, which [Settings](Settings.md#runtime-trace) describes
for users.

## Settings

The trace's settings are `trace` in `settings.json`, as `TraceDef` in
`crates/config/src/settings_file.rs` defines them, with their defaults and
limits. Two choices carry reasoning:

- `until` is an end time that the setup app sets when the user turns the trace
  on, so a trace the user forgets stops by itself, and the runtime never has to
  write the settings file to turn it off.
- `readings` is off at first, because a row for every read of every value makes
  large files quickly.

## The files

`Locations::traces` in `crates/config/src/paths.rs` names the folder. A file
that reaches its size limit ends, and the trace continues in a numbered part.

`TRACE_HEADER` in `crates/config/src/settings_file.rs` lists the columns, and
`apps/runtime/src/trace/rows.rs` words each event's row, so a field that an
event leaves out is empty. Every row one reading causes has the same `cause`,
the time its frame arrived, so a filter on it follows one change from the
frame to the action it ran. A frame from before the trace started leaves
`cause` empty.

`read` is a value read from a frame, with how long its check took. When the
value shows the same pixels as at its last check, no check runs, so the row
leaves that time empty.

`fired` is also a run that **Run actions now** asked for
([Running once](Architecture.md#running-once)); it has no reading that caused
it. `held` is a rule that would have fired, but its cooldown held it back. A rule
held back is checked again at every change of its application's values until
its cooldown ends, so one rule can make many `held` rows. An automation's
actions make a `started` and a `done` row, and its undo an `undoing` and an
`undone` one, so the Debug page's metrics count only the actions. `dropped`
rows count the records lost before the next row, as [Overhead](#overhead)
describes.

## How it works

The code is in `apps/runtime/src/trace.rs` and `apps/runtime/src/trace/`.

- **Handles.** Each thread that records holds a `Trace`. Off, it holds
  nothing, and each place that could record checks that first and does no
  more: it reads no clock, builds no record, and sends nothing. On, it knows
  which categories to record, and builds a `Record` only for those. A record
  holds no text of its own, only the session, the value's or rule's position
  in the plan, and fixed words, so building one allocates nothing.
- **Writer thread.** The writer, in `trace/writer.rs`, owns the files, and
  `trace/rows.rs` words each record's row. Each
  handle sends its records into one bounded buffer of `BUFFER` records, which
  is allocated when the trace starts. A send never waits: when the buffer is
  full, the record is dropped and counted, and the next record from the same
  handle that gets through carries the count, so the file says how many were
  lost. The writer runs at the lowest thread priority, so it takes only time
  that nothing else wants, and flushes what it wrote about once a second. It
  turns each session and position into names from label snapshots the owner gives
  it, so names are looked up only there. Compiled readers and decoded pictures
  are not retained by the writer. The owner hands it those labels, and
  tells it to stop, over a second channel with no limit, so the owner never
  waits for the writer, even when its buffer is full. The writer takes them
  before each record, and a session's labels are sent before its reader starts
  or gets the trace, so every row of the session is named. After each
  settings read, the owner hands it each running session's newest labels, so
  a rename shows in the trace without starting the reader over, and a new
  trace knows the sessions that ran before it started.
- **Files.** Once a trace starts, and at each new part, the writer deletes the
  oldest trace files past the number to keep. A file it cannot delete, as one
  open in a spreadsheet, stays and is tried again at the next part or
  trace.
- **Switch.** The owner thread holds the `Switch`, in `trace/switch.rs`. Each
  time it reads the settings, the switch starts a trace, keeps the one that
  runs, or stops it. A new end time keeps the trace that runs. Other changes,
  such as another category, the file size limit, or the number of files to
  keep, stop it and start a new one in a new file, because a file's rows
  should all record the same things.
- **Handing out a new trace.** When the trace changes, `Crew::set_trace`
  gives the new handle to the action thread, to detection, and to each reader
  over their channels, and keeps it for the owner and for the readers it
  starts later. A reader hands it on to its capture's frame handler, which
  records to it from its next frame. No reader starts over and no value is
  forgotten, so turning the trace on or off leaves the run it measures as it
  was.
- **Stopping.** The owner wakes when the trace's end time comes and stops it.
  A stopped trace's writer writes what its buffer held and ends on its own
  time, so a stop never waits for it. When a file cannot be written, as when
  the disk is full, the writer tells the owner why and stops, the owner logs
  it, and every handle turns itself off at its next record. The runtime stops
  the trace last when it quits, and waits for every writer, so the file holds
  what the other threads did up to their end.

## Overhead

Off, the trace costs one check of an empty handle at each place that could
record. On, the trace holds its buffer of `BUFFER` records in memory until it
stops: 152 bytes a slot, about 1.2 MB, all allocated and written when the trace
starts. The buffer is freed once every thread has let go of it, and a capture's
frame handler takes a new trace only when a frame arrives, so after the trace
stops, the handler of a window that sends no frames keeps that buffer until its
next frame or until its capture ends. Each recorded row costs a clock read and a
send into the buffer; the formatting and the disk writes happen on the writer
thread, at the lowest priority. `readings` adds a row and a clock read for every
read of every value, so it costs the most, and the files grow fastest. A record
dropped just before the trace stops, or before its thread gets a new trace, is
not counted, since no later record of that thread carries the count. A trace
measures a runtime that also records, so compare timings between traces that
record the same categories.

The [footprint](Architecture.md#footprint) run measures that cost on
Windows, with the trace off and then with every category recorded, and its
summary reports what the trace added. The trace phase has no target,
so a costlier trace shows in the summary without failing the run.

A buffer of 65,536 records adds about 9.7 MB, so `BUFFER` holds fewer.
