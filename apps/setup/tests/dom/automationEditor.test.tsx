import { afterEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { AppSummary, AutomationDef } from '../../src/lib/bindings.ts';
import { AutomationEditor } from '../../src/pages/AutomationEditor.tsx';

afterEach(async () => {
  await act(async () => {
    cleanup();
  });
  clearMocks();
});

const player: AppSummary = {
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
    values: [
      {
        id: 'icon',
        name: 'Playback icon',
        origin: { kind: 'byHand' },
        screen: {
          windowSize: { width: 640, height: 480 },
          region: { x: 4, y: 5, width: 10, height: 10 },
          check: { kind: 'color', color: { red: 255, green: 255, blue: 255 }, tolerance: 10 },
          fixes: [],
        },
      },
    ],
  },
};

const pause: AutomationDef = {
  id: 'pause',
  name: 'Pause music',
  enabled: true,
  when: { app: 'player', value: 'icon', is: 'equals', target: true },
  actions: [{ kind: 'media', command: 'pause', app: null }],
  undo: [],
  cooldownMs: 0,
  releaseMs: 1000,
};

test('why a draft was not saved shows in place of why the automation was not', async () => {
  mockIPC(async (command) => {
    switch (command) {
      case 'list_windows':
        return { windows: [], antiCheat: [] };
      case 'save_automation':
        return Promise.reject('The automation cannot be saved.');
      case 'save_draft':
        return Promise.reject('The draft cannot be saved.');
      default:
        return null;
    }
  });
  const user = userEvent.setup();
  render(
    <AutomationEditor
      apps={[player]}
      listed={1}
      readError={null}
      runtime={null}
      flow={{ kind: 'automation', existing: pause, draft: null, app: null, handed: null, resumed: null }}
      continued={false}
      onCancel={() => undefined}
      onSaved={() => undefined}
      onDrafted={() => undefined}
      onAddApplication={() => undefined}
      onNewValue={() => undefined}
      onHeld={() => undefined}
      onDraft={() => undefined}
    />,
  );

  await user.type(screen.getByLabelText('Name'), ' 2');
  await user.click(screen.getByRole('button', { name: 'Save automation' }));
  expect(await screen.findByText('The automation cannot be saved.')).toBeDefined();
  await user.click(screen.getByRole('button', { name: 'Save as draft' }));
  await waitFor(() => {
    expect(screen.queryAllByText('The draft cannot be saved.')).toHaveLength(1);
  });
});
