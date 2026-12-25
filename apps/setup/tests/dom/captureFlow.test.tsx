import { afterEach, beforeEach, expect, jest, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { act, fireEvent, render, screen } from '@testing-library/react';

import type { ValueFlow } from '../../src/lib/flow.ts';
import { CaptureFlow } from '../../src/pages/CaptureFlow.tsx';
import { appFile, savedApp } from '../fixtures.ts';

const window = { handle: 7, title: 'Player', class: 'Window', executable: 'Player.exe', width: 640, height: 480 };

/** A new value that finishes a draft with one screenshot. */
const flow: ValueFlow = {
  kind: 'value',
  changing: null,
  app: null,
  opener: null,
  resumed: {
    id: 'd1',
    def: { kind: 'value', app: 'player', changes: null, name: '', missing: [], pictures: [], state: null },
  },
};

const nothing = (): void => undefined;

beforeEach(() => {
  jest.useFakeTimers();
  Object.assign(globalThis, {
    devicePixelRatio: 1,
    ResizeObserver: class {
      observe(): void {}
      disconnect(): void {}
    },
  });
});

afterEach(() => {
  jest.useRealTimers();
});

async function pass(ms: number): Promise<void> {
  await act(async () => {
    jest.advanceTimersByTime(ms);
  });
  await act(async () => {});
}

test("a draft's screenshots are asked for once, so what is typed since stays when its window closes and opens", async () => {
  let open = true;
  let ended = false;
  let restores = 0;
  mockIPC((command) => {
    switch (command) {
      case 'list_app_windows':
        return {
          open: { windows: open ? [window] : [], antiCheat: [] },
          apps: [savedApp('player', appFile('Player'), open ? [window.handle] : [])],
        };
      case 'pick_window':
        ended = false;
        return 1;
      case 'capture_ended':
        return ended;
      case 'restore_draft_screenshots':
        restores += 1;
        return [{ index: 0, recorded: false }];
      case 'preview':
      case 'screenshot':
        return new ArrayBuffer(0);
      default:
        return null;
    }
  });
  render(
    <CaptureFlow
      flow={flow}
      trail={['Values']}
      continued={false}
      onCancel={nothing}
      onSaved={nothing}
      onDrafted={nothing}
      onMakeReference={null}
      onAddApplication={nothing}
      onEditApplication={nothing}
      draftedApps={new Set()}
      onHeld={nothing}
      onDraft={nothing}
    />,
  );
  await pass(0);
  fireEvent.change(screen.getByRole('textbox', { name: 'Value name' }), { target: { value: 'Volume' } });
  fireEvent.click(screen.getByRole('button', { name: 'Next: characters' }));
  fireEvent.click(screen.getByRole('button', { name: /1 · Draft$/u }));

  ended = true;
  open = false;
  await pass(1000);
  // The panel shows in place of the screenshot, so the way back to the window is in view.
  expect(screen.getByRole('heading', { name: "Player isn't open" })).toBeDefined();

  open = true;
  await pass(2000);
  expect(screen.queryByRole('heading', { name: "Player isn't open" })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: /Where to read$/u }));
  expect(screen.getByRole('textbox', { name: 'Value name' })).toHaveProperty('value', 'Volume');
  expect(restores).toBe(1);
});
