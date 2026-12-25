import type { AppFile, AppSummary } from '../src/lib/bindings.ts';

/** The file of a saved application, found by its executable alone, with nothing to read but what `parts` adds. */
export function appFile(name: string, parts: Partial<AppFile> = {}): AppFile {
  return {
    format: 1,
    name,
    window: {
      title: name,
      class: 'Window',
      executable: `${name}.exe`,
      mustMatch: { title: false, class: false },
      fallback: 'none',
    },
    sizeChanges: 'often',
    antiCheat: 'none',
    values: [],
    references: [],
    ...parts,
  };
}

/** A saved application whose file reads, with its open `windows`. */
export function savedApp(id: string, file: AppFile, windows: readonly number[] = []): AppSummary {
  const fits = windows.map((handle) => ({ handle, fallback: false, best: true, tied: true }));
  return { id, file, error: null, fits, running: null };
}
