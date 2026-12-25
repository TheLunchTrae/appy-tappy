import { afterEach, expect, test } from 'bun:test';
import { cleanup, fireEvent, render } from '@testing-library/react';

import { Dialog } from '../../src/components/Dialog.tsx';

afterEach(cleanup);

/** An open dialog, its element, and how many times it asked its page to close it. */
function open(busy: boolean): { readonly dialog: HTMLDialogElement; readonly asked: () => number } {
  let asks = 0;
  const { container } = render(
    <Dialog
      titleId="title"
      describedBy="what"
      busy={busy}
      onClose={() => {
        asks += 1;
      }}
    >
      <h2 id="title">Export</h2>
    </Dialog>,
  );
  const dialog = container.querySelector('dialog');
  if (dialog === null) {
    throw new Error('The dialog did not render.');
  }
  return { dialog, asked: () => asks };
}

test('a dialog the window closed asks its page to close it, unless it opened again since', () => {
  const { dialog, asked } = open(false);
  expect(dialog.open).toBe(true);
  // The late event of a close that the second mount of a development build follows with another opening.
  fireEvent(dialog, new Event('close'));
  expect(asked()).toBe(0);
  dialog.close();
  expect(asked()).toBe(1);
});

test('a busy dialog the window closed opens again', () => {
  const { dialog, asked } = open(true);
  dialog.close();
  expect(dialog.open).toBe(true);
  expect(asked()).toBe(0);
});
