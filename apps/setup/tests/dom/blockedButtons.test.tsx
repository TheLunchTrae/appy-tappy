import { expect, mock, test } from 'bun:test';
import { fireEvent, render, screen } from '@testing-library/react';

import { SavedStates } from '../../src/components/ValueEdit.tsx';
import type { ValueDef } from '../../src/lib/bindings.ts';
import { EMPTY_DRAFT } from '../../src/lib/check.ts';

test('Take the states again says why it waits and does nothing until it can', () => {
  const value: ValueDef = {
    id: 'icon',
    name: 'Playback icon',
    origin: { kind: 'byHand' },
    screen: {
      windowSize: { width: 640, height: 480 },
      region: { x: 4, y: 5, width: 10, height: 10 },
      check: { kind: 'state', tolerance: 10, states: [] },
      fixes: [],
    },
  };
  const onRetake = mock();
  const states = (retakeBlocked: string | null) => (
    <SavedStates
      value={value}
      draft={EMPTY_DRAFT}
      retakeBlocked={retakeBlocked}
      onDraft={() => undefined}
      onRetake={onRetake}
    />
  );
  const description = 'Select a screenshot that shows the first state.';
  const view = render(states(description));
  fireEvent.click(screen.getByRole('button', { name: 'Take the states again', description }));
  expect(onRetake).not.toHaveBeenCalled();

  view.rerender(states(null));
  fireEvent.click(screen.getByRole('button', { name: 'Take the states again' }));
  expect(onRetake).toHaveBeenCalledTimes(1);
});
