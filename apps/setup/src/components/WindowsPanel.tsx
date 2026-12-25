import { useEffect, useMemo, useState } from 'react';

import type { WindowChoice, WindowDef, WindowFit, WindowScore } from '../lib/bindings.ts';
import { errorText, windowScores } from '../lib/api.ts';
import { ask } from '../lib/request.ts';
import { type MatchRules, fitLabel, scoreText } from '../lib/matching.ts';

/** How long after a change the match waits before it looks for windows again. */
const MATCH_DELAY_MS = 200;

/** How each open window compares with a match, or why the windows could not be read. */
interface WindowScores {
  /** Null while looking, without a match, or after an error. */
  readonly scores: readonly WindowScore[] | null;
  readonly error: string | null;
}

/** How each open window compares with `window`, looked for again a moment after it changes and whenever `again` changes. */
export function useWindowScores(window: WindowDef | null, again: unknown): WindowScores {
  const [found, setFound] = useState<WindowScores>({ scores: null, error: null });
  useEffect(() => {
    setFound({ scores: null, error: null });
    if (window === null) {
      return undefined;
    }
    return ask(
      async () => windowScores(window),
      (scores) => {
        setFound({ scores, error: null });
      },
      (error) => {
        setFound({ scores: null, error: errorText(error) });
      },
      MATCH_DELAY_MS,
    );
  }, [window, again]);
  return found;
}

interface Props {
  /** The open windows, or null while they are listed. */
  readonly windows: readonly WindowChoice[] | null;
  readonly listError: string | null;
  readonly selected: number | null;
  /** The windows an application's match takes, or null while they are counted. */
  readonly fits: readonly WindowFit[] | null;
  readonly onChoose: (window: WindowChoice) => void;
  /** Says why the list is empty when no window is open. */
  readonly emptyText?: string;
  /** For the debug details, how each window compares with the match, and which fields it requires. */
  readonly scores?: { readonly windows: readonly WindowScore[]; readonly rules: MatchRules } | null;
}

/** The open windows to pick from, filtered by title or executable, marking those an application's match takes. */
export function WindowsPanel({ windows, listError, selected, fits, onChoose, emptyText, scores }: Props) {
  const [filter, setFilter] = useState('');
  const shown = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    const all = windows ?? [];
    return needle.length === 0
      ? all
      : all.filter(
          (window) => window.title.toLowerCase().includes(needle) || window.executable.toLowerCase().includes(needle),
        );
  }, [filter, windows]);
  return (
    <section className="windows" aria-label="Windows">
      <input
        className="input"
        type="search"
        placeholder="Filter by title or executable"
        aria-label="Filter windows"
        value={filter}
        onChange={(event) => {
          setFilter(event.target.value);
        }}
      />
      {listError === null ? null : <p className="warn">{listError}</p>}
      <ul className="window-list">
        {shown.map((window) => {
          const score = scores?.windows.find((each) => each.handle === window.handle);
          const label = fitLabel(fits, window.handle);
          return (
            <li key={window.handle}>
              <button
                type="button"
                aria-pressed={selected === window.handle}
                onClick={() => {
                  onChoose(window);
                }}
              >
                <span className="title">{window.title}</span>
                <small>
                  {window.width} × {window.height}
                </small>
                <small>{window.executable}</small>
                {label === null ? <small /> : <small className={label.className}>{label.text}</small>}
                {score === undefined || scores === null || scores === undefined ? null : (
                  <small className="window-score">{scoreText(score, scores.rules)}</small>
                )}
              </button>
            </li>
          );
        })}
        {windows !== null && shown.length === 0 ? (
          <li className="note list-note">
            {windows.length === 0 ? (emptyText ?? 'No windows are open.') : 'No window fits the filter.'}
          </li>
        ) : null}
      </ul>
    </section>
  );
}
