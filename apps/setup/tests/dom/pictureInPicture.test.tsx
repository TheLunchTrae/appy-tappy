import { afterEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { AppSummary, OverlayDef } from '../../src/lib/bindings.ts';
import { ApplicationsPage } from '../../src/pages/ApplicationsPage.tsx';

/** A saved application whose picture-in-picture setting is `overlay`. */
function player(overlay?: OverlayDef): AppSummary {
  return {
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
      ...(overlay === undefined ? {} : { overlay }),
    },
  };
}

afterEach(() => {
  cleanup();
  clearMocks();
});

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
  const page = (app: AppSummary) => (
    <ApplicationsPage
      apps={[app]}
      loadError={null}
      onChanged={async () => {}}
      onAdd={() => undefined}
      onEdit={() => undefined}
      drafts={[]}
      onFinish={() => undefined}
      onDeleteDraft={async () => {}}
    />
  );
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
  rerender(page(player({ enabled: true })));
  expect(button.getAttribute('aria-pressed')).toBe('true');
  answer = Promise.withResolvers<null>();
  await userEvent.click(button);
  await waitFor(() => {
    expect(saving).toEqual([
      { application: 'player', enabled: true },
      { application: 'player', enabled: false },
    ]);
  });
  await act(async () => {
    answer.resolve(null);
    await answer.promise;
  });
});
