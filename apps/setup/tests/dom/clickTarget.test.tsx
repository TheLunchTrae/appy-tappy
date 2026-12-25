import { afterEach, beforeEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { AppSummary, SelectionView } from '../../src/lib/bindings.ts';
import { ClickTarget } from '../../src/components/ClickTarget.tsx';

/** The size the screenshots and the live view show at, which is their own. */
const SHOWN = { width: 64, height: 48 };

beforeEach(() => {
  Object.assign(globalThis, {
    devicePixelRatio: 1,
    ResizeObserver: class {
      readonly answer: (entries: readonly unknown[]) => void;
      constructor(answer: (entries: readonly unknown[]) => void) {
        this.answer = answer;
      }
      observe(): void {
        // The room a picture keeps around it comes off the view's size.
        this.answer([{ contentRect: { width: 1000, height: 1000 } }]);
      }
      disconnect(): void {}
    },
  });
});

afterEach(async () => {
  await act(async () => {
    cleanup();
  });
  clearMocks();
});

const player: AppSummary = {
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
  },
};

function pixels(): ArrayBuffer {
  const buffer = new ArrayBuffer(8 + SHOWN.width * SHOWN.height * 4);
  const header = new DataView(buffer);
  header.setUint32(0, SHOWN.width, true);
  header.setUint32(4, SHOWN.height, true);
  return buffer;
}

/** Opens the screen on Player, whose window is `window`, or null while none is open. Every selection makes `select`. */
async function open(window: number | null, select?: SelectionView): Promise<void> {
  let shots = 0;
  mockIPC((command) => {
    switch (command) {
      case 'read_window':
        return window;
      case 'pick_window':
        return 1;
      case 'preview':
      case 'screenshot':
        return pixels();
      case 'take_screenshot':
        shots += 1;
        return shots - 1;
      case 'select':
        return select;
      default:
        return undefined;
    }
  });
  render(
    <ClickTarget
      apps={[player]}
      automation="Pause"
      watched={null}
      initial={{ app: 'player', button: 'left', delivery: 'message', returnFocus: false, at: null }}
      onCancel={() => undefined}
      onUse={() => undefined}
    />,
  );
  await act(async () => {});
}

test('with no window open, neither the bar nor the strip calls the view live', async () => {
  await open(null);
  expect(screen.getByText(/^No open window matches Player/u)).toBeDefined();
  expect(screen.queryByText(/^Live/u)).toBeNull();
  expect(screen.getAllByText('No window')).toHaveLength(2);
});

test('a new screenshot asks for the picture again, whatever the one before it was asked for', async () => {
  await open(7, { region: { x: 10, y: 10, width: 20, height: 10 }, spans: [] });
  const press = async (name: RegExp): Promise<void> => {
    await userEvent.click(screen.getByRole('button', { name }));
    await act(async () => {});
  };
  await press(/^Take screenshot/u);
  // A box drawn by hand can still be adjusted, so it takes the press point only once that is selected.
  expect(screen.getByText(/^Drag a box around the button\..*select Where to click on it/u)).toBeDefined();
  await press(/^Click ?Click the thing/u);
  await act(async () => {
    fireEvent.pointerDown(document.querySelector('.surface.clicking') ?? document.body, { button: 0 });
  });
  expect(screen.getByText('Click inside the picture where the click should land.')).toBeDefined();
  await press(/^Take screenshot/u);
  expect(screen.getByText(/^Click the button to select it/u)).toBeDefined();
  expect(screen.getByRole('button', { name: 'The picture', pressed: true })).toBeDefined();
});
