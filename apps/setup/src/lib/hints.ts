// What the ? beside a field explains, for the fields whose name and note leave something out.

import { LIMITS } from './bindings.ts';
import { shortcutKeysInWords } from './shortcut.ts';

/** The condition: a value and what it has to be. */
export const WHEN_HINT =
  "Pick a value and what it has to be. The automation runs once each time this becomes true, and only while the value's application is open. Is below and is above leave the number itself out; is at most and is at least count it.";

/** The actions and what media and volume actions change. */
export const ACTIONS_HINT =
  "The actions run one after another, from the top. Media and volume actions change whatever is playing or the whole system, unless you pick One application and name its executable, such as Player.exe. For a browser's media, pick Whatever is playing, since a browser can report another name.";

/** What the undo runs, and what putting back can and cannot put back. */
export const UNDO_HINT =
  'Steps that run, in order, once the condition has stopped being true for the wait set below, and also when the application closes, when automations are turned off from the tray icon, and when AppyTappy quits. Put back what it changed plays or pauses media again and sets each volume back to what it was; skipped tracks, pressed keys, clicks, opened programs, and played sounds stay as they are. Any other step is an action, such as a key press that turns something off again. Leave the list empty to undo nothing.';

/** The wait after an automation's condition stops being true. */
export const RELEASE_HINT = `How long the condition must stay not true before the undo runs and the automation can run again, from ${LIMITS.minReleaseMs / 1000} to ${LIMITS.maxReleaseMs / 1000} seconds. A longer wait keeps a value that flickers from undoing and running again each time.`;

/** The wait before an automation can run again. */
export const COOLDOWN_HINT =
  'Counted from when it last ran. If the condition becomes true during the wait and is still true when the wait ends, it runs then. 0 means no wait.';

/** The application an automation needs running. */
export const NEEDS_RUNNING_HINT =
  'The application whose value the automation watches. The automation runs only while that application is open.';

/** The anti-cheat setting. */
export const ANTI_CHEAT_HINT =
  'Anti-cheat can treat keys another program presses and clicks it makes as cheating, so AppyTappy presses keys only into an application set to None, and clicks only while the watched application and the one it clicks in are both set to None. Reading the screen, media, volume, opening, and sounds work whatever this says.';

/** The picture-in-picture button. */
export const PICTURE_IN_PICTURE_HINT =
  "Show picture in picture shows the application's values as AppyTappy reads them, in a small panel of AppyTappy's own that stays on top of every window, while AppyTappy Setup is open. It never draws over the application's window. Select it again to close the panel.";

/** The kinds of check a value can make. */
export const CHECK_HINT =
  "Number reads digits, such as a score, with a reference. Bar fill reads how full a bar is, from 0 to 100. Color is yes while the region's average color is close to one you pick. State reads which of a few named looks the region shows.";

/** Editing a saved value, beside a fix of it at one window size. */
export const EDIT_HINT =
  'An edit changes the value as it was first drawn, which every window size reads or scales from. A fix leaves that alone and draws the value again at one other size.';

/** The region's typed pixels. */
export const REGION_HINT =
  "X and Y are the region's top-left corner, counted in pixels from the window's top-left corner. Drawing on a screenshot fills these in; type here to nudge it.";

/** The tolerance's scale for a check's colors. */
export const TOLERANCE_HINT = `From 0, an exact match, up to ${LIMITS.maxTolerance}, which matches any color. Raise it if the check misses; lower it if it matches when it shouldn't.`;

/** A bar fill's two colors. */
export const BAR_COLORS_HINT =
  "Pick a filled part of the bar for Filled color and an empty part for Empty color. Borders and labels inside the region don't count.";

/** Where a recording of readings looks for characters. */
export const RECORD_SCOPE_HINT =
  'This place records only where the reference reads: its first box. The whole window also records text that stands out as the characters there do and is as tall as the text there, wherever the window shows it, so a stats panel or a second counter in the same font teaches the reference too. When the window shows the characters at another size as well, draw a box around some text of that size first: each box is one more example of a size to look for. It looks over the window twice a second, so text that flashes by faster can be missed, and it can pick up other text of that size, which you leave out in review.';

