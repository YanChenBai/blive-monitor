import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

import { app, BrowserWindow } from 'electron';

import { openDesktopDatabase } from './database';
import { registerWindowRpc } from './rpc';

async function openWindow(): Promise<void> {
  const rendererPath = join(import.meta.dirname, '../renderer/index.html');

  const devUrl = app.isPackaged ? undefined : process.env.ELECTRON_RENDERER_URL;
  const rendererUrl = devUrl ? new URL(devUrl).href : pathToFileURL(rendererPath).href;

  const window = new BrowserWindow({
    width: 1080,
    height: 720,
    webPreferences: {
      preload: join(import.meta.dirname, '../preload/index.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });

  window.webContents.on('will-navigate', event => event.preventDefault());
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  registerWindowRpc(window.webContents, rendererUrl);
  await window.loadURL(rendererUrl);
}

function reportStartupError(error: unknown): void {
  console.error(error);
  app.exit(1);
}

app
  .whenReady()
  .then(async () => {
    const database = openDesktopDatabase(app.getPath('userData'));
    app.once('will-quit', () => database.$client.close());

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
