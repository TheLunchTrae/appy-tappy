import { expect, jest, test } from 'bun:test';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import { App } from '../../src/App.tsx';
import { type AutomationSummary, DEFAULT_SETTINGS } from '../../src/lib/bindings.ts';
import { PAUSE, player } from './player.ts';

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

test('lists read before a change never replace the lists read after it', async () => {
  jest.useFakeTimers();
  try {
    const copy: AutomationSummary = {
      ...PAUSE,
      automation: { ...PAUSE.automation, id: 'copy', name: 'Pause music 2' },
    };
    const slow = Promise.withResolvers<readonly AutomationSummary[]>();
    let reads = 0;
    mockApp({
      list_apps: () => [player()],
      list_automations: () => {
        reads += 1;
        if (reads === 2) {
          return slow.promise;
        }
        return reads === 1 ? [PAUSE] : [PAUSE, copy];
      },
    });
    render(<App />);
    await act(async () => {});
    // The next timed read starts and stays unanswered while a copy is made and read.
    await act(async () => {
      jest.advanceTimersByTime(3000);
    });
    expect(reads).toBe(2);
    fireEvent.click(screen.getByRole('button', { name: 'Duplicate Pause music' }));
    await act(async () => {});
    expect(screen.getAllByRole('button', { name: 'Duplicate Pause music 2' })).toHaveLength(1);
    await act(async () => {
      slow.resolve([PAUSE]);
      await slow.promise;
    });
    expect(screen.getAllByRole('button', { name: 'Duplicate Pause music 2' })).toHaveLength(1);
  } finally {
    jest.useRealTimers();
  }
});

test('the background part is said not to run only once that is known', async () => {
  const warning = /background part isn.t running/u;
  let runs: boolean | null = null;
  mockApp({ list_automations: () => [PAUSE], runtime_runs: () => runs });
  const first = render(<App />);
  await screen.findAllByText('Pause music');
  expect(screen.queryByText(warning)).toBeNull();
  first.unmount();
  runs = false;
  render(<App />);
  expect(await screen.findByText(warning)).not.toBeNull();
});
