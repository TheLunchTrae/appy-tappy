// Text found like a box a reference learns from: which finds to add, as what, and what stops them.

import type { FoundView, Label } from './bindings.ts';
import type { NewBox } from './boxes.ts';
import { labelCharacters } from './reference.ts';
import type { Rect } from './region.ts';

/** The user's choice for one find: whether to add it, and the text the user typed, which `typed` says is theirs. */
export interface FoundEntry {
  readonly keep: boolean;
  readonly text: string;
  readonly typed: boolean;
}

export interface FoundRow {
  readonly index: number;
  readonly region: Rect;
  /** How tall its characters are, in pixels, when that is another size than the selected box's text, or null. */
  readonly otherSize: number | null;
  readonly keep: boolean;
  readonly text: string;
  readonly typed: boolean;
  /** Whether the text reader has not read it yet and the user typed nothing. */
  readonly reading: boolean;
  /** Why it cannot be added as it is, found without asking the reference, or null. */
  readonly flag: string | null;
  /**
   * Whether it may show only characters the reference needs, so the panel lists it. Text being read, and text the
   * user typed, is listed.
   */
  readonly fits: boolean;
}

/**
 * The digit each letter or mark the text reader often reads in place of one stands for. A reference that needs only
 * digits still lists a find read as 12O5, whose O may be a 0.
 */
const LOOKALIKES: Readonly<Record<string, string>> = {
  O: '0',
  o: '0',
  D: '0',
  Q: '0',
  I: '1',
  l: '1',
  i: '1',
  '|': '1',
  Z: '2',
  z: '2',
  S: '5',
  s: '5',
  G: '6',
  b: '6',
  T: '7',
  B: '8',
  g: '9',
  q: '9',
};

export function mayBeNeeded(character: string, needs: readonly string[]): boolean {
  const digit = LOOKALIKES[character];
  return needs.includes(character) || (digit !== undefined && needs.includes(digit));
}

export function fitsNeeds(text: string, needs: readonly string[]): boolean {
  return needs.length === 0 || labelCharacters(text).every((character) => mayBeNeeded(character, needs));
}

function firstLetter(text: string): string | null {
  return /\p{L}/u.exec(text)?.[0] ?? null;
}

/**
 * The finds of `view` with the user's `edits`. A find starts left out, with the text reader's guess, and is listed
 * when that guess may show only characters among `needs`, the ones the reference needs. A kept one is flagged when it
 * has no text, or, while the reference has `learned` no letter, when the reader's guess has one: the reader often
 * takes a 0 for an O. Text the user typed is theirs, letters and all.
 */
export function foundRows(
  view: FoundView,
  edits: ReadonlyMap<number, FoundEntry>,
  learned: readonly string[],
  needs: readonly string[],
): readonly FoundRow[] {
  const letters = learned.some((text) => firstLetter(text) !== null);
  return view.finds.map((find, index) => {
    const edit = edits.get(index);
    const guess = find.text.kind === 'read' ? find.text.text : '';
    const keep = edit?.keep ?? false;
    const typed = edit?.typed ?? false;
    // Text the user did not type is the reader's guess, which may arrive after the find was ticked.
    const text = typed ? (edit?.text ?? '') : guess;
    const reading = !typed && find.text.kind === 'pending';
    const letter = letters || typed ? null : firstLetter(text);
    let flag: string | null = null;
    if (keep && !reading) {
      if (text.trim() === '') {
        flag = find.text.kind === 'failed' && !typed ? find.text.text : 'Type what this shows, or leave it out.';
      } else if (letter !== null) {
        flag = `${letter} is a letter, and the reference has learned none. Type what this shows.`;
      }
    }
    const fits = reading || typed || fitsNeeds(guess, needs);
    return {
      index,
      region: find.region,
      otherSize: find.otherSize ?? null,
      keep: keep && fits,
      text,
      typed,
      reading,
      flag: fits ? flag : null,
      fits,
    };
  });
}

export function askable(rows: readonly FoundRow[]): readonly FoundRow[] {
  return rows.filter((row) => row.keep && !row.reading && row.flag === null);
}

