import { useState } from 'react';

import type { AntiCheatClass, AppSummary, DraftSummary } from '../lib/bindings.ts';
import { AntiCheatMenu } from '../components/AntiCheatMenu.tsx';
import { DeleteActions } from '../components/DeleteActions.tsx';
import { removeApp, setAntiCheat, setOverlay } from '../lib/api.ts';
import { Hint } from '../components/Hint.tsx';
import { ANTI_CHEAT_HINT, PICTURE_IN_PICTURE_HINT } from '../lib/hints.ts';
import { type AppKept, matchSummary } from '../lib/matching.ts';
import { background } from '../lib/repeat.ts';
import { usePageActions } from '../lib/usePageActions.ts';
import { ExportShared } from '../components/ExportShared.tsx';
import { ImportShared } from '../components/ImportShared.tsx';
import {
  type Resumed,
  draftOfSaved,
  draftProblem,
  draftsWith,
  isKept,
  newDrafts,
  removalLoses,
} from '../lib/drafts.ts';
import { DraftActions, DraftChanges, DraftChangesAction, DraftNote, DraftPill } from '../components/Drafts.tsx';

interface Props {
  readonly apps: readonly AppSummary[] | null;
  readonly loadError: string | null;
  readonly onChanged: () => Promise<void>;
  readonly onAdd: () => void;
  readonly onEdit: (app: AppSummary) => void;
  readonly drafts: readonly DraftSummary[] | null;
  readonly onFinish: (resumed: Resumed) => void;
  /** Deletes a draft; the page shows why when it fails. */
  readonly onDeleteDraft: (id: string) => Promise<void>;
}

function DraftRow({
  resumed,
  onFinish,
  onDelete,
}: {
  readonly resumed: Resumed;
  readonly onFinish: () => void;
  readonly onDelete: () => Promise<void>;
}) {
  const { def } = resumed;
  const problem = draftProblem(def, []);
  const window = isKept<AppKept>(def.state, 'application') ? def.state.state.window : null;
  const summary = window === null ? null : matchSummary(window);
  return (
    <tr className="draft-row">
      <td>
        {def.name} <DraftPill />
        <DraftNote missing={def.missing} problem={problem} />
      </td>
      <td className="recog">
        {summary === null ? (
          <span className="note">No window picked yet</span>
        ) : (
          <>
            <span>{summary.must}</span>
            {summary.then === null ? null : <span className="note">{summary.then}</span>}
          </>
        )}
      </td>
      <td className="note">Not set</td>
      <td className="note">Off</td>
      <td className="note">Not watched</td>
      <td className="end">
        <DraftActions name={def.name} onFinish={problem === null ? onFinish : null} onDelete={onDelete} />
      </td>
    </tr>
  );
}

