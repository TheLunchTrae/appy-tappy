import { afterEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, render, screen } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { DebugOverview } from '../../src/lib/bindings.ts';
import { DebugPage } from '../../src/pages/DebugPage.tsx';

afterEach(async () => {
  await act(async () => {
    cleanup();
  });
  clearMocks();
});

const NO_TRACE: DebugOverview = { runtime: true, trace: null, traceProblem: null };

test('a logs folder that cannot be opened says why until it opens', async () => {
  let refused = true;
  mockIPC(async (command) => {
    if (command === 'open_logs_folder' && refused) {
      return Promise.reject('The logs folder cannot be opened.');
    }
    return command === 'debug_overview' ? NO_TRACE : '';
  });
  const user = userEvent.setup();
  render(<DebugPage />);
  const open = screen.getByRole('button', { name: 'Open logs folder' });

  await user.click(open);
  // The overview is read again, and works.
  await user.click(screen.getByRole('tab', { name: 'Logs' }));
  await user.click(screen.getByRole('tab', { name: 'Overview' }));
  await screen.findByText('Running');
  expect(screen.getByRole('alert').textContent).toBe('The logs folder cannot be opened.');

  refused = false;
  await user.click(open);
  expect(screen.queryByRole('alert')).toBeNull();
});
