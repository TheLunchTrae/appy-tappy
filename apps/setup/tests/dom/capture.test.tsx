import { afterEach, beforeEach, expect, test } from 'bun:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { ReferenceDef } from '../../src/lib/bindings.ts';
import { Capture, type CaptureMode } from '../../src/components/Capture.tsx';
import { storeSetup } from '../../src/lib/captureDraft.ts';
import { EMPTY_DRAFT } from '../../src/lib/check.ts';
import { type Resumed, keep } from '../../src/lib/drafts.ts';

/** The size the screenshot and the live view show at, which is their own. */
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

/** A picture of black pixels. */
function black(): ArrayBuffer {
  const buffer = new ArrayBuffer(8 + SHOWN.width * SHOWN.height * 4);
  const header = new DataView(buffer);
  header.setUint32(0, SHOWN.width, true);
  header.setUint32(4, SHOWN.height, true);
  return buffer;
}

/** A color value named Light, set up on one screenshot and ready to save. */
const LIGHT: Resumed = {
  id: 'light',
  def: {
    kind: 'value',
    app: 'player',
    changes: null,
    name: 'Light',
    missing: [],
    pictures: [],
    state: keep(
      'value',
      storeSetup({
        valueName: 'Light',
        step: 'how',
        mayMove: false,
        editing: null,
        draft: {
          ...EMPTY_DRAFT,
          kind: 'color',
          region: { x: 4, y: 4, width: 8, height: 8 },
          drawnOn: 0,
          color: { red: 255, green: 0, blue: 0 },
          tolerance: 10,
        },
      }),
    ),
  },
};

/** A saved reference, which saves again under another name without a new box. */
const DIGITS: ReferenceDef = {
  id: 'digits',
  name: 'Digits',
  origin: { kind: 'byHand' },
  guesses: false,
  samples: [{ image: 'digits.png', text: '12' }],
};

/** Opens the capture on `mode`, whose save the button `button` starts and `save` answers. */
async function open(
  mode: CaptureMode,
  button: string,
  save: () => Promise<unknown> = async () => Promise.resolve(null),
): Promise<void> {
  const resumed = mode.kind === 'value' ? LIGHT : null;
  mockIPC(async (command) => {
    switch (command) {
      case 'preview':
      case 'screenshot':
        return black();
      case 'save_value':
      case 'save_reference_settings':
        return save();
      case 'unlearned_samples':
        return [];
      default:
        return null;
    }
  });
  render(
    <Capture
      choice={{ app: 'player', name: 'Player' }}
      absent={null}
      windowNotes={null}
      onWindowFailed={() => undefined}
      landing={{ owed: false, target: null }}
      mode={mode}
      resumed={resumed}
      restored={resumed === null ? null : { screenshots: [{ index: 0, recorded: false }] }}
      trail={['Values']}
      onCancel={() => undefined}
      onChangeWindow={null}
      onSaved={() => undefined}
      onDrafted={() => undefined}
      onMakeReference={null}
      onHeld={() => undefined}
      onDraft={() => undefined}
    />,
  );
  // Save waits until the check is tried.
  await waitFor(() => {
    expect(screen.getByRole('button', { name: button }).hasAttribute('disabled')).toBe(false);
  });
}

async function press(name: string | RegExp): Promise<void> {
  await userEvent.click(screen.getByRole('button', { name }));
}

test.each([
  ['Back', 'Back'],
  ['its step', /Where to read$/u],
])('a drag after going back with %s redraws the region and leaves the color as it was', async (_way, back) => {
  await open({ kind: 'value' }, 'Save value');
  await press(/^1 ·/u);
  await press('Pick');
  expect(screen.getByRole('button', { name: 'Cancel', pressed: true })).toBeDefined();
  await press(back);
  const surface = document.querySelector('.surface') ?? document.body;
  expect(surface.classList.contains('picking')).toBe(false);
  fireEvent.pointerDown(surface, { button: 0 });
  await press(/How to read it$/u);
  expect(screen.getByText('#ff0000')).toBeDefined();
  expect(screen.getByRole('button', { name: 'Pick', pressed: false })).toBeDefined();
});

/** Opens the capture on `mode` and hands back a way to refuse its newest save, and whether the reason shows. */
async function openRefused(
  mode: CaptureMode,
  button: string,
): Promise<{ readonly refuse: () => Promise<void>; readonly saysWhy: () => boolean }> {
  const why = 'Player already has one of that name.';
  let newest = Promise.withResolvers<unknown>();
  await open(mode, button, async () => {
    newest = Promise.withResolvers<unknown>();
    return newest.promise;
  });
  return {
    refuse: async () => {
      await act(async () => {
        newest.reject(why);
      });
    },
    saysWhy: () => screen.queryByText(why) !== null,
  };
}

test('why a value was not saved goes when the value changes, and while it is saved again', async () => {
  const { refuse, saysWhy } = await openRefused({ kind: 'value' }, 'Save value');
  await press('Save value');
  await refuse();
  expect(saysWhy()).toBe(true);
  await press('Save value');
  expect(saysWhy()).toBe(false);
  await refuse();
  expect(saysWhy()).toBe(true);

  await press('Back');
  await press(/How to read it$/u);
  expect(saysWhy()).toBe(true);
  await press('Back');
  await userEvent.type(screen.getByLabelText('Value name'), ' 2');
  await press(/How to read it$/u);
  expect(saysWhy()).toBe(false);
});

test('why a reference was not saved goes when the reference changes, and while it is saved again', async () => {
  const { refuse, saysWhy } = await openRefused({ kind: 'reference', existing: DIGITS }, 'Save reference');
  await press('Save reference');
  await refuse();
  expect(saysWhy()).toBe(true);
  await press('Save reference');
  expect(saysWhy()).toBe(false);
  await refuse();
  expect(saysWhy()).toBe(true);
  await userEvent.type(screen.getByLabelText('Name'), ' 2');
  expect(saysWhy()).toBe(false);
});
