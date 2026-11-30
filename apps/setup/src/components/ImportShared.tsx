import { type ChangeEvent, useReducer, useRef } from 'react';

import { errorText, importShared, readShared } from '../lib/api.ts';
import type { AntiCheatClass, SharedAppView } from '../lib/bindings.ts';
import { checkedText } from '../lib/build.ts';
import { ANTI_CHEAT_CHOICES, ANTI_CHEAT_NAMES } from '../lib/antiCheat.ts';
import { IMPORT_ANTI_CHEAT_HINT, ORIGIN_HINT, SHARED_CHECKED_HINT } from '../lib/hints.ts';
import { matchSummary } from '../lib/matching.ts';
import { background } from '../lib/repeat.ts';
import {
  type AppAnswer,
  type ImportState,
  NO_IMPORT,
  importBusy,
  importSpec,
  nextImport,
  originsText,
  sizeProblem,
} from '../lib/sharing.ts';
import { Dialog } from './Dialog.tsx';
import { Hint } from './Hint.tsx';

/** `names` as a count and a list, such as `2: Progress, Status`, or `None`. */
function listed(names: readonly string[]): string {
  return names.length === 0 ? 'None' : `${names.length}: ${names.join(', ')}`;
}

/** The `select` value that saves an application as a new one. */
const AS_NEW = '';

interface AskingProps {
  readonly app: SharedAppView;
  readonly answer: AppAnswer;
  /** The application's place in the file, which keeps its fields' IDs apart from the others'. */
  readonly index: number;
  readonly busy: boolean;
  readonly onTarget: (into: string | null) => void;
  readonly onName: (name: string) => void;
  readonly onClass: (antiCheat: AntiCheatClass) => void;
}

/**
 * What one application of a shared file holds, and what the user settles before it is imported: the saved application
 * to add it to, or the name and the anti-cheat of a new one.
 */
function Asking({ app, answer, index, busy, onTarget, onName, onClass }: AskingProps) {
  const { file, matches } = app;
  const summary = matchSummary(file.window);
  const checked = checkedText(file, (at) => at.toLocaleDateString(undefined, { dateStyle: 'medium' }));
  const id = (field: string): string => `import-${field}-${index}`;
  return (
    <>
      <dl className="facts">
        <dt>Found by</dt>
        <dd>
          {summary.must}
          {summary.then === null ? null : <span className="note"> {summary.then}</span>}
        </dd>
        <dt>Values</dt>
        <dd>{listed(file.values.map((value) => value.name))}</dd>
        <dt>References</dt>
        <dd>{listed(file.references.map((reference) => reference.name))}</dd>
        <dt>
          <span className="with-hint">
            Values checked
            <Hint topic="Values checked">{SHARED_CHECKED_HINT}</Hint>
          </span>
        </dt>
        <dd>{checked === null ? 'Not recorded' : checked.replace(/^checked /u, '')}</dd>
        <dt>
          <span className="with-hint">
            How they were made
            <Hint topic="How they were made">{ORIGIN_HINT}</Hint>
          </span>
        </dt>
        <dd>{originsText([...file.values, ...file.references].map((made) => made.origin))}</dd>
      </dl>
      {matches.length === 0 ? null : (
        <div className="field">
          <label htmlFor={id('into')}>Add to</label>
          <select
            id={id('into')}
            className="input"
            aria-describedby={id('into-note')}
            value={answer.into ?? AS_NEW}
            disabled={busy}
            onChange={(event) => {
              const picked = matches.find((match) => match.id === event.target.value);
              onTarget(picked === undefined ? null : picked.id);
            }}
          >
            {matches.map((match) => (
              <option key={match.id} value={match.id}>
                {match.name}
              </option>
            ))}
            <option value={AS_NEW}>A new application</option>
          </select>
          <span className="note" id={id('into-note')}>
            {answer.into === null
              ? 'Saves it beside your applications, with its own window settings.'
              : 'Adds its values and references to yours, with a number after any name you have already. Your application keeps its window settings and anti-cheat.'}
          </span>
        </div>
      )}
      {answer.into === null ? (
        <>
          <div className="field">
            <label htmlFor={id('name')}>Name</label>
            <input
              id={id('name')}
              className="input"
              value={answer.name}
              disabled={busy}
              onChange={(event) => {
                onName(event.target.value);
              }}
            />
          </div>
          <div className="field decide">
            <span className="with-hint">
              <label htmlFor={id('anti-cheat')}>Anti-cheat</label>
              <Hint topic="Anti-cheat of an imported application">{IMPORT_ANTI_CHEAT_HINT}</Hint>
            </span>
            <select
              id={id('anti-cheat')}
              className="input"
              aria-describedby={id('anti-cheat-note')}
              value={answer.antiCheat}
              disabled={busy}
              onChange={(event) => {
                const picked = ANTI_CHEAT_CHOICES.find((choice) => choice === event.target.value);
                if (picked !== undefined) {
                  onClass(picked);
                }
              }}
            >
              {ANTI_CHEAT_CHOICES.map((choice) => (
                <option key={choice} value={choice}>
                  {ANTI_CHEAT_NAMES[choice]}
                </option>
              ))}
            </select>
            <span className="note" id={id('anti-cheat-note')}>
              The file says {ANTI_CHEAT_NAMES[file.antiCheat]}. Pick what you know the application has.
            </span>
            {answer.antiCheat === 'none' ? (
              <span className="warn" role="status">
                Only pick None if the application has no anti-cheat. Pressing keys into an application with anti-cheat
                can get your account banned.
              </span>
            ) : null}
          </div>
        </>
      ) : null}
    </>
  );
}

