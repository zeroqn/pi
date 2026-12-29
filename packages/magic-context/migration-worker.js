import"./index-0h2mkab2.js";
import {
  setLogLineForwarder2,
  log2
} from "./index-cmjan4v7.js";
import {
  Database2
} from "./index-4wr4v5zx.js";
import"./index-135e8hvg.js";
import {
  runMigrationsWithRetry
} from "./index-f1p6kbn8.js";
import"./index-3bqde3gk.js";
import {
  closeQuietly
} from "./index-c5tx64nk.js";
import"./index-jpcm72zd.js";
import"./index-dwz6wm5p.js";
import"./index-93epgnc4.js";
import"./index-4eaj0ndz.js";
import"./index-9r2s0xqh.js";
import {
  setSqlitePragmaConfig2,
  initializeDatabase2
} from "./index-5d7vprn8.js";
import"./index-9zffqaza.js";
import"./index-8sqebjzk.js";
import"./index-vt02ea9v.js";
import"./index-q04axt2a.js";
import"./index-2f35xa72.js";
import"./index-dp3qvrab.js";
import {
  serveWorkerJobs
} from "./index-nypgv96r.js";

// ../plugin/src/features/magic-context/migration-worker.ts
serveWorkerJobs(async (data, port) => {
  function post(message) {
    port.postMessage(message);
  }
  async function main() {
    setLogLineForwarder2((line) => post({ type: "log", line }));
    setSqlitePragmaConfig2(data.sqlitePragmaConfig);
    post({ type: "ready" });
    let db;
    try {
      db = new Database2(data.dbPath);
      initializeDatabase2(db, data.busyTimeoutMs, undefined, data.dbPath);
      await runMigrationsWithRetry(db, {
        sleep: async (delayMs) => {
          post({ type: "lock-wait", waiting: true });
          await new Promise((resolve) => setTimeout(resolve, delayMs));
          post({ type: "lock-wait", waiting: false });
        }
      });
      const finished = db;
      db = undefined;
      finished.close();
      log2(`[migrations] migration worker connection closed: ${data.dbPath}`);
      post({ type: "done" });
    } catch (error) {
      post({
        type: "failed",
        message: error instanceof Error ? error.message : String(error)
      });
    } finally {
      if (db)
        closeQuietly(db);
      setLogLineForwarder2(null);
    }
  }
  await main();
  port.close();
});
