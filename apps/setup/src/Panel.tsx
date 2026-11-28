import { useEffect, useState } from 'react';

import type { OverlayView } from './lib/bindings.ts';
import { errorText, overlayState } from './lib/api.ts';
import { readingText } from './lib/reading.ts';
import { useRepeat } from './lib/repeat.ts';

/** How long the panel waits between two polls; its readings change at most about four times a second. */
const POLL_MS = 150;

interface Props {
  readonly app: string;
}

/** An application's live readings, in a picture-in-picture panel of their own kept on top. */
export function Panel({ app }: Props) {
  const [view, setView] = useState<OverlayView | null>(null);
  const [error, setError] = useState<string | null>(null);

  // The panel's card fills its window.
  useEffect(() => {
    document.documentElement.classList.add('panel-page');
  }, []);

  useRepeat(
    async () => {
      try {
        setView(await overlayState(app));
        setError(null);
      } catch (caught: unknown) {
        setError(errorText(caught));
      }
    },
    POLL_MS,
    true,
  );

  // A message says why there are no readings, so the values are left out under it.
  const message = error ?? view?.message ?? null;
  return (
    <section className="panel-card" aria-label={view?.name ?? 'Live values'}>
      {message === null ? null : <p className="panel-message">{message}</p>}
      {message !== null || view === null || view.values.length === 0 ? null : (
        <dl className="panel-values">
          {view.values.map((value) => (
            // An application's values have names unique to it, since their IDs come from them.
            <div key={value.name} className="panel-row">
              <dt>{value.name}</dt>
              <dd className={value.problem === null ? undefined : 'panel-problem'}>
                {value.reading === null ? (value.problem ?? '…') : readingText(value.reading)}
              </dd>
            </div>
          ))}
        </dl>
      )}
    </section>
  );
}
