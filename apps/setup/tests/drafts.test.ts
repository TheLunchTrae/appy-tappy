import { describe, expect, test } from 'bun:test';

import type { AppSummary, DraftDef, DraftKind, DraftSummary, ReferenceDef } from '../src/lib/bindings.ts';
import { newAction } from '../src/lib/actions.ts';
import { EMPTY_DRAFT as EMPTY_AUTOMATION, unfinished, valueChoices } from '../src/lib/automation.ts';
import {
  type CaptureSetup,
  captureMissing,
  captureProblem,
  finishedWith,
  fixOutdated,
  keptForReference,
  referenceForValue,
  referenceWait,
  refreshedEditing,
  startEditing,
  keptSetup,
  labeledCharacters,
  regionOnStage,
  restoreSetup,
  shownOnStep,
  storeSetup,
} from '../src/lib/captureDraft.ts';
import { type Draft, EMPTY_DRAFT, NEEDS_REFERENCE, fixDraft } from '../src/lib/check.ts';
import {
  DRAFT_FORMAT,
  draftOfSaved,
  draftProblem,
  draftsOf,
  draftsWith,
  isKept,
  keep,
  newDrafts,
  removalLoses,
  unfinishedText,
} from '../src/lib/drafts.ts';
import { DIGITS } from '../src/lib/expected.ts';
import { stageHint } from '../src/lib/stageHint.ts';
import { type AppSetup, startAppSetup, unfinishedApp } from '../src/lib/matching.ts';

const apps: readonly AppSummary[] = [
  {
    id: 'example',
    file: {
      format: 1,
      name: 'Example App',
      window: {
        title: 'Example App',
        class: 'ExampleWindow',
        executable: 'Example.exe',
        mustMatch: { title: false, class: false },
        fallback: 'none',
      },
      sizeChanges: 'often',
      antiCheat: 'unknown',
      values: [
        {
          id: 'progress',
          name: 'Progress',
          origin: { kind: 'byHand' } as const,
          screen: {
            windowSize: { width: 100, height: 50 },
            region: { x: 0, y: 0, width: 10, height: 10 },
            check: { kind: 'number', reference: 'percent', whole: false },
            fixes: [],
          },
        },
      ],
      references: [],
    },
    error: null,
    windows: [],
    running: null,
  },
];

/** What a new value's capture has set up before the user does anything. */
const EMPTY_SETUP: CaptureSetup = {
  valueName: '',
  step: 'where',
  mayMove: false,
  editing: null,
  draft: EMPTY_DRAFT,
};

function def(kind: DraftKind, state: unknown, changes: string | null = null, app: string | null = null): DraftDef {
  return { kind, app, changes, name: 'Draft', missing: [], pictures: [], state };
}

function summary(id: string, draft: DraftDef | null): DraftSummary {
  return { id, draft, problem: draft === null ? 'Its file is not valid: bad.' : null, screenshots: 0 };
}

