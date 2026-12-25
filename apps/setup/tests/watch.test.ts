import { describe, expect, test } from 'bun:test';

import type { AppSummary, CheckDef, ValueDef } from '../src/lib/bindings.ts';
import { EMPTY_DRAFT, buildAutomation, valueChoices, withSource } from '../src/lib/automation.ts';
import type { Handed } from '../src/lib/flow.ts';
import {
  type WatchStep,
  type Watching,
  arrived,
  readiness,
  returned,
  watchApps,
  watchGuide,
  watchStep,
} from '../src/lib/watch.ts';

function value(id: string, name: string, check: CheckDef): ValueDef {
  return {
    id,
    name,
    origin: { kind: 'byHand' },
    screen: {
      windowSize: { width: 100, height: 50 },
      region: { x: 0, y: 0, width: 10, height: 10 },
      check,
      fixes: [],
    },
  };
}

function app(id: string, name: string, values: readonly ValueDef[]): AppSummary {
  return {
    id,
    file: {
      format: 1,
      name,
      window: {
        title: name,
        class: 'Window',
        executable: `${name}.exe`,
        mustMatch: { title: false, class: false },
        fallback: 'none',
      },
      sizeChanges: 'often',
      antiCheat: 'none',
      values,
      references: [],
    },
    error: null,
    windows: [],
    running: null,
  };
}

const white = { red: 255, green: 255, blue: 255 };
const progress = value('progress', 'Progress', { kind: 'number', reference: 'percent', whole: false });
const status = value('status', 'Status', {
  kind: 'state',
  states: [
    { name: 'Paused', image: 'status-1.png' },
    { name: 'Live', image: 'status-2.png' },
  ],
  tolerance: 16,
});
const icon = value('icon', 'Icon', { kind: 'color', color: white, tolerance: 10 });

const hull = value('hull', 'Hull', { kind: 'barFill', filled: white, empty: { red: 0, green: 0, blue: 0 } });

const example = app('example', 'Example App', [progress, status]);
const withHull = app('example', 'Example App', [progress, status, hull]);
const player = app('player', 'Player', [icon]);
const fresh = app('fresh', 'Fresh', []);
const broken: AppSummary = { id: 'broken', file: null, error: 'the file is not valid', windows: [], running: null };

/** What the editor knows with `apps` as read number 5 answered them, and what `more` says besides. */
function knows(apps: readonly AppSummary[], more: Partial<Watching> = {}): Watching {
  return {
    apps,
    choices: valueChoices(apps),
    listed: 5,
    readError: null,
    draft: EMPTY_DRAFT,
    chosen: null,
    handed: null,
    ...more,
  };
}

function step(apps: readonly AppSummary[], more: Partial<Watching> = {}) {
  return watchStep(knows(apps, more));
}

/** What a flow handed over after read 5 started, which no read has answered since. */
function handedOver(value: string | null): Handed {
  return { value, after: 5 };
}
/** What a flow handed over before the read that `knows` has answered started. */
function handedBefore(value: string | null): Handed {
  return { value, after: 4 };
}

const watchesProgress = { ...EMPTY_DRAFT, name: 'Quiet', number: '90', source: { app: 'example', value: 'progress' } };

test('only the saved applications whose files read can be watched', () => {
  expect(watchApps([example, broken, fresh])).toEqual([
    { id: 'example', name: 'Example App' },
    { id: 'fresh', name: 'Fresh' },
  ]);
});

describe('choosing what to watch', () => {
  test('starts with adding an application while none is saved', () => {
    expect(step([])).toEqual({ kind: 'no-applications', unreadable: false });
  });

  test('says so when applications are saved but none of them reads', () => {
    expect(step([broken])).toEqual({ kind: 'no-applications', unreadable: true });
  });

  test('asks which application while several are saved and none is chosen', () => {
    expect(step([example, player])).toEqual({ kind: 'choosing' });
  });

  test('takes the only saved application without asking', () => {
    expect(step([fresh]).kind).toBe('value');
    expect(step([example, broken]).kind).toBe('pick');
  });

  test('needs a value while the chosen application has none', () => {
    const at = step([example, fresh], { chosen: 'fresh' });
    expect(at.kind).toBe('value');
    expect('app' in at ? at.app.name : null).toBe('Fresh');
    expect('lost' in at && at.lost).toBe(false);
  });

  test("offers only the chosen application's values", () => {
    const at = step([example, player], { chosen: 'player' });
    expect(at.kind).toBe('pick');
    expect('values' in at ? at.values.map((choice) => choice.value.id) : null).toEqual(['icon']);
  });

  test('is ready once a saved value of the application is picked', () => {
    const at = step([example, player], { draft: { ...EMPTY_DRAFT, source: { app: 'example', value: 'status' } } });
    expect(at.kind).toBe('ready');
    expect('choice' in at ? at.choice.value.name : null).toBe('Status');
  });

  test('asks for a value again when the watched one is not saved any more', () => {
    const gone = { ...EMPTY_DRAFT, source: { app: 'example', value: 'gone' } };
    expect(step([example, player], { draft: gone })).toMatchObject({ kind: 'pick', lost: false });
    const none = { ...EMPTY_DRAFT, source: { app: 'fresh', value: 'gone' } };
    expect(step([fresh, player], { draft: none })).toMatchObject({ kind: 'value', lost: false });
  });

  test("says so when the watched value's application cannot be read", () => {
    const draft = { ...EMPTY_DRAFT, source: { app: 'broken', value: 'progress' } };
    expect(step([example, broken], { draft })).toEqual({ kind: 'missing', id: 'broken', added: false });
  });
});

