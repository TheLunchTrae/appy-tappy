import { afterEach, expect, test } from 'bun:test';
import type { ReactElement } from 'react';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';

import type { AppSummary, AutomationSummary } from '../../src/lib/bindings.ts';
import { AutomationsPage } from '../../src/pages/AutomationsPage.tsx';
import { ValuesPage } from '../../src/pages/ValuesPage.tsx';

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
const automation: AutomationSummary = {
  automation: {
    id: 'pause',
    name: 'Pause music',
    enabled: true,
    when: { app: 'player', value: 'icon', is: 'equals', target: true },
    actions: [],
    undo: [],
    cooldownMs: 0,
    releaseMs: 1000,
  },
  problem: null,
};

const shared = {
  apps: [app],
  loadError: null,
  onNew: () => undefined,
  drafts: [],
  onFinish: () => undefined,
  onDeleteDraft: async () => {},
};
const PAGES: readonly (readonly [
  string,
  string,
  Record<string, string>,
  (onChanged: () => Promise<void>) => ReactElement,
])[] = [
  [
    'value',
    'duplicate_value',
    { application: 'player', value: 'icon' },
    (onChanged) => <ValuesPage {...shared} onChanged={onChanged} automations={[]} onChange={() => undefined} />,
  ],
  [
    'automation',
    'duplicate_automation',
    { id: 'pause' },
    (onChanged) => (
      <AutomationsPage
        {...shared}
        onChanged={onChanged}
        automations={[automation]}
        draftsError={null}
        runtime
        onEdit={() => undefined}
      />
    ),
  ],
];

afterEach(async () => {
  await act(async () => {
    cleanup();
  });
  clearMocks();
});

test.each(PAGES)('a saved %s is copied once while its copy is on its way', async (_kind, command, args, page) => {
  const pending = Promise.withResolvers<undefined>();
  const sent: unknown[] = [];
  mockIPC((called, payload) => {
    if (called === command) {
      sent.push(payload);
      return pending.promise;
    }
    return undefined;
  });
  let reads = 0;
  render(
    page(async () => {
      reads += 1;
    }),
  );

  const duplicate = screen.getByRole('button', { name: /^Duplicate/u });
  fireEvent.click(duplicate);
  fireEvent.click(duplicate);
  expect(sent).toEqual([args]);
  // The label stays as it is while the copy is on its way.
  expect(duplicate.textContent).toStartWith('Duplicate');
  expect(duplicate.getAttribute('aria-busy')).toBe('true');
  expect(reads).toBe(0);

  await act(async () => {
    pending.resolve(undefined);
    await pending.promise;
  });
  expect(reads).toBe(1);
  expect(duplicate.getAttribute('aria-busy')).toBe('false');
  await act(async () => {
    fireEvent.click(duplicate);
    await pending.promise;
  });
  expect(sent).toHaveLength(2);
});

test.each(PAGES)(
  'a %s is copied once while the delete question comes and goes',
  async (_kind, command, _args, page) => {
    const pending = Promise.withResolvers<undefined>();
    let copies = 0;
    mockIPC((called) => {
      if (called === command) {
        copies += 1;
        return pending.promise;
      }
      return undefined;
    });
    render(page(async () => {}));

    fireEvent.click(screen.getByRole('button', { name: /^Duplicate/u }));
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
    fireEvent.click(screen.getByRole('button', { name: 'Keep' }));
    const duplicate = screen.getByRole('button', { name: /^Duplicate/u });
    expect(duplicate.getAttribute('aria-busy')).toBe('true');
    fireEvent.click(duplicate);
    expect(copies).toBe(1);
    await act(async () => {
      pending.resolve(undefined);
      await pending.promise;
    });
  },
);

test.each(PAGES)('a %s that cannot be copied says why', async (_kind, command, _args, page) => {
  mockIPC((called) => {
    if (called === command) {
      throw 'That one is no longer saved.';
    }
    return undefined;
  });
  render(page(async () => {}));

  await act(async () => {
    fireEvent.click(screen.getByRole('button', { name: /^Duplicate/u }));
    await Promise.resolve();
  });
  expect((await screen.findByRole('alert')).textContent).toBe('That one is no longer saved.');
  expect(screen.getByRole('button', { name: /^Duplicate/u }).getAttribute('aria-busy')).toBe('false');
});
