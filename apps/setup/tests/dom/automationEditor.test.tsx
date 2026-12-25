import { expect, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { render, screen, waitFor } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { AutomationDef } from '../../src/lib/bindings.ts';
import { AutomationEditor } from '../../src/pages/AutomationEditor.tsx';
import { player } from './player.ts';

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
      apps={[player()]}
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