export function ApplicationsPage({
  apps,
  loadError,
  onChanged,
  onAdd,
  onEdit,
  drafts,
  onFinish,
  onDeleteDraft,
}: Props) {
  const page = usePageActions(onChanged, onDeleteDraft);
  const [askingAntiCheat, setAskingAntiCheat] = useState<string | null>(null);
  const [settingAntiCheat, setSettingAntiCheat] = useState<string | null>(null);
  const [settingPanel, setSettingPanel] = useState<string | null>(null);
  const [exporting, setExporting] = useState<{ readonly id: string; readonly name: string } | null>(null);

  const set = async (app: string, antiCheat: AntiCheatClass): Promise<void> => {
    setSettingAntiCheat(app);
    if (await page.run(() => setAntiCheat(app, antiCheat))) {
      setAskingAntiCheat(null);
    }
    setSettingAntiCheat(null);
  };

  const showPanel = async (app: string, shown: boolean): Promise<void> => {
    setSettingPanel(app);
    let warning: string | null = null;
    const set = await page.run(async () => {
      warning = await setOverlay(app, shown);
    });
    if (set) {
      page.setError(warning);
    }
    setSettingPanel(null);
  };

  const remove = async (app: string): Promise<void> => {
    let warning: string | null = null;
    await page.remove(app, async () => {
      warning = await removeApp(app);
    });
    page.setError(warning);
  };

  const fresh = newDrafts(
    drafts,
    'application',
    (id) => apps?.some((app) => app.id === id && app.file !== null) ?? false,
  );

  const removal = (app: AppSummary) => ({
    verb: 'Remove' as const,
    actLabel: 'Remove',
    loses: removalLoses(app.file?.values.length ?? 0, draftsWith(drafts, app.id)),
    confirming: page.confirming === app.id,
    onConfirm: (asking: boolean) => {
      page.setConfirming(asking ? app.id : null);
    },
    onDelete: () => remove(app.id),
  });

  return (
    <main className="page">
      <div className="page-head">
        <h1 ref={page.heading} tabIndex={-1}>
          Applications
        </h1>
        <span className="lead">
          How AppyTappy finds each application&apos;s window, whether automations may press keys into it or click while
          it runs, and whether its live values show in a picture-in-picture panel while this app is open.
        </span>
        <div className="end">
          <ImportShared onImported={onChanged} />
          <button type="button" className="btn primary" onClick={onAdd}>
            Add application
          </button>
        </div>
      </div>
      {loadError === null ? null : <p className="warn">{loadError}</p>}
      {page.error === null ? null : (
        <p className="warn" role="alert">
          {page.error}
        </p>
      )}
      {apps?.length === 0 && fresh.length === 0 ? (
        <div className="empty">
          <h2>No applications yet</h2>
          <p>
            Add the application whose screen AppyTappy should read, then give it values on the Values page. Or import an
            application that someone exported, with its values.
          </p>
        </div>
      ) : null}
      {apps !== null && (apps.length > 0 || fresh.length > 0) ? (
        <table className="table">
          <thead>
            <tr>
              <th scope="col">Application</th>
              <th scope="col">Found by</th>
              <th scope="col" aria-label="Anti-cheat">
                <span className="with-hint">
                  Anti-cheat
                  <Hint topic="Anti-cheat">{ANTI_CHEAT_HINT}</Hint>
                </span>
              </th>
              <th scope="col" aria-label="Live values">
                <span className="with-hint">
                  Live values
                  <Hint topic="Live values">{PICTURE_IN_PICTURE_HINT}</Hint>
                </span>
              </th>
              <th scope="col">Running</th>
              <th scope="col">
                <span className="visually-hidden">Change</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {apps.map((app) => {
              if (app.file === null) {
                return (
                  <tr key={app.id}>
                    <td>{app.id}</td>
                    <td colSpan={4} className="recog">
                      <span className="warn">
                        AppyTappy can&apos;t read this application, so it is never found. Remove it and add it again.
                      </span>
                      {app.error === null ? null : <span className="note">{app.error}</span>}
                    </td>
                    <td className="end">
                      <DeleteActions name={app.id} {...removal(app)}>
                        {null}
                      </DeleteActions>
                    </td>
                  </tr>
                );
              }
              const file = app.file;
              const summary = matchSummary(file.window);
              const changes = draftOfSaved(drafts, 'application', app.id);
              const changesProblem = changes === null ? null : draftProblem(changes.def, apps);
              return (
                <tr key={app.id}>
                  <td>
                    {file.name}
                    {changes === null ? null : <DraftChanges problem={changesProblem} />}
                  </td>
                  <td className="recog">
                    <span>{summary.must}</span>
                    {summary.then === null ? null : <span className="note">{summary.then}</span>}
                  </td>
                  <td>
                    <AntiCheatMenu
                      name={file.name}
                      label={`${file.name}: anti-cheat`}
                      antiCheat={file.antiCheat}
                      confirming={askingAntiCheat === app.id}
                      onConfirm={(now) => {
                        setAskingAntiCheat(now ? app.id : null);
                      }}
                      onSet={(antiCheat) => {
                        background(set(app.id, antiCheat));
                      }}
                      busy={settingAntiCheat === app.id}
                    />
                  </td>
                  <td>
                    {/* A toggle: pressed while the panel shows, so the label stays the same either way. */}
                    <button
                      type="button"
                      className="btn small pressable"
                      aria-pressed={file.overlay?.enabled === true}
                      aria-busy={settingPanel === app.id}
                      aria-label={`Show picture in picture for ${file.name}`}
                      disabled={settingPanel === app.id}
                      onClick={() => {
                        background(showPanel(app.id, file.overlay?.enabled !== true));
                      }}
                    >
                      Show picture in picture
                    </button>
                  </td>
                  <td>
                    {app.windows.length > 0 ? (
                      <span className="ok">
                        {app.windows.length === 1 ? '1 window' : `${app.windows.length} windows`}
                      </span>
                    ) : (
                      <span className="note">No</span>
                    )}
                  </td>
                  <td className="end">
                    <DeleteActions name={file.name} {...removal(app)}>
                      {changes === null ? (
                        <button
                          type="button"
                          className="btn small"
                          aria-label={`Edit ${file.name}`}
                          onClick={() => {
                            onEdit(app);
                          }}
                        >
                          Edit
                        </button>
                      ) : (
                        <DraftChangesAction
                          name={file.name}
                          problem={changesProblem}
                          onFinish={() => {
                            onFinish(changes);
                          }}
                          onDelete={() => page.removeDraft(changes.id)}
                        />
                      )}
                      <button
                        type="button"
                        className="btn small"
                        aria-label={`Export ${file.name}`}
                        onClick={() => {
                          setExporting({ id: app.id, name: file.name });
                        }}
                      >
                        Export
                      </button>
                    </DeleteActions>
                  </td>
                </tr>
              );
            })}
            {fresh.map((resumed) => (
              <DraftRow
                key={resumed.id}
                resumed={resumed}
                onFinish={() => {
                  onFinish(resumed);
                }}
                onDelete={async () => {
                  await page.removeDraft(resumed.id);
                }}
              />
            ))}
          </tbody>
        </table>
      ) : null}
      {exporting === null ? null : (
        <ExportShared
          scope={{ kind: 'app', app: exporting.id }}
          name={exporting.name}
          app={exporting.name}
          onClose={() => {
            setExporting(null);
          }}
        />
      )}
    </main>
  );
}
