import { afterEach, beforeEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { AppSummary, ClickAtDef } from '../../src/lib/bindings.ts';
import { DEFAULT_TOLERANCE } from '../../src/lib/click.ts';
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

/** Presses the one button `name` names, and waits for what follows. */
async function press(name: RegExp): Promise<void> {
  await userEvent.click(screen.getByRole('button', { name }));
  await act(async () => {});
}

/**
 * Opens the screen on Player, whose window is `window`, or null while none is open, with the target `at`. The Rust
 * side answers each command in `answers` with what it holds. Hands back the commands sent and the targets used.
 */
async function open(
  window: number | null,
  answers: Readonly<Record<string, () => unknown>> = {},
  at: ClickAtDef | null = null,
): Promise<{ readonly sent: readonly string[]; readonly used: readonly { readonly at: ClickAtDef }[] }> {
  const sent: string[] = [];
  const used: { readonly at: ClickAtDef }[] = [];
  let shots = 0;
  mockIPC((command) => {
    sent.push(command);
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
      default:
        return answers[command]?.();
    }
  });
  render(
    <ClickTarget
      apps={[player]}
      automation="Pause"
      watched={null}
      initial={{ app: 'player', button: 'left', delivery: 'message', returnFocus: false, at }}
      onCancel={() => undefined}
      onUse={(target) => used.push(target)}
    />,
  );
  await act(async () => {});
  return { sent, used };
}

test('with no window open, neither the bar nor the strip calls the view live', async () => {
  await open(null);
  expect(screen.getByText(/^No open window matches Player/u)).toBeDefined();
  expect(screen.queryByText(/^Live/u)).toBeNull();
  expect(screen.getAllByText('No window')).toHaveLength(2);
});

test('a new screenshot asks for the picture again, whatever the one before it was asked for', async () => {
  await open(7, { select: () => ({ region: { x: 10, y: 10, width: 20, height: 10 }, spans: [] }) });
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

test('a marked picture is kept once, however often it is looked for and then used', async () => {
  const region = { x: 10, y: 10, width: 20, height: 10 };
  const { sent, used } = await open(7, {
    select: () => ({ region, spans: [] }),
    add_click_picture: () => ({ image: 'button.png', windowWidth: 64, windowHeight: 48 }),
    find_click: () => ({ x: 20, y: 15, likeness: 97 }),
  });
  await press(/^Take screenshot/u);
  await press(/^Click ?Click the thing/u);
  await act(async () => {
    fireEvent.pointerDown(document.querySelector('.surface.clicking') ?? document.body, { button: 0 });
  });
  await press(/^Find it now$/u);
  await press(/^Use this target$/u);
  expect(sent.filter((command) => command === 'add_click_picture')).toHaveLength(1);
  expect(used).toMatchObject([
    {
      at: {
        kind: 'picture',
        image: 'button.png',
        windowSize: { width: 64, height: 48 },
        press: { x: 10, y: 5 },
        tolerance: DEFAULT_TOLERANCE,
      },
    },
  ]);
});

const spot: ClickAtDef = { kind: 'spot', corner: 'topLeft', x: 12, y: 8 };
const isLive = (): boolean => screen.queryByRole('button', { name: 'Live', pressed: true }) !== null;

test('Find it now shows the live window with where the click would land, or why it found nothing', async () => {
  let found = true;
  const { sent } = await open(
    7,
    {
      find_click: () => (found ? { x: 12, y: 8, likeness: null } : Promise.reject('The picture was not found.')),
    },
    spot,
  );
  await press(/^Take screenshot/u);
  expect(isLive()).toBe(false);
  await press(/^Find it now$/u);
  expect(screen.getByText('It would click 12 px across and 8 px down the window.')).toBeDefined();
  expect(isLive()).toBe(true);
  found = false;
  await press(/^Take screenshot/u);
  await press(/^Find it now$/u);
  expect(screen.getByText('The picture was not found.')).toBeDefined();
  expect(isLive()).toBe(true);
  expect(sent).not.toContain('click_now');
});

test('Click it now sends one click and says where it went, or why it was not sent', async () => {
  let refused = false;
  const { sent } = await open(
    7,
    { click_now: () => (refused ? Promise.reject('The window closed.') : { window: 8, title: 'Player 2' }) },
    spot,
  );
  await press(/^Click it now$/u);
  expect(sent.filter((command) => command === 'click_now')).toHaveLength(1);
  expect(screen.getByText(/Player 2/u)).toBeDefined();
  // It went to another window than the one shown, so the way to look again shows.
  expect(screen.getByRole('button', { name: 'Look again' })).toBeDefined();
  refused = true;
  await press(/^Click it now$/u);
  expect(screen.getByText('The window closed.')).toBeDefined();
  expect(sent.filter((command) => command === 'click_now')).toHaveLength(2);
});
