import { describe, expect, test } from 'bun:test';

import { editorLanding, pickerLanding, settle } from '../src/lib/landing.ts';

describe('no control is known to land on', () => {
  test('while the automation editor still reads what a flow saved', () => {
    expect(editorLanding({ kind: 'arriving', id: 'example', error: null })).toBeNull();
  });
  test('while the picker looks for applications', () => {
    expect(pickerLanding({ kind: 'looking' })).toBeNull();
  });
});

describe('a landing that is owed', () => {
  test('lands while nothing holds the focus, and only once', () => {
    expect(settle(true, 'comparison', false)).toEqual({ land: 'comparison', owed: false });
    expect(settle(false, 'comparison', false)).toEqual({ land: null, owed: false });
  });

  test('waits while the control to land on is not known', () => {
    expect(settle(true, null, false)).toEqual({ land: null, owed: true });
  });

  test('leaves the focus where the user put it', () => {
    expect(settle(true, 'comparison', true)).toEqual({ land: null, owed: false });
  });

  test('does not come back once the user moved the focus while it waited', () => {
    // The user clicks a field while what was saved is still read, then the step becomes known.
    const typing = settle(true, null, true);
    expect(typing).toEqual({ land: null, owed: false });
    expect(settle(typing.owed, 'comparison', true)).toEqual({ land: null, owed: false });
    // Also after they left that field again, so nothing holds the focus.
    expect(settle(typing.owed, 'comparison', false)).toEqual({ land: null, owed: false });
  });
});
