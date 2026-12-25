import { useEffect, useState } from 'react';

import { LIMITS, type ReadIntervalDef, type StartsWithWindows } from '../lib/bindings.ts';
import { errorText, setStartsWithWindows, startsWithWindows } from '../lib/api.ts';
import { READING_HINT, SHORTCUT_HINT } from '../lib/hints.ts';
import { background } from '../lib/repeat.ts';
import { ask } from '../lib/request.ts';
import { ExportShared } from '../components/ExportShared.tsx';
import { Hint } from '../components/Hint.tsx';
import { ImportShared } from '../components/ImportShared.tsx';
import { NumberSetting } from '../components/NumberSetting.tsx';
import { RuntimeTrace } from '../components/RuntimeTrace.tsx';
import { useSettings, withWait } from '../lib/settings.ts';
import { useShortcutChoice } from '../lib/useShortcutChoice.ts';

interface Props {
  /** Why the saved settings cannot be read, when the page shows the defaults. */
  readonly problem: string | null;
  /** Called once a shared file was imported, to list what it added. */
  readonly onImported: () => Promise<void>;
}

/** Whether the runtime starts at sign-in, as Windows says, with the switch that changes it. */
function StartWithWindows() {
  const [starts, setStarts] = useState<StartsWithWindows | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Asking Windows again is what a press does after a failed read, and while only Windows can change the answer.
  const [asks, setAsks] = useState(0);
  useEffect(
    () =>
      ask(
        startsWithWindows,
        (state) => {
          setStarts(state);
          setError(null);
        },
        (failure) => {
          setError(errorText(failure));
        },
      ),
    [asks],
  );
  const toggle = async (): Promise<void> => {
    if (busy) {
      return;
    }
    if (starts === null || starts === 'turnedOffInWindows') {
      if (starts !== null || error !== null) {
        setAsks((count) => count + 1);
      }
      return;
    }
    setBusy(true);
    try {
      setStarts(await setStartsWithWindows(starts === 'off'));
      setError(null);
    } catch (failure: unknown) {
      setError(errorText(failure));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="set-row">
      <div className="what">
        <span id="start-with-windows">Start AppyTappy when I sign in to Windows</span>
        <span className="note">Runs automations in the background from sign-in.</span>
        {starts === 'turnedOffInWindows' ? (
          <span className="warn" role="status">
            Windows has turned startup off for AppyTappy. To turn it on, open Windows Settings, then Apps, then Startup.
          </span>
        ) : null}
        {error === null ? null : (
          <span className="warn" role="alert">
            {error}
          </span>
        )}
      </div>
      <button
        type="button"
        role="switch"
        className="switch"
        aria-labelledby="start-with-windows"
        aria-checked={starts === 'on'}
        aria-busy={busy}
        aria-disabled={busy || (starts === null && error === null)}
        onClick={() => {
          background(toggle());
        }}
      />
    </div>
  );
}

/** Whether the runtime starts with automations as the tray's Enabled item last left them, or always on. */
function RememberEnabled() {
  const { settings, change } = useSettings();
  const [error, setError] = useState<string | null>(null);
  const turn = (on: boolean): void => {
    change((current) => ({ ...current, rememberEnabled: on })).then(
      (problem) => {
        setError(problem);
      },
      (failure: unknown) => {
        setError(errorText(failure));
      },
    );
  };
  return (
    <div className="set-row">
      <div className="what">
        <span className="set-name">
          <span id="remember-enabled">Remember whether automations are on</span>
          <Hint topic="Remember whether automations are on" id="remember-enabled-hint">
            When on, AppyTappy starts with automations on or off as you last set them from the tray.
          </Hint>
        </span>
        <span className="note" id="remember-enabled-note">
          When off, automations are on each time AppyTappy starts.
        </span>
        {error === null ? null : (
          <span className="warn" role="alert">
            {error}
          </span>
        )}
      </div>
      <button
        type="button"
        role="switch"
        className="switch"
        aria-labelledby="remember-enabled"
        aria-describedby="remember-enabled-note remember-enabled-hint"
        aria-checked={settings.rememberEnabled}
        onClick={() => {
          turn(!settings.rememberEnabled);
        }}
      />
    </div>
  );
}

/** Whether the setup app shows its debug details: the Debug page, and `setup.log`. */
function ShowDebug() {
  const { settings, change } = useSettings();
  const [error, setError] = useState<string | null>(null);
  const turn = (on: boolean): void => {
    change((current) => ({ ...current, showDebug: on })).then(
      (problem) => {
        setError(problem);
      },
      (failure: unknown) => {
        setError(errorText(failure));
      },
    );
  };
  return (
    <div className="set-row">
      <div className="what">
        <span className="set-name">
          <span id="show-debug">Show debug details</span>
          <Hint topic="Show debug details" id="show-debug-hint">
            While on, AppyTappy Setup also writes its own log, setup.log, beside the runtime&apos;s log.
          </Hint>
        </span>
        <span className="note" id="show-debug-note">
          Adds a Debug page with the runtime&apos;s state, the newest trace, both logs and a debug bundle to share, and
          shows the working behind live readings, capture outlines and window match scores.
        </span>
        {error === null ? null : (
          <span className="warn" role="alert">
            {error}
          </span>
        )}
      </div>
      <button
        type="button"
        role="switch"
        className="switch"
        aria-labelledby="show-debug"
        aria-describedby="show-debug-note show-debug-hint"
        aria-checked={settings.showDebug}
        onClick={() => {
          turn(!settings.showDebug);
        }}
      />
    </div>
  );
}

/** The screenshot shortcut, and a button that records a new one from the next key press. */
function ScreenshotShortcut() {
  const { label, choosing, saveError, toggle, cancel, onKeyDown } = useShortcutChoice();
  return (
    <div className="set-row">
      <div className="what">
        <span className="with-hint">
          Screenshot shortcut
          <Hint topic="Screenshot shortcut">{SHORTCUT_HINT}</Hint>
        </span>
        <span className="note">Takes a screenshot of the picked window while you make a value or a reference.</span>
        <span className="note" role="status">
          {choosing ? 'Press the new shortcut, or Esc to keep this one.' : null}
        </span>
        {saveError === null ? null : (
          <span className="warn" role="alert">
            {saveError}
          </span>
        )}
      </div>
      <span className="chip">{label}</span>
      <button
        type="button"
        className="btn small"
        aria-label="Change screenshot shortcut"
        aria-pressed={choosing}
        onClick={toggle}
        onBlur={cancel}
        onKeyDown={onKeyDown}
      >
        Change
      </button>
    </div>
  );
}

interface WaitProps {
  readonly which: keyof ReadIntervalDef;
  readonly label: string;
  readonly note: string;
}

/** One of the read interval's waits. */
function Wait({ which, label, note }: WaitProps) {
  const { settings } = useSettings();
  return (
    <NumberSetting
      id={`wait-${which}`}
      label={label}
      note={note}
      unit="ms"
      saved={settings.readInterval[which]}
      min={LIMITS.fastestReadMs}
      max={LIMITS.slowestReadMs}
      invalid={`${label} must be a whole number of milliseconds from ${LIMITS.fastestReadMs} to ${LIMITS.slowestReadMs}.`}
      update={(current, ms) => {
        const next = withWait(current.readInterval, which, ms);
        return 'problem' in next ? next : { ...current, readInterval: next.interval };
      }}
    />
  );
}

interface ShareProps {
  readonly onImported: () => Promise<void>;
}

/** Exporting every application in one file to share, and importing a shared file. */
function Share({ onImported }: ShareProps) {
  const [exporting, setExporting] = useState(false);
  return (
    <section className="card" aria-labelledby="settings-share">
      <h2 id="settings-share">Share</h2>
      <div className="set-row">
        <div className="what">
          <span>Export everything</span>
          <span className="note">
            Saves every application with its values, references, and automations in one file to share.
          </span>
        </div>
        <button
          type="button"
          className="btn small"
          onClick={() => {
            setExporting(true);
          }}
        >
          Export everything
        </button>
      </div>
      <div className="set-row">
        <div className="what">
          <span>Import</span>
          <span className="note">Adds what a file someone shared holds: applications, values or references.</span>
        </div>
        <ImportShared onImported={onImported} />
      </div>
      {exporting ? (
        <ExportShared
          scope={{ kind: 'everything' }}
          name=""
          app=""
          onClose={() => {
            setExporting(false);
          }}
        />
      ) : null}
    </section>
  );
}

/** The settings that apply to AppyTappy as a whole. Each change is saved as it is made. */
export function SettingsPage({ problem, onImported }: Props) {
  return (
    <main className="page">
      <div className="page-head">
        <h1>Settings</h1>
        <span className="lead">Changes apply right away.</span>
      </div>
      {problem === null ? null : (
        <p className="warn" role="alert">
          {problem}
        </p>
      )}
      <div className="settings">
        <section className="card" aria-labelledby="settings-general">
          <h2 id="settings-general">General</h2>
          <StartWithWindows />
          <RememberEnabled />
          <ScreenshotShortcut />
        </section>
        <Share onImported={onImported} />
        <section className="card" aria-labelledby="settings-reading">
          <div className="with-hint">
            <h2 id="settings-reading">Reading</h2>
            <Hint topic="Reading">{READING_HINT}</Hint>
          </div>
          <Wait
            which="fastestMs"
            label="Fastest read"
            note="How often a value is read while it changes. Shorter notices changes sooner."
          />
          <Wait
            which="slowestMs"
            label="Slowest read"
            note="How long AppyTappy waits at most while a value holds still. Longer uses less CPU."
          />
        </section>
        <section className="card" aria-labelledby="settings-debug">
          <h2 id="settings-debug">Debug</h2>
          <ShowDebug />
        </section>
        <RuntimeTrace />
      </div>
    </main>
  );
}
