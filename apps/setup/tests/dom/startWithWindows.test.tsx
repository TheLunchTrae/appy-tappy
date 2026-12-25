import { afterEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import { SettingsPage } from '../../src/pages/SettingsPage.tsx';
import type { StartsWithWindows } from '../../src/lib/bindings.ts';

const windowsTurnedItOff = /Windows has turned startup off for AppyTappy/u;

afterEach(() => {
  cleanup();
  clearMocks();
});

/** Shows the page while Windows answers `state`, and gives the values the switch asked to set. */
function show(windows: { state: StartsWithWindows; turnedOff: boolean }): boolean[] {
  const changes: boolean[] = [];
  mockIPC((command, args) => {
    if (command === 'set_starts_with_windows' && args !== undefined && 'on' in args) {
      changes.push(args['on'] === true);
      windows.state = args['on'] !== true ? 'off' : windows.turnedOff ? 'turnedOffInWindows' : 'on';
      return windows.state;
    }
    return command === 'starts_with_windows' ? windows.state : undefined;
  });
  render(<SettingsPage problem={null} onImported={async () => {}} />);
  return changes;
}

function startSwitch(): HTMLElement {
  return screen.getByRole('switch', { name: 'Start AppyTappy when I sign in to Windows' });
}

async function reads(checked: boolean): Promise<void> {
  await waitFor(() => {
    expect(startSwitch().getAttribute('aria-disabled')).toBe('false');
    expect(startSwitch().getAttribute('aria-checked')).toBe(String(checked));
  });
}

test('the switch turns starting with Windows off and on', async () => {
  const user = userEvent.setup();
  const changes = show({ state: 'on', turnedOff: false });
  await reads(true);
  await user.click(startSwitch());
  await reads(false);
  await user.click(startSwitch());
  await reads(true);
  expect(changes).toEqual([false, true]);
  expect(screen.queryByText(windowsTurnedItOff)).toBeNull();
});

test('startup turned off in Windows shows as off until Windows turns it on', async () => {
  const user = userEvent.setup();
  const windows = { state: 'turnedOffInWindows' as StartsWithWindows, turnedOff: true };
  const changes = show(windows);
  await screen.findByText(windowsTurnedItOff);
  await reads(false);
  windows.state = 'on';
  await user.click(startSwitch());
  await reads(true);
  expect(changes).toEqual([]);
  expect(screen.queryByText(windowsTurnedItOff)).toBeNull();
});

test('turning startup on while Windows has it off says so', async () => {
  const user = userEvent.setup();
  show({ state: 'off', turnedOff: true });
  await reads(false);
  await user.click(startSwitch());
  await screen.findByText(windowsTurnedItOff);
  await reads(false);
});