/** What the sizes of text are that a recording of the whole window looks for. */
export const TEXT_SIZES_HINT =
  'A recording of the whole window looks for text about as tall as an example: the text where the reference reads, and the text in each box you drew. Two examples of nearly the same height are one size. To collect another size, stop, draw a box around some text of that size, and select Record more. A character that looks the same at two sizes is still kept once.';

/** What a recording does when its window changes size. */
export const RECORD_RESIZED_HINT =
  "This application's window changes size often, so a recording goes on when it does. Once the window has kept its new size for a moment, the place is scaled to it and keeps its distance from the side it stays at, and the whole window is searched for text at the scaled sizes. A character that looks the same at two window sizes is kept once. A recording for an application whose window rarely changes size waits for the size its place was drawn at instead.";

/** What a reference is. */
export const REFERENCE_HINT =
  'A reference knows what each character looks like in one font, learned from the boxes you draw on screenshots and the readings you record. Values that show the same font can share one, and each value chooses the characters it needs of it.';

/** The boxes a reference learns from. */
export const BOXES_HINT =
  'Drag on the live window or any screenshot to draw a box tightly around some characters, then type exactly what it shows, such as 87% or 1,250. Draw as many as you like, several on one screenshot too. Press a box to select it; drag it to move it, drag a corner to resize it, or press Delete to remove it. Each box with text teaches the reference the characters in it. A reference is tried on the live window at box 1, the first in the list, and a recording that looks in This place records there.';

/** The saved pictures a reference can't learn. */
export const UNLEARNED_HINT =
  'A reference keeps a picture of every box and reading it learned from, and learns them all again each time it is saved. A picture teaches it nothing when its file is missing, or when it does not split into as many characters as its text has. Removing a picture takes away only what that picture taught. If a character goes missing, draw a box around it on a screenshot.';

/** The characters a number value needs. */
export const EXPECTED_HINT =
  "The characters this value can show. It reads only these, so it doesn't mistake one for a lookalike, such as 0 for O, and AppyTappy shows which of them its reference has yet to learn. A value reads only characters its reference reads too, so other values in the same font can share it and need fewer. A number ends at a colon or slash, so 12:30 and 12/50 each read as 12.";

/** The characters a reference reads. */
export const READS_HINT =
  "The characters this reference is for. Find more like it lists only text that may show them, recording review starts readings without them unkept, and the reference reads only them, so text with other characters on the screen doesn't get in the way. Turn on every character its values show; each value can need fewer. With nothing chosen, it reads every character it learns.";

/** Finding more text like the selected box. */
export const FIND_LIKE_HINT =
  "Looks on the selected box's screenshot for other text that stands out as the text in the box does, at any size, and reads each as text. Text as tall as the box's comes first, and a find of another size says how tall it is. It lists only text that may show the characters the reference reads. Each one you tick and add becomes a box, and a reference that learns a size reads it better. A later search on that screenshot skips the finds you didn't add from earlier lists, until you close the reference editor or select Show them again. Draw the box tightly around the text first, so its size is right.";

/** What the found text's list shows, and what each row's box and field do. */
export const FOUND_HINT =
  'Each find listed is outlined on the screenshot under the same number, with what the text reader made of it. A find that is skipped keeps its number, so the numbers can have gaps. Tick the ones to add, or Select all, and fix any text it misread. A flagged one needs its text typed, or leaving out, before you can add them; Deselect flagged leaves out every flagged one at once.';

/** What Check characters steps through, and what an answer changes. */
export const CHECK_CHARACTERS_HINT =
  'Goes through the characters one at a time, across the boxes, the finds listed, and the readings a recording keeps. Each step shows one character and every place it appears, and asks once whether that is what it is. Your answer fixes the text of every place that shows it, so a character the text reader misread the same way everywhere needs one fix. A later check asks only about characters you have not answered for yet. You can still change any text by hand.';

