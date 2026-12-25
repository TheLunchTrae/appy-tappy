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

/** A screenshot shortcut's named key. */
type ShortcutKey = (typeof SHORTCUT_KEYS.named)[number];

/** The browser's `code` for each named key a shortcut can end with, and its name in a sentence. */
const SHORTCUT_KEY_CODES: Readonly<Record<ShortcutKey, { readonly code: string; readonly words: string }>> = {
  Space: { code: 'Space', words: 'Space' },
  Up: { code: 'ArrowUp', words: 'an arrow' },
  Down: { code: 'ArrowDown', words: 'an arrow' },
  Left: { code: 'ArrowLeft', words: 'an arrow' },
  Right: { code: 'ArrowRight', words: 'an arrow' },
  Insert: { code: 'Insert', words: 'Insert' },
  Delete: { code: 'Delete', words: 'Delete' },
  Home: { code: 'Home', words: 'Home' },
  End: { code: 'End', words: 'End' },
  PageUp: { code: 'PageUp', words: 'Page Up' },
  PageDown: { code: 'PageDown', words: 'Page Down' },
  PrintScreen: { code: 'PrintScreen', words: 'Print Screen' },
  Pause: { code: 'Pause', words: 'Pause' },
};

/** Which key press flag holds each modifier a shortcut can hold down, and its keycap name. */
const SHORTCUT_MODIFIERS: Readonly<
  Record<
    (typeof SHORTCUT_KEYS.modifiers)[number],
    { readonly flag: keyof Omit<KeyPress, 'code' | 'key'>; readonly keycap: string }
  >
> = {
  Control: { flag: 'ctrlKey', keycap: 'Ctrl' },
  Alt: { flag: 'altKey', keycap: 'Alt' },
  Shift: { flag: 'shiftKey', keycap: 'Shift' },
  Super: { flag: 'metaKey', keycap: 'Win' },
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
  const modifiers = SHORTCUT_KEYS.modifiers.filter((modifier) => press[SHORTCUT_MODIFIERS[modifier].flag]);
  const alone = key !== undefined && (/^F\d/u.test(key) || STAND_ALONE.has(key));
  return key === undefined || (modifiers.length === 0 && !alone) ? null : [...modifiers, key].join('+');
}

/** `items` joined as a sentence lists them, such as `a, b, or c`. */
function listed(items: readonly string[], type: 'conjunction' | 'disjunction'): string {
  return new Intl.ListFormat('en', { type }).format(items);
}

/** Which shortcuts the screenshot shortcut can be, in words. */
export function shortcutKeysInWords(): string {
  const words = (names: readonly ShortcutKey[]): string[] => [
    ...new Set(names.map((name) => SHORTCUT_KEY_CODES[name].words)),
  ];
  const typing = SHORTCUT_KEYS.named.filter((name) => !STAND_ALONE.has(name));
  const modifiers = SHORTCUT_KEYS.modifiers.map((modifier) => SHORTCUT_MODIFIERS[modifier].keycap);
  return `${listed([`F1 to F${SHORTCUT_KEYS.maxFunctionKey}`, ...words(SHORTCUT_KEYS.alone)], 'conjunction')} work alone. ${listed(['A letter', 'a digit', ...words(typing)], 'disjunction')} needs ${listed(modifiers, 'disjunction')} with it, so it keeps working everywhere else. Other keys can't be the shortcut.`;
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