/** `count` of `one`, such as `1 value` or `2 values`. */
function counted(count: number, one: string): string {
  return `${count} ${one}${count === 1 ? '' : 's'}`;
}

/** What the file `file` holds, as the dialog's first sentence says it. */
function holds(file: string, apps: readonly SharedAppView[]): string {
  const [only] = apps;
  if (apps.length !== 1 || only === undefined) {
    return `${file} holds ${apps.length} applications and their values.`;
  }
  const values = only.file.values.length;
  const references = only.file.references.length;
  const parts = [
    values === 0 ? null : counted(values, 'value'),
    references === 0 ? null : counted(references, 'reference'),
  ].filter((part) => part !== null);
  return parts.length === 0
    ? `${file} holds how AppyTappy finds ${only.file.name}.`
    : `${file} holds ${parts.join(' and ')} for ${only.file.name}.`;
}

interface Props {
  /** Called once an application was imported, to list it. */
  readonly onImported: () => Promise<void>;
}

/**
 * The Import button and its dialog: the user picks a shared file and sees what it holds. For each of its applications
 * they pick a saved one to add it to, or name a new one and confirm its anti-cheat, and it is saved. `nextImport` holds
 * the dialog's states.
 */
export function ImportShared({ onImported }: Props) {
  const [state, send] = useReducer(nextImport, NO_IMPORT);
  const picker = useRef<HTMLInputElement>(null);
  const busy = importBusy(state);

  const read = async (picked: File): Promise<void> => {
    const problem = sizeProblem(picked.name, picked.size);
    send({ kind: 'picked', file: picked.name, problem });
    if (problem !== null) {
      return;
    }
    try {
      const bytes = new Uint8Array(await picked.arrayBuffer());
      send({ kind: 'read', bytes, view: await readShared(bytes, picked.name) });
    } catch (failure: unknown) {
      send({ kind: 'failed', problem: errorText(failure) });
    }
  };
  const pick = (event: ChangeEvent<HTMLInputElement>): void => {
    const picked = event.target.files?.[0];
    // Emptied, so picking the same file again after a refusal asks again.
    event.target.value = '';
    if (picked !== undefined) {
      background(read(picked));
    }
  };
  const save = async (asked: Extract<ImportState, { kind: 'asking' }>): Promise<void> => {
    send({ kind: 'import' });
    try {
      await importShared(asked.bytes, importSpec(asked));
      send({ kind: 'imported' });
      await onImported();
    } catch (failure: unknown) {
      send({ kind: 'failed', problem: errorText(failure) });
    }
  };
  const close = (): void => {
    send({ kind: 'close' });
  };

  return (
    <>
      <button
        type="button"
        className="btn"
        onClick={() => {
          picker.current?.click();
        }}
      >
        Import
      </button>
      <input
        ref={picker}
        type="file"
        accept=".zip,application/zip"
        hidden
        aria-label="File to import"
        onChange={pick}
      />
      {state.kind === 'closed' ? null : (
        <Dialog titleId="import-title" describedBy="import-what" busy={busy} onClose={close}>
          <h2 id="import-title">Import</h2>
          {state.kind === 'reading' ? (
            <p id="import-what" role="status">
              Reading {state.file}…
            </p>
          ) : null}
          {state.kind === 'refused' ? (
            <p id="import-what" className="warn" role="alert">
              {state.problem} Nothing was imported.
            </p>
          ) : null}
          {state.kind === 'asking' || state.kind === 'importing' ? (
            <>
              <p id="import-what">
                {holds(state.file, state.view.apps)} An import adds to what you have and replaces nothing, and nothing
                uses its values until you make an automation with them.
              </p>
              {state.view.apps.map((app, index) => {
                const answer = state.answers[index];
                if (answer === undefined) {
                  return null;
                }
                const asking = (
                  <Asking
                    app={app}
                    answer={answer}
                    index={index}
                    busy={busy}
                    onTarget={(into) => {
                      send({ kind: 'target', index, into });
                    }}
                    onName={(name) => {
                      send({ kind: 'named', index, name });
                    }}
                    onClass={(antiCheat) => {
                      send({ kind: 'classed', index, antiCheat });
                    }}
                  />
                );
                // One application needs no heading: the sentence above names it.
                return state.view.apps.length === 1 ? (
                  <div key={index}>{asking}</div>
                ) : (
                  <fieldset key={index} className="import-app">
                    <legend>{app.file.name}</legend>
                    {asking}
                  </fieldset>
                );
              })}
            </>
          ) : null}
          {state.kind === 'asking' && state.problem !== null ? (
            <p className="warn" role="alert">
              {state.problem}
            </p>
          ) : null}
          <div className="dialog-actions">
            <button type="button" className="btn" disabled={busy} onClick={close}>
              {state.kind === 'refused' ? 'Close' : 'Cancel'}
            </button>
            {state.kind === 'asking' || state.kind === 'importing' ? (
              <button
                type="button"
                className="btn primary"
                aria-busy={busy}
                disabled={busy}
                onClick={() => {
                  if (state.kind === 'asking') {
                    background(save(state));
                  }
                }}
              >
                Import
              </button>
            ) : null}
          </div>
        </Dialog>
      )}
    </>
  );
}