describe('what a draft keeps', () => {
  test('only the same format and kind is read back', () => {
    const kept = keep('application', { name: 'Example' });
    expect(kept.format).toBe(DRAFT_FORMAT);
    expect(isKept(kept, 'application')).toBe(true);
    expect(isKept(kept, 'automation')).toBe(false);
    expect(isKept({ ...kept, format: DRAFT_FORMAT + 1 }, 'application')).toBe(false);
    expect(isKept({ format: DRAFT_FORMAT, kind: 'application' }, 'application')).toBe(false);
    expect(isKept(null, 'application')).toBe(false);
  });

  test('a capture keeps its boxes and drops the recording readings', () => {
    const region = { x: 1, y: 2, width: 3, height: 4 };
    const setup: CaptureSetup = {
      ...EMPTY_SETUP,
      valueName: 'Score',
      step: 'how',
      draft: { ...EMPTY_DRAFT, boxes: [{ id: 0, screenshot: 0, region, text: '12' }], recorded: new Map([[3, '45']]) },
    };
    // The draft goes through JSON, as the file keeps it.
    const kept: unknown = JSON.parse(JSON.stringify(keep('value', storeSetup(setup))));
    const back = keptSetup(def('value', kept));
    expect(back?.valueName).toBe('Score');
    expect(back?.step).toBe('how');
    expect(back?.draft.boxes).toEqual([{ id: 0, screenshot: 0, region, text: '12' }]);
    expect(back?.draft.recorded.size).toBe(0);
    expect(keptSetup(def('reference', kept))).toBeNull();
    expect(restoreSetup(storeSetup(setup)).draft.boxes).toEqual(setup.draft.boxes);
  });

  test('a capture comes back with everything it set up, but for what belongs to a recording', () => {
    const region = { x: 3, y: 4, width: 20, height: 10 };
    // Every field of the check's draft, each away from what a new value starts with.
    const draft: Draft = {
      kind: 'state',
      region,
      drawnOn: 2,
      pin: { kind: 'byHand', pin: 'bottomRight' },
      tolerance: 7,
      boxes: [
        { id: 0, screenshot: 0, region, text: '12%' },
        { id: 3, screenshot: 2, region: { x: 1, y: 2, width: 3, height: 4 }, text: '99' },
      ],
      recorded: new Map([[3, '45']]),
      dropped: ['ref-percent-1.png'],
      filled: { red: 1, green: 2, blue: 3 },
      empty: { red: 4, green: 5, blue: 6 },
      color: { red: 7, green: 8, blue: 9 },
      states: [
        {
          name: 'Paused',
          screenshot: 0,
          steps: [
            { kind: 'snap', region, combine: 'add' },
            { kind: 'click', x: 5, y: 6, combine: 'remove' },
          ],
        },
      ],
      stateNames: ['Playing'],
      colorMatch: 31,
      ignoreBackground: false,
      reference: 'percent',
      whole: true,
      characters: ['1', '%'],
    };
    const drawn: Readonly<Record<string, unknown>> = { ...draft };
    for (const [key, start] of Object.entries(EMPTY_DRAFT)) {
      expect([key, drawn[key]]).not.toEqual([key, start]);
    }
    const setup: CaptureSetup = {
      valueName: 'Score',
      step: 'how',
      mayMove: true,
      editing: {
        existing: null,
        name: 'Digits',
        reads: ['1', '2', '%'],
        guesses: false,
      },
      draft,
    };
    const made: Readonly<Record<string, unknown>> = { ...setup };
    for (const [key, start] of Object.entries(EMPTY_SETUP)) {
      expect([key, made[key]]).not.toEqual([key, start]);
    }
    const kept: unknown = JSON.parse(JSON.stringify(keep('value', storeSetup(setup))));
    expect(keptSetup(def('value', kept))).toEqual({ ...setup, draft: { ...draft, recorded: new Map(), dropped: [] } });
  });
});

describe('the shape a draft keeps', () => {
  // A draft keeps each flow's state as it is. When one of these lists changes, raise DRAFT_FORMAT, so drafts kept in
  // the older shape say they were saved by another version instead of opening with fields missing.
  test('is the one this format names', () => {
    expect(DRAFT_FORMAT).toBe(12);
    expect(Object.keys(startEditing(null)).sort()).toEqual(['existing', 'guesses', 'name', 'reads']);
    expect(Object.keys(EMPTY_AUTOMATION).sort()).toEqual([
      'actions',
      'cooldown',
      'enabled',
      'flag',
      'is',
      'name',
      'number',
      'release',
      'source',
      'state',
      'undo',
    ]);
    expect(Object.keys(newAction(0, 'click')).sort()).toEqual([
      'app',
      'at',
      'button',
      'clickApp',
      'command',
      'delivery',
      'key',
      'keys',
      'kind',
      'opens',
      'percent',
      'returnFocus',
      'sound',
      'target',
    ]);
    const application: AppSetup = startAppSetup(null, null);
    expect(Object.keys(application).sort()).toEqual(['antiCheat', 'name', 'sizeChanges', 'window']);
    const stored = storeSetup(EMPTY_SETUP);
    expect(Object.keys(stored).sort()).toEqual(['draft', 'editing', 'mayMove', 'step', 'valueName']);
    expect(Object.keys(stored.draft).sort()).toEqual([
      'boxes',
      'characters',
      'color',
      'colorMatch',
      'drawnOn',
      'dropped',
      'empty',
      'filled',
      'ignoreBackground',
      'kind',
      'pin',
      'reference',
      'region',
      'stateNames',
      'states',
      'tolerance',
      'whole',
    ]);
  });
});

