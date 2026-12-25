// What may keep a reference from reading as its samples do, which the reference editor warns about: characters it
// can't tell apart, because the shapes it learned for them match each other.

import type { CharactersSpec, ReferenceDef } from './bindings.ts';
import { readingRisks, savedReadingRisks } from './api.ts';
import { type Outcome, useAnswer } from './request.ts';

/** Two characters whose learned shapes match each other. */
type Pair = readonly [string, string];

/** How long the samples must rest before the risks are asked for, so a label asks once it is typed. */
const CHECK_DELAY_MS = 250;

/**
 * The pairs of `pairs` a value that needs `needs` can misread: those with a character it needs, or every pair when it
 * needs none and so reads every character the reference knows. A read takes a character it does not need for a
 * lookalike it does, and a lookalike it does not need that is a digit fails the read.
 */
export function neededPairs(pairs: readonly Pair[], needs: readonly string[]): readonly Pair[] {
  return needs.length === 0 ? pairs : pairs.filter(([a, b]) => needs.includes(a) || needs.includes(b));
}

/**
 * What the reference editor says about `pairs`, the characters a reference can't tell apart, or null for none. A
 * wrong label is the usual cause, so it says to check the text first.
 */
export function lookalikeWarning(pairs: readonly Pair[]): string | null {
  const [first, ...rest] = pairs;
  if (first === undefined) {
    return null;
  }
  const which =
    rest.length === 0
      ? `${first[0]} and ${first[1]} have the same shape in what it learned, so it can't tell one from the other.`
      : `Some characters have the same shape in what it learned, so it can't tell one of each pair from the other: ${pairs.map(([a, b]) => `${a} and ${b}`).join('; ')}.`;
  return `${which} Check that the text typed for each picture is what it shows. A value that needs both won't read them.`;
}

/** What the editor shows of a reference's risks: the risks, or why they could not be checked. */
export interface ShownRisks {
  /** The pairs of characters whose learned shapes match each other, so it may read one as the other. */
  readonly lookalikes: readonly Pair[];
  /** Why the check failed, as a sentence, or null when it answered or has yet to. */
  readonly problem: string | null;
}

/**
 * What the editor shows of `outcome`. A null answer is a reference that can't learn one of its lessons: it shows no
 * risks and no problem, since the reading says which lesson and why. A failure says so, unlike finding none.
 */
export function shownRisks({ answer, error }: Outcome<readonly Pair[] | null>): ShownRisks {
  return {
    lookalikes: answer ?? [],
    problem: error === null ? null : `Can't check for characters that look alike. ${error}`,
  };
}

/** What may keep the reference `spec` teaches from reading as its samples do, asked once `spec` rests. */
export function useReadingRisks(spec: CharactersSpec | null): ShownRisks {
  return shownRisks(useAnswer(spec, readingRisks, CHECK_DELAY_MS));
}

/**
 * What the References page says of a saved reference that `lookalikes` may keep from reading as its samples do, when a
 * value that reads with it needs `needs`, or null for one with nothing to warn about. Its editor says what to do.
 */
export function riskMark(lookalikes: readonly Pair[], needs: readonly string[]): string | null {
  const pairs = neededPairs(lookalikes, needs);
  const [first] = pairs;
  if (first === undefined) {
    return null;
  }
  const reason =
    pairs.length === 1
      ? `${first[0]} and ${first[1]} have the same shape in what it learned.`
      : 'Some characters have the same shape in what it learned.';
  return `${reason} Edit it to see what to do.`;
}

/**
 * The mark of the saved reference `reference` of the application `app`, as {@link riskMark} words it for values
 * that need `needs`, or null while it has none: before the setup app answers, when it has nothing to warn about, or
 * when the check fails. It asks once the row shows, and again when the reference, as its application's file has it,
 * changes.
 */
export function useSavedRiskMark(app: string, reference: ReferenceDef, needs: readonly string[]): string | null {
  const { answer } = useAnswer({ app, reference }, async (asked) =>
    savedReadingRisks({ app: asked.app, id: asked.reference.id }),
  );
  return answer === null ? null : riskMark(answer, needs);
}
