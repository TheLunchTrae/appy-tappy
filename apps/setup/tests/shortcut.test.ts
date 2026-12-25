import { describe, expect, test } from 'bun:test';

import { KEY_NAMES, SHORTCUT_KEYS } from '../src/lib/bindings.ts';
import { accelerator, actionKeys, shortcutLabel } from '../src/lib/shortcut.ts';

const none = { key: '', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false };

describe('accelerator', () => {
  test('takes function keys alone', () => {
    expect(accelerator({ ...none, code: 'F9' })).toBe('F9');
    const last = `F${SHORTCUT_KEYS.maxFunctionKey}`;
    expect(accelerator({ ...none, code: last })).toBe(last);
    expect(accelerator({ ...none, code: `F${SHORTCUT_KEYS.maxFunctionKey + 1}` })).toBeNull();
  });

  test('needs a modifier for typing keys', () => {
    expect(accelerator({ ...none, code: 'KeyS' })).toBeNull();
    expect(accelerator({ ...none, code: 'Digit4' })).toBeNull();
    expect(accelerator({ ...none, code: 'Space' })).toBeNull();
    expect(accelerator({ ...none, ctrlKey: true, shiftKey: true, code: 'KeyS' })).toBe('Control+Shift+S');
    expect(accelerator({ ...none, altKey: true, code: 'Digit4' })).toBe('Alt+4');
    expect(accelerator({ ...none, metaKey: true, code: 'ArrowUp' })).toBe('Super+Up');
  });

  test('ignores modifiers alone and unknown keys', () => {
    expect(accelerator({ ...none, ctrlKey: true, code: 'ControlLeft' })).toBeNull();
    expect(accelerator({ ...none, code: 'IntlBackslash' })).toBeNull();
  });

  test('takes the keys that work alone without a modifier', () => {
    for (const key of SHORTCUT_KEYS.alone) {
      expect(accelerator({ ...none, code: key })).toBe(key);
    }
  });
});

test('shortcutLabel uses keycap names', () => {
  expect(shortcutLabel('Control+Shift+S')).toBe('Ctrl+Shift+S');
  expect(shortcutLabel('Super+F9')).toBe('Win+F9');
});

describe('actionKeys', () => {
  test('spells modifiers in order, then the key', () => {
    expect(actionKeys({ ...none, code: 'KeyM' })).toBe('M');
    expect(actionKeys({ ...none, code: 'Digit5' })).toBe('5');
    expect(actionKeys({ ...none, code: `F${KEY_NAMES.maxFunctionKey}` })).toBe(`F${KEY_NAMES.maxFunctionKey}`);
    expect(actionKeys({ ctrlKey: true, altKey: true, shiftKey: true, metaKey: true, key: 'm', code: 'KeyM' })).toBe(
      'Ctrl+Alt+Shift+Win+M',
    );
    expect(actionKeys({ ...none, shiftKey: true, code: 'ArrowLeft' })).toBe('Shift+Left');
  });

  test('takes the keys an action can press, Tab and Escape included', () => {
    expect(actionKeys({ ...none, code: 'Tab' })).toBe('Tab');
    expect(actionKeys({ ...none, code: 'Escape' })).toBe('Escape');
    expect(actionKeys({ ...none, code: 'Enter' })).toBe('Enter');
    expect(actionKeys({ ...none, code: 'Backspace' })).toBe('Backspace');
    expect(actionKeys({ ...none, code: 'PageDown' })).toBe('PageDown');
  });

  test('ignores modifiers alone and keys an action cannot press', () => {
    expect(actionKeys({ ...none, ctrlKey: true, code: 'ControlLeft' })).toBeNull();
    expect(actionKeys({ ...none, code: `F${KEY_NAMES.maxFunctionKey + 1}` })).toBeNull();
    expect(actionKeys({ ...none, code: 'PrintScreen' })).toBeNull();
    expect(actionKeys({ ...none, code: 'Numpad1' })).toBeNull();
  });
});

test('a letter is the one the layout types, not the one in that place in English', () => {
  // The key labeled A on a French keyboard sits where Q does in English.
  expect(actionKeys({ ...none, ctrlKey: true, key: 'a', code: 'KeyQ' })).toBe('Ctrl+A');
  expect(actionKeys({ ...none, shiftKey: true, key: 'Z', code: 'KeyY' })).toBe('Shift+Z');
  expect(accelerator({ ...none, ctrlKey: true, shiftKey: true, key: 'A', code: 'KeyQ' })).toBe('Control+Shift+A');
  expect(accelerator({ ...none, ctrlKey: true, key: 'm', code: 'Semicolon' })).toBe('Control+M');
  // A layout that types no Latin letter keeps the letter of the key's place.
  expect(accelerator({ ...none, altKey: true, key: 'ф', code: 'KeyA' })).toBe('Alt+A');
  expect(actionKeys({ ...none, key: 'ф', code: 'KeyA' })).toBe('A');
});
