import { useEffect, useRef, useState } from 'react';

import {
  type AppSummary,
  type AutomationSummary,
  type DraftSummary,
  NO_STATE,
  type SizeDef,
  type ValueDef,
  type ValueView,
} from '../lib/bindings.ts';
import { deleteValue, duplicateValue, errorText, markChecked, removeFix } from '../lib/api.ts';
import { keptByAutomations, usedBy } from '../lib/automation.ts';
import { readingText } from '../lib/reading.ts';
import { buildState, checkedText } from '../lib/build.ts';
import { DeleteActions } from '../components/DeleteActions.tsx';
import { DuplicateButton, useCopies } from '../components/DuplicateButton.tsx';
import { ExportShared } from '../components/ExportShared.tsx';
import { ImportShared } from '../components/ImportShared.tsx';
import { Hint } from '../components/Hint.tsx';
import { Question, useQuestion } from '../components/Question.tsx';
import { MARK_CHECKED_HINT } from '../lib/hints.ts';
import { hex } from '../lib/pixels.ts';
import { originText } from '../lib/sharing.ts';
import { background } from '../lib/repeat.ts';
import { focusIsFree, useRowGone } from '../lib/focus.ts';
import {
  FIX_HINT,
  NOW_HINT,
  type NowCell,
  nowCell,
  nowText,
  offersFix,
  REMOVE_FIX_HINT,
  regionText,
  sameSize,
  sizeText,
} from '../lib/sizes.ts';
import { type LiveApp, useLiveValues } from '../lib/useLiveValues.ts';
import type { Changing } from '../lib/flow.ts';
import { type Resumed, draftsOf } from '../lib/drafts.ts';
import { captureProblem, finishedWith, referenceWait } from '../lib/captureDraft.ts';
import { CHECKS, checkSummary } from '../lib/check.ts';
import { CaptureDraftRow } from '../components/Drafts.tsx';

/** What a page's draft rows need: every draft, the saved applications, and what Finish and Delete do. */
interface DraftRows {
  readonly apps: readonly AppSummary[];
  readonly onFinish: (resumed: Resumed) => void;
  readonly onDelete: (id: string) => Promise<void>;
}

/** The value and fix drafts, the first belonging to `app`, or with null to no application that is still listed. */
function valueDrafts(drafts: readonly DraftSummary[] | null, apps: readonly AppSummary[], app: string | null) {
  const saved = (id: string | null): boolean => apps.some((each) => each.id === id);
  return [...draftsOf(drafts, 'value'), ...draftsOf(drafts, 'fix')].filter((resumed) =>
    app === null ? !saved(resumed.def.app) : resumed.def.app === app,
  );
}

/** How many columns the table has, which the heading of each group of rows spans. */
const COLUMNS = 6;

interface ValueDraftProps {
  readonly list: readonly Resumed[];
  /** The application the drafts belong to, or null when it is no longer saved. */
  readonly app: AppSummary | null;
  readonly rows: DraftRows;
}

/**
 * A value or fix draft's rows, with as many cells as the table has columns. A number kept without a reference
 * finishes once its application has a reference it can read with, which Finish opens it with.
 */
function ValueDraftRows({ list, app, rows }: ValueDraftProps) {
  return list.map((resumed) => {
    const wait = referenceWait(resumed.def, app?.file?.references ?? []);
    const name = app?.file?.name ?? 'its application';
    return (
      <CaptureDraftRow
        key={resumed.id}
        resumed={resumed}
        problem={
          captureProblem(resumed.def, rows.apps) ??
          (wait.kind === 'waiting' ? `Needs a reference. Make one for ${name} on the References page.` : null)
        }
        ready={wait.kind === 'ready' ? `Ready to finish with ${wait.reference.name}.` : null}
        cells={(setup) => (
          <>
            <td className="note">{setup === null ? '' : CHECKS[setup.draft.kind].label}</td>
            <td className="note">
              {setup?.draft.region === null || setup === null ? 'No region yet' : 'Region drawn'}
            </td>
            <td className="note">Doesn&apos;t read</td>
            <td className="note">Can&apos;t be used until finished</td>
          </>
        )}
        onFinish={() => {
          rows.onFinish(wait.kind === 'ready' ? finishedWith(resumed, wait.reference.id) : resumed);
        }}
        onDelete={async () => {
          await rows.onDelete(resumed.id);
        }}
      />
    );
  });
}

