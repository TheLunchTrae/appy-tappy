# Screen regions

A screen region source reads a signal from part of an application's window, such
as a progress bar, a number counter, or whether an icon is showing. The setup
app has the user pick the window, take a screenshot, draw a box around the
information, and choose a check. The code lives in `appytappy-sources`; `crates/sources/src/screen.rs` lists its
modules.
Issue [#5](https://github.com/TheLunchTrae/appy-tappy/issues/5) tracks it.

## Checks

Each check reads a cropped region and produces a signal value. All four are
plain Rust over the region's pixels: they call no operating system API and
give the same answer on every system. Only a number allocates as it reads: a
color for each pixel of its region, and the ink of each color.

- **Number** reads digits, a decimal point, and a minus sign against a
  reference of the application's: pictures labeled with the text they show,
  from which it learns each character's shape. `DigitReader::reading` in
  `crates/sources/src/screen/digits.rs` says how it assembles the number. It
  reads `12,5` as 12 rather than guess that the `,` is a decimal point, and
  it never drops without a word a character that is part of the number. A
  value may name the characters it needs (`characters`), so a value of
  digits cannot read a `0` as the `O` its font also has, and a value that
  leaves out `9` fails to read a `9` rather than reading it as the `3` it
  may look like. A character it has not learned fails the read, unless the
  number has already ended, as in the "HP" of "37% HP", or the reference
  [guesses](#guessing), and a read that fails
  [says at which stage](#why-a-number-is-not-read). It does not read rotated
  text, characters that touch, or text over a background of many colors, such
  as a scene that shows through; those need a different check.
- **Bar fill** returns how full a bar is, from 0 to 100. The user clicks one
  filled spot and one empty spot. The check counts the region's pixels closer
  to each color and ignores pixels near neither, such as a border or a label:
  a pixel counts only within half the distance between the two colors of the
  nearer one.
- **Color** is yes when the region's average color is within a tolerance of a
  chosen color.
- **State** reads as the name of the saved picture the region looks most
  like, among those within a tolerance per color channel on average, or
  `none` when no picture is within it. The closest picture wins by its
  average difference, and a tie goes to the earlier state. A picture's mask
  can leave pixels out: its average is then over its kept pixels only, so a
  changing background behind the thing does not count. Each mask becomes runs
  of kept pixel indexes once, when the check loads, so a read walks the runs
  without testing each pixel.

### Colors

A game draws the same text in more than one color: white while it counts,
gold when it is done, red when it is low. So a reference keeps no color and
no tolerance. A read splits the region into its few colors and asks of each
whether its pixels are characters the reference knows
(`screen/digits/layers.rs`).

A reader is given a region together with the pixels around it, one on each
side (`digits::reads`): `SavedValue::at` places a number there, so the
capture copies them, and the setup app cuts a reference's samples the same
way (`digits::cut`), so a saved sample is its region and those pixels. The
color most of those outermost pixels have is the background, and the
outermost pixels themselves are never ink. So a region may be as tight as
its text, even where a character fills it edge to edge, and text beside the
region does not change the background while another color has more of
the pixels around. A sample saved as its region alone, without the pixels
around it, cuts short the text that touches its edge: the reference learns
the cut character from it, or can't learn from it, and then the setup app
lists the sample among the
[saved pictures the reference can't learn](Setup-app.md#saved-pictures-a-reference-cant-learn).
On a side at the window's edge there is no pixel past the region, and the
region's own outermost pixels stand in.

`layers.rs` documents how the pixels are split into colors, and how the blend
along an anti-aliased edge goes to the color it is mostly of, so a stroke is
as wide at any size.

A pause menu or a dialog lays a dark sheet over a part of a window, and a
region that the sheet's edge crosses shows a part of its number dim. Such a
region is made light again before its colors are layers (`lit` in
`screen/digits/shade.rs`, which says what it takes for a shade and which
shades stay as they show), so a lesson from such a picture learns the shapes
without it.

Small text under a shade reads less often: in the reader's tests, about
four in five pictures of digits 20 pixels tall with a shade over a part
read, and nearly all at 28 and 40. None reads as another number. Text under
a dark shade can be the background's color to a reader. Where the shade
leaves about a quarter of each color or more and covers the region from top
to bottom, the read fails rather than leave that text out. Under a darker
shade, or one that ends inside the region, a number can still read without
the characters in it.

Each color is a layer, and the characters are in one of them. The typed text
chooses the layer a lesson learns from, so a box whose text is typed as it
shows always teaches when one layer splits into that many characters. Where
two layers the reference knows about as much of read as different text, the
read fails rather than choose (`ReadError::ColorsDisagree`). The docs of
`Attempt::chosen` in `screen/digits.rs` and of `layers.rs` hold the rest.

### Matching

An application that scales its interface, or centers a number whose width
changes, draws the same character at another size or another fraction of a
pixel each time. So a character is scaled to a fixed grid by its own bounds,
which are taken to a fraction of a pixel, and each cell holds how much of it
is ink (`screen/digits/shape.rs`). The same character
has the same shape, within an edge's width, at any size and wherever it
lands on the pixel grid.

Two shapes are compared by how much ink each has around every cell, so an
edge that is blurred, or a fraction of a pixel off, moves ink between
neighboring cells and leaves about as much around each, while a stroke that
one character has and the other lacks leaves none there. The one place two
characters differ most decides, however much ink the rest of the two share
(`Sample::distance`). In the font the tests draw, a digit 14 pixels tall
or more is at most about 300 from its own glyph, learned at any size, and
at least about 750 from every other digit's, on a scale of 0 to 1000.

Scaling a character by its own bounds makes a `.` as large as a `0`, so a
shape also carries its place against the text line, and characters of very
different place or proportion are as far apart as shapes can be whatever
their ink.

A shape takes the closest learned glyph's character only when the glyph is
near and no glyph of another character is nearly as near
(`MATCH_WITHIN` and `CLEAR_BY` in `screen/digits.rs`). A shape two
characters are about as close to is neither, and the read fails rather than
guess. Two learned glyphs of different characters that close are
[lookalikes](References.md#what-it-has-learned), which the setup
app warns about. Glyphs further apart than that can still have a shape
between them that is about as close to both, and it reads as neither.

The tests draw text as a game does, bold with an outline and anti-aliased
at any fraction of a pixel (`screen/digits/drawn.rs`). One reference
learned from three labeled pictures reads that text in other fill and
outline colors, on other backgrounds, and from under half the size it
learned to three times it, and no read in the sweep gives a wrong number
(`one_reference_reads_other_sizes_and_colors_and_never_a_wrong_number`). A
reference that never learned one of the digits reads that digit as none
(`a_digit_the_reference_never_learned_is_not_read_as_one_it_looks_like`).

These limits follow:

- Characters that touch are one mark, and no learned shape.
- The text line's height is that of the characters the region shows, so a
  character's place depends on what stands beside it.
- In text about 12 pixels tall, a `.` is two pixels wide and an outline
  less than one. That is too few pixels to tell some characters from ones
  learned at another size, and those reads fail. Teach the reference a
  picture at the small size too.
- Text of the background's color needs an outline more than one pixel
  wide to close it in.
- Text filled with a color between its outline's and the background's,
  such as gray with a white outline on black, reads from about 28 pixels
  tall. Smaller, its strokes are as thin as the blend along an edge and are
  left out, and those reads fail.
- An outline in a color between the fill's and the background's, such as
  gray around white text on black, is itself the color of the blend along
  the text's edges, and some of those reads fail at any size.
- A stroke thinner than about a twentieth of its character's height fills
  less than a third of the square, so two characters that differ only by
  such a stroke can be within reach of each other. In so thin a font, a
  digit the reference never learned can read as one it did, so teach it
  every digit.
- A mark alone in its color is its own text line, so how tall it is beside
  the other colors' text does not count. Beside a sign in another color and
  no number, a bar of a third color can read as a `1`.
- A different font is different shapes. Each font takes its own reference,
  or more labeled pictures in the same one.

### Guessing

A reference saved with `guesses` lets a running automation guess at a
character it has not learned ([Let a reference
guess](References.md#let-a-reference-guess) is what the user sees). It is
off unless the user turns it on, because a wrong reading is worse than no
reading: without it, the runtime reads only shapes the user's own labels
taught.

A read that meets an unlearned shape still fails. The runtime then asks
the text reader, [`ocrs`](https://github.com/robertknight/ocrs)
(`crates/sources/src/screen/text.rs`), what the region says, on a thread of
its own, and `DigitReader::guessing` takes the answer only when all of
these hold:

- The answer has one character for each character the read split the
  region into.
- The region shows at least one character the reference has learned, and
  each such character, kept or left out by the value, is that character in
  the answer. A text reader that is wrong about what the reference knows
  is not believed about the rest, and one with nothing to be right about
  is not believed either, so a region of unlearned shapes alone is not
  guessed.
- Each unlearned shape's character is one the reference reads, when the
  reference [reads only some characters](References.md#characters-it-reads).
- With the new shapes, the reader reads the region as the answer says. A
  shape as close to another character's shape as to its own stays unread
  however often it is learned ([Matching](#matching)), so such a guess is
  refused.

The value then reads with the reference's shapes and the guessed ones, so
the text reader is asked once for each new shape, and the next read of that
shape takes under a millisecond like any other. A guessed character that
the value leaves out is text beside the number, as a learned one is. The
guessed shapes are kept in memory only: they are not saved to the
reference, and a capture that starts again guesses again. A refused answer
makes the value wait before it asks again: a second at first, and twice as long
after each refusal in a row, up to a minute.

The text reader can misread a character, most often in small or stylized
text, and a misread that passes these checks is learned and read wrong
until the capture starts again. A digit misread as another digit reads as
another number, and one misread as a character that ends a number, such as
a letter, cuts the number short there. That is the cost the user accepts
with the switch.

The answer comes while the window may hold still, and a window that holds
still makes no frames. So while a value waits for an answer, the frame
handler asks the capture for its frame again (`NextFrame::Again`), and
takes the answer with it.

The model file, `models/text-recognition.onnx` beside the runtime, is the
one [the installer](Installer.md) puts there for the setup app. The runtime
loads it for the first question and drops it after 30 seconds without one.
Loaded, it holds about 13 MB, and a read peaks at about 21 MB, measured on
Linux, so a session that guesses is outside the
[footprint](Architecture.md#footprint) targets while the model is loaded.
A session with no reference that guesses, or with nothing left to guess,
never loads it. A value whose guess is refused each time asks once a
minute at most, and loads the model each time.

### Why a number is not read

A read fails at one of six stages, `ReadError` in `screen/digits.rs`. The
runtime's log says which in the read's own words. The setup app says it in
its own, with the reference's name and, for a saved value, what to do about
it (`cant_read` and `cant_read_saved` in
`apps/setup/src-tauri/src/reading.rs`), and
[Troubleshooting](Troubleshooting.md#a-number-reads-in-setup-but-the-automation-does-nothing)
gives both wordings. The stages:

- **No ink.** No pixel in the region stands out from its background.
- **Too many characters.** The region holds more than 24.
- **An unlearned shape.** A character matched no learned shape. The message
  shows every character the read made out, with a `?` for each unlearned
  one, such as `8 7 ?`, and names the learned character the first of them is
  closest to. No number is made of the characters that did match.
- **A character left out.** A character the value does not read is a part
  of the number: with it, the characters hold another number. The message
  shows the characters.
- **No number.** Every character matched, and those the value reads hold no
  digits, such as `%` alone. The message shows them.
- **Colors that disagree.** Two colors of the region each hold characters
  the reference knows about as much of, and they read as different text.
  The message shows both.

The runtime logs each stage a value fails at (`ReadError::stage`) once
until the value reads again, so a counter that stays unreadable while it
counts is one line, with what its first failed read showed, and a region
that flickers between two stages is two.
[Troubleshooting](Troubleshooting.md#a-number-reads-in-setup-but-the-automation-does-nothing)
says what the user does about each.

On the fixture screenshots, a number check takes a few hundred microseconds
per read on one CPU core, since it reads its region once for each color,
and each other check takes a few microseconds at most. `mise run rust:bench`
prints the current numbers.

Windows has its own OCR engine, and `ocrs` is a pure-Rust neural OCR crate.
The runtime reads no value with either. Windows OCR would make results depend on the Windows
version and its language packs. `ocrs` keeps a neural network model in
memory and runs it on the CPU for each read, to read text that a learned shape
match reads in under a millisecond. The setup app uses `ocrs` to guess the text of
[recorded readings](Setup-app.md#recording) for the user to check, and the
runtime uses it only to [guess](#guessing) at a shape a reference has not
learned, for a reference set to guess.

## Saved pictures

A reference's samples and a state check's pictures are PNG files. AppyTappy
reads any PNG, converting it to 8-bit color. It refuses a picture over 8192
pixels on a side or with more pixels than `LARGEST_PICTURE`, 7680 by 4320.
Every picture AppyTappy saves is a window's content or part of it. A window
that spans displays can be larger, but AppyTappy chooses this bound, an 8K
display's worth, so a picture's cost stays bounded wherever it came from.
`Image::decode_png` reads the size from the PNG header and refuses a larger
picture before it allocates its pixels, which take about 10 bytes each while
they decode, so a small, highly compressed file cannot claim gigabytes.
Beside the pixels, the decoder may allocate 4 MB, for its rows and the file's
metadata. A sample is read as it looks, ignoring alpha. In a state picture,
alpha is the mask: a pixel at least half opaque is compared,
and a more transparent one is left out. A picture with no transparent pixel is
compared whole, and one with no opaque pixel is refused. AppyTappy writes
8-bit RGB, or RGBA with the left-out pixels fully transparent when a mask
leaves any out, and writes no picture larger than it reads. It uses the PNG
encoder's fast setting, since the user waits while the setup app encodes a
draft's screenshots or a state's pictures. The files are larger than the
default setting makes, and take as long to read.

## Window content

A capture of a window takes in its frame, title bar and borders included,
but the application draws only in its client area, and only that grows with
the window: a title bar keeps its height in a small window and a large one,
and borderless fullscreen has none. So everything AppyTappy reads is the
window's content, the part of the frame its client area covers. Each frame
the capture copies, the setup app's screenshots, a window's size, a
region's coordinates, and where a click lands are all measured from the
content's corner, and a value drawn in a window with a title bar lands on
the same place in fullscreen.

`screen::content` finds the content in a frame from the frame's bounds on the
screen, which a capture takes in (`DWMWA_EXTENDED_FRAME_BOUNDS`), and the
client area's (`GetWindowInfo`, which gives it in screen pixels whole, also
for a window the system stretches or one laid out right to left), as the
capture reads them for each frame it copies, and `screen::in_frame` places
each region it copies in the frame. `screen::content_on_screen` gives the same
area on the screen, which `System::content_bounds` returns: the one read of
where a window's content is, for the size the reader places values at and for
where a click lands. Where the client area cannot be read or
covers none of the frame, the whole frame is the content.

## Window sizes

A region is drawn on a screenshot of one window size. Each application says
how often its window changes size, as `sizeChanges`, and that decides what
its values read at a size they were not drawn at.

- **Often**, the default, scales each value from its first drawing.
  Applications draw their interface larger as their window grows taller, so
  `scale::scaled` scales the region by one factor, the new height over the
  drawn height. The region keeps its scaled distance from the side of the
  window it is pinned to, one of nine: a corner, the middle of an edge, or
  the center. A value saved without a pin stays at the third of the window
  its region's center is in, across and down, and the setup app guesses the
  same way. Since the factor follows the height, the pin down the window
  changes only how the region rounds; across a wider or narrower window it
  moves the region. Each of the region's edges is placed and rounded, a
  half away from zero, and its width and height are the distance between
  them, at least 1 pixel, so a region that touches the side it is pinned to
  still touches it. When both edges round onto the far window edge, the
  single retained pixel lies inside that edge. A region that scales outside the window does not read
  there. Regions are measured from the window's
  [content](#window-content), so a title bar, which keeps its height as the
  window grows, moves nothing. The runtime's log says when a value could not
  be read where its region scales to, and to fix it at that size if the
  region is off.
- **Rarely** reads each value only at the sizes it was drawn at, so nothing
  is guessed.

A **fix** draws a value again at one more window size, up to `MAX_FIXES`.
At that size the value reads at the fix's region, while its application's
size changes either way. A fix of a state check has its own picture of each
state, in the first drawing's order; a fix of a number check may name its
own reference, for characters that look different at that size; a bar or
color check keeps its first drawing's colors and fixes only its region. A
fix cannot be at the size of the first drawing or of another fix, and the
setup app and the runtime refuse such a file with the same checks
(`saved::build`).

`SavedValue::at` resolves where a value reads at a size. A number reads at
any size, since a character's shape is scaled to a fixed grid before it is
compared; at a size so small that its strokes merge, a fix with a reference
learned at that size reads it. A bar or color check counts colors, which do
not change with size. A state check compares pixel by pixel, so a scaled
region needs its pictures and masks redrawn at its size. Redrawing costs one
pass over each picture, so the runtime and the setup app resolve a size once,
after the window has settled at it, and read every frame at that size with
the result; a frame costs what it did before.

A window dragged by its corner passes many sizes. The runtime and the setup
app read nothing at a new size until frames have shown it, and no other,
for `SETTLE` (250 ms, `screen::settle`). Then they resolve it, and start the
capture again at the regions there when some value reads, once for each
settled size. Until a size settles, its values are unseen, so no rule acts
on them. Why a value does not read at a size leaves the size out, so the
log says it once for each reason, not once for each size the window
passes.

A capture is started for one window size, and `FrameMeaning` in
`screen/placed.rs` says what each of its frames means, so the runtime's
reader, the picture-in-picture panels and the Values page, the automation
editor's live reading, and the capture screen's live check agree. Any other
frame error is the capture's own: the runtime's reader counts it, and starts a
new capture after several in a row or once the capture has ended.

## Content that moves

A check reads one fixed region. Nothing in the runtime looks for a value or
follows it, so content that moves around inside the window, such as a number
that shifts as it gains digits, is read only where the region covers it. A
pin is no help with that: it places the region when the window changes size.

Two checks read their content wherever it is inside the region, so a region
drawn larger than the content, a reading area, covers every place it shows:

- **Number** finds the ink anywhere in the region, so blank margin on any
  side changes nothing. All ink on the text's rows is read as characters,
  left to right, so other ink of the text's color beside the number is read
  with it. A shape the reference has not learned fails the read, and is
  [guessed](#guessing) for a reference that guesses, when it
  comes before the number or right after its digits; once a learned
  character such as `%` has ended the number, whether the value reads it or
  leaves it out, a shape after it is skipped.
  The line read is the run of inked rows that holds the most ink, so ink
  above or below the number, with a blank row between, is skipped unless it
  holds more.
- **Bar fill** counts the pixels near its two colors wherever they are: each
  pixel within half the distance between the two colors of the nearer one.
  Any other pixel that near either color counts with the bar's.

**Color** averages the whole region, and **State** compares it pixel by
pixel, so both need their content to stay put in the region. The setup app's
**This content may move** option says this where the region is drawn.

A value saves that its region is a reading area as `readingArea`, which only
a number or bar fill check may have (`AppFile::check`,
`CheckDef::reads_anywhere`). It is setup guidance: the Values page names the
region a reading area, and a fix of the value asks for one again. Nothing
that places or reads the region looks at it, so the value reads the same
with and without it (`saved::build`).

## Selection

The setup app's `selection/select.rs` finds the thing to compare on a
screenshot, without a model. Only the setup app selects, so the code lives
there and not in `appytappy-sources`; the runtime reads the mask the
selection saved:

- **Snap** takes a rough box drawn around the thing. The colors along the
  box's edge are the background, the first 256 different ones. Every pixel
  within the tolerance of a background color is left out, wherever it is, so
  background showing inside the thing is left out too; each color in the box
  is compared with the background once. The selection is the rest, trimmed
  to its box.
- **Grow** takes a point. It floods out to the pixels beside it, left, right,
  up, and down, whose colors are within the tolerance of the point's color,
  then fills the holes: unselected pixels that cannot reach the edge of the
  box through other unselected pixels.

Colors are alike when each channel is within the tolerance. `Rgb::near` is
the one place that says so, for a selection, the colors of a number's region, and the color
check. Selections combine with union and difference, and `mask_in` gives the
mask of any region, as after the user adjusts the box by hand.

## Bar detection

`screen::detect` proposes a bar fill check's two colors, so the user does
not have to click them. It infers only what the bar reader can use. The
reader counts pixels near two colors wherever they are, with no direction,
tolerance, or edge, so the detector's whole answer is two colors. It refuses
a region rather than propose colors the reader would read wrongly. Each
threshold below is a constant at the top of `screen/detect.rs`, which says
what it is for.

- **Which color is filled.** The reader cannot tell, so the color at the
  start of the long side is: the left of a wide region, the bottom of a tall
  one. The setup app's **Swap colors** turns it around.
- **The reader agrees.** `BarFill::percent` must read the screenshot within
  `AGREE` points of the fill the layout shows, or the region is refused.
- **Every screenshot.** The colors come from the first screenshot whose
  layout shows a bar. Each other screenshot must show the same two colors the
  same way, or neither, because a bar that changes color with its fill or
  between screenshots cannot be read with two colors.
- **Around a label.** A label or an icon hides the layout in the columns it
  covers, though the reader leaves its pixels out. So when the whole region
  shows no bar, the detector looks again over only the lanes that each show
  the bar from end to end on their own.
- **Even spread.** The reader divides the pixels of the filled color by
  those of either color, so what lies over part of the bar and has neither
  color shifts the reading by an amount that depends on the fill. One
  screenshot shows that at one fill only, where the reader may well agree, so
  the counted pixels have to be spread evenly along the bar on every
  screenshot.
- **Even parts.** What lowers the count in one part only and moves with the
  fill, such as a shine in another shade along the filled part, leaves the
  spread even while the bar is nearly full or nearly empty. So the detector
  works out from a column of each part what every fill would read, and none
  may be off by more than `AGREE`.

A refusal carries a `NoBar` reason. The detector does not find a bar drawn as
separate segments, a striped, textured, or fading fill, a bar with a trail
between its parts, a bar with a shine in another shade over half or more of
one part's columns, a bar under a label or an icon that leaves too few lanes
free or takes the reader
too far off at some fill, or a bar that fills from its middle. A fill that
fades so little along the bar that it stays one plain color is proposed, and
every screenshot must still read with it. Text or marks in one of the bar's
own two colors cannot be told from the bar on a screenshot where they blend
into a part, with detected colors or hand-picked ones. The reader reads some
of those bars with hand-picked colors; supporting them here needs a wider
detector, not another reader.

A shade over fewer than half of a part's columns passes the even parts rule,
so such a bar can be proposed and then read some points off at other fills,
as it does with hand-picked colors.

## Read interval

The runtime reads an application's values in one pass of its reader, so each
reader keeps one read interval for all of them: a minimum and a maximum time
between reads. The defaults are 16 ms and 500 ms; `ReadInterval` in
`crates/config/src/settings_file.rs` holds them and the rule that the minimum
is no longer than the maximum. A shorter minimum notices changes sooner; a
longer maximum saves CPU while nothing changes. Reads happen only on frames the
window draws, so a window that draws nothing new is not read at all.

Between the two, the reader adapts. After a read that changed a value, it waits
the minimum. Each read that changed nothing doubles the wait, up to the maximum.
A bar that holds still, in a window that keeps drawing, is read about twice a
second; one that moves is read at full speed.

The Settings page sets one read interval for every reader, as **Fastest read**
and **Slowest read**, which `settings.json` keeps. A setting in the app
definition, with an override for one binding, belongs to
[#6](https://github.com/TheLunchTrae/appy-tappy/issues/6).

## Capture

Capture is the one part that needs the operating system, so it sits behind the
`Capture` trait. Windows Graphics Capture, the API screen recorders use, is the
only implementation. Its thread runs `run_frames`
(`crates/sources/src/screen/frames.rs`), which decides when a frame is read,
which one, and what ends the capture; the Windows code
(`crates/sources/src/win/capture.rs`) only makes the system calls
the loop asks for, as its `FrameSource`. The system pushes a frame when the window's content
changes, so a window that does not change costs nothing. The capture also asks
the system for no more frames than its handler reads: after a read that waits 64
ms or more, it sets the session's minimum update interval to that wait, never
below the throttle it started with, so a game that repaints all the time while
its values hold still is copied into the frame pool about as often as it is
read. A shorter wait keeps the throttle, so a value that moves does not change
the setting on every read. Windows is expected to hold back a change drawn
inside the interval and deliver it once the interval passes; the footprint
check's settle check tests that. Between reads the capture keeps only the newest
frame and copies nothing.

For each frame, the system copies the window into one of two textures, which take
graphics memory all the time a capture runs. It clips a window larger than the
textures to them, from the window's top left corner. So a capture of some values
makes them only as large as it takes to reach the values' regions from that
corner, with some room for a title bar that appears (`first_frames`). A value
near the top left corner of a large window costs little; one at the bottom right
costs as much as the whole window, which is what the setup app's live view
copies. A window that changes size keeps the same textures while they still hold
every region. A window too small for its regions gets textures as large as they
need once it grows, which is larger than the window itself, so that its first
frame after it grows is whole.

When a read is due, the graphics card copies just the
values' regions into a small texture the CPU can read, stacked one under another
as the capture's `Layout` places them, and those rows land in a buffer that is
reused for every frame. When the window closes, the capture tells its handler
and stops. It does the same when it can no longer produce frames: when the
graphics device is lost, such as after a driver reset or update, and when it
cannot follow the window to a new size. A panic in the capture's frame loop tells
the handler too, with the panic's message, instead of ending the capture's
thread unheard (`run_capture` in `crates/sources/src/screen/capture.rs`). A
closed window and a lost device stop frames rather than fail them, so every
`HEALTH_CHECK`, 2 seconds, whatever arrives meanwhile, the capture checks that
its window is still there and still belongs to the process that owned it at
the start, and that its device still works. It does not use the capture item's own
Closed event, which would say sooner that the window closed: registering a
handler for it left a thread handle, events and thread pool waits open after
every capture, even once the handler was removed.

Each frame carries the time since the system composed it. The benchmark uses
that to report capture-to-decision latency on a live window:

```sh
APPYTAPPY_BENCH_WINDOW="Example App" APPYTAPPY_BENCH_REGION="0,0,200,20" mise run rust:bench
```
