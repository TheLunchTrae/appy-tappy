// Runs after every test, so no component or mocked command of one test reaches the next.
import { afterEach } from 'bun:test';
import { clearMocks } from '@tauri-apps/api/mocks';
import { act, cleanup } from '@testing-library/react';

afterEach(async () => {
  await act(async () => {
    cleanup();
    await Promise.resolve();
  });
  clearMocks();
});
