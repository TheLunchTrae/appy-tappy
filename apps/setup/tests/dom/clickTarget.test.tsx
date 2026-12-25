import { afterEach, beforeEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, render, screen } from '@testing-library/react';

import type { AppSummary } from '../../src/lib/bindings.ts';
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

/** Opens the screen on Player, whose window is `window`, or null while none is open. */
async function open(window: number | null): Promise<void> {
  mockIPC((command) => {
    switch (command) {
      case 'read_window':
        return window;
      case 'pick_window':
        return 1;
      case 'preview':
        return pixels();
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
