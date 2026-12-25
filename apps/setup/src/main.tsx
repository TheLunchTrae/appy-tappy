import { getCurrentWindow } from '@tauri-apps/api/window';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './App.tsx';
import { Panel } from './Panel.tsx';
import { PANEL_LABEL } from './lib/bindings.ts';
import './styles.css';

const root = document.getElementById('root');
if (root !== null) {
  // Rust labels a picture-in-picture panel's window with its application's ID.
  const { label } = getCurrentWindow();
  const panel = label.startsWith(PANEL_LABEL) ? label.slice(PANEL_LABEL.length) : null;
  createRoot(root).render(<StrictMode>{panel === null ? <App /> : <Panel app={panel} />}</StrictMode>);
}
