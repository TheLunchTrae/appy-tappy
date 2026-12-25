import { expect, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { act, render, screen, waitFor } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { AppSummary } from '../../src/lib/bindings.ts';
import { ApplicationsPage } from '../../src/pages/ApplicationsPage.tsx';
import { PAGE, player } from './player.ts';

test('the picture-in-picture button turns the panel on and off and keeps its label while it saves', async () => {
  const saving: { application: string; enabled: boolean }[] = [];
  let answer = Promise.withResolvers<null>();
  mockIPC((command, args) => {
    if (command === 'set_overlay') {
      const { application, enabled } = args as { application: string; enabled: boolean };
      saving.push({ application, enabled });
      return answer.promise;
    }
    return null;
  });
  const page = (app: AppSummary) => <ApplicationsPage {...PAGE} apps={[app]} />;
  const { rerender } = render(page(player()));
  const button = screen.getByRole('button', { name: 'Show picture in picture for Player' });
  expect(button.getAttribute('aria-pressed')).toBe('false');

  await userEvent.click(button);
  await waitFor(() => {
    expect(saving).toEqual([{ application: 'player', enabled: true }]);
  });
  expect(button.textContent).toBe('Show picture in picture');
  expect(button.getAttribute('aria-busy')).toBe('true');
  expect((button as HTMLButtonElement).disabled).toBe(true);
  await act(async () => {
    answer.resolve(null);
    await answer.promise;
  });
  expect(button.getAttribute('aria-busy')).toBe('false');

  // Once the saved files say it shows, the button is pressed, and pressing it again turns the panel off.
  rerender(page(player({ overlay: { enabled: true } })));
  expect(button.getAttribute('aria-pressed')).toBe('true');
  answer = Promise.withResolvers<null>();
  await userEvent.click(button);
  await waitFor(() => {
    expect(saving).toEqual([
      { application: 'player', enabled: true },
      { application: 'player', enabled: false },
    ]);
  });
});