/** The keys that answer a step of Check characters. */
export const CHECK_KEYS_HINT =
  'While the check has focus, Enter presses the highlighted button: Yes, Next, or Done. To fix a shape, type the right character: it goes in It is under the first shape not checked yet, or under the first shape once all are checked, and Enter there makes it your answer. Alt+S skips the step and Alt+B goes back; with a character typed and not entered yet, either first makes it your answer. Escape closes the check. A text field keeps Enter and what you type, a button that has focus keeps Enter, and neither Enter nor typing answers a step while something outside the check has focus.';

/** Why the reference editor offers Check characters before a save, and that the save does not wait for it. */
export const CHECK_OFFER_HINT =
  'AppyTappy read these in text you added or kept without typing it, and keeping a text does not confirm its characters. It tends to misread a character the same way everywhere, and a reference that learns one wrong reads its values wrong. Check characters asks about each once. Saving does not wait for it.';

/** The read interval's two waits. */
export const READING_HINT = `AppyTappy reads a value only when its window draws something new. It waits the fastest read while a value changes, and up to the slowest read while it holds still. Each is ${LIMITS.fastestReadMs} to ${LIMITS.slowestReadMs} ms.`;

/** Which shortcuts the screenshot shortcut can be. */
export const SHORTCUT_HINT = `${shortcutKeysInWords()} Change shortcut on the screenshot page changes the same setting.`;

/** What the runtime trace is for. */
export const TRACE_HINT =
  'Useful when something reads or runs slower than expected. The files stay on this computer, in the trace folder.';

/** What marking an application's values as checked does. */
export const MARK_CHECKED_HINT =
  'Records the build of the application running now, so the Values page tells you again only when it changes.';

/** Saving an unfinished item as a draft. */
export const DRAFT_HINT =
  "A draft keeps what you set up so you can finish it later. It never runs and isn't part of what AppyTappy reads until you finish and save it.";

/** The build a shared file's values were checked against. */
export const SHARED_CHECKED_HINT =
  'The build of the application that whoever made this file checked its values against. An update can move or restyle what a value reads, so the Values page warns while you run another build.';

/** How a shared file's values and references were made. */
export const ORIGIN_HINT =
  'How whoever made this file got its values and references: by hand on screenshots they took, with a recording, or imported from a file of someone else.';

/** Confirming the anti-cheat setting of an imported application. */
export const IMPORT_ANTI_CHEAT_HINT =
  'AppyTappy presses keys into an application, and clicks while it runs, only once its anti-cheat is set to None, because anti-cheat can treat those keys and clicks as cheating. A file from someone else could say None for an application that has anti-cheat, so the file never sets this: you do. You can change it later on this page.';

/** Why a reference can't tell two characters it learned apart, and what changes that. */
export const LOOKALIKE_HINT =
  'AppyTappy reads a character as the learned shape it matches, whatever its color or size, and forgives an edge that is a little off. When the shapes it learned for two characters are that close, it cannot say which one it sees, and reads neither. Most often one of the pictures has the wrong text: check each, and remove or retype the wrong one.';

/** What a reference that guesses does while automations run, and what it costs. */
export const GUESSES_HINT =
  'Off, a number with a character this reference has not learned is not read until you teach it here. On, AppyTappy reads the text with its text reader while your automations run, and learns the new shape when the text reader agrees with every character the reference already knows. A guess needs a character the reference knows beside the new one, such as the % of 57%. A guess can still be wrong, and then the number is read wrong, or cut short, until the window changes size or AppyTappy starts again, so teach the characters here when a wrong number matters. The text reader uses more memory while it works, and what it guesses is not saved to the reference.';

/** How to zoom a screenshot and move around it. */
export const ZOOM_HINT =
  'Hold Ctrl and turn the mouse wheel to zoom around the pointer. While the screenshot is larger than the view, hold the right or the middle mouse button and drag to move around it, or turn the wheel.';