describe('why a draft cannot be finished', () => {
  test('another version, a missing application, or a missing fixed value', () => {
    expect(draftProblem(def('automation', { format: 0 }), apps)).toBe(
      'It was saved by another version of AppyTappy Setup, so it cannot be finished here.',
    );
    expect(draftProblem(def('automation', keep('automation', {})), apps)).toBeNull();
    expect(draftProblem(def('value', keep('value', {}), null, 'gone'), apps)).toBe(
      'Its application is no longer saved.',
    );
    expect(draftProblem(def('value', keep('value', {}), null, 'example'), apps)).toBeNull();
    const unreadable: readonly AppSummary[] = [{ ...apps[0]!, file: null, error: 'Its file is not valid.' }];
    expect(draftProblem(def('value', keep('value', {}), null, 'example'), unreadable)).toBe(
      "Its application's file cannot be read.",
    );
    expect(draftProblem(def('fix', keep('fix', {}), 'gone', 'example'), apps)).toBe(
      'The value it fixes is no longer saved.',
    );
    expect(draftProblem(def('fix', keep('fix', {}), 'progress', 'example'), apps)).toBeNull();
  });

  test('what is left reads as sentences', () => {
    expect(unfinishedText([])).toBe('Ready to finish.');
    expect(unfinishedText(['Name the value.', 'Add an action.'])).toBe('Not finished. Name the value. Add an action.');
  });
});

describe('which list a draft shows in', () => {
  const drafts = [
    summary('a', def('automation', keep('automation', {}))),
    summary('b', def('automation', keep('automation', {}), 'saved')),
    summary('c', def('automation', keep('automation', {}), 'deleted')),
    summary('d', def('reference', keep('reference', {}), 'saved', 'example')),
    summary('e', null),
  ];

  test('a draft of changes belongs to its saved item, in its application', () => {
    expect(draftOfSaved(drafts, 'automation', 'saved')?.id).toBe('b');
    expect(draftOfSaved(drafts, 'automation', 'other')).toBeNull();
    expect(draftOfSaved(drafts, 'reference', 'saved', 'example')?.id).toBe('d');
    expect(draftOfSaved(drafts, 'reference', 'saved', 'elsewhere')).toBeNull();
  });

  test('new drafts, and drafts of items no longer saved, get rows of their own', () => {
    expect(newDrafts(drafts, 'automation', (id) => id === 'saved').map((each) => each.id)).toEqual(['a', 'c']);
    expect(draftsOf(drafts, 'automation')).toHaveLength(3);
    expect(draftsOf(null, 'automation')).toEqual([]);
  });
});

