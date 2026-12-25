import { expect, test } from 'bun:test';

import type { CharactersSpec, SampleDef } from '../src/lib/bindings.ts';
import { unlearnedAsk } from '../src/lib/useUnlearned.ts';

const percent = { app: 'example', id: 'percent' };
const region = { x: 0, y: 0, width: 10, height: 10 };
const samples: readonly SampleDef[] = [
  { image: 'ref-percent-1.png', text: '87%' },
  { image: 'ref-percent-2.png', text: '12%' },
];
const characters: CharactersSpec = {
  region,
  screenshot: 0,
  reference: percent,
  labels: [{ screenshot: 0, region, text: '5' }],
  recorded: [],
  dropped: ['ref-percent-2.png'],
  guesses: false,
};

test('a saved reference asks about its pictures without the ones it leaves out', () => {
  const saved = ['ref-percent-1.png', 'ref-percent-2.png'];
  expect(unlearnedAsk(null, samples)).toBeNull();
  expect(unlearnedAsk({ kind: 'taught', characters: { ...characters, reference: null } }, samples)).toBeNull();
  expect(unlearnedAsk({ kind: 'taught', characters }, samples)).toEqual({
    reference: percent,
    dropped: ['ref-percent-2.png'],
    saved,
  });
  expect(unlearnedAsk({ kind: 'settings', reference: percent, dropped: [], guesses: false }, samples)).toEqual({
    reference: percent,
    dropped: [],
    saved,
  });
  // The boxes it adds are learned after its saved pictures, so they ask nothing new.
  expect(unlearnedAsk({ kind: 'taught', characters: { ...characters, labels: [] } }, samples)).toEqual(
    unlearnedAsk({ kind: 'taught', characters }, samples),
  );
});
