// The screenshot shortcut, as a global-shortcut accelerator such as `Control+Shift+S`, and the keys a recording hears
// for a key press action.

import { KEY_NAMES, SHORTCUT_KEYS } from './bindings.ts';

/** A key press as a recording reads it: the key's place, and the character it types. */
export interface KeyPress {
  readonly code: string;
  readonly key: string;
  readonly ctrlKey: boolean;
  readonly altKey: boolean;
  readonly shiftKey: boolean;
  readonly metaKey: boolean;
}

/** Which key press flag holds each modifier a shortcut can hold down. */
const SHORTCUT_MODIFIERS: Readonly<
  Record<(typeof SHORTCUT_KEYS.modifiers)[number], keyof Omit<KeyPress, 'code' | 'key'>>
> = {
  Control: 'ctrlKey',
  Alt: 'altKey',
  Shift: 'shiftKey',
  Super: 'metaKey',
};

/** The named keys that may be a shortcut with no modifier without stealing typing. */
const STAND_ALONE: ReadonlySet<string> = new Set(SHORTCUT_KEYS.alone);

/** The keys a press can be read as, beside letters and digits. */
interface Keys<Named extends string> {
  readonly named: readonly Named[];
  readonly maxFunctionKey: number;
}

/**
 * The key `press` presses, of a letter, a digit, a function key, and the named ones of `keys`, or undefined for another
 * key. A letter is the one the keyboard layout types, not the one in that place on an English keyboard, because
 * Windows knows a letter's key by its letter. A layout that types no Latin letter keeps the letter of the key's place.
 */
function pressedKey<Named extends string>({ key, code }: KeyPress, keys: Keys<Named>): string | undefined {
  if (/^[A-Za-z]$/u.test(key)) {
    return key.toUpperCase();
  }
  const number = /^F([1-9]\d*)$/u.exec(code)?.[1];
  if (number !== undefined) {
    return Number(number) <= keys.maxFunctionKey ? code : undefined;
  }
  const name = code.replace(/^Arrow/u, '');
  return /^(?:Key|Digit)([A-Z\d])$/u.exec(code)?.[1] ?? keys.named.find((named) => named === name);
}

/**
 * The accelerator for `press`, or null when it cannot be a shortcut: a
 * modifier alone, an unsupported key, or a typing key with no modifier,
 * which would stop that key working in every other app.
 */
export function accelerator(press: KeyPress): string | null {
  const key = pressedKey(press, SHORTCUT_KEYS);
  const modifiers = SHORTCUT_KEYS.modifiers.filter((modifier) => press[SHORTCUT_MODIFIERS[modifier]]);
  const alone = key !== undefined && (/^F\d/u.test(key) || STAND_ALONE.has(key));
  return key === undefined || (modifiers.length === 0 && !alone) ? null : [...modifiers, key].join('+');
}

/** The accelerator as the keycap labels show it, such as `Ctrl+Shift+S`. */
export function shortcutLabel(shortcut: string): string {
  return shortcut.replace('Control', 'Ctrl').replace('Super', 'Win');
}

/**
 * The keys `press` presses, as a key press action spells them, such as `Ctrl+Shift+M`, or null for a
 * modifier alone or a key that an action cannot press.
 */
export function actionKeys(press: KeyPress): string | null {
  const found = pressedKey(press, KEY_NAMES);
  if (found === undefined) {
    return null;
  }
  return [
    press.ctrlKey ? 'Ctrl' : null,
    press.altKey ? 'Alt' : null,
    press.shiftKey ? 'Shift' : null,
    press.metaKey ? 'Win' : null,
    found,
  ]
    .filter((part) => part !== null)
    .join('+');
}
