import { describe, expect, test } from 'bun:test';

import { IDLE, type Try, type TryAnswer, type TryEvent, tryStep } from '../src/lib/clickTry.ts';

const found: TryAnswer = { kind: 'found', at: { x: 4, y: 2, likeness: 97 } };
const sent: TryAnswer = { kind: 'sent', message: 'Sent.', elsewhere: false };

function after(...events: readonly TryEvent[]): Try {
  return events.reduce(tryStep, IDLE);
}

describe('trying a click target', () => {
  test('a try is under way until its own answer or failure comes', () => {
    expect(after({ kind: 'find' })).toEqual({ kind: 'finding' });
    expect(after({ kind: 'click' })).toEqual({ kind: 'clicking' });
    expect(after({ kind: 'find' }, { kind: 'answered', answer: found })).toEqual({
      kind: 'answered',
      answer: found,
    });
    expect(after({ kind: 'click' }, { kind: 'failed', message: 'No window.' })).toEqual({
      kind: 'failed',
      message: 'No window.',
    });
  });

  test('an answer to a find that the user changed the target under is dropped', () => {
    for (const what of ['place', 'press'] as const) {
      const changed = after({ kind: 'find' }, { kind: 'changed', what });
      expect(changed).toEqual(IDLE);
      expect(tryStep(changed, { kind: 'answered', answer: found })).toEqual(IDLE);
      expect(tryStep(changed, { kind: 'failed', message: 'Late.' })).toEqual(IDLE);
    }
  });

  test('a click that is being sent keeps its try through a change, so its answer always shows', () => {
    for (const what of ['place', 'press'] as const) {
      const sending = after({ kind: 'click' }, { kind: 'changed', what });
      expect(sending).toEqual({ kind: 'clicking' });
      expect(tryStep(sending, { kind: 'answered', answer: sent })).toEqual({
        kind: 'answered',
        answer: sent,
      });
      expect(tryStep(sending, { kind: 'failed', message: 'No window.' })).toEqual({
        kind: 'failed',
        message: 'No window.',
      });
    }
  });

  test('where it would land stays through a change of button, and nothing stays through a change of place', () => {
    const landed = after({ kind: 'find' }, { kind: 'answered', answer: found });
    expect(tryStep(landed, { kind: 'changed', what: 'press' })).toEqual(landed);
    expect(tryStep(landed, { kind: 'changed', what: 'place' })).toEqual(IDLE);
    const clicked = after({ kind: 'click' }, { kind: 'answered', answer: sent });
    expect(tryStep(clicked, { kind: 'changed', what: 'press' })).toEqual(IDLE);
    const failed = after({ kind: 'click' }, { kind: 'failed', message: 'No.' });
    expect(tryStep(failed, { kind: 'changed', what: 'press' })).toEqual(IDLE);
  });
});
