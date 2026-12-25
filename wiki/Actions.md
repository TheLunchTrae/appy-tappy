# Actions

An action is what a rule does when it fires, or a step of its undo when it is
released ([Undo](Rules.md#undo)). The types live in
`appytappy-config` (`crates/config/src/action.rs`), and the Windows code that
performs them lives in `appytappy-actions`. The runtime's action worker calls
that crate, and the engine only says which rule fired. The setup app calls it
for one thing, a click the user asks for ([Trying a click](#trying-a-click)).

## Available actions

`Action` in `crates/config/src/action.rs` lists the actions: media, volume,
key presses, [opening](#opening), [sounds](#sounds), and [clicks](#clicks).
`crates/actions/src/win.rs` names the Windows API behind each.

An app is named the way Windows reports it, ignoring ASCII case: for media,
the session's app ID, and for volume, the executable name. Naming an audio
session's executable lists the processes through `appytappy-sources`, the
same snapshot call detection uses, which never opens a process, so no action
opens a watched application's process. The action worker hands that lister to
the controls, so `appytappy-actions` keeps no process code of its own.

An app can have several sessions at once, such as one per browser tab. A
pause holds all the app's sessions for putting back, including those already
paused, so another automation's release cannot resume them while this pause
holds.

A media request that gets no answer within two seconds fails, so an app
that hangs cannot hold up the actions behind it. The app may still act on
a request after it times out; such a late change is not put back.

## Key presses

`KeyChord` in `crates/config/src/action.rs` defines the saved text, and
`crates/actions/src/keys.rs` the strokes.

It uses `SendInput`, which types into whichever window has the keyboard focus,
so the action first checks that the window in front belongs to the process the
runtime follows for the watched application. If another window is in front,
even one of another process with the same executable name, it presses nothing
and the log says so; anti-cheat was checked only for the watched application,
so keys are pressed only into the watched application. An application whose
window belongs to a second process of its own cannot be pressed into.
Windows does not deliver
keys to a window that runs as administrator unless AppyTappy does too, and says
nothing when it drops them.

Anti-cheat can see injected input and treat it as cheating, so an automation
with a key press action runs only for an application whose anti-cheat class
is `none` (see [#11](https://github.com/TheLunchTrae/appy-tappy/issues/11)). A
new application starts as `unknown`, so the user has to set it first. Saving
an automation checks this, and so does the runtime whenever it reads the
automations. Changing the class in the setup app makes the runtime read them
again at once, so it stops running that automation; a class changed by
editing `app.json` by hand counts from the next reload or restart.

## Opening

An open action names a full path on a drive, such as `C:\Tools\Timer.exe`,
or a link that starts with `http://` or `https://`, up to 2048 bytes. A
relative path would depend on the runtime's working folder, which the user
never sees, so it is refused. A network path, which starts with `\\`, is
refused too: reaching one sends the user's Windows sign-in to that server, and
a file there, such as a shortcut or a saved search, can hand a link of any kind
to its program.

The action passes nothing to what it opens, so no reading of the watched
application can reach a program's command line. A failure, such as a file
that is not there, goes to the log, not to an error dialog.

The shell needs a single-threaded COM apartment, while Core Audio's controls
need the action thread in the multithreaded one, so each open runs on a
short-lived thread of its own. The action thread waits for it for at most 2
seconds, so a program that is slow to start cannot hold up the actions behind
it. While a thread that timed out is still running, a later open is skipped,
so a target that never answers leaves one waiting thread, not one for each
time the automation runs.

Links are only `http` and `https`, because a link of another kind goes to
whichever program registered that kind, and some such programs have run
commands from a crafted link. An automations file from someone else can still
open any program or file on the computer and any web page, so read its open
actions before you use it.

## Sounds

A sound action names a WAV file by its full path on a drive, which ends in
`.wav`. It uses `PlaySoundW`, which returns once the sound is queued, so the
action thread does not wait for it to end. A new sound stops one that is still
playing. Played this way, the call does not report a missing file, so the
adapter checks that the file is there first; when it is not, the sound does not
play and the log says so. A file that is there but that Windows cannot play
fails without a sign. It plays on the default playback device, at the volume
Windows gives AppyTappy in the volume mixer.

Neither opening nor a sound is restricted by anti-cheat class: neither sends
input or touches the watched application's process. A program an open action
starts can send input of its own, which anti-cheat may count against the user;
the user guide says so.

## Clicks

A click names the saved application it clicks in, by its ID, and says where
in that application's window it lands:

- **A spot:** a distance across and down from one corner of the window, so a
  spot near the right edge stays put when the window gets wider.
- **A picture:** a PNG in the `clicks` folder beside `automations.json`, with
  the area of the window it is looked for in, the window's size when it was
  taken, where on it to press, and a tolerance. Its transparent pixels are
  not compared. The pictures cannot live in the target application's folder,
  because saving that application removes the pictures its own `app.json`
  does not name.

A click also says how it reaches the window, its delivery:

- **With the cursor,** the default: the window comes to the front, and the
  real cursor moves there and presses, as a real mouse does. See
  [A click with the cursor](#a-click-with-the-cursor).
- **As messages:** the click is posted to the window as mouse messages.
  AppyTappy moves neither the cursor nor the focus for it, which is what a
  game in front, such as one in exclusive full screen, needs to keep running
  undisturbed. What the clicked application does then is its own: one that
  brings itself to the front when it is clicked still takes the focus. Many
  applications ignore such a click, and a click under a game in exclusive
  full screen is not tested. See
  [A click sent as messages](#a-click-sent-as-messages).

The owner decided that the delivery is each click's own choice and that the
cursor stays the default. `automations.json` keeps it on the click action as
`delivery`, `cursor` or `message`, and a click that names none clicks with the
cursor. Giving the focus back belongs to a click with the cursor alone:
`ClickDelivery` in `appytappy-config` holds it only in its `Cursor` variant, so
a click sent as messages cannot carry one, and the file's `returnFocus` is not
read for it. The setup app calls the two **Move the cursor** and **Send to the
window**, and shows **Go back to the window that was in front** only for the
first.

The runtime places a click just before it runs, on the action thread, because
where it lands depends on where the window is now. It takes the target's
window that a new session would read, as
[Lifecycle](Architecture.md#lifecycle) describes, with the application's
window match, but never a window taken only as the fallback: that may be
another of the application's windows, where the spot or the picture means
something else. A window that is not open, is minimized, or is hidden is not
clicked. The
place is measured from the window's
[content](Screen-regions.md#window-content) on the screen, without its title
bar and borders, so it matches what a capture of the window shows. For a
picture, the window must have the size the picture was taken
at; the runtime then grabs one frame of the area, waits up to a second for
it, and looks for the picture there (see
[Screen regions](Screen-regions.md)). It reads where the window's content is again
after the search, and a window that moved since the grab is not clicked. Nothing is
clicked when the picture is not found, and the log says why. Placing is the
same for both deliveries. `place` in `appytappy-sources`
(`crates/sources/src/screen/place.rs`) owns it, for the runtime and for the
click the setup app sends on request. `ClickSearch` in
`appytappy-sources` owns reading a click's picture, checking it against the
click, and turning where it is found into where the click lands. The runtime
places clicks with it, and the setup app's **Find it now** and its check
before saving an automation use it too, so the preview lands where the
runtime clicks.

The search (`ClickSearch`) takes the closest place within the picture's
tolerance. A 40×20 picture in a 180×120 area takes about 0.1 ms. It takes
longer the more places look like the picture: a 200×200 picture in a 400×400
area full of near matches can take over half a second. So the setup app
draws the area around where the picture shows rather than across the whole
window, and an area holds at most 160,000 pixels, such as 400 by 400, because
other actions wait for the search.

`click` in `appytappy-actions` (`crates/actions/src/click.rs`) runs a placed
click either way and makes every choice. It reaches Windows through the
`Input` trait, whose adapter only makes the calls, so the setup app can send a
click without the media and audio controls that the other actions need.

### A click with the cursor

A click with the cursor clicks only while the watched application or the
application it clicks in has the keyboard focus, because anti-cheat was
checked for those two, and only when its window is the one that shows at its
place. `click.rs` and `win.rs` carry the steps. A right click that opens a menu
usually wants return focus off, since the menu closes when the focus goes
back. Windows does not let a program send input to a program running as
administrator, and `SendInput` does not say when it was blocked, so a click
in such a window is logged as done although nothing happened.

### A click sent as messages

A click sent as messages is placed like any click. It needs no focus, because
a posted message goes only to the window it names, and it does not look at
what shows at its place, because a message cannot land in a window that covers
the click's window. It needs the click's window not to be disabled, as a
window is while it shows a dialog of its own, because the mouse reaches no
part of a disabled window. The messages go to the window that a real click at
the place would reach; `win.rs` describes how the adapter finds it, in the
window's own pixels.

What a click sent as messages cannot promise:

- **Many applications ignore it.** A game that reads the mouse through raw
  input or DirectInput never sees window messages, and some applications that
  draw their own controls, or that ask where the real cursor is, do not act on
  them. Which kinds of applications take such a click is not tested yet: it is
  an open question, and this page does not answer it.
  [Checking on Windows](#checking-on-windows) says how to check an
  application.
- **Nothing reports whether it worked.** A posted message has no answer, so
  AppyTappy knows only that Windows took the messages. Each click that is sent
  gets a line in the log, which says that it was sent and that nothing tells
  whether the application acted on it. The log never says that such a click
  worked.
- **A window that runs as administrator refuses it.** Windows blocks messages
  from a program with fewer rights, and for a posted message, unlike
  `SendInput`, it says so. The click fails, and the log says why.
- **A window that Windows stretches is not checked.** The conversion to the
  window's own pixels rests on what Microsoft documents and on no
  check of a stretched window yet: the CI display is not scaled, so the
  adapter's test of it shows only that the calls work.
- **Busy windows hold the click up for a moment.** Each window that is asked
  where the place is on it has up to 200 ms to answer, and all the windows a
  click asks have 500 ms between them, however many they are. When a window
  does not answer in time, or the 500 ms run out, the click is not sent, and
  the log says so. The actions behind the click wait that long at most for
  the answers, and so does the setup app during **Click it now**.
- **The application may think the pointer stays.** The messages say that the
  pointer came to the click's place, and nothing says that it left, so an
  application that highlights what the pointer is over may keep the highlight
  until the real pointer moves over its window.

### Anti-cheat and clicks

Both applications need the anti-cheat class `none`, the watched one and the
one it clicks in, because a click is injected input too. Saving an
automation checks this, and so does the runtime whenever it reads the
automations. A click cannot be put back, so a rule that puts back needs another
action that can.

The owner decided that a click sent as messages does not relax this rule. A
posted message is not system-wide input, but it is still input that AppyTappy
makes for another program, and anti-cheat can notice mouse messages that no
mouse made and treat them as cheating. So `Action::input_sent` counts a click
whatever its delivery, and both applications need the class `none` for either.
Letting a click sent to another application run while a protected application
is watched is a separate decision, which needs the owner.

### Trying a click

On the click target screen, **Click it now** sends one real click with the
button and the delivery chosen there, when the user presses it and at no
other time. The setup app's owner checks the anti-cheat class of the
application it clicks in, and of the watched application once the automation
watches a value. It then places the click with the same `place` and sends it
with the same `click` and the same adapter as the runtime, which is what the
setup app depends on `appytappy-actions` for. The setup app stands where the
runtime has the watched application: a click with the cursor clicks only
while the setup app's window or the click's window is in front, as it is when
the user has just pressed the button, and the focus goes back to the setup
app when the click asks for that. The screen says that the click was sent,
not that it worked.

Like the runtime, **Click it now** finds the window through the application's
window rules at that moment. With several of the application's windows open,
that can be another window than the one the screen shows and **Find it now**
looked at, so the answer names the window by its title and says when it is
another one, and **Look again** then shows it.

## Putting back

A rule whose undo puts back restores what its actions changed when it is
released (see [Rules](Rules.md#undo)). Each of its actions records the state of
each session or volume it touched, just before it acted:

- **Pause** and **play** put back whether each session was playing. A session
  that was already in the wanted state is left alone, and so is its restore.
- **Set volume** puts back each audio session's own level, or the device's.
  A restore goes to the same device or session the action changed, even if
  the default device has changed since.
- **Next**, **previous**, **press keys**, **open**, **play a sound**, and
  **click** cannot be put back. A rule that puts back needs at least one action that can.

A rule's actions are put back newest first. When several rules that put back change
the same session or volume, the original state comes back only when the last
of them is released; until then, releasing one leaves the others' changes in
place. If one rule pauses the music while an icon is visible and another
lowers its volume while the watched application has the focus, switching to
another window while the icon shows puts the volume back but keeps the music
paused.

A rule that does not put back makes a permanent change: no earlier rule's
release undoes it. So does each action of an undo. If an action fails partway, such as on the second of two
audio sessions, what it changed before the failure is still restored.

A restore that fails is kept and tried again, and the log says so:

- **Volume:** tried again after each later job and every 10 seconds, until it
  works. A device that was unplugged gets a new volume control from Windows
  when it comes back, so the retry finds the device again by its endpoint ID,
  or the audio session again by its session ID on that device. An audio
  session that is no longer on its device ended with its app, so its restore
  is dropped.
- **Media:** tried once more after 2 seconds, then given up, because a player
  that refused twice is unlikely to take a third request, and playing music
  long after the release would surprise the user. Other jobs that come
  meanwhile do not shorten the wait.

A rule that puts back and changes a target with a pending restore takes the
restore over, so its own release puts back the state from before the first
change, and the pending restore is not sent just before the rule's action; a
rule that does not put back, or an undo's action, drops it. When an earlier rule that changed the
same target is released, its undo takes the pending restore in: it puts back
the earlier rule's state, from the state the failed restore left, so the
pending restore is not sent after it. When the runtime stops, each restore
still pending gets one last try.

## When the controls cannot start

The action worker makes the media and audio controls when the runtime starts.
Right after sign-in, Windows may not have the media session manager ready yet,
so the controls start without it and ask for it again when a media action
needs it, with the same growing wait as below, because each request can take
2 seconds; volume and key press actions run meanwhile.

If the controls cannot be made at all, the log says so, and each automation
that fires meanwhile logs that its actions did not run. The worker makes the
controls again a second after the first failure and twice as long after each
one after it, up to a minute, or when an automation fires after that wait.
The worker tells the owner when actions cannot run and when they can again,
and the [tray](Architecture.md#tray) shows it; the log says so too. An
automation that fired while the controls were missing changed nothing, so its
release has nothing to put back, and its undo's actions do not run either if
the controls are still missing then.

## Actions not offered

- **Sending keys to another application:** keys go only to the watched
  application while it is in front, so a hotkey meant for another application
  cannot be sent.
- **Arguments for a program, and links other than `http` and `https`:** see
  [Opening](#opening).
- **HTTP and WebSocket calls** (to streaming or smart-home software): useful,
  but each needs its own connection settings and error handling, so they can
  come after the core set works.

## Checking on Windows

CI compiles and lints the Windows code, and the logic is tested with fake
controls on every platform. Two tests drive a real media player; they change
what is playing, so they only run when asked. Start a desktop app that plays
audio and whose media session reports its executable name as its app ID,
which most desktop apps do. Play something, and run with
`APPYTAPPY_TEST_PLAYER` set to that executable name:

```sh
APPYTAPPY_TEST_PLAYER=Player.exe cargo test -p appytappy-actions --test media_player -- --ignored --test-threads=1
```

The tests pause and restore the player and check that it ends as it was.

A click with the cursor is checked by hand. Save a click on a spot and one on
a picture in
another application's window, with both applications' anti-cheat set to
none, and check that each lands where the setup app showed it, on a window
with and without a title bar, maximized, on a second monitor with another
scale, on an application that Windows stretches because it doesn't know the
monitor's scale, and on one laid out right to left; that a window covering the place stops the click; that a
game that keeps the cursor inside its window gets no click; and that the
focus goes back to the watched application.

The `windows` CI job runs the adapter's tests of a click sent as messages. A
display that is not scaled, as in CI, shows only that the calls work for a
window that Windows stretches.

Whether a real application acts on such a click is checked by hand,
one application at a time: set up a target in it with **Send to the window**,
put another window in front, select **Click it now**, and see whether the
application did what a click there does, and whether the cursor and the
window in front stayed as they were. Check too a place inside a child
control, a game in exclusive full screen in front, a window that Windows
stretches on a monitor with another scale, and a window that runs as
administrator, which the log says it cannot click.
