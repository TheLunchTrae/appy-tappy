import { expect, test } from 'bun:test';

import { SHORTCUT_HINT } from '../src/lib/hints.ts';

test('the screenshot shortcut hint lists the keys a shortcut can be', () => {
  expect(SHORTCUT_HINT).toBe(
    "F1 to F24, Print Screen, and Pause work alone. A letter, a digit, Space, an arrow, Insert, Delete, Home, End, Page Up, or Page Down needs Ctrl, Alt, Shift, or Win with it, so it keeps working everywhere else. Other keys can't be the shortcut. Change shortcut on the screenshot page changes the same setting.",
  );
});
