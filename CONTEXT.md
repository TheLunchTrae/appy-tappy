# Context

Domain vocabulary for AppyTappy. Use these terms in code, docs, and issues.
[`wiki/Architecture.md`](wiki/Architecture.md) shows how the
parts fit.

- **Action.** A side effect from the runtime's fixed set, such as pausing media
  or setting an app's volume. A rule runs its actions when it fires, and its
  undo can run more.
- **Anti-cheat class.** How an application protects itself from other
  programs: `none`, `user-mode`, `kernel-level`, or `unknown`. A protected
  application is one whose class is not `none`, such as one with anti-cheat.
  Only `none` permits input-injection actions.
- **App definition.** Data, never code, that says how to recognize one
  application, detect its version, and read its signals.
- **Application.** Any program AppyTappy watches: a game, a media player, a
  browser, or anything else with a window. Code and short UI labels call it
  an app.
- **Binding.** The concrete way to read one signal for one application
  version: a source primitive and its parameters, such as a screen region and
  its check.
- **Character check.** A setup-app pass over a reference's characters one at
  a time: each step shows one character with the boxes, the listed finds,
  and the kept recorded readings whose text has it, and one answer fixes
  that character in the text of every place that shows its shape.
- **Check.** How a screen region binding turns a region's pixels into a value:
  a number read with a reference, a bar's fill, a color match, or a match
  with a saved image.
- **Click delivery.** How a click action reaches its window: with the
  cursor, which comes to the window and presses, or as mouse messages sent
  to the window, which move neither the cursor nor the focus.
- **Cooldown.** How long after firing a rule cannot fire again. It is not a
  hold time: a rule fires on the first value that makes its condition hold.
- **Expected characters.** The characters the user says a number value
  needs, of those its reference reads. The value reads only these characters
  of its reference, and the setup app shows which of them the reference has
  yet to learn. With none, the value reads every character its reference
  reads. The UI calls them **Characters it needs**.
- **Edit.** A saved value changed as it was first drawn, under the ID it
  has, so the automations that watch it stay linked.
- **Fix.** A screen region value drawn again at one more window size, which
  it reads there exactly instead of scaled from its first drawing.
- **Ink.** The pixels of a number's region that belong to its characters:
  those of the one color, among the region's few, whose shapes the
  reference knows the most of.
- **Look.** What the whole of a value's region shows at one moment. Two looks
  are the same when the region's pixels differ by no more than a tolerance on
  average, the way a state check compares a region with a state's whole
  picture. A look takes no account of what a state selects in the region.
- **Origin.** How a value or a reference was made: by hand, with a
  recording, or imported, and from which file. Each value and reference
  keeps its own. Nothing reads with it.
- **Picture in picture.** A small panel of the setup app's own that shows one
  application's live readings, kept on top of every window while the setup
  app is open. It never draws over the application's window. Code calls its
  saved setting `overlay` and its window a panel.
- **Pin.** The side of the window, a corner, an edge's middle, or the center,
  that a region keeps its scaled distance from as the window changes size.
  The UI calls it **Stays at**.
- **Put back.** An undo step that restores what the rule's paired actions,
  such as a pause or a volume change, changed. The UI calls it
  **Put back what it changed**.
- **Read interval.** The minimum and maximum time between a source's reads.
  The source reads at the minimum while its value moves and backs off toward
  the maximum while it holds still.
- **Reading area.** A screen region drawn larger than what it reads, to
  cover every place content that moves inside the window can show. A number
  or bar fill check reads its content wherever it is in the area; nothing
  follows the content. A value saves that its region is one, as guidance
  for the setup app: it reads the same either way.
- **Re-arm.** Let a rule that fired fire again, once it is released.
- **Release.** End a fired rule's effect: its condition stayed false for the
  release hold, or the session ended. The rule's undo runs then.
- **Recording.** A setup-app capture of one region over time, while the user
  uses the application. A recording of readings keeps a reading for each
  different character shape a number region shows, for the user to review
  and label; kept readings teach a reference like labeled screenshots. It
  looks in the region alone, or over the whole window for text like the
  region's, at the size of each example the user drew. It follows its window
  to another size as a saved value does: scaled where the application's
  window changes size often, and not at all where it rarely does. A
  recording of looks keeps a screenshot each time a value's region shows a
  look that no screenshot shows yet. A capture records one of the two at a
  time.
- **Reference.** The characters of one font in one application, learned from
  labeled pictures of its text. A number check reads with one, at any size
  and in any color. A reference reads only the characters chosen for it,
  which the UI calls **Characters it reads**, or every character it learns
  when none are chosen. Finding text like a box lists only text that may show
  those characters, and a recording's review starts readings without them
  unkept.
- **Guess.** What the text reader says a shape is that a reference has not
  learned, while automations run. Only a reference set to guess takes one,
  which the UI calls **Guess characters it has not learned**, and only when
  the region shows a character the reference has learned and the text
  reader agrees with every such character.
  A guessed shape is not saved.
- **Rule.** A condition on signals, the actions to run when it starts to hold,
  a cooldown, and its undo.
- **Runtime.** The always-on background program.
- **Sample.** One value a source read for a signal.
- **Saved files.** The files the setup app saves: each application's
  `app.json` with its pictures, `automations.json`, and `settings.json`. The
  runtime reads them when it starts and again each time the setup app saves an
  application, a value, a reference, an anti-cheat class, an automation, or the
  settings; saving only a picture-in-picture setting does not tell it.
  `appytappy-config` calls each one an authoring file.
- **Session.** One run of an application's automations: from when they start
  (the application starts, automations are turned on, or a reload changes what
  it runs) until they stop. Rule state resets with each session.
- **Setup app.** The program the user opens to discover signals, build rules,
  and save its files.
- **Shade.** A dark sheet over a part of a number's region that leaves a
  part of each color's light, as a pause menu lays over a window. A read
  makes the shaded part light again before it looks for ink.
- **Shared file.** One zip file that holds one or more applications, each as
  its `app.json` and the pictures it names, whole or with only the value or
  the reference the user exports. **Export** and **Export everything** write
  one, and **Import** saves each application in it as a new application or
  adds its values and references to a saved one. It also holds the
  automations that watch its values, which an import saves turned off.
- **Signal.** A named, typed value an application exposes, such as `progress`
  or `icon_visible`.
- **Size changes.** How often an application's window changes size: often,
  so its values scale with the window, or rarely, so each is read only at
  the sizes it was drawn at.
- **Source primitive.** One kind of state reader the runtime ships: screen
  region, log file, local API, or process and window events.
- **Undo.** The steps a rule runs, in order, when it is released: put back, or
  an action whose change stays. An empty undo leaves the changes in place.
- **Window content.** The part of a window's frame its client area covers:
  what the application draws, without the title bar and borders Windows
  draws around it. Captures, screenshots, window sizes, regions, and click
  spots are all measured from its corner.