describe('what an unfinished item still needs', () => {
  test('an automation needs a name, a value, and an action first', () => {
    const choices = valueChoices(apps);
    expect(unfinished({ ...EMPTY_AUTOMATION, actions: [] }, choices, apps)).toEqual([
      'Name the automation.',
      'Pick the value to watch.',
      'Add an action.',
    ]);
    const named = { ...EMPTY_AUTOMATION, name: 'Pause', source: { app: 'example', value: 'gone' }, actions: [] };
    expect(unfinished(named, choices, apps)).toEqual(['Pick the value to watch.', 'Add an action.']);
    const ready = {
      ...named,
      source: { app: 'example', value: 'progress' },
      number: '90',
      actions: [newAction(0)],
    };
    expect(unfinished(ready, choices, apps)).toEqual([]);
  });

  test('an application needs a window and a name', () => {
    expect(unfinishedApp({ name: ' ', window: null, sizeChanges: 'often', antiCheat: null })).toEqual([
      "Pick the application's window.",
      'Name the application.',
    ]);
  });

  test('a capture needs a name and a region, then what the check asks for', () => {
    const setup = EMPTY_SETUP;
    const next = { ok: false, next: 'Pick the reference.' } as const;
    expect(captureMissing(setup, next, false)).toEqual(['Name the value.', 'Draw the region where it shows.']);
    expect(captureMissing(setup, next, true)).toEqual(['Draw the region where it shows.']);
    const drawn = {
      ...setup,
      valueName: 'Score',
      draft: { ...EMPTY_DRAFT, region: { x: 0, y: 0, width: 4, height: 4 } },
    };
    expect(captureMissing(drawn, next, false)).toEqual(['Pick the reference.']);
    const editing = {
      ...drawn,
      editing: { existing: null, name: '', reads: [], guesses: false },
    };
    expect(captureMissing(editing, next, false)).toEqual(['Name the reference.']);
  });

  test('a reference draft lists each labeled character once', () => {
    const setup = {
      ...EMPTY_SETUP,
      draft: {
        ...EMPTY_DRAFT,
        boxes: [
          { id: 0, screenshot: 0, region: { x: 0, y: 0, width: 4, height: 2 }, text: '12' },
          { id: 1, screenshot: 0, region: { x: 9, y: 0, width: 4, height: 2 }, text: '2 3' },
          { id: 2, screenshot: 1, region: { x: 0, y: 0, width: 4, height: 2 }, text: '' },
        ],
      },
    };
    expect(labeledCharacters(setup)).toBe('1 2 3');
  });
});

