import { afterEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { AppSummary } from '../../src/lib/bindings.ts';
import { type Resumed, keep } from '../../src/lib/drafts.ts';
import { startAppSetup } from '../../src/lib/matching.ts';
import { ApplicationEditor } from '../../src/pages/ApplicationEditor.tsx';

const app: AppSummary = {
  id: 'player',
  error: null,
  running: null,
  windows: [],
  file: {
    format: 1,
    name: 'Player',
    window: {
      title: 'Player',
      class: 'Window',
      executable: 'Player.exe',
      mustMatch: { title: false, class: false },
      fallback: 'none',
    },
    sizeChanges: 'often',
    antiCheat: 'none',
    references: [],
    values: [],
  },
};

afterEach(async () => {
  await act(async () => {
    cleanup();
  });
  clearMocks();
});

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
    state: keep('application', startAppSetup(app.file, null)),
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
      existing={app}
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
