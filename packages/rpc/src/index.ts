import { oc, type } from '@orpc/contract';
import type { RouterContractClient } from '@orpc/contract';

export const appContract = {
  app: {
    getInfo: oc.output(type<{ name: string; version: string }>()),
  },
};

export type AppRpcClient = RouterContractClient<typeof appContract>;