interface AppRowsProps {
  readonly app: AppSummary;
  readonly automations: readonly AutomationSummary[] | null;
  /** What its values read now, or null while it has no window to read. */
  readonly live: LiveApp | null;
  readonly confirming: string | null;
  readonly onConfirm: (key: string | null) => void;
  readonly onDelete: (value: string) => Promise<void>;
  /** Whether the copy of a value is on its way. */
  readonly copying: (value: string) => boolean;
  /** Saves a copy of the value after it and its copies. */
  readonly onDuplicate: (value: string) => void;
  /** Asks to export the value in a file to share. */
  readonly onExport: (value: ValueDef) => void;
  readonly onMarkChecked: () => void;
  readonly onFix: (value: ValueDef) => void;
  readonly onEdit: (value: ValueDef) => void;
  readonly onRemoveFix: (value: string, size: SizeDef) => Promise<boolean>;
  /** Its value and fix drafts. */
  readonly drafts: readonly Resumed[];
  readonly rows: DraftRows;
}

interface NowProps {
  readonly value: ValueDef;
  readonly cell: NowCell;
  readonly size: SizeDef;
  readonly onFix: () => void;
  /** Removes the value's fix at `size`, and answers whether it did. */
  readonly onRemoveFix: () => Promise<boolean>;
}

/** A value's reading at the window's size now, or why it has none, with a way to fix it at that size. A state
 * check that matches none of its states may be right, so it shows as a note, not a warning. Remove fix asks first,
 * in its own place, about the fix at `size` alone. */
function NowCellView({ value, cell, size, onFix, onRemoveFix }: NowProps) {
  const tone = { reading: undefined, waiting: undefined, noState: 'note', unread: 'warn', notDrawn: 'warn' }[cell.kind];
  const fixed = cell.kind !== 'notDrawn' && cell.kind !== 'waiting' && cell.from === 'fixed';
  // The question is about the fix at `size`: the row gives the cell a key of the size, so a window that takes
  // another size starts the cell again, and what it asked goes with it.
  const [asking, setAsking] = useState(false);
  const [removing, setRemoving] = useState(false);
  useEffect(() => {
    // A question about a fix the cell reads from no more is not asked again when the cell reads from one later.
    if (!fixed && !removing) {
      setAsking(false);
    }
  }, [fixed, removing]);
  const { control, refs } = useQuestion<HTMLButtonElement>(asking && fixed);
  const fixButton = useRef<HTMLButtonElement>(null);
  // Whether the question's answer removed the fix, until the focus it left behind is placed.
  const removed = useRef(false);
  useEffect(() => {
    if (!removed.current || asking || fixed) {
      return;
    }
    removed.current = false;
    // The fix took Remove fix with it, which the question would give the focus back to.
    if (focusIsFree()) {
      fixButton.current?.focus();
    }
  }, [asking, fixed]);
  const label = `Remove the fix of ${value.name} at ${sizeText(size)}?`;
  return (
    <span className="now">
      <span className={tone}>{nowText(cell, size)}</span>
      {fixed ? <small className="note">fixed at this size</small> : null}
      {offersFix(cell) ? (
        <>
          <button ref={fixButton} type="button" className="btn small" onClick={onFix}>
            Fix at this size<span className="visually-hidden"> for {value.name}</span>
          </button>
          <Hint topic="Fix at this size">{FIX_HINT}</Hint>
        </>
      ) : null}
      {fixed && asking ? (
        <Question
          refs={refs}
          label={label}
          keepLabel="Keep"
          actLabel="Remove fix"
          busy={removing}
          onKeep={() => {
            setAsking(false);
          }}
          onAct={() => {
            setRemoving(true);
            background(
              onRemoveFix()
                .then((worked) => {
                  removed.current = worked;
                })
                .finally(() => {
                  setRemoving(false);
                  setAsking(false);
                }),
            );
          }}
        >
          {label} Its drawing at that size is lost.
        </Question>
      ) : null}
      {fixed && !asking ? (
        <>
          <button
            ref={control}
            type="button"
            className="btn small"
            onClick={() => {
              setAsking(true);
            }}
          >
            Remove fix<span className="visually-hidden"> of {value.name}</span>
          </button>
          <Hint topic="Remove fix">{REMOVE_FIX_HINT}</Hint>
        </>
      ) : null}
    </span>
  );
}

