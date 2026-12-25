import { describe, expect, test } from 'bun:test';

import { spellKeys, trimmed } from '../src/lib/text.ts';

describe('trimmed', () => {
  test('takes off white space as Rust does', () => {
    expect(trimmed(' \t Ctrl+M　\n')).toBe('Ctrl+M');
    expect(trimmed('﻿C:\\Timer.exe﻿')).toBe('﻿C:\\Timer.exe﻿');
    expect(trimmed('   ')).toBe('');
    expect(trimmed('a 😀 ')).toBe('a 😀');
  });

  test('keeps a long run of spaces inside the text', () => {
    const text = `a${' '.repeat(200_000)}b`;
    expect(trimmed(text)).toBe(text);
  });
});

test('spellKeys does not read the Kelvin sign as K, as a case-insensitive match would', () => {
  expect(spellKeys('\u212A')).toBeNull();
});