describe('a draft and what it belongs to', () => {
  const progress = apps[0]!.file!.values[0]!;
  const fixOf = (draft: Draft): DraftDef =>
    def('fix', JSON.parse(JSON.stringify(keep('fix', storeSetup({ ...EMPTY_SETUP, draft })))), 'progress', 'example');

  test('a fix whose value was changed since no longer fits it, and can only be deleted', () => {
    const fits = fixOf(fixDraft(progress.screen.check));
    expect(fixOutdated(fits, progress)).toBe(false);
    expect(captureProblem(fits, apps)).toBeNull();
    // The reference a fix reads with is its own choice, so another one still fits.
    expect(fixOutdated(fixOf({ ...fixDraft(progress.screen.check), reference: 'other' }), progress)).toBe(false);
    expect(fixOutdated(fixOf({ ...fixDraft(progress.screen.check), tolerance: 173 }), progress)).toBe(false);
    // What a number counts and which characters it reads are the value's, which a fix follows.
    const whole = { ...progress.screen.check, whole: true };
    expect(fixOutdated(fits, { ...progress, screen: { ...progress.screen, check: whole } })).toBe(true);
    const digits = { ...progress.screen.check, characters: '0123456789' };
    expect(fixOutdated(fits, { ...progress, screen: { ...progress.screen, check: digits } })).toBe(true);
    expect(fixOutdated(fixOf(fixDraft(digits)), { ...progress, screen: { ...progress.screen, check: digits } })).toBe(
      false,
    );
    const bar = {
      kind: 'barFill' as const,
      filled: { red: 1, green: 2, blue: 3 },
      empty: { red: 4, green: 5, blue: 6 },
    };
    const asBar = fixOf(fixDraft(bar));
    expect(fixOutdated(asBar, progress)).toBe(true);
    expect(captureProblem(asBar, apps)).toBe('The value it fixes was changed since, so this fix no longer fits it.');
    // The same kind with another color is another way to read it too.
    const recolored = {
      ...progress,
      screen: { ...progress.screen, check: { ...bar, filled: { red: 9, green: 9, blue: 9 } } },
    };
    expect(fixOutdated(asBar, recolored)).toBe(true);
    expect(fixOutdated(asBar, { ...progress, screen: { ...progress.screen, check: bar } })).toBe(false);
    // A missing value comes first, and a value draft has nothing to be outdated against.
    expect(captureProblem({ ...asBar, changes: 'gone' }, apps)).toBe('The value it fixes is no longer saved.');
    expect(fixOutdated({ ...asBar, kind: 'value' }, progress)).toBe(false);
  });

  test('a fix with an old color or state tolerance cannot preview settings it would not save', () => {
    for (const check of [
      { kind: 'color' as const, color: { red: 1, green: 2, blue: 3 }, tolerance: 7 },
      { kind: 'state' as const, states: [{ name: 'Shown', image: 'status-1.png' }], tolerance: 7 },
    ]) {
      const saved = { ...progress, screen: { ...progress.screen, check } };
      const kept = fixOf(fixDraft(check));
      expect(fixOutdated(kept, saved)).toBe(false);
      expect(fixOutdated(kept, { ...saved, screen: { ...saved.screen, check: { ...check, tolerance: 8 } } })).toBe(
        true,
      );
    }
  });

  test('a reference editor a draft kept open goes on from the reference as it is saved now', () => {
    const saved = {
      id: 'percent',
      name: 'Percent',
      origin: { kind: 'byHand' } as const,
      ink: { red: 0, green: 0, blue: 0 },
      tolerance: 0,
      guesses: false,
      samples: [],
    };
    const taught = { ...saved, tolerance: 12 };
    const editing = { existing: saved, name: 'Percent', reads: [], guesses: false };
    expect(refreshedEditing(editing, [taught])).toEqual({ ...editing, existing: taught });
    // A reference deleted since is made as a new one, and a new one stays new.
    expect(refreshedEditing(editing, [])).toEqual({ ...editing, existing: null });
    const fresh = { ...editing, existing: null };
    expect(refreshedEditing(fresh, [taught])).toBe(fresh);
    expect(refreshedEditing(null, [taught])).toBeNull();
  });

  test('a resumed draft reviews removals again even when picture names and labels were reused', () => {
    const saved = {
      id: 'percent',
      name: 'Percent',
      origin: { kind: 'byHand' } as const,
      tolerance: 40,
      guesses: false,
      samples: [{ image: 'ref-percent-2.png', text: '1' }],
    };
    const draft = { ...EMPTY_DRAFT, dropped: ['ref-percent-2.png'] };
    const setup = { ...EMPTY_SETUP, editing: { existing: saved, name: 'Percent', reads: [], guesses: false }, draft };
    // Two replacements can give a different picture the same name and label.
    const reused = { ...saved, guesses: false, samples: [{ image: 'ref-percent-2.png', text: '1' }] };
    for (const current of [undefined, saved, reused, null]) {
      expect(restoreSetup(storeSetup(setup), current).draft.dropped).toEqual([]);
    }
    expect(restoreSetup(storeSetup(setup), reused).editing?.existing).toBe(reused);
  });

  test('the newest draft of a saved item is the one finished', () => {
    const both = [
      summary('a', def('application', keep('application', {}), 'example')),
      summary('b', def('application', keep('application', {}), 'example')),
    ];
    expect(draftOfSaved(both, 'application', 'example')?.id).toBe('b');
  });

  test('removing an application says what goes with it', () => {
    const drafts = [
      summary('a', def('value', keep('value', {}), null, 'example')),
      summary('b', def('fix', keep('fix', {}), 'progress', 'example')),
      summary('c', def('application', keep('application', {}), 'example')),
      summary('d', def('application', keep('application', {}), 'other')),
      summary('e', def('automation', keep('automation', {}), 'example')),
      summary('f', null),
    ];
    expect(draftsWith(drafts, 'example')).toBe(3);
    expect(draftsWith(null, 'example')).toBe(0);
    expect(removalLoses(0, 0)).toBe('This cannot be undone.');
    expect(removalLoses(1, 0)).toBe('Its value goes with it, and this cannot be undone.');
    expect(removalLoses(0, 1)).toBe('Its draft goes with it, and this cannot be undone.');
    expect(removalLoses(2, 0)).toBe('Its 2 values go with it, and this cannot be undone.');
    expect(removalLoses(1, 1)).toBe('Its value and draft go with it, and this cannot be undone.');
    expect(removalLoses(2, 3)).toBe('Its 2 values and 3 drafts go with it, and this cannot be undone.');
  });
});

