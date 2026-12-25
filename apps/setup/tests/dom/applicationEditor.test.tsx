import { expect, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { render, screen, waitFor } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import { type Resumed, keep } from '../../src/lib/drafts.ts';
import { startAppSetup } from '../../src/lib/matching.ts';
import { DEFAULT_SETTINGS, type WindowChoice, type WindowScore } from '../../src/lib/bindings.ts';
import { SettingsContext } from '../../src/lib/settings.ts';
import { ApplicationEditor } from '../../src/pages/ApplicationEditor.tsx';
import { player } from './player.ts';

/** A draft of changes to Player. */
const changes: Resumed = {
  id: 'changes',
  def: {
    kind: 'application',
    app: null,
    changes: 'player',
    name: 'Player',
    missing: [],
    pictures: [],
    state: keep('application', startAppSetup(player().file, null)),
  },
};

test('a failed save says why until something changes, and never hides why its draft failed', async () => {
  mockIPC(async (command) => {
    switch (command) {
      case 'list_windows':
        return { windows: [], antiCheat: [] };
      case 'save_app':
        return Promise.reject('The application cannot be saved.');
      case 'save_draft':
        return Promise.reject('The draft cannot be saved.');
      case 'delete_draft':
        return Promise.reject('The draft cannot be deleted.');
      default:
        return [];
    }
  });
  const user = userEvent.setup();
  render(
    <ApplicationEditor
      existing={player()}
      draft={changes}
      trail={[]}
      onCancel={() => undefined}
      onSaved={() => undefined}
      onDrafted={() => undefined}
      onHeld={() => undefined}
      onDraft={() => undefined}
    />,
  );

  const save = screen.getByRole('button', { name: 'Save application' });
  await user.click(save);
  expect((await screen.findByRole('alert')).textContent).toBe('The application cannot be saved.');
  await user.type(screen.getByLabelText('Name'), ' 2');
  expect(screen.queryByRole('alert')).toBeNull();

  await user.click(save);
  expect((await screen.findByRole('alert')).textContent).toBe('The application cannot be saved.');
  await user.click(screen.getByRole('button', { name: 'Save as draft' }));
  await waitFor(() => {
    expect(screen.getByRole('alert').textContent).toBe('The draft cannot be saved.');
  });

  await user.click(save);
  expect((await screen.findByRole('alert')).textContent).toBe('The application cannot be saved.');
  await user.click(screen.getByRole('button', { name: 'Delete draft' }));
  await user.click(screen.getByRole('button', { name: 'Delete draft' }));
  await waitFor(() => {
    expect(screen.getByRole('alert').textContent).toBe('The draft cannot be deleted.');
  });
});

test('the windows the match takes are marked and counted, and debug details add how each compares', async () => {
  const open = (handle: number, title: string): WindowChoice => ({
    handle,
    title,
    class: 'Window',
    executable: 'Player.exe',
    width: 640,
    height: 480,
  });
  const scores: readonly WindowScore[] = [
    {
      handle: 7,
      title: true,
      class: true,
      executable: true,
      fit: { handle: 7, fallback: false, best: true, tied: true },
    },
    { handle: 8, title: false, class: true, executable: true, fit: null },
  ];
  mockIPC((command) => {
    switch (command) {
      case 'list_windows':
        return { windows: [open(7, 'Now playing'), open(8, 'Playlist')], antiCheat: [] };
      case 'window_scores':
        return scores;
      default:
        return [];
    }
  });
  const editor = (showDebug: boolean) => (
    <SettingsContext value={{ settings: { ...DEFAULT_SETTINGS, showDebug }, change: () => Promise.resolve(null) }}>
      <ApplicationEditor
        existing={player()}
        draft={null}
        trail={[]}
        onCancel={() => undefined}
        onSaved={() => undefined}
        onDrafted={() => undefined}
        onHeld={() => undefined}
        onDraft={() => undefined}
      />
    </SettingsContext>
  );
  const page = render(editor(false));
  expect(await screen.findByText('1 open window qualifies.')).not.toBeNull();
  expect(screen.getByRole('button', { name: /Now playing/u }).textContent).toContain('best match');
  expect(screen.getByRole('button', { name: /Playlist/u }).textContent).not.toContain('match');
  expect(screen.queryByText(/^Title /u)).toBeNull();

  page.rerender(editor(true));
  expect(screen.getByText('Title matches, class matches, executable matches.')).not.toBeNull();
  expect(screen.getByText(/^Title differs, class matches, executable matches\. Not taken: /u)).not.toBeNull();
});
