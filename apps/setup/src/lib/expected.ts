// The characters a number value needs, as the user chooses them, and how they compare with what a reference learned.
//
// The choice is one set of characters. The presets are a way to add and remove several of them at once, and each
// reads its own state back from the set, so nothing but the set is saved. The value reads only the characters of
// the set, and teaching its reference shows which of them the reference has yet to learn. An empty set is every
// character the reference knows.

import { LIMITS } from './bindings.ts';
import { knownCharacters } from './reference.ts';

export interface Preset {
  readonly name: string;
  /** Its characters as its name shows them, such as `0–9` or `.`. */
  readonly shown: string;
  readonly characters: readonly string[];
}

/**
 * The set of the characters in `text`, as a value saves them: each character a label teaches that is no control
 * character, once, the digits first and the rest by code point. A list a person wrote into the file by hand reads
 * as this set, and the next save writes it so.
 */
export function expectedSet(text: string): readonly string[] {
  return knownCharacters([text]).filter((character) => !/\p{Cc}/u.test(character));
}

/** Whether `expected` holds more characters than a value saves, which the save refuses. */
export function tooMany(expected: readonly string[]): boolean {
  return expected.length > LIMITS.maxExpectedCharacters;
}

/** What to do about a list that {@link tooMany} refuses. */
export const TOO_MANY = `A value needs at most ${LIMITS.maxExpectedCharacters} characters. Remove some.`;

function preset(name: string, shown: string, characters: string): Preset {
  return { name, shown, characters: expectedSet(characters) };
}

export const DIGITS = preset('Digits', '0–9', '0123456789');

export const NUMBER_PRESETS: readonly Preset[] = [
  DIGITS,
  preset('Decimal point', '.', '.'),
  preset('Comma', ',', ','),
  preset('Percent', '%', '%'),
  preset('Minus', '-', '-'),
  preset('Plus', '+', '+'),
  preset('Colon', ':', ':'),
];

export const LETTER_PRESETS: readonly Preset[] = [
  preset('Uppercase', 'A–Z', 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'),
  preset('Lowercase', 'a–z', 'abcdefghijklmnopqrstuvwxyz'),
  preset('Question mark', '?', '?'),
  preset('Exclamation mark', '!', '!'),
];

const PRESETS: readonly Preset[] = [...NUMBER_PRESETS, ...LETTER_PRESETS];

export type PresetState = 'on' | 'partial' | 'off';

export function presetCount(expected: readonly string[], preset: Preset): number {
  return preset.characters.filter((character) => expected.includes(character)).length;
}

export function presetState(expected: readonly string[], preset: Preset): PresetState {
  const count = presetCount(expected, preset);
  if (count === 0) {
    return 'off';
  }
  return count === preset.characters.length ? 'on' : 'partial';
}

export function withPreset(expected: readonly string[], preset: Preset, on: boolean): readonly string[] {
  return on
    ? expectedSet([...expected, ...preset.characters].join(''))
    : expected.filter((character) => !preset.characters.includes(character));
}

function presetCharacters(expected: readonly string[]): readonly string[] {
  const whole = PRESETS.filter((preset) => presetState(expected, preset) === 'on').flatMap(
    (preset) => preset.characters,
  );
  return expected.filter((character) => whole.includes(character));
}

/**
 * The characters of `expected` that no preset it holds whole covers, as the text of the field they are typed in. Part
 * of a preset, such as the digits 0 to 5, shows here, where each can be removed.
 */
export function otherCharacters(expected: readonly string[]): string {
  const covered = presetCharacters(expected);
  return expected.filter((character) => !covered.includes(character)).join('');
}

/**
 * `expected` with the characters of `text` in place of its {@link otherCharacters}. The presets it holds whole stay,
 * so typing a character one of them covers changes nothing.
 */
export function withOther(expected: readonly string[], text: string): readonly string[] {
  return expectedSet(presetCharacters(expected).join('') + text);
}

export interface Coverage {
  readonly known: readonly string[];
  readonly missing: readonly string[];
  /** The characters it learned that are not needed, which is every one it learned when none is needed. */
  readonly extra: readonly string[];
}

/**
 * Whether a reference that knows `learned` knows none of `expected`, the characters a value needs, so that the value
 * reads nothing with it. A value that needs none reads every character the reference knows.
 */
export function knowsNone(expected: readonly string[], learned: readonly string[]): boolean {
  return expected.length > 0 && !expected.some((character) => learned.includes(character));
}

export function coverage(expected: readonly string[], learned: readonly string[]): Coverage {
  return {
    known: expected.filter((character) => learned.includes(character)),
    missing: expected.filter((character) => !learned.includes(character)),
    extra: learned.filter((character) => !expected.includes(character)),
  };
}
