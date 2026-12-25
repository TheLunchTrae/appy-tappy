// The saved application the page tests list, with its value and the automation that watches it.
import type { AppFile, AppSummary, AutomationSummary, ValueDef } from '../../src/lib/bindings.ts';
import { appFile, savedApp } from '../fixtures.ts';

export const ICON: ValueDef = {
  id: 'icon',
  name: 'Playback icon',
  origin: { kind: 'byHand' },
  screen: {
    windowSize: { width: 640, height: 480 },
    region: { x: 4, y: 5, width: 10, height: 10 },
    check: { kind: 'color', color: { red: 255, green: 255, blue: 255 }, tolerance: 10 },
    fixes: [],
  },
};

export const PAUSE: AutomationSummary = {
  automation: {
    id: 'pause',
    name: 'Pause music',
    enabled: true,
    when: { app: 'player', value: 'icon', is: 'equals', target: true },
    actions: [],
    undo: [],
    cooldownMs: 0,
    releaseMs: 1000,
  },
  problem: null,
};

export function player(parts: Partial<AppFile> = {}, windows: readonly number[] = []): AppSummary {
  return savedApp('player', appFile('Player', { values: [ICON], ...parts }), windows);
}

/** What the list pages take, doing nothing. A test passes what it is about after it. */
export const PAGE = {
  apps: [player()],
  automations: [PAUSE],
  drafts: [],
  loadError: null,
  draftsError: null,
  runtime: true,
  onChanged: async () => Promise.resolve(),
  onNew: () => undefined,
  onAdd: () => undefined,
  onChange: () => undefined,
  onEdit: () => undefined,
  onFinish: () => undefined,
  onDeleteDraft: async () => Promise.resolve(),
};
