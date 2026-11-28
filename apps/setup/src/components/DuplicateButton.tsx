import { useRef, useState } from 'react';

import { background } from '../lib/repeat.ts';

interface Props {
  /** The item's name, which the button's label names for screen readers. */
  readonly name: string;
  /** Saves the copy; the page says why when it fails. */
  readonly onDuplicate: () => Promise<void>;
}

/**
 * A saved item's Duplicate button. It takes no press while its copy is on its way, so one press makes one copy, and
 * stays focusable meanwhile, because disabling a focused button drops keyboard focus.
 */
export function DuplicateButton({ name, onDuplicate }: Props) {
  const [busy, setBusy] = useState(false);
  // The same flag, read when a press arrives: a second press can come before the first one's render.
  const pending = useRef(false);
  return (
    <button
      type="button"
      className="btn small"
      aria-busy={busy}
      aria-disabled={busy}
      onClick={() => {
        if (pending.current) {
          return;
        }
        pending.current = true;
        setBusy(true);
        background(
          onDuplicate().finally(() => {
            pending.current = false;
            setBusy(false);
          }),
        );
      }}
    >
      Duplicate<span className="visually-hidden"> {name}</span>
    </button>
  );
}
