import type { CaptureOutline } from './bindings.ts';
import { plural } from './words.ts';

/** What the capture outline shows, in one sentence or two. */
export function outlineSummary(outline: CaptureOutline): string {
  const watched = outline.values.filter((value) => value.watched);
  if (watched.length === 0) {
    return 'No enabled automation watches a value of this application, so the background part copies nothing at this window size.';
  }
  const reading = watched.filter((value) => value.region !== null).length;
  if (outline.copies.length === 0 || reading === 0) {
    return 'No watched value reads at this window size, so the background part copies nothing here.';
  }
  return (
    `At this window size the background part copies ${plural(outline.copies.length, 'rectangle')} for ` +
    `${plural(reading, 'watched value')}. Dashed outlines are the copies, solid ones the watched values, and faint ` +
    'ones the values no enabled automation watches.'
  );
}
