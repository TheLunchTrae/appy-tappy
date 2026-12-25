import { useEffect, useRef, useState } from 'react';

import { errorText } from './api.ts';

/** Lets `task` finish on its own; its errors are already shown to the user, so any left are only logged. */
export function background(task: Promise<unknown>): void {
  task.catch((error: unknown) => {
    console.error(error);
  });
}

/**
 * Runs `task` while `active`, waiting `pauseMs` after each run finishes, so a
 * slow answer never piles up requests behind it. The latest `task` is used on
 * each run.
 */
export function useRepeat(task: () => Promise<void>, pauseMs: number, active: boolean): void {
  const latest = useRef(task);
  useEffect(() => {
    latest.current = task;
  });
  useEffect(() => {
    if (!active) {
      return undefined;
    }
    let stopped = false;
    // A function, because the check after the await must see a stop made meanwhile.
    const isStopped = (): boolean => stopped;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const run = async (): Promise<void> => {
      if (stopped) {
        return;
      }
      await latest.current();
      if (!isStopped()) {
        timer = setTimeout(() => {
          background(run());
        }, pauseMs);
      }
    };
    background(run());
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [active, pauseMs]);
}

/**
 * What `request` last answered, or null before it did, and why the newest ask failed, until one succeeds. It asks
 * while `active`, waiting `pauseMs` between asks, and on `refresh`.
 */
export function usePolled<Answer>(
  request: () => Promise<Answer>,
  pauseMs: number,
  active = true,
): { readonly answer: Answer | null; readonly error: string | null; readonly refresh: () => Promise<void> } {
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [error, setError] = useState<string | null>(null);
  const refresh = async (): Promise<void> => {
    try {
      const answered = await request();
      setAnswer(() => answered);
      setError(null);
    } catch (failure: unknown) {
      setError(errorText(failure));
    }
  };
  useRepeat(refresh, pauseMs, active);
  return { answer, error, refresh };
}

/** Runs `task` each time it changes, but not as the component mounts, when a {@link useRepeat} runs it already. */
export function useOnChange(task: () => Promise<void>): void {
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    background(task());
  }, [task]);
}

/** Runs `task` in the background once `afterMs` passed. */
export function backgroundLater(task: () => Promise<unknown>, afterMs: number): void {
  setTimeout(() => {
    background(task());
  }, afterMs);
}
