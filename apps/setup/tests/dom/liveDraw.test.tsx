import { expect, test } from 'bun:test';
import { act, renderHook } from '@testing-library/react';

import { type Placed, useLiveDraw } from '../../src/lib/liveDraw.ts';
import type { Taken } from '../../src/lib/useScreenshots.ts';

const box = { rect: { x: 1, y: 2, width: 30, height: 10 }, at: { width: 800, height: 450 } };
const shot = { index: 4, size: { width: 1600, height: 900 } };
const NOTHING = { frozen: false, shot: null, box: null };

/** The hook, with the screenshots its presses take in the test's hands and what it placed. */
function drawing() {
  const taken: PromiseWithResolvers<Taken | null>[] = [];
  const placed: Placed[] = [];
  const { result } = renderHook(() =>
    useLiveDraw(
      async () => {
        const next = Promise.withResolvers<Taken | null>();
        taken.push(next);
        return next.promise;
      },
      (made) => placed.push(made),
    ),
  );
  return {
    taken,
    placed,
    live: () => result.current,
    does: async (step: () => void) =>
      act(async () => {
        step();
        await Promise.resolve();
      }),
  };
}

test('a box let go before its screenshot arrives stays outlined, and is placed once it does', async () => {
  const { taken, placed, live, does } = drawing();
  await does(() => live().press());
  expect(live().shown).toEqual({ frozen: true, shot: null, box: null });
  expect(live().isFrozen()).toBe(true);
  await does(() => {
    live().drew(box);
    live().release();
    // A drag or a second release after the pointer was let go changes nothing.
    live().drew({ ...box, rect: { ...box.rect, x: 99 } });
    live().release();
  });
  expect(live().shown).toEqual({ frozen: true, shot: null, box });
  expect(placed).toEqual([]);
  await does(() => taken[0]?.resolve(shot));
  expect(placed).toEqual([{ shot, box }]);
  expect(live().shown).toEqual(NOTHING);
  expect(live().isFrozen()).toBe(false);
});

test('a screenshot that arrives while the drag goes on shows until the pointer is let go', async () => {
  const { taken, placed, live, does } = drawing();
  await does(() => live().press());
  await does(() => taken[0]?.resolve(shot));
  expect(live().shown).toEqual({ frozen: true, shot, box: null });
  await does(() => {
    // A second press while one is under way takes no screenshot.
    live().press();
    live().drew(box);
  });
  expect(taken).toHaveLength(1);
  await does(() => live().release());
  expect(placed).toEqual([{ shot, box }]);
  expect(live().shown).toEqual(NOTHING);
});

test('a click places the screenshot alone, a failed one places none, and the next press starts afresh', async () => {
  const { taken, placed, live, does } = drawing();
  await does(() => {
    live().press();
    live().release();
  });
  await does(() => taken[0]?.resolve(shot));
  await does(() => live().press());
  expect(live().shown).toEqual({ frozen: true, shot: null, box: null });
  await does(() => taken[1]?.reject(new Error('The window closed.')));
  expect(live().shown).toEqual({ frozen: true, shot: null, box: null });
  await does(() => {
    live().drew(box);
    live().release();
  });
  expect(placed).toEqual([
    { shot, box: null },
    { shot: null, box },
  ]);
});
