// Which application's picture-in-picture panel a window shows, from the label its Rust side gave it.

import { PANEL_LABEL } from './bindings.ts';

/** The application ID a panel's window `label` names, or null for the main window. */
export function panelOf(label: string): string | null {
  return label.startsWith(PANEL_LABEL) && label.length > PANEL_LABEL.length ? label.slice(PANEL_LABEL.length) : null;
}
