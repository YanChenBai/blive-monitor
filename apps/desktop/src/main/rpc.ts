import { appContract } from '@blive-monitor/rpc';
import { implement } from '@orpc/server';
import { RPCHandler } from '@orpc/server/message-port';
import { app } from 'electron';
import type { WebContents } from 'electron';

import { RPC_CONNECT_CHANNEL } from '../shared/rpc';

const contract = implement(appContract);

const handler = new RPCHandler(
  contract.router({
    app: {
      getInfo: contract.app.getInfo.handler(() => ({
        name: app.getName(),
        version: app.getVersion(),
      })),
    },
  }),
);

export function registerWindowRpc(contents: WebContents, rendererUrl: string): void {
  contents.ipc.on(RPC_CONNECT_CHANNEL, event => {
    const [port] = event.ports;
    const frame = event.senderFrame;

    if (!port) {
      return;
    }

    if (frame !== contents.mainFrame || frame.url.split('#')[0] !== rendererUrl) {
      port.close();

      return;
    }

    handler.upgrade(port);
    port.start();
  });
}
