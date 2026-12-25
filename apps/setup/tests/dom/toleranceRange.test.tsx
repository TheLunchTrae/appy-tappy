import { afterEach, expect, test } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';

import { LIMITS } from '../../src/lib/bindings.ts';
import { ToleranceRange } from '../../src/components/Fields.tsx';

afterEach(cleanup);

test('a tolerance is set with the slider or typed in, kept within its limits', () => {
  const set: number[] = [];
  render(<ToleranceRange id="match" label="Color match" value={24} onChange={(value) => set.push(value)} />);
  const typed = screen.getByRole('spinbutton', { name: 'Color match, typed' });
  fireEvent.change(screen.getByRole('slider'), { target: { value: '30' } });
  fireEvent.change(typed, { target: { value: '7' } });
  fireEvent.change(typed, { target: { value: '9000' } });
  fireEvent.change(typed, { target: { value: '-4' } });
  fireEvent.change(typed, { target: { value: '' } });
  expect(set).toEqual([30, 7, LIMITS.maxTolerance, 0]);
});
