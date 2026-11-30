import { join } from 'node:path';

import { app, BrowserWindow } from 'electron';

async function openWindow(): Promise<void> {
  const window = new BrowserWindow({
    width: 1080,
    height: 720,
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });

  const rendererUrl = process.env.ELECTRON_RENDERER_URL;

  if (!app.isPackaged && rendererUrl) {
    await window.loadURL(rendererUrl);

    return;
  }

  await window.loadFile(join(import.meta.dirname, '../renderer/index.html'));
}

function reportStartupError(error: unknown): void {
  console.error(error);
  app.exit(1);
}

app
  .whenReady()
  .then(async () => {
    app.on('activate', () => {
      if (BrowserWindow.getAllWindows().length === 0) {
        void openWindow().catch(reportStartupError);
      }
    });

    await openWindow();
  })
  .catch(reportStartupError);

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') {
    app.quit();
  }
});
