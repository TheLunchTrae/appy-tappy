import { type ReactNode, useState } from 'react';

import { Question, useQuestion } from './Question.tsx';
import { type CaptureSetup, keptSetup } from '../lib/captureDraft.ts';
import { type Resumed, unfinishedText } from '../lib/drafts.ts';
import { background } from '../lib/repeat.ts';

/** The mark on a draft's row: Draft for a new item, Draft changes for a saved one that has a draft. */
export function DraftPill({ changes = false }: { readonly changes?: boolean }) {
  return <span className={changes ? 'pill changes' : 'pill draft'}>{changes ? 'Draft changes' : 'Draft'}</span>;
}

/**
 * What a draft row says under its name: why it cannot be finished, or else `ready`, what finishing it gives it, or
 * else what is still to do.
 */
export function DraftNote({
  missing,
  problem,
  ready = null,
}: {
  readonly missing: readonly string[];
  readonly problem: string | null;
  readonly ready?: string | null;
}) {
  return <small className="warn draft-missing">{problem ?? ready ?? unfinishedText(missing)}</small>;
}

interface ActionsProps {
  /** The draft's name, which the buttons name for screen readers. */
  readonly name: string;
  /** Why it cannot be finished, which leaves only Delete, or null. */
  readonly problem: string | null;
  readonly onFinish: () => void;
  /** Deletes the draft; the page shows why when it fails. */
  readonly onDelete: () => Promise<void>;
}

/** A draft row's buttons: Finish, which opens its flow, and Delete, which asks first in the buttons' place. */
export function DraftActions({ name, problem, onFinish, onDelete }: ActionsProps) {
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const { control, refs } = useQuestion<HTMLButtonElement>(confirming);
  if (confirming) {
    return (
      <Question
        refs={refs}
        label={`Delete the draft ${name}?`}
        keepLabel="Keep"
        actLabel="Delete draft"
        busy={busy}
        onKeep={() => {
          setConfirming(false);
        }}
        onAct={() => {
          setBusy(true);
          background(
            onDelete().finally(() => {
              setBusy(false);
              setConfirming(false);
            }),
          );
        }}
      >
        Delete the draft {name}? What it has set up is lost.
      </Question>
    );
  }
  return (
    <span className="confirm">
      {problem === null ? (
        <button type="button" className="btn small primary" onClick={onFinish}>
          Finish<span className="visually-hidden"> {name}</span>
        </button>
      ) : null}
      <button
        ref={control}
        type="button"
        className="btn small"
        onClick={() => {
          setConfirming(true);
        }}
      >
        Delete<span className="visually-hidden"> the draft {name}</span>
      </button>
    </span>
  );
}

interface DeleteProps {
  /** The saved item the draft changes, which the button names for screen readers in a list, or null in a flow. */
  readonly of?: string | null;
  /** Whether the draft changes a saved item, which deleting it leaves as it was. */
  readonly changes: boolean;
  /** Whether the flow is saving, which holds the button. */
  readonly disabled: boolean;
  /** Deletes the draft and closes the flow; the flow shows why when it fails. */
  readonly onDelete: () => Promise<void>;
}

/** The Delete draft button of a flow that finishes a draft, or of a saved item's row, which asks first in its place. */
export function DeleteDraft({ of = null, changes, disabled, onDelete }: DeleteProps) {
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const { control, refs } = useQuestion<HTMLButtonElement>(confirming);
  if (confirming) {
    return (
      <Question
        refs={refs}
        label="Delete this draft?"
        keepLabel="Keep"
        actLabel="Delete draft"
        busy={busy}
        onKeep={() => {
          setConfirming(false);
        }}
        onAct={() => {
          setBusy(true);
          background(
            onDelete().finally(() => {
              setBusy(false);
              setConfirming(false);
            }),
          );
        }}
      >
        {changes
          ? 'Delete this draft? Its changes are lost, and the saved one stays as it was.'
          : 'Delete this draft? What it has set up is lost.'}
      </Question>
    );
  }
  return (
    <button
      ref={control}
      type="button"
      className={of === null ? 'btn' : 'btn small'}
      disabled={disabled}
      onClick={() => {
        setConfirming(true);
      }}
    >
      Delete draft{of === null ? null : <span className="visually-hidden"> of {of}</span>}
    </button>
  );
}

/** The mark of a saved item's draft of changes beside its name, with `problem`, why it cannot be finished, if any. */
export function DraftChanges({ problem }: { readonly problem: string | null }) {
  return (
    <>
      {' '}
      <DraftPill changes />
      {problem === null ? null : <DraftNote missing={[]} problem={problem} />}
    </>
  );
}

interface ChangesActionProps {
  /** The saved item's name. */
  readonly name: string;
  readonly problem: string | null;
  readonly onFinish: () => void;
  readonly onDelete: () => Promise<void>;
}

/**
 * What takes Edit's place on a saved item that has a draft of changes, since the draft holds the changes: Finish
 * draft, or Delete draft for one that cannot be finished.
 */
export function DraftChangesAction({ name, problem, onFinish, onDelete }: ChangesActionProps) {
  return problem === null ? (
    <button type="button" className="btn small" onClick={onFinish}>
      Finish draft<span className="visually-hidden"> of {name}</span>
    </button>
  ) : (
    <DeleteDraft of={name} changes disabled={false} onDelete={onDelete} />
  );
}

interface CaptureRowProps {
  readonly resumed: Resumed;
  readonly problem: string | null;
  /** What finishing the draft gives it, which the row says in place of what it still needs, or null. */
  readonly ready?: string | null;
  /** The cells between the name and the buttons, which differ from page to page. */
  readonly cells: (setup: CaptureSetup | null) => ReactNode;
  readonly onFinish: () => void;
  readonly onDelete: () => Promise<void>;
}

/** A value, fix, or reference draft's row: its name and what is left to do, the page's cells, and its buttons. */
export function CaptureDraftRow({ resumed, problem, ready = null, cells, onFinish, onDelete }: CaptureRowProps) {
  const { def } = resumed;
  const fix = def.kind === 'fix';
  const name = fix ? `Fix of ${def.name}` : def.name;
  return (
    <tr className="draft-row">
      <td>
        {name} <DraftPill changes={fix || def.changes !== null} />
        <DraftNote missing={def.missing} problem={problem} ready={ready} />
      </td>
      {cells(keptSetup(def))}
      <td className="end">
        <DraftActions name={name} problem={problem} onFinish={onFinish} onDelete={onDelete} />
      </td>
    </tr>
  );
}
