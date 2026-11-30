import { useEffect, useState } from 'react';

import type { ExportScope, ExportView } from '../lib/bindings.ts';
import { errorText, exportShared, previewExport } from '../lib/api.ts';
import { background } from '../lib/repeat.ts';
import { ask } from '../lib/request.ts';
import { exportName } from '../lib/sharing.ts';
import { saveZip } from '../lib/zipFile.ts';
import { Dialog } from './Dialog.tsx';

interface Props {
  readonly scope: ExportScope;
  /** The name of what is exported: the application's, the value's or the reference's. Unread for everything. */
  readonly name: string;
  /** The name of the application it belongs to. Unread for everything. */
  readonly app: string;
  readonly onClose: () => void;
}

/** What the file of `scope` holds, as the dialog says it. */
function holds(scope: ExportScope, name: string, app: string): string {
  switch (scope.kind) {
    case 'app':
      return `how AppyTappy finds ${app}, its values and references, and the pictures they use`;
    case 'value':
      return `${name}, the references it reads with, how AppyTappy finds ${app}, and the pictures they use`;
    case 'reference':
      return `${name}, the pictures it learned from, and how AppyTappy finds ${app}`;
    case 'everything':
      return 'each of your applications with its values and references, and the pictures they use. An application AppyTappy can’t read stays out';
  }
}

/** Which automations go with the file, and which stay out with why, as the dialog says it. */
function Automations({ view }: { readonly view: ExportView }) {
  return (
    <>
      {view.automations.length === 0 ? null : (
        <p>
          It holds the automations {view.automations.join(', ')}, each turned off for whoever imports it. The file holds
          the full path of each program, file, and sound they open or play.
        </p>
      )}
      {view.leftOut.length === 0 ? null : (
        <>
          <p className="note">These automations stay out of the file:</p>
          <ul className="note">
            {view.leftOut.map((left, index) => (
              // The list never reorders while shown, so the place names each.
              <li key={index}>
                {left.name}: {left.why}
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}

/**
 * Says what an exported file holds and shows, then makes it and saves it where the user picks. Nothing is sent
 * anywhere.
 */
export function ExportShared({ scope, name, app, onClose }: Props) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The dialog exports what it opened for, whatever object the page passes on a later render.
  const [asked] = useState(scope);
  const [preview, setPreview] = useState<ExportView | string | null>(null);
  useEffect(
    () =>
      ask(
        async () => previewExport(asked),
        setPreview,
        (failure) => {
          setPreview(`AppyTappy can’t tell which automations go with it. ${errorText(failure)}`);
        },
      ),
    [asked],
  );
  const everything = asked.kind === 'everything';
  const save = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      if (await saveZip(exportName(everything ? 'everything' : name), async () => exportShared(asked))) {
        onClose();
      }
    } catch (failure: unknown) {
      setError(`${errorText(failure)} The file was not saved.`);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog titleId="export-title" describedBy="export-what" busy={busy} onClose={onClose}>
      <h2 id="export-title">{everything ? 'Export everything' : `Export ${name}`}</h2>
      <p id="export-what">
        Saves one zip file with {holds(asked, name, app)}, for someone else to import. Nothing is sent anywhere.
      </p>
      {preview === null ? null : typeof preview === 'string' ? (
        <p className="warn">{preview}</p>
      ) : (
        <Automations view={preview} />
      )}
      <p className="note">Picture-in-picture settings stay out of the file.</p>
      <p className="warn">
        {everything
          ? 'The pictures show parts of your applications’ windows, and the file holds the window titles AppyTappy looks for.'
          : `The pictures show parts of ${app}’s window, and the file holds the window title AppyTappy looks for.`}
      </p>
      {error === null ? null : (
        <p className="warn" role="alert">
          {error}
        </p>
      )}
      <div className="dialog-actions">
        <button type="button" className="btn" disabled={busy} onClick={onClose}>
          Cancel
        </button>
        <button
          type="button"
          className="btn primary"
          aria-busy={busy || preview === null}
          // The file is saved only once the dialog says which automations it holds.
          disabled={busy || preview === null}
          onClick={() => {
            background(save());
          }}
        >
          Save file
        </button>
      </div>
    </Dialog>
  );
}
