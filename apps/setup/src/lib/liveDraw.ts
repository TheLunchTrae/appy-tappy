// Drawing the value's region over the live window. The press takes the screenshot the region goes on and holds the
// live view still, and the screenshot shows in its place once it arrives; once the pointer is let go and the
// screenshot has arrived, the region is placed on it.

import { useCallback, useRef, useState } from 'react';

import { type Rect, type Size, scaleRect } from './region.ts';
import { background } from './repeat.ts';
import type { Taken } from './useScreenshots.ts';

/** A box drawn over the live view, in the pixels of the live frame of size `at`. */
export interface LiveBox {
  readonly rect: Rect;
  readonly at: Size;
}

/** What a press over the live view made: the screenshot it took, or null when that failed, and the box drawn. */
export interface Placed {
  readonly shot: Taken | null;
  readonly box: LiveBox | null;
}

/** What the stage shows of a press over the live view. */
export interface LiveShown {
  /** Whether the live view holds still for a press under way. */
  readonly frozen: boolean;
  /** The screenshot the press took, once it arrives, which shows in place of the frame held still. */
  readonly shot: Taken | null;
  /** The box drawn, once the pointer is let go, which stays outlined until its screenshot arrives. */
  readonly box: LiveBox | null;
}

const NOTHING_SHOWN: LiveShown = { frozen: false, shot: null, box: null };

/** A press over the live view under way. */
interface Press {
  /** The screenshot it takes, which answers null when taking it fails. */
  readonly shot: Promise<Taken | null>;
  box: LiveBox | null;
  released: boolean;
}

/**
 * The live view's size after a frame of size `frame` arrives. A frame asked for before a press can arrive while the
 * view holds still for it, `frozen`; the box being drawn is measured in the size held, so that frame's size is not
 * taken. A frame of the size held keeps `current` itself.
 */
export function liveSizeAfter(current: Size | null, frame: Size, frozen: boolean): Size | null {
  if (frozen || (current?.width === frame.width && current.height === frame.height)) {
    return current;
  }
  return frame;
}

/**
 * Whether `frame` is a live frame of a `window`-sized window: the preview shrinks a window to a width and rounds its
 * height down, so a frame alone does not tell the window's size.
 */
function isFrameOf(frame: Size, window: Size): boolean {
  if (window.width <= 0 || frame.width > window.width) {
    return false;
  }
  return frame.height === Math.max(1, Math.floor((window.height * frame.width) / window.width));
}

/**
 * `region`, drawn on a screenshot of size `drawnAt`, outlined over a live frame of size `frame`, or null when the
 * frame is not one of a window of that size, where it would land beside the value.
 */
export function regionOverFrame(region: Rect | null, drawnAt: Size | null, frame: Size): Rect | null {
  return region === null || drawnAt === null || !isFrameOf(frame, drawnAt) ? null : scaleRect(region, drawnAt, frame);
}

/**
 * The region a box drawn over the live view places on `shot`, the screenshot its press took, or null when it places
 * none: no box was drawn, or an edited saved value keeps its region to window size `keepsTo` and the shot has another.
 */
export function regionFromLiveBox(box: LiveBox | null, shot: Size, keepsTo: Size | null): Rect | null {
  if (box === null || (keepsTo !== null && (keepsTo.width !== shot.width || keepsTo.height !== shot.height))) {
    return null;
  }
  return scaleRect(box.rect, box.at, shot);
}

/**
 * Drawing over the live view with `take`, which takes a screenshot without showing it; `onPlaced` hears what each
 * press made. `shown` is what the stage shows of the press under way, and `isFrozen` says, as of the last event
 * rather than the last render, whether the live view holds still.
 */
export function useLiveDraw(
  take: () => Promise<Taken | null>,
  onPlaced: (placed: Placed) => void,
): {
  readonly shown: LiveShown;
  readonly isFrozen: () => boolean;
  readonly press: () => void;
  readonly drew: (box: LiveBox) => void;
  readonly release: () => void;
} {
  const [shown, setShown] = useState(NOTHING_SHOWN);
  const current = useRef<Press | null>(null);
  const placedRef = useRef(onPlaced);
  placedRef.current = onPlaced;
  const release = async (): Promise<void> => {
    const press = current.current;
    if (press === null || press.released) {
      return;
    }
    press.released = true;
    setShown((now) => ({ ...now, box: press.box }));
    const shot = await press.shot;
    current.current = null;
    setShown(NOTHING_SHOWN);
    placedRef.current({ shot, box: press.box });
  };
  return {
    shown,
    isFrozen: useCallback(() => current.current !== null, []),
    press: () => {
      if (current.current !== null) {
        return;
      }
      const shot = take().catch(() => null);
      current.current = { shot, box: null, released: false };
      setShown({ ...NOTHING_SHOWN, frozen: true });
      background(
        shot.then((taken) => {
          setShown((now) => ({ ...now, shot: taken }));
        }),
      );
    },
    drew: (box) => {
      if (current.current !== null && !current.current.released) {
        current.current.box = box;
      }
    },
    release: () => {
      background(release());
    },
  };
}
