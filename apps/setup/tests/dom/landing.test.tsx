import { expect, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { act, render, screen } from '@testing-library/react';

import { Picker } from '../../src/components/Picker.tsx';
import { EMPTY_DRAFT } from '../../src/lib/automation.ts';
import type { AppSummary } from '../../src/lib/bindings.ts';
import { AutomationEditor } from '../../src/pages/AutomationEditor.tsx';
import { player } from './player.ts';

const nothing = (): void => undefined;
const watchesIcon = { ...EMPTY_DRAFT, source: { app: 'player', value: 'icon' } };
const other: AppSummary = { ...player(), id: 'other' };

function hasFocus(role: string, name: string | RegExp): boolean {
  return screen.getByRole(role, { name }) === document.activeElement;
}

test.each([
  ['no application is saved', [], EMPTY_DRAFT, 'button', 'Add application'],
  ['several applications are saved', [player(), other], EMPTY_DRAFT, 'combobox', 'Application'],
  ['the application has no value', [player({ values: [] })], EMPTY_DRAFT, 'button', 'New value'],
  ['the application has values', [player()], EMPTY_DRAFT, 'combobox', 'Value'],
  ['the value is picked', [player()], watchesIcon, 'combobox', 'Comparison'],
] as const)(
  "back in the automation editor, the focus is on the next step's control while %s",
  async (_when, apps, draft, role, name) => {
    mockIPC((command) => (command === 'list_windows' ? { windows: [], antiCheat: [] } : null));
    render(
      <AutomationEditor
        apps={apps}
        listed={1}
        readError={null}
        runtime
        flow={{ kind: 'automation', existing: null, draft, app: null, handed: null, resumed: null }}
        continued
        onCancel={nothing}
        onSaved={nothing}
        onDrafted={nothing}
        onAddApplication={nothing}
        onNewValue={nothing}
        onHeld={nothing}
        onDraft={nothing}
      />,
    );
    await act(async () => {});
    expect(hasFocus(role, name)).toBe(true);
  },
);

test.each([
  [
    'adding an application',
    async () => Promise.resolve({ open: { windows: [], antiCheat: [] }, apps: [] }),
    /^Add application/u,
  ],
  ['Refresh once the look failed', async () => Promise.reject('Access is denied.'), 'Refresh'],
] as const)('back in the picker, the focus is on %s', async (_what, look, name) => {
  mockIPC(async () => look());
  render(
    <Picker
      heading="New reference"
      trail={['References']}
      continued
      onCancel={nothing}
      onChoose={nothing}
      onAddApplication={nothing}
    />,
  );
  await act(async () => {});
  expect(hasFocus('button', name)).toBe(true);
});