test("entering Where to read shows the screenshot the value's region is drawn on, which is the one it lists", () => {
  // Screenshot 5 was selected in a later step; the region is drawn on 2.
  expect(shownOnStep('where', 2, 5)).toBe(2);
  expect(shownOnStep('where', 2, null)).toBe(2);
  // With no region drawn, and in the other steps, what shows stays.
  expect(shownOnStep('where', null, 5)).toBe(5);
  expect(shownOnStep('how', 2, 5)).toBe(5);
});

test("a number's second step leaves its region to Where to read, unless a recording of it runs", () => {
  expect(regionOnStage('where', 'number', false)).toBe(true);
  expect(regionOnStage('how', 'number', false)).toBe(false);
  expect(regionOnStage('how', 'number', true)).toBe(true);
  // Other checks read colors and looks inside the region in their second step.
  expect(regionOnStage('how', 'state', false)).toBe(true);
  const onScreenshot = {
    recording: null,
    selected: 2,
    shotCount: 1,
    picking: false,
    liveError: null,
    shortcut: 'F9',
    tool: 'box',
    area: false,
    otherSize: false,
    drawnAt: null,
    boxBlock: null,
  } as const;
  expect(stageHint({ ...onScreenshot, drawing: 'none' })).toBe('Go back to Where to read to change the region.');
  expect(stageHint({ ...onScreenshot, selected: null, drawing: 'none' })).toBe(
    'Go back to Where to read to change the region.',
  );
  expect(stageHint({ ...onScreenshot, drawing: 'region' })).toStartWith('Drag to draw a region.');
  expect(stageHint({ ...onScreenshot, selected: null, drawing: 'live', drawnAt: '1920 × 1080' })).toStartWith(
    'Drag over the window at 1920 × 1080 where the value shows;',
  );
  // A reference's box goes on a screenshot at the size it reads at.
  expect(stageHint({ ...onScreenshot, selected: null, drawing: 'liveBoxes', drawnAt: '1920 × 1080' })).toStartWith(
    'Drag over the window at 1920 × 1080 around some characters to draw a box;',
  );
});

test('the characters a reference reads start as saved, else as the digits', () => {
  const saved = { id: 'percent', name: 'Percent', origin: { kind: 'byHand' } as const, guesses: false, samples: [] };
  expect(startEditing(null).reads).toEqual(['0', '1', '2', '3', '4', '5', '6', '7', '8', '9']);
  expect(startEditing({ ...saved, characters: '% 1' }).reads).toEqual(['1', '%']);
  // A saved reference that names none reads every character it learns, and goes on doing so.
  expect(startEditing(saved).reads).toEqual([]);
});

test('a reference goes on guessing as it was saved, and a new one guesses nothing', () => {
  const saved = { id: 'percent', name: 'Percent', origin: { kind: 'byHand' } as const, guesses: true, samples: [] };
  expect(startEditing(saved).guesses).toBe(true);
  expect(startEditing({ ...saved, guesses: false }).guesses).toBe(false);
  expect(startEditing(null).guesses).toBe(false);
});