/** The reading of `view`, in a few words, and whether it is a state check that matched none of its states. */
function readingOf(view: ValueView | undefined): { readonly text: string; readonly noState: boolean } | null {
  if (view?.reading === undefined || view.reading === null) {
    return null;
  }
  const { reading } = view;
  return { text: readingText(reading), noState: reading.kind === 'state' && reading.value === NO_STATE };
}

/** The automations that use a value, in a few words. */
function usedByText(names: readonly string[] | null): string {
  if (names === null) {
    return '';
  }
  return names.length === 0 ? 'No automations yet' : names.join(', ');
}

function AppRows({
  app,
  automations,
  live,
  confirming,
  onConfirm,
  onDelete,
  copying,
  onDuplicate,
  onExport,
  onMarkChecked,
  onFix,
  onEdit,
  onRemoveFix,
  drafts,
  rows,
}: AppRowsProps) {
  const running = app.windows.length > 0;
  if (app.file === null) {
    return (
      <tbody>
        <tr className="group">
          <th colSpan={COLUMNS} scope="rowgroup">
            {app.id}
            <small className="warn">{app.error ?? 'This application could not be read.'}</small>
          </th>
        </tr>
        <ValueDraftRows list={drafts} app={app} rows={rows} />
      </tbody>
    );
  }
  const { file } = app;
  if (file.values.length === 0 && drafts.length === 0) {
    return null;
  }
  const build = buildState(file, app.running);
  const checked = checkedText(file, (at) => at.toLocaleDateString(undefined, { dateStyle: 'medium' }));
  const view = live?.kind === 'view' ? live.view : null;
  const size = view?.windowSize ?? null;
  return (
    <tbody>
      <tr className="group">
        <th colSpan={COLUMNS} scope="rowgroup">
          <span className={running ? 'dot running' : 'dot'} />
          {app.file.name}
          <small>
            {app.file.window.executable} · {running ? 'running' : 'not running'}
            {checked === null ? null : ` · ${checked}`}
            {size === null ? null : ` · ${sizeText(size)} now`}
          </small>
          {live?.kind === 'error' ? <small className="warn">{live.message}</small> : null}
          {view?.message === null || view?.message === undefined ? null : (
            <small className="note">{view.message}</small>
          )}
          {build === null ? null : (
            <div className="changed">
              <span className={build.kind === 'changed' ? 'warn' : 'note'}>
                {build.kind === 'changed'
                  ? `Changed since its values were checked (${build.change}). Check that each value still reads right.`
                  : 'Which build its values were checked against is not recorded yet.'}
              </span>
              <span className="with-hint">
                <button type="button" className="btn small" onClick={onMarkChecked}>
                  Mark as checked
                </button>
                <Hint topic="Mark as checked">{MARK_CHECKED_HINT}</Hint>
              </span>
            </div>
          )}
        </th>
      </tr>
      {app.file.values.map((value) => {
        const summary = checkSummary(value.screen.check, file.references);
        const key = `${app.id}/${value.id}`;
        const read = view?.values.find((shown) => shown.id === value.id);
        const cell =
          size === null ? null : nowCell(value.screen, file.sizeChanges, size, readingOf(read), read?.problem ?? null);
        return (
          <tr key={value.id}>
            <td>
              {value.name}
              {value.origin.kind === 'byHand' ? null : <span className="note origin">{originText(value.origin)}</span>}
            </td>
            <td>
              {summary.colors.map((color) => (
                <span key={hex(color)} className="swatch" style={{ background: hex(color) }} />
              ))}
              {summary.name}
            </td>
            <td className="note">{regionText(value.screen)}</td>
            <td>
              {cell === null || size === null ? (
                <span className="note">{running ? '' : 'Not running'}</span>
              ) : (
                <NowCellView
                  key={`${size.width}x${size.height}`}
                  value={value}
                  cell={cell}
                  size={size}
                  onFix={() => {
                    onFix(value);
                  }}
                  onRemoveFix={() => onRemoveFix(value.id, size)}
                />
              )}
            </td>
            <td className="note">{usedByText(automations === null ? null : usedBy(automations, app.id, value.id))}</td>
            <td className="end">
              <DeleteActions
                name={value.name}
                loses={
                  drafts.some((each) => each.def.kind === 'fix' && each.def.changes === value.id)
                    ? 'Its fix drafts go with it.'
                    : undefined
                }
                actLabel="Delete value"
                blocked={automations === null ? undefined : keptByAutomations(usedBy(automations, app.id, value.id))}
                confirming={confirming === key}
                onConfirm={(asking) => {
                  onConfirm(asking ? key : null);
                }}
                onDelete={() => onDelete(value.id)}
              >
                <button
                  type="button"
                  className="btn small"
                  onClick={() => {
                    onEdit(value);
                  }}
                >
                  Edit<span className="visually-hidden"> {value.name}</span>
                </button>
                <DuplicateButton
                  name={value.name}
                  busy={copying(value.id)}
                  onDuplicate={() => {
                    onDuplicate(value.id);
                  }}
                />
                <button
                  type="button"
                  className="btn small"
                  aria-label={`Export ${value.name}`}
                  onClick={() => {
                    onExport(value);
                  }}
                >
                  Export
                </button>
              </DeleteActions>
            </td>
          </tr>
        );
      })}
      <ValueDraftRows list={drafts} app={app} rows={rows} />
    </tbody>
  );
}

