import { ipcRenderer } from 'electron';

import { RPC_CONNECT_CHANNEL } from '../shared/rpc';

const rendererOrigin = window.location.protocol === 'file:' ? 'null' : window.location.origin;

window.addEventListener('message', event => {
  if (
    event.source !== window ||
    event.origin !== rendererOrigin ||
    event.data !== RPC_CONNECT_CHANNEL ||
    event.ports.length !== 1
  ) {
    return;
  }

  ipcRenderer.postMessage(RPC_CONNECT_CHANNEL, null, [...event.ports]);
});
