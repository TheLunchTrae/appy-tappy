import { getCurrentWindow } from '@tauri-apps/api/window';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './App.tsx';
import { Panel } from './Panel.tsx';
import { PANEL_LABEL } from './lib/bindings.ts';
import './styles.css';

/**
 * The application whose picture-in-picture panel this window shows, or null for the main window, such as outside the
 * app while the UI is worked on.
 */
function currentPanel(): string | null {
  try {
    const { label } = getCurrentWindow();
    return label.startsWith(PANEL_LABEL) ? label.slice(PANEL_LABEL.length) : null;
  } catch {
    return null;
  }
}

const root = document.getElementById('root');
if (root !== null) {
  const panel = currentPanel();
  createRoot(root).render(<StrictMode>{panel === null ? <App /> : <Panel app={panel} />}</StrictMode>);
}