interface Props {
  readonly apps: readonly AppSummary[] | null;
  readonly automations: readonly AutomationSummary[] | null;
  readonly loadError: string | null;
  readonly onChanged: () => Promise<void>;
  readonly onNew: () => void;
  /** Opens the flow that fixes a saved value at its window's size now, or edits it. */
  readonly onChange: (changing: Changing) => void;
  /** Every saved draft, or null before they are read. */
  readonly drafts: readonly DraftSummary[] | null;
  readonly onFinish: (resumed: Resumed) => void;
  /** Deletes a draft; the page shows why when it fails. */
  readonly onDeleteDraft: (id: string) => Promise<void>;
}

/** The column's heading for what values read now: the window's size when every running window has the same. */
function nowHeading(live: ReadonlyMap<string, LiveApp>): string {
  const sizes = [...live.values()].flatMap((each) =>
    each.kind === 'view' && each.view.windowSize !== null ? [each.view.windowSize] : [],
  );
  const [first] = sizes;
  return first !== undefined && sizes.every((size) => sameSize(size, first))
    ? `At ${sizeText(first)} now`
    : "At the window's size now";
}

export function ValuesPage({
  apps,
  automations,
  loadError,
  onChanged,
  onNew,
  onChange,
  drafts,
  onFinish,
  onDeleteDraft,
}: Props) {
  const [confirming, setConfirming] = useState<string | null>(null);
  const [exporting, setExporting] = useState<{ readonly app: AppSummary; readonly value: ValueDef } | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const live = useLiveValues(apps);

  // Answers whether the fix is removed; the page says why when it is not.
  const unfix = async (app: string, value: string, size: SizeDef): Promise<boolean> => {
    try {
      await removeFix(app, value, size.width, size.height);
      setActionError(null);
      // The question stays until the fix is gone, so its buttons take no press meanwhile.
      await onChanged();
      return true;
    } catch (error: unknown) {
      setActionError(errorText(error));
      return false;
    }
  };

  const { heading, rowGone } = useRowGone<HTMLHeadingElement>();
  // The row says why when this fails.
  const remove = async (app: string, value: string): Promise<void> => {
    await deleteValue(app, value);
    setActionError(null);
    // The question stays until the row is gone, so its buttons take no press meanwhile.
    await onChanged();
    setConfirming((current) => (current === `${app}/${value}` ? null : current));
    rowGone();
  };

  const copies = useCopies();
  const duplicate = (app: string, value: string): void => {
    copies.duplicate(`${app}/${value}`, async () => {
      try {
        await duplicateValue(app, value);
        setActionError(null);
        await onChanged();
      } catch (error: unknown) {
        setActionError(errorText(error));
      }
    });
  };

  const markAsChecked = async (app: string): Promise<void> => {
    try {
      await markChecked(app);
      setActionError(null);
      await onChanged();
    } catch (error: unknown) {
      setActionError(errorText(error));
    }
  };

  const rows: DraftRows = {
    apps: apps ?? [],
    onFinish,
    onDelete: async (id) => {
      try {
        await onDeleteDraft(id);
        setActionError(null);
        rowGone();
      } catch (error: unknown) {
        setActionError(errorText(error));
      }
    },
  };
  const orphans = valueDrafts(drafts, apps ?? [], null);
  const total =
    (apps?.reduce((sum, app) => sum + (app.file?.values.length ?? 0), 0) ?? 0) +
    draftsOf(drafts, 'value').length +
    draftsOf(drafts, 'fix').length;

  return (
    <main className="page">
      <div className="page-head">
        <h1 ref={heading} tabIndex={-1}>
          Values
        </h1>
        <span className="lead">What AppyTappy reads from each application&apos;s window.</span>
        <div className="end">
          <ImportShared onImported={onChanged} />
          <button type="button" className="btn primary" onClick={onNew}>
            New value
          </button>
        </div>
      </div>
      {loadError === null ? null : (
        <p className="warn" role="alert">
          {loadError}
        </p>
      )}
      {actionError === null ? null : (
        <p className="warn" role="alert">
          {actionError}
        </p>
      )}
      {apps !== null && total === 0 && apps.every((app) => app.error === null) ? (
        <div className="empty">
          <h2>No values yet</h2>
          <p>
            A value is something AppyTappy reads from an application&apos;s window, such as a number in a certain place
            on screen, whether an icon is showing or how full a bar is. Pick a window, take a screenshot and draw around
            what to read.
          </p>
          <button type="button" className="btn primary" onClick={onNew}>
            New value
          </button>
        </div>
      ) : null}
      {apps !== null && (total > 0 || apps.some((app) => app.error !== null)) ? (
        <table className="table">
          <thead>
            <tr>
              <th scope="col">Value</th>
              <th scope="col">Check</th>
              <th scope="col">Region</th>
              <th scope="col">
                {nowHeading(live)}
                <Hint topic={nowHeading(live)}>{NOW_HINT}</Hint>
              </th>
              <th scope="col">Used by</th>
              <th scope="col">
                <span className="note">Actions</span>
              </th>
            </tr>
          </thead>
          {apps.map((app) => (
            <AppRows
              key={app.id}
              app={app}
              automations={automations}
              live={live.get(app.id) ?? null}
              confirming={confirming}
              onConfirm={setConfirming}
              onDelete={(value) => remove(app.id, value)}
              copying={(value) => copies.copying(`${app.id}/${value}`)}
              onDuplicate={(value) => {
                duplicate(app.id, value);
              }}
              onExport={(value) => {
                setExporting({ app, value });
              }}
              onMarkChecked={() => {
                background(markAsChecked(app.id));
              }}
              onFix={(value) => {
                onChange({ app: app.id, value, how: 'fix' });
              }}
              onEdit={(value) => {
                onChange({ app: app.id, value, how: 'edit' });
              }}
              onRemoveFix={(value, size) => unfix(app.id, value, size)}
              drafts={valueDrafts(drafts, apps, app.id)}
              rows={rows}
            />
          ))}
          {orphans.length === 0 ? null : (
            <tbody>
              <tr className="group">
                <th colSpan={COLUMNS} scope="rowgroup">
                  Drafts
                  <small className="warn">Their application is no longer saved.</small>
                </th>
              </tr>
              <ValueDraftRows list={orphans} app={null} rows={rows} />
            </tbody>
          )}
        </table>
      ) : null}
      {exporting === null ? null : (
        <ExportShared
          scope={{ kind: 'value', app: exporting.app.id, value: exporting.value.id }}
          name={exporting.value.name}
          app={exporting.app.file?.name ?? exporting.app.id}
          onClose={() => {
            setExporting(null);
          }}
        />
      )}
    </main>
  );
}
