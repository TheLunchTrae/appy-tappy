// Rules of the reference editor on the capture screen: what its buttons wait for.

export interface ReferenceSave {
  readonly named: boolean;
  /** Whether its characters build: boxes with text, or kept readings, in a color. */
  readonly built: boolean;
  /** Whether the live window is read with the characters as they are now. */
  readonly tried: boolean;
  readonly busy: boolean;
  /** Whether a recording's review is open, under the character check or not. */
  readonly reviewing: boolean;
  /** How many of its saved pictures it can't learn as it finds its characters now. */
  readonly unlearned: number;
}

export const SAVE_AFTER_UNLEARNED = "Remove the saved pictures it can't learn first.";

export const SAVE_AFTER_REVIEW =
  "Keep the readings to save them with the reference, or go back to the screenshot to save without review's changes. Saving ends the recording.";

export const NAME_THE_REFERENCE = 'Name the reference.';

/**
 * Whether the reference can be saved now, and what the editor says when it waits. Saving ends the recording, so
 * while review is open it waits for Keep. Waits that end by themselves, or that the reading box explains, say nothing.
 */
export function referenceSave(save: ReferenceSave): { readonly can: boolean; readonly waits: string | null } {
  const ready = save.built && save.tried && !save.busy;
  let waits: string | null = null;
  if (save.reviewing) {
    waits = SAVE_AFTER_REVIEW;
  } else if (save.unlearned > 0) {
    waits = SAVE_AFTER_UNLEARNED;
  } else if (!save.named) {
    waits = NAME_THE_REFERENCE;
  }
  return { can: ready && waits === null, waits };
}

/**
 * The label of the button that closes the character check: it goes back to the recording's review it was opened
 * from while one is open, `reviewing`, and to the screenshot otherwise.
 */
export function checkBackLabel(reviewing: boolean): string {
  return reviewing ? 'Back to review' : 'Back to the screenshot';
}
