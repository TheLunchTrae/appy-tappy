import { expect, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { renderHook, waitFor } from '@testing-library/react';

import { type Draft, EMPTY_DRAFT } from '../../src/lib/check.ts';
import { useBarSetup } from '../../src/lib/useBarSetup.ts';

const bar: Draft = {
  ...EMPTY_DRAFT,
  kind: 'barFill',
  region: { x: 0, y: 0, width: 30, height: 4 },
  drawnOn: 0,
  filled: { red: 40, green: 210, blue: 60 },
  empty: { red: 55, green: 55, blue: 70 },
};

test('a new screenshot measures the colors again, so its reading shows with the others', async () => {
  let taken = [0];
  mockIPC((command) =>
    command === 'measure_bar' ? { readings: taken.map((screenshot) => ({ screenshot, fill: 50 })), leftOut: 0 } : null,
  );
  const { result, rerender } = renderHook(({ shots }) => useBarSetup(bar, () => undefined, shots, true), {
    initialProps: { shots: [0] },
  });
  await waitFor(() => expect(result.current.readings).toHaveLength(1));

  taken = [0, 1];
  rerender({ shots: [0, 1] });
  expect(result.current.readings).toBeNull();
  await waitFor(() => expect(result.current.readings).toHaveLength(2));
});
