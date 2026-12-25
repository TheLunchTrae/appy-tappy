import { expect, test } from 'bun:test';
import { act, renderHook } from '@testing-library/react';

import { useAnswer } from '../../src/lib/request.ts';

interface Question {
  readonly text: string;
}

/** The hook asked `first`, with the asks it sent, which the test settles when it chooses. */
function asking(first: Question | null) {
  const sent: (PromiseWithResolvers<string> & { readonly asked: Question })[] = [];
  const request = async (asked: Question): Promise<string> => {
    const answer = Promise.withResolvers<string>();
    sent.push({ asked, ...answer });
    return answer.promise;
  };
  const view = renderHook(({ asked }: { readonly asked: Question | null }) => useAnswer(asked, request), {
    initialProps: { asked: first },
  });
  return {
    sent,
    ask: (asked: Question | null) => view.rerender({ asked }),
    settle: async (index: number, how: (ask: PromiseWithResolvers<string>) => void) =>
      act(async () => {
        how(sent[index]!);
        await Promise.resolve();
      }),
    shown: () => view.result.current,
  };
}

const NOTHING = { answer: null, error: null };

test('an outcome shows only while its question has the same contents, and equal contents ask once', async () => {
  const hook = asking({ text: 'first' });
  await hook.settle(0, (ask) => ask.resolve('one'));
  expect(hook.shown()).toEqual({ answer: 'one', error: null });
  hook.ask({ text: 'first' });
  expect(hook.sent).toHaveLength(1);
  expect(hook.shown()).toEqual({ answer: 'one', error: null });
  hook.ask({ text: 'second' });
  expect(hook.sent.map((ask) => ask.asked.text)).toEqual(['first', 'second']);
  expect(hook.shown()).toEqual(NOTHING);
  hook.ask({ text: 'third' });
  await hook.settle(1, (ask) => ask.resolve('two'));
  expect(hook.shown()).toEqual(NOTHING);
  hook.ask(null);
  await hook.settle(2, (ask) => ask.resolve('three'));
  expect(hook.shown()).toEqual(NOTHING);
  expect(hook.sent).toHaveLength(3);
});

test('a failed ask shows and logs why, until the next question', async () => {
  const logged = console.error;
  const errors: unknown[] = [];
  console.error = (error: unknown) => {
    errors.push(error);
  };
  try {
    const hook = asking({ text: 'first' });
    await hook.settle(0, (ask) => ask.reject('That screenshot is gone.'));
    expect(hook.shown()).toEqual({ answer: null, error: 'That screenshot is gone.' });
    expect(errors).toEqual(['That screenshot is gone.']);
    hook.ask({ text: 'second' });
    expect(hook.shown()).toEqual(NOTHING);
  } finally {
    console.error = logged;
  }
});