describe('a value kept without a reference', () => {
  const region = { x: 4, y: 2, width: 20, height: 8 };
  const number: CaptureSetup = {
    ...EMPTY_SETUP,
    valueName: 'Progress',
    step: 'how',
    draft: { ...EMPTY_DRAFT, region, drawnOn: 3, characters: ['1', '%'] },
  };
  const kept = (setup: CaptureSetup, kind: DraftKind = 'value', missing = [NEEDS_REFERENCE]): DraftDef => ({
    ...def(kind, keep(kind, storeSetup(setup)), null, 'example'),
    missing,
  });
  const reference = (id: string, text: string, characters?: string): ReferenceDef => ({
    id,
    name: id,
    origin: { kind: 'byHand' },
    guesses: false,
    samples: text === '' ? [] : [{ image: `${id}.png`, text }],
    ...(characters === undefined ? {} : { characters }),
  });

  test('waits for a reference that reads every character it needs, and is ready with the newest', () => {
    const digits = reference('digits', '0123456789', '0 1 2 3 4 5 6 7 8 9');
    const empty = reference('empty', '');
    const percent = reference('percent', '1%');
    const later = reference('later', '1 %');
    expect(referenceWait(kept(number), [])).toEqual({ kind: 'waiting' });
    // One that reads too few characters, has yet to learn one, or learned none yet, does not fit.
    expect(referenceWait(kept(number), [digits, empty, reference('ones', '1')])).toEqual({ kind: 'waiting' });
    expect(referenceWait(kept(number), [percent, digits, later])).toEqual({ kind: 'ready', reference: later });
  });

  test('only a new number without a reference waits for one', () => {
    const percent = reference('percent', '1%');
    expect(referenceWait(kept({ ...number, draft: { ...number.draft, reference: 'percent' } }), [percent])).toEqual({
      kind: 'none',
    });
    expect(referenceWait(kept({ ...number, draft: { ...number.draft, kind: 'color' } }), [percent])).toEqual({
      kind: 'none',
    });
    expect(referenceWait(kept(number, 'fix'), [percent])).toEqual({ kind: 'none' });
    // A draft that still needs its name or region first finishes as any draft does.
    expect(referenceWait(kept({ ...number, valueName: '' }, 'value', ['Name the value.']), [percent])).toEqual({
      kind: 'none',
    });
  });

  test('Save value keeps it as a draft only when the reference is all it still needs', () => {
    expect(keptForReference(true, 0, [NEEDS_REFERENCE])).toBe(true);
    expect(keptForReference(false, 0, [NEEDS_REFERENCE])).toBe(false);
    expect(keptForReference(true, null, [NEEDS_REFERENCE])).toBe(false);
    expect(keptForReference(true, 0, ['Name the value.'])).toBe(false);
    expect(keptForReference(true, 0, [])).toBe(false);
  });

  test('finishes on Characters with the reference picked', () => {
    const finished = finishedWith({ id: 'draft-1', def: kept(number) }, 'percent');
    const setup = keptSetup(finished.def);
    expect(finished.id).toBe('draft-1');
    expect(setup?.step).toBe('how');
    expect(setup?.draft.reference).toBe('percent');
    expect(setup?.draft.characters).toEqual(['1', '%']);
  });

  test("opens a reference's draft with one box at the value's region, reading what the value needs", () => {
    const made = referenceForValue('example', number);
    const setup = made === null ? null : keptSetup(made);
    expect(made).toMatchObject({ kind: 'reference', app: 'example', changes: null });
    expect(setup?.editing).toEqual({ existing: null, name: '', reads: ['1', '%'], guesses: false });
    expect(setup?.draft.boxes).toEqual([{ id: 0, screenshot: 3, region, text: '' }]);
    const anything = referenceForValue('example', { ...number, draft: { ...number.draft, characters: [] } });
    expect((anything === null ? null : keptSetup(anything))?.editing?.reads).toEqual([...DIGITS.characters]);
    expect(referenceForValue('example', { ...number, draft: { ...number.draft, region: null } })).toBeNull();
  });
});
