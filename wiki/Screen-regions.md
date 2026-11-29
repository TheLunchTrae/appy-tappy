# Screen regions

A screen region source reads a signal from part of an application's window, such
as a progress bar, a number counter, or whether an icon is showing. The setup
app has the user pick the window, take a screenshot, draw a box around the
information, and choose a check. The code lives in `appytappy-sources`:
`screen/image.rs` holds images, regions, sizes, and colors, with their
conversions from and to the saved types, `screen/layout.rs` where a
capture packs the regions it copies, `screen/placed.rs` values placed at
one window size and what a frame means to their capture,
`screen/capture.rs` the capture trait
and where a window's content lies in its frame, `screen/frames.rs` the
capture's frame loop,
`screen/check.rs` and `screen/digits.rs` the checks, `screen/detect.rs` the
proposal of a bar's colors, `screen/masked.rs` the comparison of a region
with a saved picture, which a state check and a click's picture search
share, `screen/mask.rs` a state picture's mask, `screen/saved.rs`
the saved checks, `screen/scale.rs` and `screen/resample.rs` how a value
reads at another window size, and `schedule.rs` the read schedule.
Issue [#5](https://github.com/TheLunchTrae/appy-tappy/issues/5) tracks it.

## Checks

Each check reads a cropped region and produces a signal value. All four are
plain Rust over the region's pixels: they call no operating system API and
give the same answer on every system. Only a number allocates as it reads: a
color for each pixel of its region, and the ink of each color.

- **Number** reads digits, a decimal point, and a minus sign, with a reference
  of the application's: how it finds its characters, and pictures
  labeled with the text they show, such as `0123456789.%`, from which it
  learns each character's shape. Several values read with one reference, and
  each says whether only the whole part counts: a whole value ends the number
  at its `.`, so `87.5%` reads as 87 and needs no glyphs after the point. A
  number that starts with its point reads as `0.`, so `.5` reads as 0.5 and
  `-.5` as -0.5, unless letters came first, as in `Lv.5`, which reads as 5; a
  `.` with no digit after it, as in `...`, is no number. A learned `,` is
  skipped between groups of three digits, so `1,234,567` reads as 1234567. Any
  other character ends the number, so `12/50` reads as 12, and so does a `,`
  that is not followed by exactly three digits, so `12,5` reads as 12 rather
  than guessing that the `,` is a decimal point. A read splits the region into its few colors
  ([Colors](#colors) says how), and in each color splits the ink into
  characters at blank columns and scales each one to a fixed grid by its
  own bounds. The text line is the band of rows with the most ink, so a stray
  speck elsewhere in the region does not throw it off. Each character takes
  the closest learned shape, if the two are close and no other character's
  shape is about as close, as [Matching](#matching) describes. A character it has not learned fails the
  read, unless the number has already ended, as in
  the "HP" of "37% HP", or the reference [guesses](#guessing), and a read that fails
  [says at which stage](#why-a-number-is-not-read). It does not read rotated
  text, characters that touch, or text over a background of many colors, such as
  a scene that shows through; those need a different check. A character drawn as marks
  with blank columns between them, as some fonts draw `%`, is one character
  for each mark. A value may name the characters it needs, `characters` in
  its check, and then takes its number from its reference's glyphs for them
  alone: a shape takes the closest of those glyphs first, so a value of
  digits cannot read a `0` as the `O` its font also has. A digit the value
  leaves out is the exception: when the closest of the glyphs the value
  leaves out is a digit, matches the shape, and is closer to it than every
  glyph the value reads, the shape is that digit, so a value that leaves
  out `9` fails to read a
  `9` rather than reading it as the `3` it may look like. A shape that
  matches none of them is matched against the reference's other glyphs, the
  ones the value leaves out, and one that matches is text: it ends the
  number or comes before it, so a value of digits reads `53%` as 53. A
  letter left out still keeps a `.` after it out of the number, as in
  `Lv.5`. The read also takes the number as it is with the left-out
  characters, and fails when that is another number: a left-out `-`, `.`,
  `,`, or digit that is a part of the number, as in `-5`, `.5`, `87.5`, and
  `1,234` for a value of digits, is never dropped without a word. A
  character the value reads that is drawn far enough off to match only a
  left-out lookalike is text too, so `105` whose `0` matches only a
  left-out `O` reads as 1; that takes a shape that matches no glyph of its
  own character and matches one of another's, which is rare. `DigitReader::reading` sorts the glyphs once, when
  `saved::build` builds the check, so a read matches each character against
  the glyphs the value reads first. The reference's own characters, its
  `characters` list, narrow the reader the same way before the value's do,
  so a value reads only what both read. A value whose reference reads none
  of the characters it needs is not read (`SavedError::NotRead`). Characters
  the reference has yet to learn are passed over, and a value whose
  reference knows none of its characters is not read
  (`SavedError::NoCharacters`).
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

The pixels are counted by color, to the nearest 16 of red, green, and
blue. The most common color is the first, and each next most common one
whose red, green, or blue is more than 40 from every color so far is
another (`SAME_COLOR`), up to 12 (`MAX_COLORS`). A pixel has the color
nearest its own. A read is integers only and gives the same answer for the
same pixels.

The blend along an anti-aliased edge is no color of its own (`blends`).
Where a color lies between two others, each piece of it, the pixels that
touch one another, is a blend when it is thin, with few pixels that have
the color on every side, and a quarter of its pixels have both of those
colors within two pixels. A blend goes to the nearest color, so each pixel
of an edge goes to the side it is mostly of, and a stroke is as wide at any
size and at any fraction of a pixel. A color that lies within two others
takes a blend only where it touches it: the outer edge of a white outline
on black passes through the gray of the fill inside the outline, and is no
part of the fill. Thin gray text beside white text on black stays text: the
white's edge passes through the gray, and only the pieces along that edge
are blends. A color with blends and nothing else but pieces
of fewer than 4 pixels (`SPECK`) is left out whole, so a lone mark that
small in such a color is not read.

A pause menu or a dialog lays a dark sheet over a part of a window, and a
region that the sheet's edge crosses shows a part of its number dim. Such a
region is made light again before its colors are layers (`lit` in
`screen/digits/shade.rs`), so the number is the one color it is without the
sheet, and a lesson from such a picture learns the shapes without it. A
shade is found where all of these hold:

- Two of the region's colors are the same color with a part of its light
  left, from a fifth (`DARKEST`) to all but the whole, and at least 16
  pixels are all of each (`STRAY`). Pixels that are a blend tell nothing.
- One straight line across or down has the light one on one side and the
  dark one on the other, with no more than one pixel in 16 of either on
  the wrong side.
- The dark side shows few pixels in a color of the light side that the
  shade would have changed. So a background that is the same on both sides
  lies under no shade: gray text beside white text on it is two
  brightnesses of text. On a background so dark that a shade leaves it as
  it is, nothing tells the two apart, and the gray text is made white.
- No pixel on the dark side is lighter than the shade leaves white, give
  or take 12 (`OFF`). A gray panel beside a white one is no shade where
  light text is on it: made light again, that text would be as white as
  the panel, and the digits beside it would read as a number alone.

The row or column on each side of the line keeps what most of its pixels
show of the next one, so an edge one pixel soft is lifted too. A shade over
the whole region needs none of this, since a reference keeps no color.
These stay as they show, and read or fail as their colors do:

- A shade whose edge is slanted, curved, or more than a pixel soft on each
  side.
- A sheet that is not black, which changes the colors and not only how
  light they are.
- A shade that leaves less than a fifth of the light, or one over text so
  dark that the shaded text is the background's color.

Small text under a shade reads less often: in the reader's tests, about
four in five pictures of digits 20 pixels tall with a shade over a part
read, and nearly all at 28 and 40. None reads as another number.

Each color is a layer, and one more layer holds every color but the
background's, for text that is no one color, such as a gradient. The
background's own color is ink only where other colors close it in, so
white text with an outline reads over a white background. A fill, its
outline, and its shadow are each a layer, and the characters are in one of
them:

- **A lesson** learns from the color with the most ink that splits into as
  many characters as the text typed for the picture has (`lesson` in
  `screen/digits.rs`): the fill of text whose outlines run into each other.
  Where that color's line is much shorter than the line of every color
  together, the text is several colors, and every color together teaches
  it. The typed text chooses the layer, so a box whose text is typed as it
  shows always teaches when one layer splits into that many characters.
- **A read** takes a layer whose every character the reference knows
  (`Attempt::chosen`). A layer the reference knows less than half as much
  of as another is no contender: a speck that happens to match, or the
  inside of a `0`. A layer with a digit that shares no column with a
  contender counts too: a `1` beside a wider `%` in a color of its own. A
  layer with a digit comes before one without, and then the one with the
  most pixels across in the characters it matched. Where two contenders read as different text, the
  read fails rather than choose (`ReadError::ColorsDisagree`). A read takes
  its number from one color, so where other colors show something as tall
  as half the line beside the number, which neither touches the number's
  ink nor lies within one of its characters, the read fails at that place
  as for an unlearned shape (`Attempt::beside`). A sign in a color of its
  own, such as a gold `%` after a white number, is no such thing where a
  layer knows it as a character no number holds. A character in another
  color whose outline runs into the number's outline is not seen at all.

A color whose one mark fills the image from side to side and top to bottom,
where another color has ink too, is a plate behind the text and not the
text (`plate`): a region drawn along the edge of a button or a panel shows
one, with more ink than its text. A plate is the last layer a lesson
takes, and a read that knows none of the characters takes none.

### Matching

An application that scales its interface, or centers a number whose width
changes, draws the same character at another size or another fraction of a
pixel each time. So a character is scaled to a grid of 32 by 32 cells by
its own bounds, which are taken to a fraction of a pixel, and each cell
holds how much of it is ink (`screen/digits/shape.rs`). The same character
has the same shape, within an edge's width, at any size and wherever it
lands on the pixel grid.

Two shapes are compared by how much ink each has around every cell, in
the square of 5 cells by 5 centered on it (`AROUND`). An edge that is
blurred, or a fraction of a pixel off, moves ink between neighboring cells
and leaves about as much around each. A stroke that one character has and
the other lacks leaves none there. The distance between the shapes is the
most that this ink differs around any one cell, in thousandths of a square
that is all ink (`Sample::distance`): 0 for the same shape, 1000 at most.
The one place two characters differ most decides, however much ink the
rest of the two share. In the font the tests draw, a digit 14 pixels tall
or more is at most about 300 from its own glyph, learned at any size, and
at least about 750 from every other digit's.

Scaling a character by its own bounds makes a `.` as large as a `0`, so a
shape also carries its place (`Place`): how tall the character is and how
far down it starts, both against the text line. Two characters that differ
in either by more than a quarter of the line's height, or one of which is
more than twice as wide for its height as the other, are 1000 apart
whatever their ink.

A character takes the closest learned glyph's character when the glyph is
at most 350 away (`MATCH_WITHIN`) and no glyph of another character is
within 100 more (`CLEAR_BY`). Only the closest glyph is asked: a shape two
characters are about as close to is neither, and the read fails rather
than guess. A lesson keeps a new glyph of a character unless a learned
glyph of that character is within 60 of it (`SAME_GLYPH`), so labeling the
same text again adds little, and a reader holds at most 256 glyphs. Two
learned glyphs of different characters within 100 of each other, so that
neither is clearly closer to its own shape, are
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
makes the value wait before it asks again, as
[Guesses at unlearned characters](State-machines.md#guesses-at-unlearned-characters)
maps.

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
and each other check takes microseconds: a bar fill the most, a color check
less, and a state check about a microsecond for each of its states. `mise run rust:bench`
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
leaves any out, and writes no picture larger than it reads.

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

`SavedValue::at` resolves where a value reads at a size: its drawing made
there, the first or a fix, or its first drawing scaled, or why it does not
read (`Unread`). A number reads at any size, since a character's shape is
scaled to a fixed grid before it is compared and a match lets its edges
land a cell away; at a size so small that its strokes merge, a fix with a
reference learned at that size reads it. A bar or color check counts
colors, which do not change with size. A state check compares pixel by
pixel, so a scaled region needs its pictures and masks redrawn at its size.
`resample` redraws each axis on its own: shrinking averages the pixels each
new pixel covers, and growing takes the nearest one, so an interface's
sharp edges stay sharp. A mask keeps a pixel when at least half the pixels
it covers are kept, and its color averages only those, so a left-out
background does not tint the thing's edge. A picture redrawn to no pixel
to compare does not read. Redrawing costs one pass over each picture, so
the runtime and the setup app resolve a size once, after the window has
settled at it, and read every frame at that size with the result; a frame
costs what it did before.

A window dragged by its corner passes many sizes. The runtime and the setup
app read nothing at a new size until frames have shown it, and no other,
for `SETTLE` (250 ms, `screen::settle`). Then they resolve it, and start the
capture again at the regions there when some value reads, once for each
settled size. Until a size settles, its values are unseen, so no rule acts
on them. Why a value does not read at a size leaves the size out, so the
log says it once for each reason, not once for each size the window
passes.

A capture is started for one window size, and `FrameMeaning` in
`screen/placed.rs` says what each of its frames means. The runtime's
reader, the picture-in-picture panels and the Values page, the automation editor's live
reading, and the capture screen's live check all ask it, so a frame means
the same to each:

- **Readable.** The window has the size the capture reads at, and the frame
  is read.
- **Resized.** The window has another size, whether the capture copied its
  regions there or they lie outside the window. Nothing is read, and the
  size starts to settle.
- **Unreadable.** The window has the size the capture reads at, and a
  region lies outside it all the same. The reader says so and keeps the
  capture, since one started again would find the same.

Any other frame error is the capture's own: the reader counts it or stops,
as [State machines](State-machines.md) describes for each. `Placed` holds
several values placed at one size with the layout a capture copies for
those that read there, so a reader compares no sizes itself.

State pictures are named after the value and the state's place, such as
`status-1.png`. A fix's pictures, and those of a drawing whose states an
edit took again, are named after the value, a number for the set, and the
state's place, such as `status-2-1.png`. Value IDs have no `-`, so the two
never clash. Each new set takes a number no saved picture of the value
uses, so its pictures never overwrite the ones it replaces, and the setup
app deletes the old ones once the file is saved.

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

- **Layout.** The region's long side is its width, or its height when it is
  taller than wide. Each column along it takes the median color of its
  pixels, which a thin border, a thin label, and shading across the bar do
  not move. The columns' colors are gathered into classes of alike colors
  (`SAME`), and the bar's two colors are the most common class and the most
  common one far enough apart from it (`APART`), each on at least a part's
  worth of columns (`PARTS`, `MIN_PART`).
- **Two plain parts and nothing between.** A column belongs to a part only
  while it is as near the part's color as one plain color stays (`SAME`),
  which is nearer than the reader needs. The columns must then read, from
  the start: the filled part, at most an edge of columns that belong to
  neither (`EDGE`), and the empty part. Columns that belong to neither may
  lie only before and after the two, and take up only so much of the long
  side (`COVER`): a border, a rounded cap, some background. A column of
  another color inside a part refuses the region, so a segmented, striped,
  or fading fill is not proposed.
- **Which color is filled.** The reader cannot tell, so the color at the
  start of the long side is: the left of a wide region, the bottom of a tall
  one. The setup app's **Swap colors** turns it around.
- **The reader agrees.** `BarFill::percent` must read the screenshot within
  `AGREE` points of the fill its layout shows. Otherwise something beside
  the bar has one of the colors, or part of the bar has another shade, and
  the region is refused. Past `ROUGH`
  points the proposal says that readings can be a few points off.
- **Every screenshot.** The colors come from the first screenshot whose
  layout shows a bar, the one the region was drawn on first. Each other
  screenshot must then show the same two colors the same way, as a full, an
  empty, or a partly filled bar that the reader agrees with, or show neither
  color on a part's worth of columns, as a screenshot of something else
  does. One that shows a color but not the bar refuses the region and is
  named: a bar that changes color with its fill or between screenshots
  cannot be read with two colors. Two screenshots that show both parts at
  fills a part apart say that the bar moves, which a picture in two colors
  would not.
- **Around a label.** A label, an icon, or what lies beside a loosely drawn
  bar hides the layout in the columns it covers, though the reader leaves
  its pixels out and reads the bar all the same. So when the whole region
  shows no bar, the detector looks again over only the lanes that each show
  the bar from end to end on their own: two plain parts by the lane's own
  colors, under the same rule as the columns. It takes the lanes that do so
  on every screenshot where enough lanes do, and needs a share of the
  region's lanes to be left (`CLEAR`). Each of those lanes spans the bar by
  itself, so where they lie across the bar does not matter. The same rules
  then hold over those lanes on every screenshot, with the reader still
  reading the whole region. A fill that is striped, segmented, or fading in
  every lane leaves no such lane and stays refused. One that is so in only
  some lanes leaves the others, and is held to the two rules below. The
  proposal says that it went by part of the region.
- **Even spread.** The reader divides the pixels of the filled color by
  those of either color. So what lies over part of the bar, stays there, and
  has neither color shifts the reading by an amount that depends on the
  fill: a label, an icon, a fade in some lanes. A screenshot shows that at
  one fill only, where the reader may well agree. So on every screenshot
  that shows the bar, the pixels the reader counts have to be spread evenly
  along the bar: were the fill to end at any column, the share of the
  counted pixels before that column may differ from the column's place along
  the bar by no more than `AGREE`.
- **Even parts.** What lowers the count in one part only and moves with the
  fill, such as a shine in another shade along the filled part, leaves the
  counted pixels spread evenly while the bar is nearly full or nearly empty.
  So on every screenshot that shows both parts, the detector takes what the
  reader counts in a column of each part: the median over the part's
  columns, the lower of the middle two. A shine over half a part's columns
  or more lowers it, whichever columns it leaves free, while a label, an
  icon, or a rounded end over fewer columns does not, and is held to the
  even spread. From those two counts the detector works out what every fill
  would read, and none may differ from the fill by more than `AGREE`. A
  shine across both parts lowers both counts alike and passes.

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
which one, and what ends the capture, as the
[capture frame loop](State-machines.md#capture-frame-loop) describes; the
Windows code (`crates/sources/src/win/capture.rs`) only makes the system calls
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
frame and copies nothing. When a read is due, the graphics card copies just the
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

The capture asks Windows to drop the yellow border that marks a captured
window, and each capture asks for leave to drop it. Windows versions without
that option keep the border. A capture that stops, or fails partway through
starting, flushes its Direct3D device, which destroys what it released, and
closes the device too. Each capture's thread joins the Windows
Runtime's multithreaded apartment while it runs and leaves it once it has
released everything, so Windows cleans up the thread's calls before the thread
ends.
