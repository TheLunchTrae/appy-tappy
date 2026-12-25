import { DRAFT_HINT } from '../lib/hints.ts';
import { DeleteDraft } from './Drafts.tsx';
import { Hint } from './Hint.tsx';

interface Props {
  /** Whether the editor finishes a draft, which it can then delete. */
  readonly resumed: boolean;
  readonly changes: boolean;
  readonly busy: boolean;
  readonly unsaved: boolean;
  /** Whether a recording runs or kept readings, which a draft does not keep. */
  readonly losesRecording?: boolean;
  readonly onDelete: () => Promise<void>;
  readonly onSave: () => void;
}

export function DraftButtons({ resumed, changes, busy, unsaved, losesRecording = false, onDelete, onSave }: Props) {
  return (
    <>
      {resumed ? <DeleteDraft changes={changes} disabled={busy} onDelete={onDelete} /> : null}
      <span className="with-hint">
        <button type="button" className="btn" disabled={!unsaved} aria-describedby="hint-draft" onClick={onSave}>
          Save as draft
        </button>
        <Hint topic="Save as draft" id="hint-draft">
          {DRAFT_HINT}
          {losesRecording
            ? ' A draft keeps the screenshots, those a recording kept too, but not a recording that runs or the readings kept from one.'
            : ''}
        </Hint>
      </span>
    </>
  );
}
