// A click's target: where it lands in its application's window, as the
// target screen sets it up and the automation editor shows it.

import type { Guarded } from './antiCheat.ts';
import {
  type AppSummary,
  type ClickAtDef,
  type ClickButtonDef,
  type ClickDeliveryDef,
  type CornerDef,
  LIMITS,
} from './bindings.ts';
import type { Point, Rect, Size } from './region.ts';

export const BUTTON_NAMES: Readonly<Record<ClickButtonDef, string>> = {
  left: 'Left',
  right: 'Right',
  double: 'Double',
};

export const BUTTONS: readonly ClickButtonDef[] = ['left', 'right', 'double'];

export const DELIVERIES: readonly ClickDeliveryDef[] = ['cursor', 'message'];

export const DELIVERY_NAMES: Readonly<Record<ClickDeliveryDef, string>> = {
  cursor: 'Move the cursor',
  message: 'Send to the window',
};

export const DELIVERY_WORDS: Readonly<Record<ClickDeliveryDef, string>> = {
  cursor: 'Presses like a real mouse',
  message: 'Leaves the cursor alone',
};

/** What each way does and what it cannot promise, where the user chooses between them. */
export const DELIVERY_NOTES: Readonly<Record<ClickDeliveryDef, string>> = {
  cursor:
    'AppyTappy brings the window to the front for a moment, moves the cursor there, clicks, and puts the cursor back.',
  message:
    'AppyTappy does not move the cursor or bring the window to the front. What the application does with the click is up to it: some ignore a click sent this way, and nothing tells AppyTappy whether it worked. Test it with Click it now.',
};

/**
 * Whether a click gives the focus back to the window that was in front, after its target was set up with `button`:
 * what it did before while the button is the same, and otherwise yes unless it is a right click, which usually opens a
 * menu that going back would close.
 */
export function returnsFocus(
  button: ClickButtonDef,
  before: { readonly button: ClickButtonDef; readonly returnFocus: boolean },
): boolean {
  return button === before.button ? before.returnFocus : button !== 'right';
}

/**
 * What the target screen says once Click it now sent a click: never that it worked, since nothing reports whether the
 * application acted on it, and which window it went to when that is another than the one shown (`elsewhere`).
 */
export function sentText(delivery: ClickDeliveryDef, app: string, title: string, elsewhere: boolean): string {
  const window = title === '' ? `${app}'s window` : `${app}'s window “${title}”`;
  const sent =
    delivery === 'cursor'
      ? `AppyTappy clicked in ${window}. Check that ${app} did what you wanted.`
      : `AppyTappy sent the click to ${window}. Nothing tells it whether ${app} acted on it, so check that it did. If it did nothing, choose ${DELIVERY_NAMES.cursor} instead.`;
  return elsewhere
    ? `${sent} That is not the window shown here: with several open, AppyTappy clicks the one that ${app}'s window rules find first, as the automation will. Select Look again to see that window.`
    : sent;
}

/** How alike a picture must look, as a new target starts: a little room for a highlighted button. */
export const DEFAULT_TOLERANCE = 20;

/** How far around the picture a new search area reaches, in pixels. */
export const SEARCH_MARGIN = 50;

/** The side of the largest square search area the runtime allows, in pixels. */
export const SEARCH_SIDE = Math.floor(Math.sqrt(LIMITS.maxSearchPixels));

/** The spot at `point` of a window `size`, measured from the corner nearest it, so it stays put when the window grows away from that corner. */
export function spotAt(point: Point, size: Size): Extract<ClickAtDef, { kind: 'spot' }> {
  const right = point.x >= size.width / 2;
  const bottom = point.y >= size.height / 2;
  const corner: CornerDef = bottom ? (right ? 'bottomRight' : 'bottomLeft') : right ? 'topRight' : 'topLeft';
  return {
    kind: 'spot',
    corner,
    x: right ? size.width - 1 - point.x : point.x,
    y: bottom ? size.height - 1 - point.y : point.y,
  };
}

/** Where a spot lands in a window `size`, from its top-left corner, or null when it lies outside it. */
export function placeSpot(at: Extract<ClickAtDef, { kind: 'spot' }>, size: Size): Point | null {
  const right = at.corner === 'topRight' || at.corner === 'bottomRight';
  const bottom = at.corner === 'bottomLeft' || at.corner === 'bottomRight';
  const x = right ? size.width - 1 - at.x : at.x;
  const y = bottom ? size.height - 1 - at.y : at.y;
  return x >= 0 && y >= 0 && x < size.width && y < size.height ? { x, y } : null;
}

/**
 * The area a picture `picture` is looked for in: up to {@link SEARCH_MARGIN} pixels around it, inside the window
 * `size`, and narrower where that would hold more than `LIMITS.maxSearchPixels`. Null when the picture alone is too
 * large.
 */
export function searchArea(picture: Rect, size: Size): Rect | null {
  if (picture.width * picture.height > LIMITS.maxSearchPixels) {
    return null;
  }
  for (let margin = SEARCH_MARGIN; margin >= 0; margin -= 1) {
    const left = Math.max(picture.x - margin, 0);
    const top = Math.max(picture.y - margin, 0);
    const right = Math.min(picture.x + picture.width + margin, size.width);
    const bottom = Math.min(picture.y + picture.height + margin, size.height);
    const area = { x: left, y: top, width: right - left, height: bottom - top };
    if (area.width * area.height <= LIMITS.maxSearchPixels) {
      return area;
    }
  }
  return picture;
}

export function middle(size: Size): Point {
  return { x: Math.floor(size.width / 2), y: Math.floor(size.height / 2) };
}

export function clickName(button: ClickButtonDef): string {
  return `${BUTTON_NAMES[button]} click`;
}

function spotWords(at: Extract<ClickAtDef, { kind: 'spot' }>): string {
  const across = at.corner === 'topRight' || at.corner === 'bottomRight' ? 'right' : 'left';
  const down = at.corner === 'bottomLeft' || at.corner === 'bottomRight' ? 'bottom' : 'top';
  return `${at.x} px from the ${across}, ${at.y} px from the ${down}`;
}

/**
 * A target in a few words, after its picture if it has one, such as `Left click on this picture, when it's found near
 * where it was`. A click sent to the window says so first, since it may do nothing in some applications.
 */
export function targetSummary(button: ClickButtonDef, at: ClickAtDef | null, delivery: ClickDeliveryDef): string {
  if (at === null) {
    return 'No target yet. Set up where it clicks.';
  }
  const where = at.kind === 'spot' ? spotWords(at) : "on this picture, when it's found near where it was";
  return delivery === 'cursor' ? `${clickName(button)} ${where}` : `${clickName(button)}, sent to the window, ${where}`;
}

/** A saved application whose file reads. */
export interface SavedApp extends Guarded {
  readonly id: string;
}

/** The saved applications whose files read, in the order they are listed. */
export function savedApps(apps: readonly AppSummary[]): readonly SavedApp[] {
  return apps.flatMap((app) =>
    app.file === null ? [] : [{ id: app.id, name: app.file.name, antiCheat: app.file.antiCheat }],
  );
}
