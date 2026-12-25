import { expect, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { act, renderHook, waitFor } from '@testing-library/react';
import { useState } from 'react';

import type { RecordingView, SelectionView } from '../../src/lib/bindings.ts';
import { type Draft, EMPTY_DRAFT, withKind } from '../../src/lib/check.ts';
import { useRecording } from '../../src/lib/useRecording.ts';
import { useScreenshots } from '../../src/lib/useScreenshots.ts';
import { useStateSelections } from '../../src/lib/useStateSelections.ts';

const settings = {
  app: 'example',
  region: { x: 0, y: 0, width: 4, height: 2 },
  drawnOn: 0,
  scope: 'place' as const,
  examples: [],
};

/** The recording `id` of `settings` as its state reads, with `count` readings. */
function recordingView(recording: boolean, count = 0, id = 7): RecordingView {
  const size = { width: 4, height: 2 };
  return {
    id,
    recording,
    elapsedMs: 0,
    full: null,
    problem: null,
    settings: { region: settings.region, windowSize: size, scope: settings.scope },
    readings: Array.from({ length: count }, () => ({
      firstMs: 0,
      seen: 1,
      size: null,
      text: { kind: 'read', text: '5' },
      shapes: [],
      width: 4,
      characters: [],
    })),
    shapes: [],
    sizes: [],
    spots: [],
    place: null,
    at: size,
  };
}

// Deferred IPC makes each race deterministic: the test controls when the old work answers.
test('a state selection cannot move a different kind of check after switching kinds', async () => {
  const pending = Promise.withResolvers<SelectionView>();
  let asked = false;
  mockIPC((command) => {
    if (command === 'select') {
      asked = true;
      return pending.promise;
    }
    return undefined;
  });
  const { result } = renderHook(() => {
    const [draft, setDraft] = useState<Draft>({
      ...EMPTY_DRAFT,
      kind: 'state',
      states: [{ name: 'Ready', screenshot: 0, steps: [{ kind: 'click', x: 1, y: 1, combine: 'replace' }] }],
    });
    useStateSelections(draft, setDraft, 0);
    return { draft, setDraft };
  });
  await waitFor(() => expect(asked).toBe(true));
  const region = { x: 20, y: 20, width: 30, height: 30 };
  act(() => result.current.setDraft((draft) => ({ ...withKind(draft, 'number'), region })));
  await act(async () => {
    pending.resolve({ region: { x: 1, y: 1, width: 2, height: 2 }, spans: [[0, 4]] });
    await pending.promise;
  });
  expect(result.current.draft.region).toEqual(region);
});

test('a screenshot failure after leaving capture cannot remove a new captures screenshot', async () => {
  const pixels = Promise.withResolvers<ArrayBuffer>();
  let asked = false;
  const removed: unknown[] = [];
  mockIPC((command, args) => {
    if (command === 'take_screenshot') {
      return 0;
    }
    if (command === 'screenshot') {
      asked = true;
      return pixels.promise;
    }
    if (command === 'remove_screenshots') {
      removed.push(args);
    }
    return undefined;
  });
  const { result, unmount } = renderHook(() => useScreenshots());
  let taken: Promise<unknown> | undefined;
  act(() => {
    taken = result.current.take();
  });
  await waitFor(() => expect(asked).toBe(true));
  unmount();
  await act(async () => {
    pixels.reject(new Error('old capture ended'));
    await taken;
  });
  expect(removed).toEqual([]);
});

test('closing the reference editor stops a late recording start without reviving review', async () => {
  const pending = Promise.withResolvers<number>();
  const stopped: unknown[] = [];
  let read = false;
  let started = false;
  mockIPC((command, args) => {
    if (command === 'start_recording') {
      return pending.promise;
    }
    if (command === 'stop_recording') {
      stopped.push(args);
    }
    if (command === 'recording_state') {
      read = true;
      return null;
    }
    return undefined;
  });
  const { result, unmount } = renderHook(() => useRecording());
  let start: Promise<void> | undefined;
  act(() => {
    start = result.current.start(settings, false, () => {
      started = true;
    });
  });
  unmount();
  await act(async () => {
    pending.resolve(7);
    await start;
  });
  expect(stopped).toEqual([{ recording: 7 }]);
  expect(started).toBe(false);
  expect(read).toBe(false);
  expect(result.current.view).toBeNull();
});

test('closing the reference editor cancels a stop waiting for its final state', async () => {
  const pending = Promise.withResolvers<RecordingView>();
  let asked = false;
  mockIPC((command) => {
    if (command === 'recording_state') {
      asked = true;
      return pending.promise;
    }
    return undefined;
  });
  const { result, unmount } = renderHook(() => useRecording());
  let stop: Promise<RecordingView | null> | undefined;
  act(() => {
    stop = result.current.stop();
  });
  await waitFor(() => expect(asked).toBe(true));
  unmount();
  await act(async () => {
    pending.resolve(recordingView(false));
    expect(await stop).toBeNull();
  });
  expect(result.current.view).toBeNull();
});

test('repeated Record more clicks share one pending command without stopping its ticket', async () => {
  const pending = Promise.withResolvers<number>();
  let requests = 0;
  let started = 0;
  const stopped: unknown[] = [];
  mockIPC((command, args) => {
    if (command === 'start_recording') {
      requests += 1;
      return pending.promise;
    }
    if (command === 'stop_recording') {
      stopped.push(args);
    }
    return null;
  });
  const { result } = renderHook(() => useRecording());
  const onStarted = (): void => {
    started += 1;
  };
  await act(async () => {
    const first = result.current.start(settings, true, onStarted);
    const second = result.current.start(settings, true, onStarted);
    pending.resolve(7);
    await Promise.all([first, second]);
  });
  expect(requests).toBe(1);
  expect(started).toBe(1);
  expect(stopped).toEqual([]);
});

test('a state read begun during a stop cannot replace the stopped recording after it finishes', async () => {
  const stopping = Promise.withResolvers<void>();
  const late = Promise.withResolvers<RecordingView>();
  let stopAsked = false;
  let lateAsked = false;
  let stopped = false;
  mockIPC(async (command) => {
    switch (command) {
      case 'start_recording':
        return 7;
      case 'stop_recording':
        stopAsked = true;
        await stopping.promise;
        stopped = true;
        return undefined;
      case 'recording_state':
        if (stopAsked && !stopped) {
          lateAsked = true;
          return late.promise;
        }
        return recordingView(!stopped);
      default:
        return undefined;
    }
  });
  const shown: (boolean | undefined)[] = [];
  const { result } = renderHook(() => {
    const recording = useRecording();
    shown.push(recording.view?.recording);
    return recording;
  });
  await act(async () => result.current.start(settings, false, () => undefined));
  expect(result.current.view?.recording).toBe(true);
  let stop: Promise<RecordingView | null> | undefined;
  act(() => {
    stop = result.current.stop();
  });
  await waitFor(() => expect(lateAsked).toBe(true));
  await act(async () => {
    stopping.resolve();
    expect((await stop)?.recording).toBe(false);
  });
  shown.length = 0;
  await act(async () => {
    late.resolve(recordingView(true));
    await late.promise;
  });
  // The next read would put the stopped recording back, so what showed meanwhile counts too.
  expect(shown).not.toContain(true);
  expect(result.current.view?.recording).toBe(false);
});

test("each recorded reading's picture is asked for once, and all of a new recording's", async () => {
  const views = [recordingView(true, 2), recordingView(true, 3), recordingView(false, 1, 8)];
  const asked: unknown[] = [];
  mockIPC((command, args) => {
    switch (command) {
      case 'start_recording':
        return 7;
      case 'recording_state':
        return views.length > 1 ? views.shift() : views[0];
      case 'recorded_reading':
        asked.push(args);
        return new ArrayBuffer(0);
      default:
        return undefined;
    }
  });
  const { result } = renderHook(() => useRecording());
  await act(async () => result.current.start(settings, false, () => undefined));
  await waitFor(() => expect(result.current.view?.id).toBe(8));
  expect(asked).toMatchObject([
    { recording: 7, index: 0 },
    { recording: 7, index: 1 },
    { recording: 7, index: 2 },
    { recording: 8, index: 0 },
  ]);
});