describe('what a flow just saved', () => {
  test('is awaited until a read of the saved lists that started after it answers', () => {
    const arriving: WatchStep = { kind: 'arriving', id: 'player', error: null };
    expect(step([example], { chosen: 'player', handed: handedOver(null) })).toEqual(arriving);
    expect(step([], { chosen: 'player', handed: handedOver(null) })).toEqual(arriving);
    expect(step([example], { chosen: 'example', handed: handedOver('hull') })).toEqual({ ...arriving, id: 'example' });
  });

  test('is awaited with the reason while the saved lists cannot be read', () => {
    const at = step([example], { chosen: 'example', handed: handedOver('hull'), readError: 'access is denied' });
    expect(at).toEqual({ kind: 'arriving', id: 'example', error: 'access is denied' });
  });

  test('is missing once a newer read answers without the application', () => {
    expect(step([example], { chosen: 'player', handed: handedBefore(null) })).toEqual({
      kind: 'missing',
      id: 'player',
      added: true,
    });
  });

  test('is lost once a newer read answers without the value, and the other values stay to pick', () => {
    expect(step([example], { chosen: 'example', handed: handedBefore('hull') })).toMatchObject({
      kind: 'pick',
      lost: true,
    });
    expect(step([fresh], { chosen: 'fresh', handed: handedBefore('hull') })).toMatchObject({
      kind: 'value',
      lost: true,
    });
    // A value that is listed is there to pick, not lost.
    expect(step([withHull], { chosen: 'example', handed: handedBefore('hull') })).toMatchObject({
      kind: 'pick',
      lost: false,
    });
  });

  test('an application that is listed is the next step whatever read listed it', () => {
    expect(step([fresh], { chosen: 'fresh', handed: handedOver(null) })).toMatchObject({ kind: 'value', lost: false });
    expect(step([example], { chosen: 'example', handed: handedBefore(null) })).toMatchObject({
      kind: 'pick',
      lost: false,
    });
  });

  test('a value is picked once the saved values list it', () => {
    const choices = valueChoices([withHull, player]);
    expect(arrived({ choices, chosen: 'example', handed: handedOver('hull') })?.value.name).toBe('Hull');
    expect(arrived({ choices, chosen: 'player', handed: handedBefore('icon') })?.kind).toBe('flag');
  });

  test('a value is not picked before the lists have it, nor from another application', () => {
    const choices = valueChoices([example, player]);
    expect(arrived({ choices, chosen: 'example', handed: handedOver('hull') })).toBeNull();
    expect(arrived({ choices, chosen: 'player', handed: handedOver('progress') })).toBeNull();
    expect(arrived({ choices: [], chosen: 'player', handed: handedOver('icon') })).toBeNull();
  });

  test('nothing is picked when no flow saved a value', () => {
    const choices = valueChoices([example, player]);
    expect(arrived({ choices, chosen: 'player', handed: null })).toBeNull();
    expect(arrived({ choices, chosen: 'player', handed: handedOver(null) })).toBeNull();
    expect(arrived({ choices, chosen: null, handed: handedOver('icon') })).toBeNull();
  });
});

