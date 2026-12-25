import type { ReactNode } from 'react';

import type { Draft } from '../lib/check.ts';
import { hex } from '../lib/pixels.ts';
import { type SelectTool, SELECT_TOOLS, TOOL_NAMES } from '../lib/selection.ts';
import { BAR_COLORS_HINT } from '../lib/hints.ts';
import { ToleranceField, ToleranceRange } from './Fields.tsx';
import { Hint } from './Hint.tsx';

export type ColorTarget = 'filled' | 'empty' | 'color';

const TOOL_HELP: Readonly<Record<SelectTool, string | null>> = {
  box: null,
  snap: 'Drag a rough box around the thing. It shrinks to fit, and the plain background around and between its parts is left out. Shift+drag adds a part; Alt+drag removes one.',
  click:
    'Click the thing. The selection spreads over similar colors and fills any holes. Shift+click adds a part; Alt+click removes one.',
};

export function SelectFields({
  tool,
  colorMatch,
  canSelect,
  preview,
  onTool,
  onColorMatch,
}: {
  readonly tool: SelectTool;
  readonly colorMatch: number;
  readonly canSelect: boolean;
  /** How to see what the color match selects, under its slider, on a screen that remakes selections as it moves. */
  readonly preview?: ReactNode;
  readonly onTool: (tool: SelectTool) => void;
  readonly onColorMatch: (value: number) => void;
}) {
  const help = TOOL_HELP[tool];
  return (
    <>
      <div className="field">
        <span id="select-tool">Select with</span>
        <div className="seg" role="group" aria-labelledby="select-tool">
          {SELECT_TOOLS.map((option) => (
            <button
              key={option}
              type="button"
              aria-pressed={tool === option}
              onClick={() => {
                onTool(option);
              }}
            >
              {TOOL_NAMES[option].name}
              <small>{TOOL_NAMES[option].hint}</small>
            </button>
          ))}
        </div>
        {help === null ? null : <span className="note">{canSelect ? help : `Select a screenshot first. ${help}`}</span>}
      </div>
      {tool === 'box' ? null : (
        <div className="field">
          <label htmlFor="color-match">Color match</label>
          <ToleranceRange id="color-match" label="Color match" value={colorMatch} onChange={onColorMatch} />
          <span className="note">
            How close a color must be to count as the same. Raise it if the selection stops short; lower it if it spills
            over.
          </span>
        </div>
      )}
      {tool === 'box' ? null : preview}
    </>
  );
}

interface ColorProps {
  readonly draft: Draft;
  readonly picking: ColorTarget | null;
  readonly canPick: boolean;
  readonly preview: ReactNode;
  readonly onPicking: (target: ColorTarget | null) => void;
}

function PickedColor({
  target,
  label,
  hint,
  draft,
  picking,
  canPick,
  onPicking,
}: Omit<ColorProps, 'preview'> & { readonly target: ColorTarget; readonly label: string; readonly hint?: string }) {
  const color = draft[target];
  const pickingThis = picking === target;
  return (
    <div className="field">
      {hint === undefined ? (
        <span>{label}</span>
      ) : (
        <span className="name">
          <span>{label}</span>
          <Hint topic={label}>{hint}</Hint>
        </span>
      )}
      <div className="colorpick">
        <span className="chip">
          {color === null ? (
            'Not picked'
          ) : (
            <>
              <span className="swatch" style={{ background: hex(color) }} />
              {hex(color)}
            </>
          )}
        </span>
        <button
          type="button"
          className="btn small"
          aria-pressed={pickingThis}
          disabled={!canPick}
          title={canPick ? undefined : 'Select a screenshot first'}
          onClick={() => {
            onPicking(pickingThis ? null : target);
          }}
        >
          {pickingThis ? 'Cancel' : 'Pick'}
        </button>
      </div>
    </div>
  );
}

export function BarColorFields({ preview, ...colors }: ColorProps) {
  return (
    <>
      <PickedColor target="filled" label="Filled color" hint={BAR_COLORS_HINT} {...colors} />
      <PickedColor target="empty" label="Empty color" {...colors} />
      {preview}
    </>
  );
}

export function ColorFields({
  preview,
  onDraft,
  ...colors
}: ColorProps & { readonly onDraft: (update: (draft: Draft) => Draft) => void }) {
  return (
    <>
      <PickedColor target="color" label="Color to look for" {...colors} />
      <ToleranceField
        help="How far the region's average color may be."
        value={colors.draft.tolerance}
        onChange={(value) => {
          onDraft((current) => ({ ...current, tolerance: value }));
        }}
      />
      {preview}
    </>
  );
}