export function asLabels(screenshot: number, rows: readonly FoundRow[]): readonly Label[] {
  return rows.map((row) => ({ screenshot, region: row.region, text: row.text.trim() }));
}

/** Why each of `asked` cannot be learned, by its index, from `answers`, the reference's answers in the same order. */
export function flaggedFinds(
  asked: readonly FoundRow[],
  answers: readonly (string | null)[],
): ReadonlyMap<number, string> {
  const flagged = new Map<number, string>();
  asked.forEach((row, position) => {
    const answer = answers[position];
    if (answer !== null && answer !== undefined) {
      flagged.set(row.index, answer);
    }
  });
  return flagged;
}

export function rowFlags(
  rows: readonly FoundRow[],
  learnProblems: ReadonlyMap<number, string>,
): ReadonlyMap<number, string> {
  const flags = new Map<number, string>();
  for (const row of rows) {
    const flag = row.keep ? (row.flag ?? learnProblems.get(row.index) ?? null) : null;
    if (flag !== null) {
      flags.set(row.index, flag);
    }
  }
  return flags;
}

export function addLabel(kept: number): string {
  return kept === 0 ? 'Add to the reference' : `Add ${kept} to the reference`;
}

/** Why the kept rows cannot be added yet, or null when they can; `checked` says the reference has answered for them. */
export function addBlocked(
  rows: readonly FoundRow[],
  flags: ReadonlyMap<number, string>,
  checked: boolean,
): string | null {
  const kept = rows.filter((row) => row.keep);
  if (kept.length === 0) {
    return 'Tick at least one to add it.';
  }
  if (kept.some((row) => row.reading)) {
    return 'Reading the text…';
  }
  const flagged = kept.filter((row) => flags.has(row.index)).length;
  if (flagged > 0) {
    return flagged === 1
      ? 'Fix or leave out the flagged one to add them.'
      : 'Fix or leave out the flagged ones to add them.';
  }
  return checked ? null : 'Checking the text…';
}

/**
 * The kept rows as the boxes the draft adds, on screenshot `screenshot`. A box whose text the user did not type
 * says that it is the text reader's guess.
 */
export function keptFound(screenshot: number, rows: readonly FoundRow[]): readonly NewBox[] {
  return rows
    .filter((row) => row.keep && row.text.trim() !== '')
    .map((row) => ({
      screenshot,
      region: row.region,
      text: row.text.trim(),
      ...(row.typed ? {} : { guessed: true as const }),
    }));
}

export function listed(rows: readonly FoundRow[]): readonly FoundRow[] {
  return rows.filter((row) => row.fits);
}

export function keepAll(rows: readonly FoundRow[], keep: boolean): ReadonlyMap<number, FoundEntry> {
  return new Map(listed(rows).map((row) => [row.index, { keep, text: row.text, typed: row.typed }] as const));
}

export function keptState(rows: readonly FoundRow[]): 'all' | 'some' | 'none' {
  const shown = listed(rows);
  const kept = shown.filter((row) => row.keep).length;
  return kept === 0 ? 'none' : kept === shown.length ? 'all' : 'some';
}

export function withoutFlagged(
  rows: readonly FoundRow[],
  flags: ReadonlyMap<number, string>,
): ReadonlyMap<number, FoundEntry> {
  return new Map(
    rows
      .filter((row) => row.keep && flags.has(row.index))
      .map((row) => [row.index, { keep: false, text: row.text, typed: row.typed }] as const),
  );
}

/**
 * `passed`, the finds by screenshot that a later search there skips, with each find of `rows` on screenshot
 * `screenshot` that is not added, ticked or not, listed or not: the finds the user passed over.
 */
export function passOver(
  passed: ReadonlyMap<number, readonly Rect[]>,
  screenshot: number,
  rows: readonly FoundRow[],
): ReadonlyMap<number, readonly Rect[]> {
  const left = rows.filter((row) => !row.keep).map((row) => row.region);
  if (left.length === 0) {
    return passed;
  }
  return new Map(passed).set(screenshot, [...(passed.get(screenshot) ?? []), ...left]);
}
