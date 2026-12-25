// Saving a zip file the setup app makes, the debug bundle or an exported application, where the user picks.

/** The file the save picker made, as {@link saveZip} writes it. */
export interface PickedFile {
  readonly createWritable: () => Promise<Pick<FileSystemWritableFileStream, 'write' | 'abort' | 'close'>>;
  readonly remove: () => Promise<void>;
}

/** Asks where to save a zip, with `name` offered, or answers null when the user closed the picker without picking. */
async function pickZipFile(name: string): Promise<PickedFile | null> {
  try {
    return await window.showSaveFilePicker({
      suggestedName: name,
      types: [{ description: 'Zip file', accept: { 'application/zip': ['.zip'] } }],
    });
  } catch (error: unknown) {
    if (error instanceof DOMException && error.name === 'AbortError') {
      return null;
    }
    throw error;
  }
}

/**
 * Asks where to save a zip, with `name` offered, as `pick` does, then makes it with `make` and writes it there. Says
 * false when the user closed the picker, and makes nothing then. It asks first, since the click that asked for it
 * lets the page open the picker for only about 5 seconds and a zip can take longer to make. The picker empties a
 * file it picks, so a zip that fails to be made or written rejects and leaves no file there, not even one the user
 * picked to replace.
 */
export async function saveZip(
  name: string,
  make: () => Promise<Blob>,
  pick: (name: string) => Promise<PickedFile | null> = pickZipFile,
): Promise<boolean> {
  const file = await pick(name);
  if (file === null) {
    return false;
  }
  try {
    const zip = await make();
    const writable = await file.createWritable();
    try {
      await writable.write(zip);
    } catch (error: unknown) {
      await writable.abort();
      throw error;
    }
    await writable.close();
  } catch (error: unknown) {
    // The save's own failure says why nothing was saved; a file left behind is at most an empty one.
    await file.remove().catch(() => undefined);
    throw error;
  }
  return true;
}
