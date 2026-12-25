import { expect, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { act, render, screen } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import { ApplicationsPage } from '../../src/pages/ApplicationsPage.tsx';
import { appFile, savedApp } from '../fixtures.ts';
import { PAGE } from './player.ts';

test("a saved anti-cheat answer closes its own question and leaves another application's open", async () => {
  mockIPC(() => null);
  const listed = Promise.withResolvers<void>();
  const user = userEvent.setup();
  render(
    <ApplicationsPage
      {...PAGE}
      apps={[
        savedApp('player', appFile('Player', { antiCheat: 'unknown' })),
        savedApp('editor', appFile('Editor', { antiCheat: 'unknown' })),
      ]}
      onChanged={async () => listed.promise}
    />,
  );
  const pickNone = async (name: string): Promise<void> =>
    user.selectOptions(screen.getByRole('combobox', { name: `${name}: anti-cheat` }), 'none');

  await pickNone('Player');
  await user.click(screen.getByRole('button', { name: 'Set to None' }));
  await pickNone('Editor');
  await act(async () => {
    listed.resolve();
    await listed.promise;
  });
  expect(screen.getByRole('alertdialog', { name: "Set Editor's anti-cheat to None?" })).not.toBeNull();
});
