import { useRef, useState } from 'react';

import { background } from '../lib/repeat.ts';

interface Copies {
  readonly copying: (key: string) => boolean;
  readonly duplicate: (key: string, copy: () => Promise<void>) => void;
}

/**
 * The page's copies on their way, by item. The page holds them rather than each button, because the delete question
 * takes a row's buttons away and gives them back while a copy is still on its way.
 */
export function useCopies(): Copies {
  const [copying, setCopying] = useState<ReadonlySet<string>>(new Set());
  // The same set, read when a press arrives: a second press can come before the first one's render.
  const inFlight = useRef(new Set<string>());
  return {
    copying: (key) => copying.has(key),
    duplicate: (key, copy) => {
      if (inFlight.current.has(key)) {
        return;
      }
      inFlight.current.add(key);
      setCopying((current) => new Set(current).add(key));
      background(
        copy().finally(() => {
          inFlight.current.delete(key);
          setCopying((current) => {
            const next = new Set(current);
            next.delete(key);
            return next;
          });
        }),
      );
    },
  };
}

interface Props {
  readonly name: string;
  readonly busy: boolean;
  readonly onDuplicate: () => void;
}

/**
 * A saved item's Duplicate button. It keeps its label while its copy is on its way, and stays focusable meanwhile,
 * because disabling a focused button drops keyboard focus.
 */
export function DuplicateButton({ name, busy, onDuplicate }: Props) {
  return (
    <button type="button" className="btn small" aria-busy={busy} aria-disabled={busy} onClick={onDuplicate}>
      Duplicate<span className="visually-hidden"> {name}</span>
    </button>
  );
}
