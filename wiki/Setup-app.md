# Setup app

The setup app is where the user tells AppyTappy what to read from an
application's window and what to do about it. It is a Tauri v2 program:
the UI is React and TypeScript in `apps/setup/src`, and the Rust side in
`apps/setup/src-tauri` holds the capture and the checks.
[Architecture](Architecture.md#the-setup-app) explains why it is built this
way.

The user guide owns the pages and flows as the user sees them:
[Applications](Applications.md), [Values](Values.md),
[Automations](Automations.md), and
[Picture in picture](Applications.md#picture-in-picture).
This page covers what the user guide leaves out.

## Behavior the guide leaves out

- **Capturing without asking.** A value's or reference's capture screen
  looks for its application's window from there and captures it itself
  (`lib/windowSearch.ts`, `lib/useWindowSearch.ts`);
  [Window search](State-machines.md#window-search) lists its states. It
  resolves the window with the application's own match (`pickerStep` in
  `lib/picker.ts`), so it captures only a window a session would read. One
  look (`lib/useAppWindows.ts`) is one `list_app_windows` command: the owner
  reads the saved applications and lists the desktop once, and answers the
  applications, the open windows, and the windows each application's match
  takes, so the three agree. `window_list::matching` marks the window a new
  session would read as `best`, and every offered window that fits as well
  as it as `tied`. `tied` covers only offered windows: one the list filters
  out, untitled, without a size, or of a desktop class, ties with none even
  where the runtime could read it, and when the runtime reads such a window
  no offered window is tied. Capture allows only a tied window, since the
  runtime reads one of those: the only one without asking, or the one the
  user picks among several. A window the match takes with a worse fit is
  never offered. The owner's commands that the editor calls answer without a
  picked window: `try_edit` judges the trial against the saved files,
  `reading`, `explain_reading`, and `window_size` answer nothing,
  `edit_value` saves what names no screenshot, and `save_reference_settings`
  saves a saved reference's name with its samples as they are, but for the
  ones the editor left out. `set_characters` and `save_reference` learn from
  a region on a screenshot, so they need a session that has one. The
  anti-cheat products the look found show above the stage while the
  application's anti-cheat class is `unknown`. A window taken only as the
  fallback shows there too. When the window closes, the editor keeps its
  session and captures the window again once it is back. The flow's
  application ID travels with every save, so nothing reads the owner back
  from the window.
- **Picker.** A new value or reference whose flow doesn't know its
  application chooses it first ([Picker](State-machines.md#picker)), from the
  same look, so **Refresh** reads the saved applications again and a failed
  read shows with its reason. With one saved application it takes that one
  without asking. **Add application** there, and **Change how it's found** on
  the capture screen, open the application flow for the value's or
  reference's flow, as
  [Pages and flows](State-machines.md#pages-and-flows) describes.
- **One flow from an automation.** The automation editor is where a first
  automation starts: its condition chooses the application, then one of that
  application's values (`lib/watch.ts`), and says which step is missing while
  there is no value to compare. **Add application** and **New value** open
  those flows for the automation, which waits under them with its draft
  (`lib/flow.ts`). `save_value` answers the saved value's application and ID,
  which the editor picks once the pages' lists show it, so nothing is looked
  up by name. Until then the draft has no value and cannot be saved. The
  pages' lists are read every three seconds, except while a screen holds
  the capture (`lib/capture.ts`), and after each save; the reads
  are numbered, so an answer that arrives after a newer one is dropped
  (`lib/reads.ts`), and the editor can tell what is still on its way from
  what a newer read shows to be gone. When a flow shows because another
  ended, the focus lands on the control the next step is taken with
  (`lib/landing.ts`). [Pages and flows](State-machines.md#pages-and-flows)
  and
  [What an automation watches](State-machines.md#what-an-automation-watches)
  list the transitions.
- **Application editor.** A new application's match starts from the picked
  window's title, class, and executable and requires only the executable, with
  no fallback. An application that an automation uses cannot be removed. The
  editor asks the anti-cheat question with the Applications page's menu and
  its **None** question (`components/AntiCheatMenu.tsx`), and sends a class
  in `AppSpec` only when one was picked there, as an `AntiCheatPick` with the
  class it was picked over: otherwise `antiCheat` is `null` and the save
  keeps the saved class. A draft's pick made over a class that is no longer
  saved is dropped when the editor resumes it (`resumedPick` in
  `lib/antiCheat.ts`), so it shows the class saved now and asks again before
  **None**. `applications::apply` refuses a pick whose class it was made over
  is not the saved one, so a pick never replaces a class set on the
  Applications page unseen.
- **Screenshots.** The owner thread keeps the session's screenshots, taken or
  [recorded](#recording-looks), in memory until the user removes them or
  their capture stops: on **Change window**, when another window is picked, or
  when the flow closes ([Pictures kept](#pictures-kept)). None is written to
  disk unless the user saves a [draft](#drafts), which copies them to its
  folder. A recording, with the looks or readings it holds, goes with them.
  Each screenshot is named by the index it got when it was kept
  (`screenshots.rs`).
  Removing one releases its pixels and leaves its index empty, so the indexes
  the draft holds stay right, and the strip numbers a screenshot by its index
  so its number never changes. The UI refuses to remove a screenshot the draft
  uses: the one its region is drawn on, one a state is taken from, and one a
  reference's box is on (`lib/looks.ts`), and one whose found text is
  listed. A check that names a removed screenshot is refused like
  one that names a screenshot of another session. The draft keeps
  the screenshot its region was drawn on, and a value saves that screenshot's
  window size. The owner refuses a check or a save that cuts the region from
  a screenshot a box is on, a recording, or a compared screenshot of another
  window size, and names which (`check_spec::drawn_size`). The screenshot
  shortcut is a global shortcut from `tauri-plugin-global-shortcut`; a letter,
  digit, or Space needs a modifier so the shortcut does not take that key from
  every other program.
- **Region.** The region is kept in the pixels of the screenshot it is drawn
  on, whatever size the screenshot shows at. `ZoomView` lays the picture out:
  the whole picture with room around it at first, and larger by the zoom,
  which belongs to screenshots of one size. `RegionSurface` reads the pointer
  against the picture's box on the page at each pointer event, and again when
  a scroll or a zoom moves the picture under a pointer that stays still, so
  the zoom, the scroll, and the window's size are no state of the drag. A
  drag with the right or the middle button pans the view, which holds that
  pointer and keeps its press from the surface and its menu from opening. The
  region's outline, its label, and the dim around it are drawn by `Marquee`,
  outside the box. A corner takes presses 12 pixels out from the box and up
  to 4 into it, less into a small box, which keeps 8 pixels each way, or all
  of a smaller side, to be moved by (`.marquee .corner` in `styles.css`). The
  zoom controls stay focusable at their limits and say so with
  `aria-disabled`, and the percentage is a status that screen readers hear
  when it changes. The surface reaches over the
  room around the picture, which is how a drag starts outside it, and only
  while a tool drags: a click that picks a color or selects a pixel lands on
  the picture alone. `onRegion` is called once, when a drag is let go
  ([Region drag](State-machines.md#region-drag)), so a check runs for the
  finished region and not for each one on the way. A selection that fails
  says why above the view, on either step.
- **Capture failures.** A frame error shows in the preview until the next good
  frame of the same capture; only a closed window ends the capture. While a
  failure stands, a screenshot is refused, and a recording stops with the
  failure as its problem. Once the window has closed, no recording starts or goes
  on until another window is picked.
- **Live reading.** `read_value` answers what the check being set up reads
  on the newest frame, or why that frame cannot be read, in the setup app's
  words for the check's error (`reading::cant_read`), which the box under
  the check shows in place of a reading. The live check is the value the check would save
  (`owner/live.rs`): `set_check` converts the page's description to its
  saved form with `check_spec::to_saved` and reads it back with
  `saved::build`, as a save does, so no second implementation of a check
  exists for the two to disagree in. The owner then places the value at
  the window size its frames settle at with `SavedValue::at`, as the
  runtime does: the drawing made at that size, the first drawing scaled to
  it while the application's window changes size often, or nothing, and
  then the box says that the value is not read at that size and why.
  [Live check](State-machines.md#live-check) says what a frame of another
  size means meanwhile. A reference being
  taught (`CharactersSpec`, `set_characters`) is never read by the text
  reader: its labels become the reference's saved form, pictures included,
  and the owner reads a number check that names it back with `saved::build`,
  as `set_check` does, so every rule of a saved number holds for it. It
  reads as a number in its region, placed as a value of its application
  is. A reference is tried with every character it knows, with the digits
  after a decimal point (`ReferenceTrial`).
- **Leaving a flow.** Each flow reports what leaving it would lose
  (`lib/unsaved.ts`): nothing while what it shows has the same content as
  what it started with, unsaved work otherwise, or a save under way. A
  capture counts its screenshots and recording too, since only the session
  has them. A fix and an edit open on a screenshot the capture takes
  itself, and start from what they show once the region is placed on it
  (`withFixRegion`, `placedOn`), so leaving one that nobody touched asks
  nothing. The page tabs, the page already shown included, ask before they
  drop unsaved work, and **Change window** asks the same. While a save runs,
  the tabs, **Change window**, the questions' answers, and **Discard** or
  **Cancel** wait. A save closes its flow only while that flow is still open,
  so one that finishes after the user moved on leaves the next flow alone.
  Leaving a capture, as **Change window** also does, stops it, which drops
  its screenshots and recording.
  A flow opened for another unmounts that one, so what a waiting flow would
  lose has to travel in its `Flow` value. Only the automation editor opens a
  flow while it holds work, so it hands over its draft, and the window counts
  that draft with what the open flow reports (`heldInAll`). A tab then asks
  even when the open flow holds nothing, and the question names both losses
  (`lostText`). **Cancel** in a flow opened for another shows that one again
  and drops only its own work.
- **Selection.** Each state of a state check has its own selection, which travels as the steps the user
  took: snap boxes and clicks, each replacing, adding to, or taking from the
  selection, with one color match for all of them (`selection.rs`, with the
  snap and the grow themselves in `selection/select.rs`). The owner
  replays a state's steps on the screenshot the state is taken from, both to
  answer the UI's `select` command and to build and save the check, so moving
  the slider remakes every selection from the same steps. A new step fits the
  region around what every state selects, and so does the slider while the
  region is as it was last fitted; a region changed by hand stays. A step on a
  screenshot with no state adds a state for it, and taking away from nothing
  is ignored. The UI gets the
  selection's box and its runs of selected pixels, and shades the rest of the
  region itself.
- **Bar detection.** **Detect the bar** sends the region and the screenshot
  it was drawn on (`detect_bar`). The owner cuts the region from that
  screenshot and from the newest others of its window size that the session
  still keeps, taken or recorded, at most `MAX_OTHERS` of them
  (`check_spec/bar.rs`), since the region means another
  spot at another size and each screenshot costs the owner thread a copy of
  the region and a few passes over it. It hands them to [the
  detector](Screen-regions.md#bar-detection), the drawn-on one first, and
  answers the two colors, the screenshot they were found on, the ones that
  show the bar and the ones that show neither color, whether it went by only
  part of the region, and how many older ones it left out; or a sentence
  that says why none are proposed and names the screenshots concerned.
  `measure_bar` reads the same screenshots with two colors through the bar
  reader itself, and answers what each one reads. The UI measures the
  draft's colors, or the detected ones while it asks whether they replace
  colors picked by hand, so the list describes hand-picked colors as well.
  Which pixels count is the matching pixels preview's to show. Colors found
  go into a draft with no color at once. An edit's region sits on the
  newest screenshot of the size its value was drawn at, so both commands
  look at the screenshots of that size whichever one shows, and the UI asks
  for one while there is none. A fix keeps its value's colors and offers
  neither. [Bar detection](State-machines.md#bar-detection) covers the
  request and its stale answers.
- **Matching pixels.** The preview's tint comes from the owner, never from
  the page: `match_pixels` takes a screenshot's index, a rectangle of it, and
  the rule, and answers the pixels the rule takes (`match_preview.rs`). Each
  rule asks the function its reader asks, so the tint and the reading agree
  at the tolerance's edge: `BarFill::classify` for a bar, and `Rgb::near`
  for a color check, which the check itself asks about the region's average color.
  A color check's answer carries that average, its distance from the color,
  and what the check reads on the rectangle. The answer holds each kind of
  pixel as a count and as runs in the rectangle, spelled as a selection's
  are. The runs cross to the page as JSON, so the answer caps them: a kind
  with more than 500,000 runs carries only its count, and the page says that
  it tints none of them. The page draws the runs
  (`lib/matchPreview.ts`) on a canvas of the rectangle's own pixels inside
  the frame that holds the screenshot, placed in fractions of the frame, so
  the tint stays on its pixels at any size the frame shows at, and under the
  surface that takes the pointer. It awaits one request at a time and sends the
  newest settings when that one is answered, so the tint follows a dragged
  slider as fast as the owner answers. A request the page stopped awaiting,
  as when the switch is turned off, may still be with the owner, and its
  answer is dropped.
  [State machines](State-machines.md#matching-pixels-preview) maps its
  requests and answers. **Show selected pixels** asks the owner nothing of
  its own: it draws the runs the `select` answer for the screenshot shown
  already carries, on the same canvas. That selection is remade once
  **Color match** rests (`SELECT_DELAY_MS`), so until then the tint is the
  last selection's and its count says that it is updating; a `select` that
  fails drops the tint. The tint is the selection, not what the state check
  compares: that is the selected pixels that lie in the region while
  **Ignore the background** is on, and the whole region otherwise, and the
  switch's help says which.
- **Live reading.** The value editor and the automation editor read the
  window the runtime would, and capture only the value's region. The
  automation editor reads about twice a second and shows numbers as read, to
  four decimals unless more are needed to compare them with the target.
- **Window sizes.** A new value saves the side of the window it stays at
  as `pin`. The pin follows where the region is, the same guess the runtime
  makes for a value saved without one, until the user picks a side by hand
  ([Pin choice](State-machines.md#pin-choice)); either way the file names
  it. Guide lines over the screenshot run from the region to the edges or
  the middle of the window that the pin measures from (`PinGuides.tsx`).
  **This content may move** asks for a reading area where the check can
  read one, and the value saves it as `readingArea`
  ([Content that moves](Screen-regions.md#content-that-moves)). A fix of
  such a value asks for a reading area at its size too, and has no flag of
  its own.
  The Values page reads each running application's values about
  once a second at the window's size now, with a capture of its own like a
  picture-in-picture panel's. Each `live_values` poll lists the applications whose captures
  it needs. The page sends an empty list when it closes. The automation editor's
  reading follows its window to each size the same way and keeps its watch's
  number, so the editor's poll goes on. **Fix at this size** opens the
  capture locked to the value's application. Its first screenshot whose
  pixels arrive sets the size, and its region starts where the value reads
  at that size: its fix
  there, or its first drawing scaled (`place_value`). The owner refuses a
  fix at the size of the first drawing, of another kind of check, or with
  other states than the value's, and saves it over any fix at the same size
  (`save_fix`, `remove_fix`). A fix of a number names its own reference only
  when it differs from the value's.
- **Editing a value.** **Edit** opens the capture locked to the value's
  application, on a first screenshot like a fix's. The draft starts as the
  saved value (`lib/edit.ts`), with its region on no screenshot. Once a
  screenshot of the window size the value was drawn at exists, the region
  sits on the newest one (`useValueEdit`); on a screenshot of any other
  size the region does not show and cannot be drawn. The page sends an
  `EditSpec`: the value's ID, its name, its pin, whether its region is a
  reading area, and a drawing. The pin and the reading area are picked as
  for a new value, on the capture's draft and with **This content may
  move**, and open as the saved value has them: the pin by hand only when
  it is saved and is not the side the region is nearest (`pickedPin`). The
  owner refuses a reading area on a check that does not read anywhere in
  its region, tried or saved, so an edit that makes a number a color has to
  turn it off; the page sends it only for a check that reads one. The flag
  is setup guidance, so the value's fixes stay whatever it says. A `kept`
  drawing keeps the saved region and spells the check as the file does, so
  it needs no screenshot and the window may have any size; a state check in
  it names the value's saved pictures in their order, under the names the
  states have now. A `drawn` drawing is a check on a screenshot, which must
  have the window size the value was drawn at, and a state check in it
  takes every state's picture again. The owner builds the value as edited
  once (`owner/edits.rs`) for both commands. `try_edit` reads it back with
  `saved::build` and makes it the live check where `SavedValue::at` places
  it at the newest frame's size, so the editor's reading is the runtime's at
  the window's size now, and answers an `EditPreview`: why the value is not
  read at that size, the fixes the edit removes, and the automations that
  refuse it. An edit that cannot be tried clears the live check, so nothing
  reads with the edit before it. The page asks the owner for the window's
  size twice a second (`window_size`, the newest frame's own size, not the
  scaled live view's) and tries the edit again when it changes, and after a
  save the owner refused. `edit_value` saves the same value over the saved
  one, under its ID, and leaves the application's `checked` build alone. It
  refuses an edit when an automation's condition suits the saved value but
  not the edited one (`TargetDef::suits`). The page sends the window sizes
  of the fixes the user agreed to lose as `dropFixes`, and the owner
  refuses the save, listing the fixes it would remove, unless those are
  exactly the ones the edit removes. An edit removes a value's fixes when
  the check's kind changes or a state check's states no longer line up with
  the fixes' pictures: each state has to keep its picture or its name, in
  the same place. A fix that stays keeps the reference it reads with: when a number value's
  reference changes, a fix that read with the old one names it, and a fix
  that named the new one names none, so a fix still names a reference only
  when it differs from the value's. A fix has no `whole` and no
  `characters` of its own and follows the value's. A value saved without a `pin` keeps none while the
  edit names the side guessed from its region, so an edit that changes
  nothing writes nothing. Two values of an application cannot share a
  name: `AppFile::check` refuses a file in which two values, or two
  references, have names that match with spaces at either end trimmed and
  ASCII letters' case ignored, as automations and applications compare
  theirs. Such a file loads neither in the runtime nor in the setup app, and
  importing it is refused. Saving refuses the name first and quotes the
  value that has it. The ID never decides: a
  value keeps its ID when renamed, and a new value whose name makes a taken
  ID, such as a renamed one's old name, a name with no ASCII letter, or one
  that differs from another only past the ID's length, gets that ID with a
  number.
- **References.** A number value names a reference of its own application
  by ID, and saving refuses one of another application. The reference editor
  sends the characters it teaches as a `characters` check, which names the
  saved reference it adds to, if any; the owner learns that reference's saved
  pictures first, so trying an edit reads as the saved reference will.
  `set_characters` learns the characters once and reads the number back with
  the reader it learned (`Readers::learned`), not one learned again from the
  same pictures. A
  reference belongs to a saved application. Its name and ID follow the
  rules a value's do, so it keeps its ID when renamed.
  One that a value reads with cannot be deleted.
- **Guessing.** A reference saves whether it guesses, its `guesses`, as
  [Guessing](Screen-regions.md#guessing) describes. The editor keeps it as
  `Editing.guesses`, which `startEditing` takes from the saved reference
  and starts off for a new one, and `buildCharacters` and
  `buildReferenceSave` send it with the reference's list
  (`ReferenceChoices`), whichever way the reference saves. Only the runtime
  guesses: what the setup app tries and shows is what the reference has
  learned.
- **Expected characters.** A number value may list the characters it needs,
  as [Characters a number needs](Values.md#characters-a-number-needs)
  describes, in its check's `characters`. The list is the value's, of the
  characters its reference reads: a reference saves its own list, its
  `characters`, and values that need different characters of it share one.
  `Readers::reading` in `appytappy-sources` applies the reference's list and
  then the value's, so a value reads only what both read. The editor keeps
  the reference's list as `Editing.reads`, which `startEditing` takes from
  the saved reference, or starts as the digits for a new one. What the
  reference learns is compared with that list, so finding text, recording,
  and what is missing go by it, and `buildCharacters` and
  `buildReferenceSave` send it as `characters`, which the save writes
  through `expected_characters` with no cap. The value's list does two
  jobs. The value reads only those
  characters of its reference, as [Checks](Screen-regions.md#checks)
  describes, and the page compares the list with what a reference learned,
  to show what is left to teach. `appytappy-sources` builds a reference's
  reader from its samples
  alone, so the list adds no glyph and labels no shape. The save shapes the
  list: `expected_characters` in `check_spec.rs` writes each character a
  label teaches that is no control character, once, the digits `0` to `9`
  first and the rest by code point, and leaves `characters` out for an empty
  list. A save refuses more than `MAX_EXPECTED_CHARACTERS`, which the page
  reads as `LIMITS.maxExpectedCharacters` to say so before the save. A
  reference's trial takes its list through the same function. The page
  keeps the list as one set of characters on the value's draft
  (`Draft.characters`), empty for every character the reference knows.
  `lib/expected.ts` reads a saved list as that same set, so one written by
  hand shows as its characters and the next save writes it in order; it
  reads each preset's state back from the set; and its `coverage` splits the
  set and the learned characters into known, missing, and extra, for the
  reference picker and the reference editor. The list belongs to the value
  alone. A reference has its own list, the characters it reads
  (`Editing.reads`, which `startEditing` in `lib/captureDraft.ts` takes from
  the saved reference, or the digits for a new one), and a reference is set
  up only in its own capture, from the References page. The cap holds where a list
  is set or changed (`expected_within_limit`, and `buildSpec` on the page),
  so a saved value with a longer list, written by hand, still takes a fix or
  an edit that leaves the list alone. The learned characters are
  those of the saved samples, the labeled screenshots, and the kept
  readings. A character is counted as a label's is: `is_label_character` in
  `appytappy-config` serves the learner and the save, and the samples in
  `PARSE_CASES` hold the page's reading of labels and lists to the Rust
  side's.
- **Key recording.** **Record** takes the next keys pressed, Tab included,
  and records a letter as the keyboard layout types it.
- **Saving an automation** checks that its value is still saved and that the
  target is the kind the condition compares. A key press action also needs the
  application's anti-cheat class to be `none`
  ([Key presses](Actions.md#key-presses)).
- **Click it now.** The click target screen sends a click only from that
  button's press: `click_now` in the owner checks the anti-cheat classes,
  reads the click's picture from its file, and has the host place and send it
  as the runtime does ([Trying a click](Actions.md#trying-a-click)). The
  owner thread waits for it, up to a second for a picture's frame and half a
  second more for the answers of the windows a click sent to the window asks,
  so other commands wait meanwhile. It answers the window the click went to, and the
  screen says when that is not the window it picked. While anti-cheat blocks
  the click, the button stays in the tab order with `aria-disabled`, is
  described by the note that says why, and sends nothing. The click's return
  of the focus follows the same
  rule as **Use this target**: what the action had while its button is the
  same, and otherwise on unless it is a right click (`returnsFocus` in
  `lib/click.ts`). [Click target tries](State-machines.md#click-target-tries)
  maps the screen's states.
- **Reload.** Saving or removing an application, saving, editing or deleting
  a value, saving or deleting a reference or an automation, switching an automation on or off, changing
  an anti-cheat class, and changing a setting set the reload event, so the
  runtime reads the files again at once. Turning picture in picture on or
  off does not, since the runtime does not read it. [The runtime](Architecture.md#the-runtime)
  describes how it reads them.
- **Run actions now.** The automation editor's button calls
  `run_automation_once` with the saved automation's ID. The owner thread
  checks that the runtime runs that automation, leaves the request, and sets
  the reload event; the runtime runs the actions, never the setup app.
  [Running once](Architecture.md#running-once) describes the request, and
  [Run actions now](State-machines.md#run-actions-now) the button's states.

## Recording

A capture records one thing at a time (`Recorder` in `recording.rs`): the
readings a number's region shows, for a reference to learn, or
[the looks a value's region shows](#recording-looks), each kept as a
screenshot. Both sample the frames the preview capture already takes, about 30
a second, in the owner thread, and share when they record and why they stop
(`recording/lifecycle.rs`): a frame of another size than the screenshot the
region was drawn on is skipped, a capture failure stops the recording with the
failure as its problem, and a closed window ends it. Starting one kind
replaces a recording of the other. Recordings of both kinds are numbered from
one counter, and the page stops a recording by the number its start answered
([Recording](State-machines.md#recording)).

On the page, the two kinds share one hook for the recording's state, its
errors, and its commands (`useRecorder` in `lib/useRecorder.ts`), under
`useRecording` for readings and `useLookRecording` for looks. The capture
screen (`components/Capture.tsx`) owns the value and its steps. Teaching a
reference is `useReferenceTeaching` in `lib/useReferenceTeaching.ts`, which
holds the recording of readings, its review, the finds, and the character
check, and `components/ReferenceInspector.tsx` shows it. One flow page,
`pages/CaptureFlow.tsx`, picks the window and opens the capture screen for a
value and for a reference.

[Recording readings](References.md#record-readings) runs in the reference
editor, at the reference's first box. A value's capture records no readings.
Each frame is cut to the region, with the pixels around it, and reduced
to the shapes a reference reads: `DigitReader::shapes` takes the color that
holds the text, splits it
into characters, and scales each to the grid the check compares. A crop with
no ink is skipped, and so is a frame of another size than the screenshot the
region was drawn on.

A recording collects shapes, not readings (`recording/sightings.rs`). A crop
is kept when it shows a shape no kept reading has, and the first frame that
shows a new shape is the one kept. Any other crop would teach the check
nothing, so it is only counted, with one exception below. A digit, a `%`,
and a `.` are shapes alike: whatever `DigitReader::shapes` makes one
character is one shape.

- **What counts as the same shape.** Two shapes are the same only when every
  grid cell is, which is how `DigitReader::learn` tells glyphs apart. Shapes
  that differ in a cell are not merged, because nothing in a grid tells a
  blended edge from a second character, and merging would hide a glyph the
  check needs. So one character can be several shapes: a blended edge that
  changes a cell is one, and so is a digit beside a `,`, because the grid
  scales by the line's height and the `,` makes the line taller. Each costs a
  kept reading and teaches no wrong shape.
- **Clean carriers.** A reading is learned only when its text names every
  shape in it, so a shape whose one kept reading also holds something no
  character names, such as a neighbor caught half drawn, could never be
  taught. A kept reading carries a shape cleanly when every other shape in
  it has shown in another reading too, which a passing shape seldom does. A
  crop of known shapes is kept after all when it would carry cleanly a shape
  that no kept reading carries so (`Sightings::worth_keeping`). The counts
  only grow, so a shape stays cleanly carried once it is, and each shape
  costs at most two kept readings: one that first shows it and one that
  first carries it cleanly. Since **Record more** goes on with the same
  shapes and counts, recording on fixes a shape that was first caught
  badly. A shape that shows in two different readings counts as a
  character, so something that stays beside a value through several
  readings is not told from one.
- **Evidence.** Each shape holds how many frames showed it and how many
  different readings did. A reading is counted as different by a 64-bit
  fingerprint of its shapes, so no frame is kept to count it. A kept reading
  also holds how many frames showed exactly it. These are counts of what the
  recording saw. They are not a match score and say nothing of whether a
  label is right, so the UI shows them as counts and never as a percentage.
- **Bounds.** Recording runs until the user stops it. It holds at most
  `MAX_SHAPES` different shapes, the 256 glyphs a reference learns, and
  counts at most `MAX_READINGS` different readings, 1,048,576 fingerprints
  or about 16 MB, which a timer that changes every frame reaches in about
  ten hours. A frame that does not fit, with more new shapes than there is
  room for or with one reading too many, is not counted and makes the
  recording full: it keeps and counts no more, and its view says why in
  words. The shapes bound the kept readings at two each, 512. What those
  hold is not bounded by a number: a kept reading holds its crop at four
  bytes a pixel, so it grows with the region the user draws, 72 KB a reading
  for a region 300 by 60 pixels and 8 MB for a whole 1920 by 1080 window.
- **The whole window.** A recording that looks over the whole window
  (`Scope::Window`, **Look in** in the UI) collects from every run of text
  like its region's, as [Finding more like it](#finding-more-like-it) finds
  them (`find::lines`): ink of the region's tone, which starting the
  recording takes once (`find::sample`), and within 15% of the
  height the region's characters had on its screenshot, which it measures
  then too and refuses when the
  region shows no ink there. Each of the reference's boxes is one more
  example of a size (`RecordSpec::examples`): its text is measured the same
  way, and the recording looks for each height that the look for a size
  it holds does not take already, within 15% of that size
  (`find::Sizes`). A box that shows no ink, or that
  is on a screenshot of another window size, is no example and is left out
  without a word, since it is a box for teaching first. **Record more**
  measures the boxes again and adds the sizes drawn since; it drops none,
  so the counts stay those of one recording. Each size is looked for by
  itself, among the ink no taller than twice the size and in runs no
  further apart than the size, as one search finds one. A run that two
  sizes take is a line once, at the smaller size: the ink of a smaller
  size's run is left out before a larger size's runs are joined, so text
  of the larger size beside it is still found. A kept reading holds the
  size its run was taken for (`size`): how tall its text is in its picture,
  and the example it is the size of, which differ when the window had
  another size. Review shows it when the recording looked for more than
  one. A shape is a character scaled to the
  grid, so one that shows at two sizes is counted and kept once, and the
  shapes stay one set across sizes. Each run is cropped with its margin and goes
  through the same counting and keeping as a place's crop, so the bounds
  above hold, and a kept reading is the run's own crop. A run the reader
  cannot split, such as one of more than 24 characters, is skipped. The
  example's color and size are all that tie a run to the reference's font;
  nothing compares shapes with the example, since a recording starts before
  any shape has a character. Review starts a reading left out when its text
  is not the reference's (`unrelated` in `lib/review.ts`): it has none of
  the expected characters, and it is not all lookalikes of expected digits
  either, as `SOS` is of `505`. `untaught` then offers only expected
  characters. A look reads every pixel of the frame, so it runs on a thread
  of its own (`recording/look.rs`) and commands do not wait for it. The
  owner sends it one frame at a time, at most once every `SCAN_EVERY`,
  500 ms, and skips the frames between without counting them
  ([Window look](State-machines.md#window-look)). A look takes the 32 runs
  nearest the region (`MAX_LINES`), nearest first, so a window full of text
  does not use up the recording's 256 shapes
  before the value's. The view carries where the last look found text
  (`spots`), which the page outlines on the live window.
- **Sizes.** A recording follows its window to another size as a saved
  value does ([Window sizes](Screen-regions.md#window-sizes)), and
  `Follows` in `recording/follow.rs` is the one place that says how. For an
  application whose window changes size often, the region is scaled with
  `scale::scaled` and a text size with `scale::scaled_length`, both by the
  window's new height over the height it was drawn at. The region stays at
  the side it is nearest (`PinDef::guess`), as the live check places a
  reference. For an
  application whose window rarely changes size, nothing is guessed: the
  recording waits for the size the region was drawn at. A recording of the
  whole window only looks near its region, so a region that scales outside
  the window is moved and cut to lie inside it (`scale::scaled_within`)
  rather than refused. Text that scaling made shorter than
  `follow::MIN_TEXT_HEIGHT` has too few rows to tell characters apart, so
  the recording waits for a larger window. A new size counts
  once frames have kept it for `SETTLE`, so a drag records nothing on its
  way, and a size at which the recording is not placed is its
  problem until the window leaves it
  ([Where a recording is placed](State-machines.md#where-a-recording-is-placed)).
  The view carries the size the recording is placed at (`at`), which the
  page says when it is not the size the region was drawn at, and scales the
  outlines of the last look by. Shapes scale to the grid, so a character
  kept at one window size is the same shape at another and is kept once. A
  wrong side records other pixels at another size, which review shows as
  readings that are not the value's: that is why the region's side is the
  value's where there is one, and why the rule is in one place.
- **Signs in several marks.** The reader splits characters at columns with no
  ink. A sign whose marks share no column, such as a `%` drawn as two dots
  and a stroke apart, is one shape for each mark, each time alike, and no
  one-character label can teach it.

The page works out what the shapes mean, because the labels live there
(`lib/review.ts`, `lib/discovery.ts`). A reading's text names its shapes
when it has one character for each. From that, while recording and in
review, the page shows the characters the reference reads that nothing
shows, using the [expected characters](#behavior-the-guide-leaves-out) and
`coverage`; the ones only the text reader's unchecked guesses show; and the
ones the reference knows or a reading the user checked shows. A reading is
checked once the user edits it, which **Keep all** does to every reading, or
keeps it with the **Keep** button. A guess is never counted as learned: a
character is learned only when the user keeps its reading and the reference
learns it as before.

In review, a reading adds the shapes no other kept reading teaches
(`additions`). Going through the kept readings in order, one whose every
shape another still shows is dropped, and each shape counts for the first of
the rest that shows it. A reading that adds nothing starts left out. Three
rules keep that default from hiding anything:

- **A start is decided once** (`decide`). Review decides a reading's start
  when it first shows the reading with its text read, against the readings
  the user edited and the ones decided before, which stay as they are. After
  that only the user changes its **Keep**. A text that arrives later decides
  its own reading alone.
- **Texts are compared on every shape** (`disagreements`). When two
  readings' texts give one shape two characters, both are flagged, kept or
  left out, and neither starts left out. With both kept, the owner's
  `review_problems` flags the later one as it always did, and **Keep**
  waits. The owner stays the authority for what is kept; the page's
  comparison is what reaches the readings that are left out, and it does not
  hold **Keep** back by itself.
- **What is left untaught is named** (`untaught`). When the only readings
  whose text could teach a shape are left out, by default or by the user, a
  notice above the readings names the characters and offers the readings to
  keep for them, worked out against the current edits. It describes the
  **Keep** button too. It does not stop the user: leaving a character out
  can be what they want.

Review lists the readings that add shapes first, in an order that follows
the shapes alone, so tiles stay put while the user types.

Kept readings are named by index in the spec the UI sends, so their pixels
never cross into the UI except as thumbnails. A reference learns its saved
pictures first, then the kept readings, then the labeled screenshots, and
saves the new ones as samples after its old ones. Review sends the characters
it would save and asks which kept readings it could not learn, such as one
whose text has more characters than its picture shows. The owner learns the
saved pictures and the boxes, then each reading, and leaves out each reading
that fails. A shape typed as `l` in one reading and `1` in another is no
failure: the later reading's text is learned, and review flags both
(`disagreements` in `lib/review.ts`) so the user can fix the wrong one.
**Record more** goes on with the stopped
recording only when the region and window size are the
ones it was recorded with, and otherwise says so rather than start over. The
window size is the one the region was drawn at, not the one the window has
by then. The
UI then offers **Use its settings**. A reference reads at its first box, so
its recorded box goes back where the recording read
([Recording](State-machines.md#recording)). Kept readings are lost only on a discard,
on **Change window**, or when the flow is left; a closed window keeps them
for review. **Back** and Escape leave
review without keeping, and review's edits stay for the next one.

### Finding more like it

[Find more like it](References.md#find-more-like-it) searches the screenshot
the selected box is on for more text like the box shows
(`recording/find.rs`). It takes the box's tone (`DigitReader::tone`): the
color a read finds the box's text in, or, where that text is no one color,
whatever is unlike the box's background, which the pixels around the box
give as they do for a read's region. The screenshot's ink is every pixel of
that tone (`Tone::ink`). It takes the band of inked rows with the most ink
in the region with `Ink::line`, the rule a read finds its line by, so the two
cannot differ. A search for text of no one color finds text on the box's
background alone: text on a panel of another color is ink together with its
panel, too tall a blob to be a run. It joins touching ink, corners included, into blobs, leaving
out blobs taller than a quarter of the screenshot (`TALLEST_PART`), or than
twice that band's height where that is taller, such as a panel in the same
color.
The sample's height is its tallest blob centered in the region,
and a run's is its tallest blob, so a comma or a mark below the characters
measures neither.

The search looks for one size of text at a time (`sizes_among`): the
sample's height first, then each other height a blob has from 8 pixels up
(`SHORTEST_OTHER_SIZE`), largest first, where heights within 15% of one
another (`SIZE_PERCENT`) are one size. For each size, the blobs up to twice
as tall, or for the sample's size up to twice the sample's line, whose rows
meet and that start no further than the size past each
other join into a run of text, and a run whose tallest blob is within 15% of
the size is text of that size (`sized_runs`). The blobs that joined it are
left out of the sizes after it; a blob that only lies inside its bounds
joined nothing and stays for them. So the look for another size takes no
ink from text of the sample's size, and the marks and parts of larger characters, such as a comma
or the rings of a percent sign, stay with their text and are no small text
of their own. Runs are looked up by bands of rows and dropped from the
lookup once the next blobs start too far right of them, and filling the
blobs is most of the work, so the other sizes add little. A
recording of the whole window joins runs the same way, for the sizes of its
examples, smallest first.

A run that touches neither the region nor a find added already is a find,
unless an earlier search on the screenshot offered a find at the same
region, margin included, and the user didn't add it (`passed`). Only that
exact region is skipped, so text inside a large find the user passed over,
such as part of the scene, is still found, and the search counts the finds
it skipped that way. A find's margin is a quarter of the height of its own
tallest character, not of the size the search took the run for, which
follows the sample. So a search from a box of another size skips the run
too when it joins the same ink into it. Which ink a run joins
follows the sample, its size and its tone, so such a search can
offer a passed-over find again where it joins the run differently. Finds of the sample's
size come first, then each other size from the one nearest the sample's,
and each size's go top to bottom, then left to right.
The first 12 (`MAX_FOUND`) are kept, each of another size with how tall its
characters are, and the rest are counted. A reference reads other sizes
than it learned ([Matching](Screen-regions.md#matching)), and the finds of
other sizes are how one screenshot shows it small marks at their own size.

The owner keeps the search (`owner/found.rs`) with each find's pixels and
the pixels around them, and sends each find's ink to the text reader. It
cuts a find's ink and characters as a reference cuts a box at the find's
region (`digits::cut`), with the pixels around the region, so a find shows
the characters that the box it becomes shows. A new search replaces it, and
dismissing,
adding, **Change window**, picking another window, or leaving the flow
forgets it; reads already
queued for a forgotten search still run, and their text is dropped. Pictures
of finds are asked for by the search's number, so an answer for a replaced
search is empty. The UI lists
the finds that may show the characters the reference reads, every find
while it reads every character it learns (`fitsNeeds` in `lib/found.ts`),
polls while text is still being read, and asks which kept
finds the reference cannot learn (`found_problems`), learning them after the
draft's own boxes the way review learns recorded readings. Added finds become boxes of the draft
(`lib/boxes.ts`), each a label with a `region` of its own on its screenshot,
which the reference cuts instead of the spec's region, so they save as
samples like any box the user drew.

### Saved pictures a reference can't learn

A reference learns its saved samples again on each save and each trial,
before its kept readings and then its boxes (`CharactersSpec::learn`,
`saved::reader`). Each lesson is the user's word for its shapes, so the
newest wins: a shape learned as another character takes the newest
lesson's character (`DigitReader::learn`), and a box, whose text the user
always types, comes after the readings, whose text may be AppyTappy's
guess. A shape unlike the ones learned for its character is one more
glyph of it, so a character can have several shapes. A save writes only
what `saved::reader` learned from the very bytes it writes. A sample
teaches the reference nothing when no color of it splits into as many
characters as its text has, as a picture cut without the pixels around its
text can. A
picture that is missing from the
application's folder teaches nothing either. The user sees no screenshot
or box for such a sample, so the editor shows it
([Saved pictures it can't learn](References.md#saved-pictures-it-cant-learn)).

The page asks which saved samples fail (`unlearned_samples`, `useUnlearned`
in `lib/useUnlearned.ts`) and fetches each one's picture
(`sample_picture`). The owner learns the saved samples in order and leaves
out each one that fails, so the ones after it are judged on the ones that
worked (`SavedReference::unlearned`): a reference without the samples it
names learns every sample it keeps.
[Saved pictures a reference can't learn](State-machines.md#saved-pictures-a-reference-cant-learn)
has the states.

**Remove** adds the sample's picture file name to the draft's `dropped`
list, which goes with every spec the editor sends (`CharactersSpec.dropped`,
`ReferenceSettingsSpec.dropped`). The owner leaves those samples out before
it learns or judges anything (`SavedReference::without`), and a save
writes the reference without them. New pictures, for references, values,
redraws, and size fixes, take names no picture in the application's saved
file has, including samples marked for removal. Writing a picture cannot
overwrite one the saved file still names if the save fails. After the file
commits, the store removes the pictures it no longer names. A reference
needs at least one sample.

Every `CharactersSpec` is taught in the reference's own editor, so a learn
error on a saved sample there points at the list and names no reference to
open (`SpecError::SavedLearn`, and `SpecError::MissingPicture` for a
picture that is gone). An error on a box or a reading the draft adds stays
the box's own (`SpecError::Learn`). A value that reads with the reference
names it and says to edit it on the References page
(`SpecError::ReferenceLearn`, `SpecError::MissingSample`, from
`sample_problem_of`), since a reference is changed only there. While the answer lists a sample,
**Save reference** waits and says so (`referenceSave` in
`lib/teaching.ts`), so settings alone, which no trial judges, are not sent
to be refused. The answer marks a sample whose picture is missing
(`UnlearnedSample.missing`).

Resuming a draft opens the reference as it is saved now. The user reviews
saved-picture removals again because the same file name and label can
belong to different pixels after another save.

The owner decisions behind this:

- Listing only the samples that fail keeps the editor as it is for a
  reference that learns everything. Listing every saved sample was weighed
  and left out: a recorded reference has many, and the ones that learn need
  no action.
- The user removes a sample; a save never drops one on its own, since that
  would lose characters the user taught without saying so.
- The samples stay cut as they were saved: the region and the pixels
  around it, which say what the background is.

### Look-alike characters

Two learned characters whose shapes match each other, as a reading matches
a shape (`DigitReader::lookalikes`), are characters the runtime cannot
tell apart: a read takes a shape only when no other character's glyph is
about as close, so it reads neither. A wrong label does this most often.
The page asks the
owner for the pairs of the reference it teaches once its samples rest for a
quarter of a second (`reading_risks`, `useReadingRisks` in
`lib/useReadingRisks.ts`), and the editor warns about the pairs with a
character the reference reads (`neededPairs`). A pair with only one such
character is still a risk: a read can take a shown letter or symbol it
doesn't read for a kept lookalike. A reference that reads every character
it learns takes what the values that read with it need (`readersNeed`).
[Reading risks](State-machines.md#reading-risks) has its
states. Only the setup app checks this, so the runtime is unchanged.

The References page asks the same of each saved reference, once its row
shows (`saved_reading_risks`, `useSavedRiskMark`), and
marks the row (`RiskMark`). The owner learns the reference from its saved
pictures for each ask, on its own thread.
[Saved reference marks](State-machines.md#saved-reference-marks) has the
states.

### Checking characters

[Check characters](References.md#check-characters-one-at-a-time) goes by
shape instead of by place, since the text reader misreads one shape the same
way wherever it shows. `DigitReader::placed` gives each shape of a picture
with the columns it came from, and `recording/character.rs` gives the shape
a name, a hash of it, so the UI can tell that two places show the same
shape without holding shapes. Finds (`FindView`) and recorded readings
(`ReadingView`) both carry them, and `box_characters` answers them for a
box of the draft.
`lib/confirm.ts` groups the shapes by the character the places' texts give
them and turns each answer into edits of those texts and ticks, so the check
keeps no texts of its own, and the list of finds and review show what it
wrote. An answer edits only the shapes it is about, in the turn that gives
it and in each place whose text is read afterward, so a text typed by hand
afterward stays and reopens the question instead.
[Character check](State-machines.md#character-check) has its states.
A step's keys send the same turns as its buttons: `checkKey` in
`lib/checkKeys.ts` says what a key answers with, given what has focus and
which buttons the step shows, and `StepAnswers` in `CharacterCheck.tsx`
renders the buttons and listens for the keys.
A character typed in **It is** but not entered is committed first, by Alt+S
or Alt+B as by a click on **Skip** or **Back**, and the check stays on the
step.

### Recording looks

[Recording screenshots](Values.md#record-screenshots) is for the checks that
are set up on screenshots: a state, a bar fill, and a color
(`recording/looks.rs`, `owner/looks.rs`). A frame is cut to the region and
compared with every look the recording knows. Each look is an `ImageMatch` of
the whole region, the comparison a state check makes with a state's whole
picture: two looks are the same when the average difference of their red,
green, and blue is at most the tolerance. A frame that shows a look it does
not know is kept whole in the screenshot store, like a screenshot the user
takes, so every tool that works on a screenshot works on it. Only the crop of
a frame is compared; the window's whole content is copied only when it is
kept.

- **The whole region.** A state check with **Ignore the background** compares
  only the pixels each state selects, and a recording does not: it has no
  selection to compare within, since a state gets its selection on a
  screenshot the recording has yet to keep. So a changing background behind
  the thing makes most frames new looks, which stops the recording at its
  limit, and a small change in a large region can stay within the tolerance
  and never be kept. Comparing within the draft's state selections is left
  out.
- **Sensitivity.** The UI sends the tolerance when the recording starts
  (`lookTolerance`). For a state check it is the check's own **Tolerance**,
  so one control adjusts both. A bar's and a color's own tolerance compare
  colors, not looks, so they record with 16, the tolerance a state check
  starts with.
- **What it knows.** A recording starts knowing the region on every screenshot
  of the same window size that the session holds, taken or recorded. So the
  look of the screenshot the region was drawn on is not kept again, and
  recording again keeps only what is new. A screenshot removed since is not
  known, so its look is kept again if it shows.
- **Bounds.** A recording keeps at most 16 screenshots (`MAX_LOOKS`, the most
  states a check holds), then stops with the limit as its problem. A screenshot
  is a whole window at four bytes a pixel, about 8 MB at 1920 by 1080, so one
  recording holds at most about 130 MB there. Each new recording may keep 16
  more, and the screenshots the user takes have no limit; removing a
  screenshot releases it at once, and the capture's end releases all of them.
- **Cost.** A comparison is one pass over the region for each look known,
  until one matches, on the owner thread, which also answers the UI. After
  each comparison the recording rests four times as long as that frame took
  from arriving to compared (`REST`), and a frame that comes meanwhile only
  becomes the preview. So comparing takes at most a fifth of the owner
  thread's time, whatever the region's size and the number of looks, and less
  while the thread is behind, since a frame that waited took longer. A frame's
  wait behind a slow command counts too, so a recording rests longer after
  the owner was busy, while the panel still says it records. Frames
  cannot pile up behind it, and a command waits for one comparison at most:
  one pass over the region for each look known. A small region has every frame
  compared. A large one that shows many looks has fewer frames compared, so
  it can miss a look that shows only briefly.
- **Review.** There is no review sheet: the UI lists each kept screenshot in
  the strip as the recording reports it (`useLookRecording`), marked as
  recorded, and the user keeps or removes them there. The owner refuses to
  remove a screenshot while a recording of looks records, and the UI says so:
  the recording knows each look it kept and would not keep a removed one
  again. Stopping shows the first kept screenshot that the strip lists, and
  the panel counts what the recording kept against the strip. A stopped recording only says what it kept and why it stopped;
  discarding it, or starting readings in the reference editor, leaves its
  screenshots in the strip.

### The text reader

The text reader guesses each new reading's text, and each find's, so review only needs corrections
(`recording/ocr.rs`). It is `TextReader` in
`crates/sources/src/screen/text.rs`, which wraps [`ocrs`](https://github.com/robertknight/ocrs), a
pure-Rust neural text reader, so it reads the same on every system without the
operating system's OCR. Only its recognition model loads: the region holds one
line, so there is no text to find first. It runs on a thread of its own, because
a read takes tens of milliseconds and the owner answers the UI in microseconds,
and only for new readings, a few times a recording. It gets each reading's ink
as black text on white, whatever the application's colors,
cut to the rows the number reader takes as the line of text
(`Ink::line`) and the nearest mark on each side of them (`Line::of` in `screen/text/line.rs`),
with two pixels of white around it. The model takes a line cut close to its
text, as the lines it learned from are, and scales it to its input height.
White before the first character wider than about a fifth of the line's height
makes it drop or double that character, so `98.6%` reads as `8.6%`; white
above and below shrinks the text it sees; and ink that touches an edge reads
worse. Two pixels keep the ink off the edges at every text height.
A mark is a short block of inked rows, such as the dot of an i or an accent
that the text reader needs to tell letters apart: no taller than half the
letters' height, with at most a quarter of their height of blank rows, and at
least one, between it and them. Only the nearest mark on each side joins, so a
column of stray pixels adds at most one block on each side. Another line of
text is usually taller and further away, so it stays out, but one that the
region cuts to a few rows close to the letters joins like a mark, since the
region is meant to hold one line. Text for a recording or a search the user discarded or
replaced is dropped by its number, and a queued job of a recording or search
that a newer one of the same kind replaced is skipped without reading it. The runtime reads
numbers with the shapes the user's labels and kept readings taught it ([Screen
regions](Screen-regions.md#checks)), and asks its own text reader only about
a shape that a reference set to guess has not learned
([Guessing](Screen-regions.md#guessing)).

Its model, `text-recognition.onnx`, is in a `models` folder beside the setup
app's program, where [the installer](Installer.md) puts it. It loads on the
first reading, so a session that never records never loads it. When it cannot
load, recording still works and each reading says why, for the user to type
its text. For a development build, `mise run ocr:model` downloads it, checks
it against the hash pinned in `.config/mise/conf.d/installer.toml`, and copies
it beside the debug build.

The reader's guesses are tested with that model: a test in `recording/ocr.rs`
reads each row of `tests/fixtures/readings.png`, a region as a recording crops
it, and expects the exact text. The rows are numbers whose first character a
wider margin drops or doubles, a single character, letters with a dot and a
descender, dark text on light, and small text. The tasks that run the setup
app's tests depend on `ocr:model`, which downloads the model when it is
missing, and the test fails without it. CI caches the model under a key that
follows the task that pins its hash. The test looks for the model in
`apps/setup/src-tauri/models`, or where `APPYTAPPY_TEXT_READER_MODEL` says,
which the [mutation lanes](Rust-standards.md#mutation-testing) set. The root
manifest optimizes the crates that run the model in debug builds too, where a
line otherwise takes most of a second to read.

## Window matching

[How AppyTappy finds the window](Applications.md#how-appytappy-finds-the-window)
gives the patterns, the must-match fields, and the fallback. The file stores
them as `mustMatch`, with a flag for the title and the class, and `fallback`:
`none` or `executable`. The executable always has to match, because the
runtime attaches to an application by its process's executable. A window
qualifies when its executable and every required field match.
`WindowDef::check` refuses an empty executable pattern, one that matches
nearly every program, such as `*` or `*exe`, and an empty pattern for a field
that must match. The setup app saves no such match, and the runtime does not
load a file that has one. Fallback
windows count only when no window qualifies. Windows rank by fewer missed
fields, then by the title matching. On a tie the runtime keeps a window of
the process its session already follows, and the window it reads while that
shows, and otherwise takes the first that Windows lists, usually the
front-most, that is not minimized
([Lifecycle](Architecture.md#lifecycle)). The setup app marks as the best
match the window a new session would read, and watches a value, shows a
picture-in-picture panel's readings, and finds a click's target in that
window.
The setup app uses the match to show which applications are running, and the
runtime finds each application's window with the same rules. A value's region
is drawn at one window size, and the runtime reads it at another by
scaling it, or only at a size it was drawn at, as its application's
`sizeChanges` says ([Window sizes](Screen-regions.md#window-sizes)). When
the window closes or changes size, the runtime forgets the values it read.
Each automation stays as it was until the values read next show whether its
condition still holds, so it neither runs again nor undoes what it changed
while the window is out of sight.
A value that does not read at the window's size is not read. Once the
window has settled at that size, the runtime logs why and that the window
should be resized or the value fixed at that size, each reason once until
the value is read again.

## Saved files

Drafts are kept apart from these files, in `%LOCALAPPDATA%\AppyTappy\drafts\`,
so the runtime never reads them ([Drafts](#drafts)).

Each application is a folder in `%APPDATA%\AppyTappy\apps\`, named by an ID
made from its executable, such as `example`. The folder holds `app.json`
and the pictures it needs: each reference's labeled screenshots, cropped to
the region or to an added find's own region, then its kept recorded readings, named `ref-{reference}-{n}.png`;
and each state check's pictures, named after its value and the state's
place, such as `status-1.png`, and transparent where the state's selection
leaves the background out
([Saved pictures](Screen-regions.md#saved-pictures)). A fix's pictures add
a number, such as `status-2-1.png`, and so do the pictures of a drawing
whose states an edit took again. Each new set takes the smallest number no
saved picture of the value has, so a save never overwrites a picture the
saved file still names.

```json
{
  "format": 1,
  "name": "Example App",
  "window": {
    "title": "Example App*",
    "class": "ExampleWindow",
    "executable": "Example.exe",
    "mustMatch": { "title": false, "class": false },
    "fallback": "none"
  },
  "sizeChanges": "often",
  "antiCheat": "none",
  "overlay": { "enabled": true },
  "checked": {
    "build": { "version": "1.4.2.0", "size": 48234496, "modified": 1762500000 },
    "at": 1762600000
  },
  "values": [
    {
      "id": "progress",
      "name": "Progress",
      "origin": { "kind": "imported", "file": "appytappy-example-app.zip" },
      "screen": {
        "windowSize": { "width": 1920, "height": 1080 },
        "region": { "x": 1146, "y": 14, "width": 74, "height": 38 },
        "check": {
          "kind": "number",
          "reference": "percent_font",
          "whole": true
        },
        "pin": "topRight",
        "readingArea": true,
        "fixes": [
          {
            "windowSize": { "width": 3440, "height": 1440 },
            "region": { "x": 2990, "y": 18, "width": 99, "height": 51 },
            "images": []
          }
        ]
      }
    }
  ],
  "references": [
    {
      "id": "percent_font",
      "name": "Percent font",
      "origin": { "kind": "recording" },
      "characters": "0123456789.%",
      "samples": [{ "image": "ref-percent_font-1.png", "text": "87.5%" }]
    }
  ]
}
```

The automations live in one file, `%APPDATA%\AppyTappy\automations.json`.
Each names its value by application ID and value ID:

```json
{
  "format": 1,
  "automations": [
    {
      "id": "pause_music_near_the_end",
      "name": "Pause music near the end",
      "enabled": true,
      "when": { "app": "example", "value": "progress", "is": "atLeast", "target": 90.0 },
      "actions": [
        { "kind": "media", "command": "pause", "app": "Player.exe" },
        { "kind": "volume", "percent": 20, "app": null },
        { "kind": "keys", "keys": "Ctrl+Shift+M" }
      ],
      "undo": ["putBack", { "action": { "kind": "keys", "keys": "Ctrl+Shift+U" } }],
      "cooldownMs": 0,
      "releaseMs": 1000
    }
  ]
}
```

An application's `checked` is the build of its executable that its values were
checked against, and `at` is when, in seconds since 1970. A build is the
executable's file version, which is left out when the file has none, its size
in bytes, and when it was last written, in seconds since 1970; two builds are
the same only when all three match. The setup app records the running build
when it saves an application's first value, and when the user selects **Mark
as checked**. It leaves `checked` out again when
the last value is deleted or the window match's executable changes, since the
build was of the values or the executable that are gone. The Values page shows
`checked`'s version and day, and warns while a different build runs, as does
the runtime's log, as [Build detection](Architecture.md#build-detection)
describes.

Each value and each reference has an `origin`, how it was made, which is
`byHand` when the file leaves it out. Its `kind` is `byHand`, `recording`, or
`imported` with the name of the `file` it was imported from, which is empty
in a [shared file](#sharing).

- A value is `recording` when a recording of looks kept a screenshot it is
  set up on: the one its region is drawn on, or one a state's picture is
  taken from (`check_spec::origin`). `Screenshots` in `screenshots.rs` holds
  which screenshots a recording kept, and a [draft](#drafts) keeps that with
  them, so a value finished from a draft on such a screenshot is
  `recording` too.
- An edit that keeps a value's region keeps its `origin`, and one that draws
  the region again sets it as for a new value. A fix leaves it alone.
- A reference is `recording` once a recorded reading, or a box on a
  screenshot that a recording of looks kept, teaches it. A reference that is
  `imported` stays so whatever is taught in it later, since most of what it
  learned still came with the file.

Only the setup app reads an `origin`, to show where a value or a reference
came from, so no rule covers it and a file loads whatever it holds.

The settings live in `%APPDATA%\AppyTappy\settings.json`. A setting the
file leaves out takes its default:

```json
{
  "format": 1,
  "readInterval": { "fastestMs": 16, "slowestMs": 500 },
  "screenshotShortcut": "F9"
}
```

An application's `sizeChanges` is `often` or `rarely`, and `often` when the
file leaves it out. A value's `pin` is one of `topLeft`, `topCenter`,
`topRight`, `middleLeft`, `center`, `middleRight`, `bottomLeft`,
`bottomCenter`, and `bottomRight`, and is guessed from where the region is
when the file leaves it out. Its `readingArea` is `true` when the region was
drawn as a reading area and left out otherwise; only a number or bar fill
check may have it, and it changes nothing the value reads. Each of its `fixes` has its own window size and
region; a state check's fix lists `images`, a picture for each state in the
check's order, and a number check's fix may name its own `reference`.

A reference's `characters` is the characters it reads, such as
`"0123456789.%"`, and is left out when it reads every character it learns.
A number check's `characters` is the characters the value needs of its
reference, such as `"0123456789%"`, and is left out when it reads every
character the reference reads. The value reads only the characters both
lists hold. Whitespace in either does not count, and neither does a
character the reference has yet to learn. A check that names characters
names at least one, or the file does not load; a value whose reference, or
whose fix's reference, reads none of them, or knows none of them, is not
read. The
setup app writes each character once, the digits first, then the rest by
code point. Its live check reads with the same glyphs, since `saved::build` chooses
them for both.

A reference takes only the keys above. Any other key stops the file
loading, as everywhere else in the file, but for three: `expects`, a
list of characters, and `ink` and `tolerance`, a text color and how far a
pixel may be from it, are read and forgotten, so the next save leaves those
keys out (`ReferenceKeys` in `appytappy-config`). The exception is for the
owner's saved files, and the three keys go from `ReferenceKeys` once they
are saved again.

An application's `overlay` is its picture-in-picture setting, left out until
the user first turns the panel on. `enabled` says whether the panel shows,
and once the panel has been moved its `panel` holds its place and size in
screen pixels, as `x`, `y`, `width`, and `height`. It takes no other key but
one: a `mode` key, which no setting has, is read and forgotten, so the next
save leaves it out (`OverlayKeys` in `appytappy-config`). The exception is
for the owner's saved files, and the key goes from `OverlayKeys` once they are
saved again.

A yes-or-no condition has `"is": "equals"` or `"notEquals"` and a `true` or
`false` target. A state condition has the same comparisons and a state's name,
or `"none"`, as its target. A state check is saved with its states in order:

```json
{
  "kind": "state",
  "states": [
    { "name": "Paused", "image": "status-1.png" },
    { "name": "Live", "image": "status-2.png" }
  ],
  "tolerance": 16
}
```

An action's `app` is `null` for whatever is playing, or for the whole system's
volume.

A click that looks for a picture names it by file name, and the picture is in
the `clicks` folder beside `automations.json`, named `click-{n}.png`.
[Pictures kept](#pictures-kept) says what each picture holds and when it is
removed.

`AppFile::parse` reads a file's `format` before anything else, so a file of
another format says which format it has instead of naming a field this
format lacks.

`appytappy-config` owns the formats (`app_file.rs`, `automation_file.rs`,
`settings_file.rs`), the IDs and picture file names (`names.rs`), and the
files (`store.rs`). Each save writes a temporary
file and renames it over the old one, so a crash never leaves half a file; a
later save in that folder removes a temporary file that a crash left between the
two steps, once it is ten minutes old. A file that cannot be read is listed with
the reason and left alone; an automations file that cannot be read as a whole,
such as one with another format version, is not replaced: until it is fixed, the
setup app saves no automations, removes no application, and edits or deletes
no value, because it checks that file to see whether an automation still uses
the application or value. One automation that breaks a rule on its own, such as
after a hand edit, is kept in the file and listed with its problem, and nothing
runs it; the user can turn it off or delete it, and the others keep working.
Saving an automation, turning one on, and listing them all ask
`Runnable::new` in `appytappy-sources`, which runs `AutomationDef::compile`,
builds the value it watches with `saved::build`, and fits each click's picture,
the same check the runtime runs. Setup and the runtime use each automation's
ID for **Run once**. When they read the file, both reserve every valid ID
before assigning a unique ID from the automation's name to each invalid or
duplicate ID, preserving the first valid occurrence of each ID.
This happens before filtering disabled or broken automations, so the
editor and the runtime agree on which rule to run. The next save writes
the repaired IDs. Saving a value reads it
back with `saved::build`, from its new pictures and those already saved, as the
runtime will, and refuses it if the runtime could not read it. A new
application's anti-cheat class starts as `unknown`, which blocks key press
and click actions until the user sets it
([#11](https://github.com/TheLunchTrae/appy-tappy/issues/11)).

## Sharing

Export on the Applications, Values, and References pages, and **Export
everything** on the Settings page, write one file; **Import** reads it
([Sharing](Sharing.md) in the user guide). `src-tauri/src/sharing.rs` owns
the file, and `owner/sharing.rs` the four commands: `preview_export`,
`export_shared`, `read_shared`, and `import_shared`.

A shared file is a zip file with `share.json` and a folder for each
application, numbered from 1. `share.json` holds the layout's `format`, 1,
and how many `apps` the file holds; a file without it, such as one application's
folder alone, is not a shared file, and one of another format is refused. Each
folder holds the application's `app.json` and each picture that file names, flat.
When the file holds automations, `automations.json` lists them in the
automations file's own format, and `clicks/` holds the pictures their clicks
look for. Each names an application by its folder's number (`app_label`)
rather than by ID, since an import gives each application an ID of its own,
and is turned off. `Shared` is the file read, `SharedApp` one application in
it, and `SharedAutomations` the automations. What the user exports picks what
each `app.json` holds (`ExportScope`):

- `app`: the saved application whole.
- `value`: the application with only that value and the references it reads
  with, in its check or in a fix (`ScreenDef::reads_with`).
- `reference`: the application with only that reference and no value.
- `everything`: each saved application whole, one folder each, without those
  whose file cannot be read.

The automations an export holds are those that watch a value it holds
(`shared_automations`). One that also clicks in an application the file does
not hold stays out, and so does one that cannot run with what the file holds,
as `check_automation` says. **Export everything** leaves out the applications
whose file cannot be read, and with them the automations that watch them.
`preview_export` answers the names of those that
go and of those that stay out, with why, so the export dialog can say so
before anything is made. A reference holds no automation, since only a value
is watched.

Each keeps the window match, the size changes, the anti-cheat class, `checked`,
and each `origin`, with an empty `file` for a value or a reference that was
itself imported, since that names a file on its maker's machine. It has no
`overlay`, which holds where a panel is on one machine's screens. `ZipPack` in
`zip_pack.rs` packs it, as it packs the [debug bundle](#debug-page).

An imported file is a trust boundary, so `Shared::unpack` holds it to what a
saved file is held to and takes nothing else from it:

- It reads only `share.json`, the `app.json` of each folder it counts, and
  the pictures each of those names. Any other entry is ignored, so nothing
  else in the zip file reaches the disk. A picture's name passed
  `AppFile::check`, so it has no separator and cannot leave the
  application's folder. It reads each `app.json` before it looks for the
  next, so a count larger than the file holds stops at the first that is
  missing.
- It reads no file larger than `MAX_SHARED_BYTES`, 16 MB, and unpacks no more
  than that in all. Each entry is read only as far as what is left of that
  budget, whatever size the entry claims.
- `AppFile::parse` checks each `app.json` as it checks a saved file, so a file
  of another format, or one that breaks a rule, is refused with the same
  reason.
- A zip file with two entries of one name is refused, since which one is
  read would be the zip reader's choice.
- A picture an `app.json` names and the zip file lacks is refused by its
  entry's name.
- Each picture's size comes from its PNG header as it is read, and nothing
  is decoded until all of them, in every folder, together hold no more pixels
  than `LARGEST_PICTURE`, 7680 by 4320, the most one picture may hold
  ([Saved pictures](Screen-regions.md#saved-pictures)). A picture's pixels
  can cost thousands of times its file's bytes, so the 16 MB budget bounds
  none of them. An 8K display's worth is far more than a definition's crops
  of a window hold. A picture without a PNG header, or larger than AppyTappy
  reads, is refused with the value or reference that names it, in the words
  a saved file's would be.
- Reading the values decodes each picture once, so the pixels the pictures
  hold are the pixels it decodes. Each picture has one place that names it,
  and one `saved::Readers` builds each reference's reader once, however many
  values and fixes read with it. The automations' check builds no value's
  check again, since reading the values already did, and each click has a
  picture of its own, counted in the budget, which it decodes once. So
  however many automations watch one value, the file decodes no more pixels
  than the budget.
- Each picture takes the name the setup app gives it: `sample_name` for a
  reference's samples in order, and `state_image_name` for a value's states,
  with each fix's pictures in the set of its place among the fixes. The file's
  own names only find the entries. A file made elsewhere could name one
  picture for two values, or name a value's picture as another value's next
  one, which a later save would overwrite; after the renaming each picture
  has one owner, and `AppStore::save` knows every name it may remove.
- `saved::build` reads each value from the pictures, and `saved::Readers`
  each reference, as the runtime does and as saving a value does, so a file
  with a value the runtime could not read is refused.
- `automations.json` is read with `AutomationsFile::parse`, so one of another
  format is refused. Each click picture is taken as the values' pictures are,
  counted against the same pixel budget, and named `click-1.png`,
  `click-2.png` and on in the order the clicks come, so the file's names only
  find the entries in `clicks/`. Each automation is turned off.
- Each automation is checked as `Runnable::new` checks one for the runtime
  and for saving an automation, against the file's applications by their
  labels (`OpenApps`): `AutomationDef::compile`, then `click_searches` for its
  click pictures (`check_automation`). An automation that watches or clicks in an application the
  file does not hold, watches a value it does not hold, or breaks a rule of
  the automations file is refused with its name. The check treats every
  application's anti-cheat class as `none`: the user picks a new
  application's class and an application that is added to keeps its own, so
  the class in the file decides nothing. An automation that presses keys or
  clicks in an application whose class is not `none` is saved, and shows on
  the Automations page that it cannot run until the class is `none`.

`pack` holds what it exports to the same rules. It packs each picture as it
reads it and stops at the first that takes what the zip file holds past
`MAX_SHARED_BYTES`, so it reads no picture after that one, and it reads no
picture beyond one byte past `MAX_SHARED_BYTES`. It then reads back what it
packed with `unpack` and refuses what that refuses, such as pictures that hold
more bytes or pixels than an import reads. So what AppyTappy exports is what
it imports; a property test packs and unpacks generated definitions. A refused
export says what to change when the pixels are the cause.

`read_shared` answers each application of the file with a name for a new
application that no saved application, and no application before it in the
file, has, and the saved applications whose window match names the same
executable, ignoring case (`SharedAppView::matches`). The page starts each
application on the first of those, or on a new application when there is none.

`import_shared` unpacks the bytes again and takes one `AppImport` for each
application, in the file's order; a list of another length is refused. It
sets the `origin` of every value and reference to `imported` with the picked
file's name, without control characters and the format characters that
reorder or hide text, which can turn a name around on screen, and at most 60
characters long. Then, for each application:

- `new` saves it as a new application, with the name and the anti-cheat class
  the user picked, never the file's class, as saving a new application in the
  application editor does (`AppStore::create`). It makes the folder under a
  new ID from `new_app_id`, never writes into one that is there, and removes
  it again when the save fails. When the ID's name is taken by something the
  store does not list, a file or on Windows a folder that differs only in
  case, it takes the next ID, and gives up after `NEW_FOLDER_TRIES` of them.
  The import refuses a name that a saved application has, or that another new
  application of the file takes. The page offers the file's class in the
  dialog unless it is `none`, which only the user's own pick sets
  (`classToConfirm` in `src/lib/sharing.ts`).
- `into` adds its values and references to a saved application
  (`sharing::add_into`). Each takes an ID from `new_value_id` or
  `new_reference_id` that the application does not use, and its name, or
  that with a number when the application has it already (`free_name`). A
  value's number check and fixes read with the new ID of the reference that
  came with it. The pictures then take their names again under the new IDs,
  and each value is read again at the saved application's size changes, so
  one that its window cannot read is refused. `add_into` answers each added
  value's new ID, so the automations that watch it watch it under that ID. A saved picture can outlive the
  ID that named it, such as one that a value's duplicate still names after the
  value is deleted, so an ID that owns the name of a picture the application
  names is taken too, and no added picture writes over one. The saved
  application keeps its window match, size changes, anti-cheat class, and
  `overlay`. One `checked` covers all of an application's values, so one with
  values keeps its own, and one without takes the file's when the file adds
  values.

Nothing is saved until every application of the file is ready, and then the
new applications are saved before those added to, and the automations last
(`automations::add_imported`). Each automation then names the applications
and values as they were saved (`relabel`), takes a name that no saved
automation has, or that with a number (`free_name`), and an ID from
`new_automation_id`, and is saved turned off, so none runs until the user
turns it on. Its click pictures are saved under new names from
`AutomationStore::add_picture`. When a save fails, the import removes the
click pictures it saved and the new applications, and saves each application
it added to again from its file before the import, which removes the pictures
it added. Since no added picture takes a name that was there, this leaves what was
there. The cleanup is best effort: the save's own error is the one reported,
and a removal or restore that fails too is left as it is.

The page reads the picked file and sends its bytes with both `read_shared`
and `import_shared`. The owner keeps nothing between the two, so there is no
pending import to go stale, and the import checks the same bytes it saves.
The file is each request's raw body, and the file's name or the import's
choices are JSON in its `about` header (`Upload` in `commands/upload.rs`,
`aboutHeader` in `src/lib/upload.ts`). As a JSON argument the file would be a
list of numbers several times its size, which Tauri parses whole before a
command can refuse it. The page refuses a file over the limit before it sends
it, and `Upload` refuses one before it copies it for the owner thread.

Four choices shape the file:

- **Automations come along, turned off.** An automation is often what a
  person wants to share, so it goes with the values it watches. Its actions
  act on the machine: they press keys, click, open programs, and play files
  by path. So the import dialog lists each one's every action and undo step,
  and an imported automation runs only once the user turns it on. Open and
  sound actions keep their paths, and the export dialog says the file holds
  them.
- **One file for every export.** A value or a reference is shared with the
  application it belongs to, since it reads only in that application's
  window, so every export is one or more applications, whole or in part, and
  one import reads them all.
- **A zip file, not one JSON file with the pictures inside.** Each folder in
  the zip file is the application's folder as it is on disk, a person can open
  it and look at `app.json` and the pictures, and the setup app already packs
  zip files with the `zip` crate, which reads them too. One JSON file would
  need the pictures as base64 text, a third larger and unreadable, and an
  encoder the workspace does not have.
- **No checksum and no signature.** A checksum catches only a damaged file,
  which the checks above catch, and a signature needs keys and a trust model.

## Drafts

A draft is an item the user saved before it was finished
([Drafts](Drafts.md) in the user guide). It is what its flow holds, written
down: the same state the flow would carry while it waits under another flow
or shows on screen ([Pages and flows](State-machines.md#pages-and-flows)).
The setup app keeps each in its own folder under
`%LOCALAPPDATA%\AppyTappy\drafts\`, named by an ID made from the time it was
first saved (`apps/setup/src-tauri/src/drafts.rs`). The folder holds
`draft.json` and, for a value, fix, or reference, the capture's screenshots,
each under the index it has in the capture, so the indexes of removed
screenshots stay empty: `recorded-{index}.png` for one a recording of looks
kept, which `restore_draft_screenshots` marks so again, and `shot-{index}.png`
for one the user took. A screenshot larger than
AppyTappy reads back is left out too, and `save_draft` adds a sentence to the
draft's to-do list to make the window smaller and take it again. The runtime never reads this
folder, so a draft never runs and the authoring files never hold an
unfinished item.

`draft.json` names the kind of flow that finishes it, the application it
belongs to, the saved item it changes (null for a new one), the name and the
sentences the lists show, the click pictures it names, and `state`: what the
flow had set up. Only the page reads `state`, marked with its own format and
kind (`apps/setup/src/lib/drafts.ts`). A draft whose `state` has another
format was saved by another version and can only be deleted.

What each kind keeps in `state`:

| Kind                     | What it keeps                                                                                                                                                                                                                                                                                                                                                                      | What it does not keep                                                                                                                  |
| ------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| Automation               | `AutomationSetup` (`lib/flow.ts`): the editor's whole draft, with each click's application, button, way of clicking, focus choice, and target, and the application chosen for the condition                                                                                                                                                                                        | A value or application flow the editor had opened, and what such a flow would hand back                                                |
| Application              | `AppSetup` (`lib/matching.ts`): the name, how the window is found, and how often it changes size                                                                                                                                                                                                                                                                                   | The window picked in the list                                                                                                          |
| Value, fix, or reference | `CaptureSetup` (`lib/captureDraft.ts`): the name, the step, whether the content may move, the check's whole draft (region, the screenshot it is drawn on, **Stays at**, tolerances, colors, states and their selections, labels, added found text, the reference, the characters it needs and **Whole number only**), and for a reference, the reference being edited and its name | A recording that runs or waits for review, the readings kept from one, an open **Find more like it** list, and the zoom of the picture |

Screenshots follow one rule, however they were kept: every screenshot the
capture holds when the draft is saved goes into the draft, those a
[recording of looks](#recording-looks) kept as well as those the user took,
and the strip marks the recorded ones again when the draft is finished. A
recording itself lives on the owner thread with the capture and is not
written: its readings and the looks it knows go when the flow closes. An
[edit of a saved value](State-machines.md#value-edit) is never a draft. It starts
from the value as it is saved and is checked against the automations that use
it when it is saved, so a copy kept for later would be a second, stale state
of a value that runs meanwhile. Its leave question says so and offers no
**Save as draft**. A fix adds a drawing at one more size and changes nothing
saved until it is saved, so it can be a draft.

A save writes the draft into a folder of its own, ending in `.saving`, with
each file flushed to the disk. It then moves the old draft aside, to a folder
ending in `.old`, and moves the new one into place. Listing the drafts tidies
up after a save that stopped: it puts an old draft back when that save's own
`.saving` folder shows the new one never took its place, keeping that folder
until the old one is back, and removes the rest. Deleting a draft first
removes what a stopped save of it left, so tidying never brings a deleted
draft back. A draft of changes to an
automation, application, or reference replaces any other draft of the same
saved item, and a save that cannot remove the older one still worked: the
page takes the newest. Fix drafts never replace each other and are not keyed
by window size, so a value can have several, each finished from its own row.
A fix draft copies how its value is read (`fixDraft`); once the value's
check, colors, or states are edited, the draft no longer fits it, and its row
says so and offers only **Delete** (`fixOutdated` in `lib/captureDraft.ts`).
A reference draft takes its reference again from the application's file when
it is finished (`refreshedEditing`), and only a reference's capture opens with
a reference editor.
Removing an application deletes the drafts that belong to it, and deleting a
value its fix drafts (`DraftStore::delete_where`), since nothing could finish
them; that is best effort, and one that stays says it can only be deleted. Finishing a draft opens its flow; a value, fix,
or reference asks for the window again, and once it is picked, the draft's
screenshots replace the session's, each under the index the draft's state
refers to. Saving the item deletes the draft.
[Pictures kept](#pictures-kept) says how long a draft's pictures stay.

## Pictures kept

AppyTappy keeps a picture only while something saved needs it. A saved value,
reference, or click needs one to read or to click, cut to the region the user
drew or to the box around text it found that the user added, and never the
rest of the window. A saved [draft](#drafts) needs the pictures its flow was
working on, so that the flow can go on: a capture's screenshots, each the
window's whole content, and an automation's click pictures. Nothing else outlives its flow: a
window's whole content otherwise exists only in memory while its capture is
open. The user guide says so in
[What AppyTappy keeps](Getting-started.md#what-appytappy-keeps).

### In memory

The owner thread and the page hold these for the picked window. All of them
go when its capture stops (`Owner::stop`): the user selects **Change window**,
another window is picked, or the flow closes: on **Discard**, **Cancel**, a
page tab, or the save of what the flow makes or of its draft. A reference
saved from inside a value flow leaves the flow, and so its capture, open.
Closing AppyTappy Setup ends the process. **Save as draft** copies the
screenshots to the draft's folder before the flow closes; the copies in
memory go with the capture all the same.

| What                               | Held by            | How much of the window                                    |
| ---------------------------------- | ------------------ | --------------------------------------------------------- |
| The newest frame                   | Owner              | All of it; each frame replaces the one before             |
| The live view                      | Page               | All of it, scaled down to `LIVE_MAX_WIDTH` at most        |
| Each screenshot                    | Owner and page     | All of it, and a thumbnail `THUMB_WIDTH` wide on the page |
| Each recorded reading              | Owner and page     | The region; a recording keeps at most `MAX_READINGS`      |
| Each look a recording knows        | Owner              | The region, once for each screenshot it knew or kept      |
| The check being tried              | Owner              | The region, once for each state                           |
| A new reading, for the text reader | Text reader thread | The region's ink, until it is read                        |
| Each find of a search              | Owner and page     | Its box; the page's is `CROP_WIDTH` wide at most          |
| A find, for the text reader        | Text reader thread | The find's ink, until it is read                          |

A capture holds as many screenshots as the user takes, and at most
`MAX_LOOKS` more for each [recording of looks](#recording-looks). A screenshot
the user removes goes at once. Setting up a click's
target is a capture like a value's, and its screen stops the capture when it
closes and each time it looks for the window again. A recording's readings
or looks also go when it is discarded or another replaces it; the screenshots
a recording of looks kept stay with the capture's others.

The automation editor's live reading, the picture-in-picture panels, and the
Values page capture only the regions of the values they read, as the runtime
does. The panels and the Values page keep the readings alone, and the live reading
keeps its value's region of the newest frame.

### On disk

| File                                  | What it holds                                                                                        |
| ------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| `apps\{app}\ref-{reference}-{n}.png`  | A reference's sample: the region of a labeled screenshot or kept reading, or a find's box            |
| `apps\{app}\{value}-{n}.png`          | A state's picture: the region, transparent where its selection leaves the background out             |
| `apps\{app}\{value}-{fix}-{n}.png`    | A state's picture in a fix: the fix's region, the same way                                           |
| `clicks\click-{n}.png`                | A click's picture: the region the user marked, transparent where its selection leaves out            |
| `drafts\{draft}\shot-{index}.png`     | A screenshot of a value, fix, or reference draft: the window's whole content, as the capture held it |
| `drafts\{draft}\recorded-{index}.png` | The same, for a screenshot that a recording of looks kept                                            |

The first four are in `%APPDATA%\AppyTappy\`, and a draft's screenshots in
`%LOCALAPPDATA%\AppyTappy\`, where the runtime never reads. A draft's
screenshots are the only files that hold more of a window than a region the
user drew. A draft of an automation names its click pictures in `draft.json`
and keeps them in `clicks` with the others.

A number, bar fill, or color value saves no picture of its own. Nothing else
AppyTappy writes holds pixels: the runtime's log and its [trace](Trace.md)
hold names, readings, and timings as text, `setup.log` holds each command's
name, time, and failure as text, never its arguments or its answer, and the
[MCP server](Development.md#tools)'s `screen_sample` answers the colors of
single points of the screen, at most `SCREEN_POINTS_LIMIT` a call. A
[debug bundle](#debug-page) copies the picture files above into the zip file
the user saves, a draft's screenshots among them, and only when the user
includes them. Each draft's `draft.json` goes in either way, as each
application's `app.json` does.

A sample of a labeled screenshot or a recorded reading keeps the whole region,
not only the box around its characters. A
reference takes each sample's background from the sample's
outermost pixels, as a read takes its region's, so its samples are cut with
the pixels around the box (`digits::cut`). A
state's picture is the whole region because that is what the check compares.
An added find's sample is the box the search cut around its text, with a
margin of a quarter of the text's height, and the margin
is the background the find's characters stand out from.

### Removal

- Each save of an application's file removes the pictures in its folder that
  the file as saved does not name (`AppStore::save`). So the pictures of a deleted value, fix, or reference
  go with it; a save that fails takes back the pictures it wrote, since the
  file still saved does not name them; and pictures left by a save that the
  program ended in the middle of go with the application's next save.
- A click's picture is written when its target is set up, before its
  automation is saved. Each save of the automations removes the click
  pictures that neither a saved automation nor a saved draft names, and so
  does the end of the automation's flow (`forget_unsaved_click_pictures`),
  which covers a target set up for an automation the user then neither saved
  nor kept as a draft. While the editor waits under a value or application
  flow it opened, the draft it holds still names its pictures, so they stay
  until the automation is saved, saved as a draft, or left
  (`holdsAutomation`).
- A draft's pictures go with the draft. Deleting a draft, or saving the item
  it was a draft of, removes its folder with its screenshots. The click
  pictures an automation's draft named are then named by the saved
  automation, or by nothing: the page removes those that nothing names when
  the draft is deleted from the Automations page, and at the end of the flow
  that finished or deleted it. Saving a draft again with fewer screenshots
  keeps only those.
- Both remove only files named as the table above names them. Any other file
  in those folders stays, such as one the user put there, and so does a
  picture that a file edited by hand names. Removing an application removes
  its folder with everything in it.
- A temporary file that a crash left goes at the next save in its folder, as
  [Saved files](#saved-files) describes, and one in `clicks` goes with the
  click pictures.
- Nothing is removed when AppyTappy Setup starts. An application whose file
  cannot be read keeps every picture, and so do the click pictures while the
  automations file or the drafts folder cannot be read, since nothing says
  which they name. A draft whose file cannot be read counts the same way:
  nothing says which click pictures it names, so `DraftStore::pictures`
  answers an error and no click picture is removed until that draft reads
  again or the user deletes it, which its row says. It keeps its own
  screenshots until it is deleted.
- The uninstaller's **Delete the application data** removes the drafts folder
  with the saved files and the logs ([Installer](Installer.md)).

## Debug page

The [Debug page](Debug-page.md) shows only while `showDebug` in
`settings.json` is true; the runtime ignores that setting. Its commands live in
`owner/debug.rs` and its file readers in `src-tauri/src/debug/`:

- `debug_overview` checks whether the runtime runs in this Windows session,
  through `Owner::runtime_runs`, as the main pages' `runtime_runs` does, and
  summarizes the newest `trace-*.csv` in the trace folder. `TraceTail` keeps
  its place in that file, so each poll reads only the rows added since the last
  one, and starts over when a newer file appears or the file shrinks. A header
  other than the one this build writes is reported as a trace from another
  version, not parsed; the header is `TRACE_HEADER` in `appytappy-config`,
  which the runtime writes too. Frame to action is each `started` row's time
  minus its `cause`, rule handling is each `handled` row's `took_ns`, running
  actions is each `done` row's `took_ns`, and each is summarized as a median
  and 95th percentile of the newest 10,000, so a long trace keeps a fixed
  amount in memory. A poll reads at most 4 MiB, from near the end when more
  was added, and a row that no line break ends within that much is given up
  at the next line break. The summary covers the newest file only, so a trace
  that has moved to its next file starts its numbers again.
- `trace_files` lists the `trace-*.csv` files, newest first, by when each was
  last written. `trace_metrics` and `trace_rows` read the picked file through a
  `TraceView` in `debug/trace_view.rs`, which reads it from its first row, at
  most two 4 MiB windows a call, and keeps its place between calls. The page
  asks again at once while it has more to read. The view keeps each count for
  the whole file and by the second for its last 10 minutes, the newest 20,000
  times of each kind with when each happened, and the newest 100,000 rows,
  each name held once and let go with the last row that uses it, so a long trace
  holds about the same amount, more only for each value and automation it
  names. A range is measured back from the newest row. The view starts over
  when the file shrinks, and `close_trace` lets it go as the page leaves its
  **Metrics** and **Trace rows** tabs. Each read the page starts makes the
  ones before it stale, so an older answer never replaces a newer one.
- `read_log` returns the last 64 KB of `runtime.log` or `setup.log`, as whole
  lines.
- `debug_bundle` hands the owner's file locations to a blocking task, which
  builds the zip in memory away from the owner thread, so the page's other
  commands do not wait for a large trace to be packed. The page asks where to
  save with the WebView's save picker first, then saves the returned bytes
  there, as [Import](State-machines.md#import) says
  of the export dialogs. Pictures are stored, everything else is deflated,
  with the `zip` crate and its pure-Rust deflate backend. `setup.log` records
  the whole time, packing included.

The same setting adds debug details to the editors. The page asks for them
only while `showDebug` is true, so with it off they cost nothing:

- `explain_reading` and `explain_watched` score the region of the newest frame
  that the value editor's check or the automation editor's watch read, with
  `Check::explain` from `appytappy-sources`. A read decides with the same
  scores: a number's read takes the closest glyph by `GlyphScore`, and a
  state's by the `Difference` that `StateScore::within` also checks. The state
  marked as read comes from a read of the same region, so the scores and the
  state marked as read always agree. A failed read keeps its reason beside
  the scores, even when scoring succeeds; the runtime never asks for them. The live
  reading above them is its own read, so it can come from a frame before or
  after. The page asks every 500 ms, less often than the reading, as scoring a
  number checks each character against every glyph.
- `capture_outline` builds the saved application's capture as the runtime
  would at the screenshot's window size, in `debug/outline.rs`: the values
  that its enabled automations watch, of those `Runnable::new` says can run,
  as `automations::watched_values` gives them, each placed with
  `SavedValue::at`, then `Layout::new` for the rectangles copied. It answers
  every saved value, with where it reads or why it does not, and the page
  draws them over the screenshot. The page asks again when the window size or
  the saved file changes.
- `window_scores` compares each window that the picker lists with the match
  being edited, field by field, with the same `Pattern::matches` the match
  uses, and gives the `WindowFit` that `match_windows` gives the windows it
  takes. With scores, the window list takes each window's label from its
  score, so the label and the score come from the same read of the windows.

Every command passes its own name to `ask` or `try_ask`, which a test in
`bindings.rs` checks against the command table. `debug_bundle` passes its name
to `record_command` once the bundle is packed instead. The work then records how long
the command took from being sent, and why it failed, in `SetupLog`, which the
owner thread holds and opens only while `showDebug` is true. Loading or saving
the settings opens or closes it.

## Page types

The page sends and reads the Rust side's own types. `ts-rs` writes their
TypeScript declarations into `apps/setup/src/lib/bindings.ts` and reads the
serde attributes, so a field or variant that the Rust side renames, adds, or
removes shows on the page as a type error. Only the tests derive them: the
setup app takes `ts-rs`, and turns on `appytappy-config`'s `ts` feature, as
dev-dependencies, so neither program builds with `ts-rs`.

The test `bindings::bindings_match_the_rust_types` renders the file from the
types each command takes and answers, and every type they reach, and fails when
the checked-in file differs. It renders `apps/setup/src/lib/api.ts` the same
way: one function for each row of the command table,
`apps/setup/src-tauri/src/commands/table.rs`, that calls the command by its
name, sends its arguments under the camelCase keys Tauri reads, and types its
answer. The table is the one list of commands: `main.rs` registers each row
with Tauri, the compiler checks each row's argument and answer types against
its command, and
`bindings::the_command_table_names_each_argument_as_its_command_does` checks
its argument names against the command's parameters. After a change to the
table or to one of those types, write the files again and commit them:

```sh
UPDATE_BINDINGS=1 cargo test -p appytappy-setup bindings
```

Every generated type is readonly all the way down. A `u64`, such as a window
handle or a time, reaches the page as a `number`, and the test fails when a
field would become a `bigint`, which JSON does not carry. The field says so
with `#[cfg_attr(test, ts(type = "number"))]` in the setup app, or
`#[cfg_attr(feature = "ts", ts(type = "number"))]` in `appytappy-config`,
because only those builds derive the types. A command's own `u64` argument or
answer is `U64AsNumber` in the table, or `OptionalU64AsNumber` when it can be
missing, and a picture it answers as raw bytes is `Pixels`, which `api.ts`
decodes. A file the page sends is `Upload<T>`, the command's only argument,
which `api.ts` sends as the request's raw body with a `T` about it, as
[Sharing](#sharing) describes. The page imports the types from
`bindings.ts` and calls the commands through `api.ts`.

The file also holds what the page checks a draft against before it saves:
`LIMITS`, such as the longest app name a media or volume action names, the
longest path or link, the most states, the longest state name, the highest
tolerance, and the most pixels a click's search area holds; `KEY_NAMES`, the
keys a key press action can name; `SHORTCUT_KEYS`, the keys the screenshot shortcut can name;
`ACTIONS`, whether each kind of action sends input and whether the undo can put
it back; `TRACE_CATEGORIES`; `NO_STATE`; and `DEFAULT_SETTINGS`. The test
reads them from `appytappy-config`, so the page and the save agree, and the
save still checks everything again. The hints that list keys or ranges are
built from them. `PANEL_LABEL` holds how a picture-in-picture panel's label starts,
and `PICTURES` how a picture a command answers starts, with a sample picture
that `apps/setup/tests/pixels.test.ts` decodes. The UI's formatting and lint
checks skip both generated files, and its unused-type check skips
`bindings.ts`.

What the page knows of each kind of check is one entry of `CHECKS` in
`apps/setup/src/lib/check.ts`: its name, the tolerance it starts with, the
kind of value it reads, how a draft builds it, how a saved one reads on the
Values page, and what a fix keeps of it. The table's keys are the generated
`CheckDef` kinds, and so are those of the capture screen's fields for each
kind (`howFields` in `Capture.tsx`). What a kind does about content that
moves is a switch over the same kinds that must cover each
(`lib/moving.ts`). A kind the Rust side adds does not compile until it has
all three.

What the page knows of each kind of action is one entry of `ACTION_KINDS` in
`apps/setup/src/lib/actions.ts`: its choices in the action menu, what a row
of a saved one holds, how a row builds it, and how a saved one reads on the
Automations page. The table's keys are the generated `ActionDef` kinds, and
so are those of the automation editor's fields for each kind (`fields` in
`AutomationEditor.tsx`). The page takes the two facts of `ACTIONS` from the
generated table and does not restate them. A kind that `ACTIONS` says sends
input must say in its entry what anti-cheat blocks, in the words of
`lib/antiCheat.ts`, which holds the policy and the menu's names for the
classes. `UNDO_WORDS` holds a clause for each key of `ACTIONS.undoable`: what
putting back puts back, or why it cannot. A kind the Rust side adds does not compile
until it has an entry, fields, and a clause, and a row of a saved action is a
new row of its kind with what the action says, so both start from the same
defaults.

The page reads a typed path, link, key press, screenshot shortcut, or app name
itself, so the user sees what to fix as they type, and places a click's spot
in the window itself. `PARSE_CASES` holds what the Rust side makes of a fixed
list of samples, one for each way a parser accepts or refuses, and where
sample spots land in sample windows, and
`apps/setup/tests/parse-cases.test.ts` fails when the page reads one
differently. A parser that gains a rule needs a sample for it in
`bindings.rs`.

## Running it

The program embeds the UI built into `apps/setup/dist`, so build the UI first:

```sh
mise run ui:build
cargo run -p appytappy-setup
```

To work on the UI with live reloading, run the Vite dev server and the program
without its embedded UI:

```sh
cd apps/setup && bun run dev
cargo run -p appytappy-setup --no-default-features
```

`mise run ui:standards:check` runs the UI's gate: formatting, type-aware lint,
type check, tests, unused-code check, and the build.
