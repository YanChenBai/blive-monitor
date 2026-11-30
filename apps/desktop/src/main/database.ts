import { join } from 'node:path';

import { sql } from 'drizzle-orm';
import { drizzle } from 'drizzle-orm/node-sqlite';

export function openDesktopDatabase(userDataPath: string) {
  const database = drizzle(join(userDataPath, 'blive-monitor.sqlite'));

  try {
    database.run(sql`PRAGMA journal_mode = WAL`);

    return database;
  } catch (error) {
    database.$client.close();
    throw error;
  }
}
