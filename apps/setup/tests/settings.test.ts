import { describe, expect, test } from 'bun:test';

import { DEFAULT_SETTINGS } from '../src/lib/bindings.ts';
import { readWhole, traceEnd, traceRecords, withCategory, withWait } from '../src/lib/settings.ts';

describe('withWait', () => {
  const interval = { fastestMs: 16, slowestMs: 500 };

  test('sets one wait', () => {
    expect(withWait(interval, 'fastestMs', 40)).toEqual({ interval: { fastestMs: 40, slowestMs: 500 } });
    expect(withWait(interval, 'slowestMs', 16)).toEqual({ interval: { fastestMs: 16, slowestMs: 16 } });
  });

  test('keeps the fastest read no slower than the slowest', () => {
    const problem = { problem: 'The fastest read cannot wait longer than the slowest.' };
    expect(withWait(interval, 'fastestMs', 501)).toEqual(problem);
    expect(withWait(interval, 'slowestMs', 15)).toEqual(problem);
  });
});

describe('readWhole', () => {
  test('takes a whole number in range', () => {
    expect(readWhole(' 5 ', 1, 100)).toBe(5);
    expect(readWhole('1', 1, 100)).toBe(1);
    expect(readWhole('100', 1, 100)).toBe(100);
    for (const text of ['0', '101', '2.5', '', 'five']) {
      expect(readWhole(text, 1, 100)).toBeNull();
    }
  });
});

describe('the runtime trace', () => {
  const now = 1_762_612_800_000;
  const on = { ...DEFAULT_SETTINGS.trace, on: true };

  test('ends after the length picked, or never', () => {
    expect(traceEnd(10, now)).toBe(now + 600_000);
    expect(traceEnd(60, now)).toBe(now + 3_600_000);
    expect(traceEnd('off', now)).toBeNull();
  });

  test('records while on and before its end time', () => {
    expect(traceRecords(DEFAULT_SETTINGS.trace, now)).toBe(false);
    expect(traceRecords({ ...on, until: null }, now)).toBe(true);
    expect(traceRecords({ ...on, until: now + 1 }, now)).toBe(true);
    expect(traceRecords({ ...on, until: now }, now)).toBe(false);
  });

  test('keeps its categories in the page order', () => {
    expect(withCategory(on, 'readings', true).record).toEqual(['readings', 'changes', 'rules', 'actions', 'lifecycle']);
    expect(withCategory(on, 'rules', false).record).toEqual(['changes', 'actions', 'lifecycle']);
    expect(withCategory(on, 'rules', true).record).toEqual(on.record);
  });
});
