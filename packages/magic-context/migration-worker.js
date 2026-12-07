import"./index-0h2mkab2.js";
import {
  setLogLineForwarder2,
  log2
} from "./index-8a1v6dpg.js";
import {
  Database2
} from "./index-g4gysp81.js";
import"./index-135e8hvg.js";
import {
  runMigrationsWithRetry
} from "./index-14ap5sgs.js";
import"./index-zghwww7w.js";
import"./index-n0zjvs3h.js";
import"./index-fdtxzpcr.js";
import"./index-w60m06xv.js";
import {
  setSqlitePragmaConfig2,
  initializeDatabase2
} from "./index-21g2kh8g.js";
import"./index-d9pcb883.js";
import"./index-8sqebjzk.js";
import"./index-nwba42wf.js";
import"./index-x2n261wp.js";
import"./index-rada968n.js";
import"./index-9je0prqb.js";
import"./index-phrr9kny.js";
import {
  closeQuietly
} from "./index-nrzkqte4.js";
import"./index-cmv3ywnn.js";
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
      initializeDatabase2(db, data.busyTimeoutMs, data.dbPath);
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
