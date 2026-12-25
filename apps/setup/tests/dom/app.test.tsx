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

/** What the commands App calls answer, with `answers` in place of the usual ones. */
function mockApp(answers: Readonly<Record<string, () => unknown>>): void {
  mockWindows('main');
  mockIPC(async (command) => {
    const answer = answers[command];
    if (answer !== undefined) {
      return answer();
    }
    switch (command) {
      case 'load_settings':
        return { settings: DEFAULT_SETTINGS, problem: null };
      case 'list_apps':
      case 'list_automations':
      case 'list_drafts':
        return [];
      default:
        return undefined;
    }
  });
}

test('every page that lists drafts says why they cannot be listed', async () => {
  mockApp({ list_drafts: async () => Promise.reject('Access is denied.') });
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

test('no draft is said to have lost its application while the applications cannot be listed', async () => {
  const state = { format: 0, kind: 'reference', state: {} };
  const def = {
    kind: 'reference',
    app: 'player',
    changes: null,
    name: 'Percent font',
    missing: [],
    pictures: [],
    state,
  };
  mockApp({
    list_apps: async () => Promise.reject('Access is denied.'),
    list_drafts: () => [{ id: 'draft', draft: def, problem: null, screenshots: 0 }],
  });
  const user = userEvent.setup();
  render(<App />);

  await screen.findByText('Access is denied.');
  for (const page of ['Values', 'References']) {
    await user.click(screen.getByRole('button', { name: new RegExp(`^${page}`, 'u') }));
    expect(screen.getByText('Access is denied.')).not.toBeNull();
    expect(screen.queryByText(/no longer saved/u)).toBeNull();
  }
});
