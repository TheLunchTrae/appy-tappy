import { type KeyboardEvent, useState } from 'react';

import { errorText } from './api.ts';
import { useSettings } from './settings.ts';
import { accelerator, shortcutLabel } from './shortcut.ts';

/** The screenshot shortcut, and the user's choice of a new one, which is saved in the settings. */
export function useShortcutChoice(): {
  /** The shortcut as the settings hold it, such as `F9` or `Control+Shift+S`. */
  readonly shortcut: string;
  readonly label: string;
  readonly choosing: boolean;
  readonly saveError: string | null;
  readonly toggle: () => void;
  readonly cancel: () => void;
  /** The button's key handler: while choosing, Escape stops and a shortcut's keys become the shortcut. */
  readonly onKeyDown: (event: KeyboardEvent<HTMLButtonElement>) => void;
} {
  const { settings, change } = useSettings();
  const shortcut = settings.screenshotShortcut;
  const [choosing, setChoosing] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>): void => {
    if (!choosing) {
      return;
    }
    event.preventDefault();
    if (event.code === 'Escape') {
      setChoosing(false);
      return;
    }
    const next = accelerator(event);
    if (next !== null) {
      setChoosing(false);
      change((current) => ({ ...current, screenshotShortcut: next })).then(
        (problem) => {
          setSaveError(problem);
        },
        (failure: unknown) => {
          setSaveError(errorText(failure));
        },
      );
    }
  };
  return {
    shortcut,
    label: shortcutLabel(shortcut),
    choosing,
    saveError,
    toggle: () => {
      setChoosing((current) => !current);
    },
    cancel: () => {
      setChoosing(false);
    },
    onKeyDown,
  };
}
