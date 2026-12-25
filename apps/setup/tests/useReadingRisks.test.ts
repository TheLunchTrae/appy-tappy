import { expect, test } from 'bun:test';

import { lookalikeWarning, neededPairs, riskMark, shownRisks } from '../src/lib/useReadingRisks.ts';

const pairs = [
  ['8', '6'],
  ['0', '8'],
  ['O', '0'],
] as const;

test('a value is warned about the pairs with a character it reads, and every pair when it needs no list', () => {
  expect(neededPairs(pairs, ['0', '1', '6', '8'])).toEqual(pairs);
  // A shown O it does not need reads as the 0 it does.
  expect(neededPairs(pairs, ['0'])).toEqual([
    ['0', '8'],
    ['O', '0'],
  ]);
  expect(neededPairs(pairs, ['1', '%'])).toEqual([]);
  expect(neededPairs(pairs, [])).toEqual(pairs);
});

test('the warning names the pairs and says to check the text typed for them', () => {
  expect(lookalikeWarning([])).toBeNull();
  expect(lookalikeWarning([['8', '6']])).toBe(
    "8 and 6 have the same shape in what it learned, so it can't tell one from the other. Check that the text typed for each picture is what it shows. A value that needs both won't read them.",
  );
  expect(lookalikeWarning(pairs.slice(0, 2))).toBe(
    "Some characters have the same shape in what it learned, so it can't tell one of each pair from the other: 8 and 6; 0 and 8. Check that the text typed for each picture is what it shows. A value that needs both won't read them.",
  );
});

test('a reference that cannot be taught shows no risks and no problem, and a failed check says so', () => {
  const none = { lookalikes: [], problem: null };
  expect(shownRisks({ answer: null, error: null })).toEqual(none);
  expect(shownRisks({ answer: { lookalikes: [['8', '6']] }, error: null })).toEqual({
    lookalikes: [['8', '6']],
    problem: null,
  });
  expect(shownRisks({ answer: null, error: 'That screenshot is gone. Take a new one and try again.' })).toEqual({
    lookalikes: [],
    problem: "Can't check for characters that look alike. That screenshot is gone. Take a new one and try again.",
  });
});

test('a saved reference is marked for the pairs its values cannot tell apart', () => {
  expect(riskMark({ lookalikes: [] }, [])).toBeNull();
  expect(riskMark({ lookalikes: [['8', '6']] }, [])).toBe(
    '8 and 6 have the same shape in what it learned. Edit it to see what to do.',
  );
  // No value that reads with it needs either character.
  expect(riskMark({ lookalikes: [['8', '6']] }, ['1', '2'])).toBeNull();
  expect(riskMark({ lookalikes: pairs }, ['0'])).toBe(
    'Some characters have the same shape in what it learned. Edit it to see what to do.',
  );
});
