import { afterEach, expect, jest, test } from 'bun:test';
import { useState } from 'react';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, renderHook } from '@testing-library/react';

import type { SelectStep } from '../../src/lib/bindings.ts';
import { type Draft, EMPTY_DRAFT } from '../../src/lib/check.ts';
import type { Rect } from '../../src/lib/region.ts';
import { useStateSelections } from '../../src/lib/useStateSelections.ts';

afterEach(() => {
  cleanup();
  clearMocks();
  jest.useRealTimers();
});

const snap = (region: Rect): SelectStep => ({ kind: 'snap', region, combine: 'replace' });

/** Selects exactly the box a step asks for. */
function selectsTheBox(): void {
  jest.useFakeTimers();
  mockIPC((command, args) => {
    const { selection } = args as { selection: { steps: readonly { region: Rect }[] } };
    return command === 'select' ? { region: selection.steps.at(-1)?.region, spans: [] } : null;
  });
}

function capture(start: Partial<Draft>) {
  return renderHook(() => {
    const [draft, setDraft] = useState<Draft>({ ...EMPTY_DRAFT, kind: 'state', ...start });
    return { draft, setDraft, selection: useStateSelections(draft, setDraft, 0) };
  }).result;
}

/** Waits out the delay before a selection is made, and its answer. */
async function answered(): Promise<void> {
  await act(async () => {
    jest.advanceTimersByTime(100);
  });
  await act(async () => {});
}

test('finishing a draft keeps the region changed by hand after its selection', async () => {
  selectsTheBox();
  const byHand = { x: 10, y: 10, width: 50, height: 40 };
  const button = { x: 20, y: 20, width: 8, height: 6 };
  const shown = capture({
    region: byHand,
    drawnOn: 0,
    states: [{ name: 'State 1', screenshot: 0, steps: [snap(button)] }],
  });
  await answered();
  expect(shown.current.selection.selections.size).toBe(1);
  expect(shown.current.draft.region).toEqual(byHand);
  // A new selection still moves it.
  const other = { x: 100, y: 90, width: 12, height: 9 };
  act(() => {
    shown.current.selection.addStep(snap(other));
  });
  await answered();
  expect(shown.current.draft.region).toEqual(other);
});
