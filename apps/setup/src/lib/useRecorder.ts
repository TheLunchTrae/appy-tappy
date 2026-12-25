import { useEffect, useReducer, useRef, useState } from 'react';

import { discardRecording, errorText, stopRecording } from './api.ts';
import { background, useRepeat } from './repeat.ts';
import { useNewest } from './request.ts';
import { ownTicket } from './ticket.ts';

/** How long a recording's state waits between reads, while it is live. */
const RECORDING_PAUSE_MS = 250;

/** One of the session's recordings, of readings or of looks, as the hook for its kind runs it. */
export interface Recorder<View> {
  readonly view: View | null;
  /** Why the last start, stop, or discard failed, until the next one succeeds. */
  readonly commandError: string | null;
  /** Why the recording's state could not be read, until it next is. */
  readonly pollError: string | null;
  readonly clearCommandError: () => void;
  /**
   * Starts a recording with `begin`, which answers its number; `onStarted` runs once it has started. It is a callback,
   * not an answer like `stop`'s, so it runs before the recording's state is read and still runs when that read fails.
   */
  readonly start: (begin: () => Promise<number>, onStarted: () => void) => Promise<void>;
  /** Stops the recording it started and answers the stopped recording, or null when it could not stop. */
  readonly stop: () => Promise<View | null>;
  /** Forgets the recording; true once it is gone. */
  readonly discard: () => Promise<boolean>;
}

/**
 * What the page knows of its recording: the view the newest read answered, whether a start answered with no read
 * since, which leaves a recording the owner runs with no view yet, and why the newest read failed, until one
 * answers.
 */
interface Known<View> {
  readonly view: View | null;
  readonly unread: boolean;
  readonly readError: string | null;
}

type Learned<View> =
  | { readonly kind: 'started' }
  | { readonly kind: 'read'; readonly view: View | null }
  | { readonly kind: 'readFailed'; readonly error: string }
  | { readonly kind: 'forgot' };

const NOTHING_KNOWN: Known<never> = { view: null, unread: false, readError: null };

export function learn<View>(known: Known<View>, learned: Learned<View>): Known<View> {
  switch (learned.kind) {
    case 'started':
      return { ...known, unread: true };
    case 'read':
      return { view: learned.view, unread: false, readError: null };
    case 'readFailed':
      return { ...known, readError: learned.error };
    case 'forgot':
      return NOTHING_KNOWN;
  }
}

/**
 * Whether the recording's state is read again and again: until a read answers after a start, so a recording whose
 * first read failed still shows, and while `live` says its view still changes.
 */
export function keepsReading<View>(known: Known<View>, live: (view: View) => boolean): boolean {
  return known.unread || (known.view !== null && live(known.view));
}

/**
 * A recording whose state `read` answers, kept current while `live` says its view still changes. Leaving the
 * component that uses it stops the recording it started, since it samples the window until it stops, by the number
 * its start answered (`ownTicket`), so the stop never stops a recording that took its place. Both must stay the same
 * functions.
 */
export function useRecorder<View>(
  read: () => Promise<View | null>,
  live: (view: View) => boolean,
  active = true,
): Recorder<View> {
  const [known, tell] = useReducer(learn<View>, NOTHING_KNOWN);
  const { view } = known;
  // Each error clears only when what set it next succeeds: a start, stop or discard, or reading the recording's
  // state.
  const [commandError, setCommandError] = useState<string | null>(null);
  // Each start, stop, and discard makes the polls sent before it stale.
  const turn = useNewest();
  const commands = useNewest();
  const pending = useRef(false);
  const [own] = useState(() =>
    ownTicket((recording) => {
      background(stopRecording(recording));
    }),
  );

  useEffect(() => {
    if (active) {
      own.enter();
    } else {
      tell({ kind: 'forgot' });
      setCommandError(null);
    }
    return () => {
      commands.drop();
      turn.drop();
      own.leave();
    };
  }, [active, own, commands, turn]);

  const readState = async (): Promise<void> => {
    if (!own.shows()) {
      return;
    }
    const current = turn.join();
    try {
      const state = await read();
      if (current()) {
        tell({ kind: 'read', view: state });
      }
    } catch (error: unknown) {
      if (current()) {
        tell({ kind: 'readFailed', error: errorText(error) });
      }
    }
  };
  useRepeat(readState, RECORDING_PAUSE_MS, keepsReading(known, live));

  // Runs a start, stop, or discard, and answers whether it worked and still belongs to the editor. Only one runs at a
  // time, since resuming a recording reuses its ticket. It makes state reads stale when it starts and ends, and its
  // failure is the command error, which its success clears. Work checks `current` after awaits before showing its answer.
  const command = async (work: (current: () => boolean) => Promise<void>): Promise<boolean> => {
    if (pending.current || !own.shows()) {
      return false;
    }
    pending.current = true;
    turn.drop();
    const current = commands.begin();
    try {
      await work(current);
      if (current()) {
        setCommandError(null);
      }
      return current();
    } catch (error: unknown) {
      if (current()) {
        setCommandError(errorText(error));
      }
      return false;
    } finally {
      // A poll begun while the command ran must not overwrite its final state.
      turn.drop();
      pending.current = false;
    }
  };

  const start = async (begin: () => Promise<number>, onStarted: () => void): Promise<void> => {
    await command(async (current) => {
      const recording = await begin();
      if (!current()) {
        await stopRecording(recording);
        return;
      }
      own.started(recording);
      tell({ kind: 'started' });
      onStarted();
      await readState();
    });
  };

  const stop = async (): Promise<View | null> => {
    let stopped: View | null = null;
    const worked = await command(async (current) => {
      const recording = own.held();
      if (recording !== null) {
        await stopRecording(recording);
      }
      if (current()) {
        stopped = await read();
        if (current()) {
          tell({ kind: 'read', view: stopped });
        }
      }
    });
    return worked ? stopped : null;
  };

  const discard = async (): Promise<boolean> =>
    command(async (current) => {
      await discardRecording();
      if (current()) {
        turn.drop();
        tell({ kind: 'forgot' });
      }
    });

  return {
    view,
    commandError,
    pollError: known.readError,
    clearCommandError: () => {
      setCommandError(null);
    },
    start,
    stop,
    discard,
  };
}
