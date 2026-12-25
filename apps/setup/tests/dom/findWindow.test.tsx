import { expect, jest, test } from 'bun:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { act, render, renderHook, screen } from '@testing-library/react';
import { userEvent } from '@testing-library/user-event';

import type { AppSummary, AppWindows, WindowChoice } from '../../src/lib/bindings.ts';
import { useWindowSearch } from '../../src/lib/useWindowSearch.ts';
import { Picker } from '../../src/components/Picker.tsx';
import { appFile, savedApp } from '../fixtures.ts';

const window: WindowChoice = {
  handle: 7,
  title: 'Player',
  class: 'Window',
  executable: 'Player.exe',
  width: 640,
  height: 480,
};

function windows(apps: readonly AppSummary[], open: boolean): AppWindows {
  return {
    open: { windows: open ? [window] : [], antiCheat: [] },
    apps: apps.map((app) => ({
      ...app,
      fits: open && app.id === 'player' ? [{ handle: 7, fallback: false, best: true, tied: true }] : [],
    })),
  };
}

function native(look: () => AppWindows): void {
  mockIPC((command) => (command === 'list_app_windows' ? look() : null));
}

const nothing = (): void => undefined;

function picker(onChoose: (app: string) => void) {
  return (
    <Picker
      heading="New reference"
      trail={['References']}
      continued={false}
      onCancel={nothing}
      onChoose={onChoose}
      onAddApplication={nothing}
    />
  );
}

test('the only saved application is taken without asking', async () => {
  native(() => windows([savedApp('player', appFile('Player'))], true));
  const chosen: string[] = [];
  render(picker((app) => chosen.push(app)));
  await act(async () => {});
  expect(chosen).toEqual(['player']);
});

test('one of several saved applications is taken once it is chosen, with no window to pick', async () => {
  native(() => windows([savedApp('player', appFile('Player')), savedApp('other', appFile('Other'))], true));
  const chosen: string[] = [];
  render(picker((app) => chosen.push(app)));
  await act(async () => {});
  expect(chosen).toEqual([]);
  await userEvent.click(screen.getByRole('button', { name: /^Player/u }));
  expect(chosen).toEqual(['player']);
});

test('an application is captured once it opens, and again after its window closed, with nothing pressed', async () => {
  jest.useFakeTimers();
  try {
    let open = false;
    let looks = 0;
    let ended = false;
    mockIPC((command) => {
      if (command === 'capture_ended') {
        return ended;
      }
      looks += command === 'list_app_windows' ? 1 : 0;
      return windows([savedApp('player', appFile('Player'))], open);
    });
    const picked: number[] = [];
    const seen: (string | undefined)[] = [];
    const { result } = renderHook(() => {
      const search = useWindowSearch('player', async (handle) => {
        picked.push(handle);
      });
      seen.push(search.absence?.heading);
      return search;
    });
    await act(async () => {});
    expect(result.current.absence?.heading).toBe("Player isn't open");
    // A look while it stays closed changes nothing on show.
    const shown = seen.length;
    await act(async () => {
      jest.advanceTimersByTime(2000);
    });
    await act(async () => {});
    expect(looks).toBe(2);
    expect(seen.slice(shown).every((heading) => heading === "Player isn't open")).toBe(true);
    open = true;
    await act(async () => {
      jest.advanceTimersByTime(2000);
    });
    await act(async () => {});
    expect(picked).toEqual([7]);
    expect(result.current.absence).toBeNull();
    // A capture that goes on is left alone.
    await act(async () => {
      jest.advanceTimersByTime(1000);
    });
    expect(result.current.absence).toBeNull();
    ended = true;
    open = false;
    await act(async () => {
      jest.advanceTimersByTime(1000);
    });
    await act(async () => {});
    expect(result.current.absence?.heading).toBe("Player isn't open");
  } finally {
    jest.useRealTimers();
  }
});