describe('saving while a value a flow saved is awaited', () => {
  // The automation watched Progress, and a value flow just saved Hull for the same application.
  const back = returned(watchesProgress, 'example', handedOver('hull'));

  test('has no value to save, so the old one cannot be saved in its place', () => {
    expect(back.source).toBeNull();
    const built = buildAutomation(back, valueChoices([example]), '', [example]);
    expect(built).toEqual({ ok: false, next: 'Pick the value to watch.' });
    const at = step([example], { draft: back, chosen: 'example', handed: handedOver('hull') });
    expect(readiness(built, at)).toEqual({ text: 'Reading what you saved…', ready: false });
  });

  test('saves nothing while it waits, whatever the draft would build', () => {
    const built = buildAutomation(watchesProgress, valueChoices([example]), '', [example]);
    expect(built.ok).toBe(true);
    const at = step([example], { draft: watchesProgress, chosen: 'example', handed: handedOver('hull') });
    expect(readiness(built, at)).toEqual({ text: 'Reading what you saved…', ready: false });
  });

  test('builds with the new value once the saved values list it', () => {
    const choices = valueChoices([withHull]);
    const landed = arrived({ choices, chosen: 'example', handed: handedOver('hull') });
    if (landed === null) {
      throw new Error('the value is listed');
    }
    const picked = withSource(back, landed);
    const built = buildAutomation(picked, choices, '', [withHull]);
    expect(built.ok && built.automation.when).toEqual({ app: 'example', value: 'hull', is: 'atLeast', target: 90 });
    const at = step([withHull], { draft: picked, chosen: 'example' });
    expect(readiness(built, at)).toEqual({ text: 'Ready to save.', ready: true });
  });

  test('says what the automation still needs otherwise', () => {
    const built = buildAutomation(EMPTY_DRAFT, valueChoices([example]), '', [example]);
    expect(readiness(built, step([example]))).toEqual({ text: 'Name the automation.', ready: false });
  });
});

describe('the draft when the editor shows again', () => {
  test('keeps its value when only an application of its own came back, or nothing did', () => {
    expect(returned(watchesProgress, 'example', null)).toBe(watchesProgress);
    expect(returned(watchesProgress, 'example', handedOver(null))).toBe(watchesProgress);
    expect(returned(watchesProgress, null, null)).toBe(watchesProgress);
    expect(returned(EMPTY_DRAFT, 'player', null)).toBe(EMPTY_DRAFT);
  });

  test('drops a value of another application than the one that came back', () => {
    expect(returned(watchesProgress, 'player', handedOver(null))).toEqual({ ...watchesProgress, source: null });
    expect(returned(watchesProgress, 'player', null)).toEqual({ ...watchesProgress, source: null });
  });
});

describe('the guide to the next step', () => {
  const guide = (apps: readonly AppSummary[], more: Partial<Watching> = {}, picked: string | null = null) =>
    watchGuide(step(apps, more), picked);

  test('says what to do at each step, and opens a flow only when nothing in the editor is next', () => {
    const waits = { chosen: 'player', handed: handedOver(null) };
    const unreadable = { ...EMPTY_DRAFT, source: { app: 'broken', value: 'progress' } };
    const steps: readonly (readonly [
      readonly AppSummary[],
      Partial<Watching>,
      'application' | 'value' | null,
      boolean,
      string,
    ])[] = [
      [[], {}, 'application', false, 'no application is saved yet'],
      [[broken], {}, 'application', true, 'None of the saved applications can be read'],
      [[example, player], {}, null, false, 'choose the application'],
      [[example, player], { chosen: 'player' }, null, false, 'the value of Player'],
      [[fresh], {}, 'value', false, 'make a value for Fresh'],
      [[example], waits, null, false, 'Reading what you saved'],
      [[example], { ...waits, readError: 'access is denied' }, null, true, 'access is denied.'],
      [[example], { chosen: 'player', handed: handedBefore(null) }, null, true, 'The application you saved'],
      [[example], { chosen: 'example', handed: handedBefore('hull') }, null, true, "among Example App's values"],
      [[fresh], { chosen: 'fresh', handed: handedBefore('hull') }, 'value', true, "among Fresh's values"],
      [[example, broken], { draft: unreadable }, null, true, 'The application this automation watches'],
    ];
    for (const [apps, more, opens, warn, words] of steps) {
      const at = guide(apps, more);
      expect({ words, opens: at?.opens, warn: at?.warn }).toEqual({ words, opens, warn });
      expect(at?.text).toContain(words);
    }
  });

  test('names the value a flow just saved once it is picked, and is silent for any other', () => {
    const ready = { draft: watchesProgress };
    expect(guide([example], ready, 'progress')).toEqual({
      text: 'Progress is picked. Say how it compares.',
      opens: null,
      warn: false,
    });
    expect(guide([example], ready, 'status')).toBeNull();
    expect(guide([example], ready)).toBeNull();
  });
});
