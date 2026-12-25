import { type Dispatch, type RefObject, type SetStateAction, useState } from 'react';

import { errorText } from './api.ts';
import { useRowGone } from './focus.ts';

/** What {@link usePageActions} gives a page. */
interface PageActions {
  /** For the page's heading, which takes the focus of a deleted row's buttons and needs `tabIndex={-1}`. */
  readonly heading: RefObject<HTMLHeadingElement | null>;
  /** Why the page's last action failed, until the next one succeeds. */
  readonly error: string | null;
  readonly setError: (error: string | null) => void;
  /** The row whose delete question shows, by its key, or null. */
  readonly confirming: string | null;
  readonly setConfirming: Dispatch<SetStateAction<string | null>>;
  /** Makes `change` and reads the files again. True once it worked; the page says why when it did not. */
  readonly run: (change: () => Promise<unknown>) => Promise<boolean>;
  /** Deletes the item of the row `key` with `deletion`. It rejects with why when that fails, which the row says. */
  readonly remove: (key: string, deletion: () => Promise<unknown>) => Promise<void>;
  /** Deletes the draft `id`; the page says why when that fails. */
  readonly removeDraft: (id: string) => Promise<void>;
}

/** What a page that lists saved items does with them: its changes, its deletes, and what they say. */
export function usePageActions(
  onChanged: () => Promise<void>,
  onDeleteDraft: (id: string) => Promise<void>,
): PageActions {
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState<string | null>(null);
  const { heading, rowGone } = useRowGone<HTMLHeadingElement>();
  return {
    heading,
    error,
    setError,
    confirming,
    setConfirming,
    run: async (change) => {
      try {
        await change();
        setError(null);
        await onChanged();
        return true;
      } catch (error: unknown) {
        setError(errorText(error));
        return false;
      }
    },
    remove: async (key, deletion) => {
      await deletion();
      setError(null);
      // The question stays until the row is gone, so its buttons take no press meanwhile.
      await onChanged();
      setConfirming((current) => (current === key ? null : current));
      rowGone();
    },
    removeDraft: async (id) => {
      try {
        await onDeleteDraft(id);
        setError(null);
        rowGone();
      } catch (error: unknown) {
        setError(errorText(error));
      }
    },
  };
}
