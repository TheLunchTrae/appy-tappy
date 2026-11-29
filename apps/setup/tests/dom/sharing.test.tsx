import { afterEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';

import type { AppFile, AppSummary, SharedView } from '../../src/lib/bindings.ts';
import { ImportShared } from '../../src/components/ImportShared.tsx';
import { ValuesPage } from '../../src/pages/ValuesPage.tsx';

const file: AppFile = {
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
};
const app: AppSummary = { id: 'player', error: null, running: null, windows: [], file };

afterEach(async () => {
  await act(async () => {
    cleanup();
  });
  clearMocks();
});

test("a value's Export opens the dialog for that value", async () => {
  mockIPC(() => undefined);
  render(
    <ValuesPage
      apps={[app]}
      automations={[]}
      loadError={null}
      drafts={[]}
      onChanged={async () => {}}
      onNew={() => undefined}
      onChange={() => undefined}
      onFinish={() => undefined}
      onDeleteDraft={async () => {}}
    />,
  );
  fireEvent.click(screen.getByRole('button', { name: 'Export Playback icon' }));
  expect(await screen.findByRole('heading', { name: 'Export Playback icon' })).toBeTruthy();
});

test('an import starts on the saved application for the same program, and a new one asks for a name', async () => {
  const view: SharedView = { apps: [{ file, name: 'Player 2', matches: [{ id: 'player', name: 'Player' }] }] };
  let imports = 0;
  mockIPC((called) => {
    if (called === 'read_shared') {
      return view;
    }
    if (called === 'import_shared') {
      imports += 1;
      return ['player'];
    }
    return undefined;
  });
  let imported = 0;
  render(
    <ImportShared
      onImported={async () => {
        imported += 1;
      }}
    />,
  );
  const picked = new File([Uint8Array.of(80, 75)], 'friend.zip', { type: 'application/zip' });
  await act(async () => {
    fireEvent.change(screen.getByLabelText('File to import'), { target: { files: [picked] } });
    await Promise.resolve();
  });
  const into = await screen.findByLabelText('Add to');
  expect((into as HTMLSelectElement).value).toBe('player');
  expect(screen.queryByLabelText('Name')).toBeNull();
  fireEvent.change(into, { target: { value: '' } });
  expect((screen.getByLabelText('Name') as HTMLInputElement).value).toBe('Player 2');
  fireEvent.change(into, { target: { value: 'player' } });
  await act(async () => {
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Import' }));
    await Promise.resolve();
  });
  // The mock sees no headers, so importSpec's own test checks what the choices send.
  expect(imports).toBe(1);
  expect(imported).toBe(1);
});
