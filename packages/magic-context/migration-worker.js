import"./index-0h2mkab2.js";
import {
  setLogLineForwarder2,
  log2
} from "./index-70z4rh9k.js";
import {
  Database2
} from "./index-wgycedrj.js";
import"./index-135e8hvg.js";
import {
  runMigrationsWithRetry
} from "./index-h24vb78r.js";
import"./index-yztr7672.js";
import"./index-427jm5wb.js";
import"./index-n0zjvs3h.js";
import"./index-76n1gvtq.js";
import"./index-8zsv1bkh.js";
import"./index-9r2s0xqh.js";
import {
  setSqlitePragmaConfig2,
  initializeDatabase2
} from "./index-h3xx4qer.js";
import"./index-qkhcb8y0.js";
import"./index-8sqebjzk.js";
import"./index-h940bz1d.js";
import"./index-xts8b178.js";
import"./index-t97z2f0z.js";
import"./index-jgjtxten.js";
import {
  closeQuietly
} from "./index-nrzkqte4.js";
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
