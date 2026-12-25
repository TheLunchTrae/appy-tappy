import { afterEach, expect, jest, test } from 'bun:test';
import { act, cleanup, renderHook } from '@testing-library/react';

import { useNowUntil } from '../../src/components/RuntimeTrace.tsx';

afterEach(() => {
  cleanup();
  jest.useRealTimers();
});

const MINUTE_MS = 60_000;

test('a trace turned on long after the page opened shows as stopped at its end', () => {
  jest.useFakeTimers();
  const { result, rerender } = renderHook(({ until }: { until: number | null }) => useNowUntil(until), {
    initialProps: { until: null as number | null },
  });
  const pass = (ms: number): void => {
    act(() => {
      jest.advanceTimersByTime(ms);
    });
  };
  pass(30 * MINUTE_MS);
  const until = Date.now() + 10 * MINUTE_MS;
  rerender({ until });
  pass(9 * MINUTE_MS);
  expect(result.current).toBeLessThan(until);
  pass(MINUTE_MS + 100);
  expect(result.current).toBeGreaterThan(until);
});
