import type { ReactNode } from 'react';

import { Question, useAskFirst } from './Question.tsx';
import { type CaptureSetup, keptSetup } from '../lib/captureDraft.ts';
import { type Resumed, unfinishedText } from '../lib/drafts.ts';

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
  readonly name: string;
  /** Why it cannot be finished, which leaves only Delete, or null. */
  readonly problem: string | null;
  readonly onFinish: () => void;
  /** Deletes the draft; the page shows why when it fails. */
  readonly onDelete: () => Promise<void>;
}

/** A draft row's buttons: Finish, which opens its flow, and Delete, which asks first in the buttons' place. */
export function DraftActions({ name, problem, onFinish, onDelete }: ActionsProps) {
  const { asking, ask, control, answers } = useAskFirst(onDelete);
  if (asking) {
    return (
      <Question {...answers} label={`Delete the draft ${name}?`} keepLabel="Keep" actLabel="Delete draft">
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
      <button ref={control} type="button" className="btn small" onClick={ask}>
        Delete<span className="visually-hidden"> the draft {name}</span>
      </button>
    </span>
  );
}

interface DeleteProps {
  /** Whether the draft changes a saved item, which deleting it leaves as it was. */
  readonly changes: boolean;
  readonly disabled: boolean;
  /** Deletes the draft and closes the flow; the flow shows why when it fails. */
  readonly onDelete: () => Promise<void>;
}

/** A flow's Delete draft button, for the draft it finishes, which asks first in its place. */
export function DeleteDraft({ changes, disabled, onDelete }: DeleteProps) {
  const { asking, ask, control, answers } = useAskFirst(onDelete);
  if (asking) {
    return (
      <Question {...answers} label="Delete this draft?" keepLabel="Keep" actLabel="Delete draft">
        {changes
          ? 'Delete this draft? Its changes are lost, and the saved one stays as it was.'
          : 'Delete this draft? What it has set up is lost.'}
      </Question>
    );
  }
  return (
    <button ref={control} type="button" className="btn" disabled={disabled} onClick={ask}>
      Delete draft
    </button>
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
