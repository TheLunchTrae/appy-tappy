import { useRef, useState } from 'react';

import { background } from './repeat.ts';

/** What {@link useInFlight} gives a page. */
interface InFlight {
  /** Whether the work for the item `key` names is on its way. */
  readonly busy: (key: string) => boolean;
  /** Runs `work` for the item `key` names, unless work for it is on its way already. */
  readonly run: (key: string, work: () => Promise<unknown>) => void;
}

/**
 * A page's work on its way, by item, such as copies. The page holds it rather than each button, because the delete
 * question takes a row's buttons away and gives them back while the work is still on its way.
 */
export function useInFlight(): InFlight {
  const [busy, setBusy] = useState<ReadonlySet<string>>(new Set());
  // The same set, read when a press arrives: a second press can come before the first one's render.
  const inFlight = useRef(new Set<string>());
  return {
    busy: (key) => busy.has(key),
    run: (key, work) => {
      if (inFlight.current.has(key)) {
        return;
      }
      inFlight.current.add(key);
      setBusy((current) => new Set(current).add(key));
      background(
        work().finally(() => {
          inFlight.current.delete(key);
          setBusy((current) => {
            const next = new Set(current);
            next.delete(key);
            return next;
          });
        }),
      );
    },
  };
}
