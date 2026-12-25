// The owner's one capture of a window, which the screens that preview one share: whichever shows holds it.

import { useEffect, useState, useSyncExternalStore } from 'react';

import { pickWindow, stopCapture } from './api.ts';
import { background } from './repeat.ts';
import { ownTicket } from './ticket.ts';

/** Counts the screens that hold the capture, and tells its listeners when one starts or stops holding it. */
export function holders(): {
  readonly hold: () => () => void;
  readonly held: () => boolean;
  readonly subscribe: (listener: () => void) => () => void;
} {
  let count = 0;
  const listeners = new Set<() => void>();
  const changed = (by: number): void => {
    count += by;
    for (const listener of listeners) {
      listener();
    }
  };
  return {
    hold: () => {
      changed(1);
      let holding = true;
      return () => {
        if (holding) {
          holding = false;
          changed(-1);
        }
      };
    },
    held: () => count > 0,
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

const capture = holders();

/**
 * The screens' captures of a window. The owner takes what the page sends in no set order, so picks go to it one at a
 * time, each once the one before answered, and a pick whose screen went meanwhile is not sent: it could take the
 * capture after the next screen's pick. A screen stops only the capture its own pick started.
 */
export function screenCaptures(
  pick: (window: number, continues: number | null) => Promise<number>,
  stop: (capture: number) => void,
): () => {
  readonly enter: () => void;
  /** Captures `window` for the screen once the picks before it answered, unless the screen went by then. */
  readonly pick: (window: number) => Promise<void>;
  /**
   * Captures `window` in place of the capture the screen holds, such as one whose window closed, and keeps that
   * one's screenshots. A screen that holds none picks as `pick` does.
   */
  readonly pickAgain: (window: number) => Promise<void>;
  readonly stop: () => void;
  readonly leave: () => void;
} {
  // The newest pick, which the next one waits for, whether it worked or not.
  let picking: Promise<void> = Promise.resolve();
  return () => {
    const own = ownTicket(stop);
    const take = async (window: number, continues: () => number | null): Promise<void> => {
      const turn = picking.then(async () => {
        if (own.shows()) {
          own.started(await pick(window, continues()));
        }
      });
      picking = turn.catch(() => undefined);
      await turn;
    };
    return {
      enter: own.enter,
      pick: async (window) => take(window, () => null),
      pickAgain: async (window) => take(window, own.held),
      stop: own.stop,
      leave: own.leave,
    };
  };
}

const screens = screenCaptures(pickWindow, (started) => {
  background(stopCapture(started));
});

/** The component's capture, which it holds while it shows, so no other screen has to stop it for it. */
export function useCapture(): {
  readonly pick: (window: number) => Promise<void>;
  readonly pickAgain: (window: number) => Promise<void>;
  readonly stop: () => void;
} {
  const [own] = useState(screens);
  useEffect(() => {
    const release = capture.hold();
    own.enter();
    return () => {
      release();
      own.leave();
    };
  }, [own]);
  return { pick: own.pick, pickAgain: own.pickAgain, stop: own.stop };
}

export function useCaptureHeld(): boolean {
  return useSyncExternalStore(capture.subscribe, capture.held);
}
