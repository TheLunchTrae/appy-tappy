import { expect, test } from 'bun:test';
import type { ReactElement } from 'react';
import { mockIPC } from '@tauri-apps/api/mocks';
import { act, fireEvent, render, screen } from '@testing-library/react';

import { AutomationsPage } from '../../src/pages/AutomationsPage.tsx';
import { ValuesPage } from '../../src/pages/ValuesPage.tsx';
import { PAGE } from './player.ts';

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
    (onChanged) => <ValuesPage {...PAGE} automations={[]} onChanged={onChanged} />,
  ],
  [
    'automation',
    'duplicate_automation',
    { id: 'pause' },
    (onChanged) => <AutomationsPage {...PAGE} onChanged={onChanged} />,
  ],
];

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
