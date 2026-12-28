import"./index-0h2mkab2.js";
import {
  setLogLineForwarder2,
  log2
} from "./index-qhr6z99h.js";
import {
  Database2
} from "./index-etbwptek.js";
import"./index-135e8hvg.js";
import {
  runMigrationsWithRetry
} from "./index-4cjjtrvv.js";
import"./index-0zpzb7fm.js";
import {
  closeQuietly
} from "./index-9b6fwrpz.js";
import"./index-jpcm72zd.js";
import"./index-xpdm7w9w.js";
import"./index-jxf36a16.js";
import"./index-fndv6b6g.js";
import"./index-9r2s0xqh.js";
import {
  setSqlitePragmaConfig2,
  initializeDatabase2
} from "./index-p9akjqrw.js";
import"./index-1cztgrv9.js";
import"./index-8sqebjzk.js";
import"./index-202h96ff.js";
import"./index-bpk1yksg.js";
import"./index-dfw8wrrj.js";
import"./index-hg94gf8f.js";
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
