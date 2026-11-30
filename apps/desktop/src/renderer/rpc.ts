import type { AppRpcClient } from '@blive-monitor/rpc';
import { createORPCClient } from '@orpc/client';
import { RPCLink } from '@orpc/client/message-port';
import { createPiniaColadaUtils } from '@orpc/pinia-colada';

import { RPC_CONNECT_CHANNEL } from '../shared/rpc';

const { port1: clientPort, port2: serverPort } = new MessageChannel();
const client: AppRpcClient = createORPCClient(new RPCLink({ port: clientPort }));

const targetOrigin = window.location.protocol === 'file:' ? '*' : window.location.origin;
// Chromium 的 file: 页面使用不透明 origin，消息仍只发送给当前窗口。
window.postMessage(RPC_CONNECT_CHANNEL, targetOrigin, [serverPort]);
clientPort.start();

import.meta.hot?.dispose(() => clientPort.close());

export const rpc = createPiniaColadaUtils(client);
