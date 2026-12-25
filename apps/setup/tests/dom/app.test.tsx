import { afterEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { act, cleanup, render, screen } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import { App } from '../../src/App.tsx';
import { DEFAULT_SETTINGS } from '../../src/lib/bindings.ts';

afterEach(async () => {
  await act(async () => {
    cleanup();
  });
  clearMocks();
});

test('every page that lists drafts says why they cannot be listed', async () => {
  mockWindows('main');
  mockIPC(async (command) => {
    switch (command) {
      case 'load_settings':
        return { settings: DEFAULT_SETTINGS, problem: null };
      case 'list_drafts':
        return Promise.reject('Access is denied.');
      case 'list_apps':
      case 'list_automations':
        return [];
      default:
        return undefined;
    }
  });
  const user = userEvent.setup();
  render(<App />);

  const why = 'Your drafts cannot be listed: Access is denied.';
  expect(await screen.findByText(why)).not.toBeNull();
  // The saved lists were read, so a new automation can still be made.
  expect(screen.getAllByRole('button', { name: 'New automation' })[0]?.hasAttribute('disabled')).toBe(false);
  for (const page of ['Applications', 'Values', 'References']) {
    await user.click(screen.getByRole('button', { name: new RegExp(`^${page}`, 'u') }));
    expect(screen.getByRole('heading', { name: page, level: 1 })).not.toBeNull();
    expect(screen.getByText(why)).not.toBeNull();
  }
});
