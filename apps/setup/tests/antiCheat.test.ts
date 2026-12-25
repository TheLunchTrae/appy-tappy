import { describe, expect, test } from 'bun:test';

import { pickAntiCheat, resumedPick, runningToWarn, shownAntiCheat } from '../src/lib/antiCheat.ts';

describe('the application editor asks about anti-cheat too', () => {
  test('a new application shows not set until a class is picked over it', () => {
    expect(shownAntiCheat(null, null)).toBe('unknown');
    expect(pickAntiCheat('unknown', null)).toBeNull();
    const pick = pickAntiCheat('none', null);
    expect(pick).toEqual({ from: 'unknown', to: 'none' });
    expect(shownAntiCheat(pick, null)).toBe('none');
  });

  test('a saved application shows its class, and picking that class again picks nothing', () => {
    expect(shownAntiCheat(null, 'kernelLevel')).toBe('kernelLevel');
    expect(pickAntiCheat('kernelLevel', 'kernelLevel')).toBeNull();
    expect(pickAntiCheat('none', 'kernelLevel')).toEqual({ from: 'kernelLevel', to: 'none' });
  });

  test("a draft's pick stays only while the class it was picked over is saved", () => {
    const pick = { from: 'unknown', to: 'none' } as const;
    expect(resumedPick(pick, null)).toEqual(pick);
    expect(resumedPick(pick, 'unknown')).toEqual(pick);
    expect(resumedPick(pick, 'kernelLevel')).toBeNull();
    expect(resumedPick(pick, 'none')).toBeNull();
    expect(resumedPick(null, 'none')).toBeNull();
  });
});

test('running anti-cheat is warned of only while the application has no setting', () => {
  expect(runningToWarn(['Vanguard'], 'unknown')).toEqual(['Vanguard']);
  for (const setting of ['none', 'userMode', 'kernelLevel', null] as const) {
    expect(runningToWarn(['Vanguard'], setting)).toEqual([]);
  }
});
