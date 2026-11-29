import { describe, expect, test } from 'bun:test';

import { PANEL_LABEL } from '../src/lib/bindings.ts';
import { panelOf } from '../src/lib/panel.ts';

describe('panelOf', () => {
  test('names the application of a panel window and nothing else', () => {
    expect(panelOf(`${PANEL_LABEL}example-2`)).toBe('example-2');
    for (const label of ['main', PANEL_LABEL, 'panels', 'overlay-example', `x${PANEL_LABEL}example`]) {
      expect(panelOf(label)).toBeNull();
    }
  });
});
