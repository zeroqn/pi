import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  Database2
} from "./index-3xffdsbn.js";
import {
  isWorkerCloseMessage,
  exitOnWorkerClose
} from "./index-x2n261wp.js";
import"./index-8a1v6dpg.js";
import {
  tryInstallChunkScopeRepairTriggers
} from "./index-mhc35099.js";
import"./index-72kc5vmj.js";
import"./index-2nzw4tzt.js";
import"./index-8sqebjzk.js";
import"./index-hd5t8m45.js";
import"./index-nz9t31vx.js";
import"./index-3b2qzrwe.js";
import {
  replaceCompartmentChunkEmbeddings2,
  recordChunkEmbedBackoff2,
  loadUnembeddedSessionChunkCandidates2,
  countUnembeddedSessionCompartments2
} from "./index-6sz6w4k1.js";
import {
  recordSessionProjectIdentity,
  acquireGitSweepLease,
  renewGitSweepLease,
  releaseGitSweepLease
} from "./index-54yyyrks.js";
import"./index-6axsaksd.js";
import {
  LATEST_SUPPORTED_VERSION2,
  enforceSchemaFence2,
  applyContextJournalMode2
} from "./index-v7ym8bc3.js";
import"./index-d9pcb883.js";
import"./index-dkpdz275.js";
import"./index-ysa1r32p.js";
import"./index-135e8hvg.js";
import"./index-n0zjvs3h.js";
import"./index-cmv3ywnn.js";
import {
  serveWorkerJobs
} from "./index-nypgv96r.js";

// ../plugin/src/features/magic-context/chunk-embedding-write-worker.ts
serveWorkerJobs((workerData, port) => {
  setHarness2(workerData.harness);
  const db = new Database2(workerData.path);
  if (!enforceSchemaFence2(db, workerData.path, LATEST_SUPPORTED_VERSION2)) {
    db.close();
    throw new Error("chunk embedding writer rejected an unsupported store schema");
  }
  const timeout = Math.max(0, Math.floor(workerData.timeout));
  db.exec(`PRAGMA busy_timeout=${timeout}; PRAGMA foreign_keys=ON`);
  applyContextJournalMode2(db, workerData.path);
  tryInstallChunkScopeRepairTriggers(db);
  exitOnWorkerClose(port, () => db.close(), false);
  port.on("message", (input) => {
    if (isWorkerCloseMessage(input))
      return;
    try {
      let value;
      switch (input.kind) {
        case "replace":
          replaceCompartmentChunkEmbeddings2(db, input.rows, input.sourceKey);
          break;
        case "project":
          recordSessionProjectIdentity(db, input.session, input.project);
          break;
        case "count":
          value = countUnembeddedSessionCompartments2(db, input.project, input.session, input.model, input.tokens);
          break;
        case "candidates":
          value = loadUnembeddedSessionChunkCandidates2(db, input.project, input.session, input.model, input.limit, input.excluded, input.tokens, true);
          break;
        case "backoff":
          recordChunkEmbedBackoff2(db, input.candidate, input.project, input.model);
          break;
        case "acquire":
          value = acquireGitSweepLease(db, input.project, input.holder, {
            ignoreCooldown: true
          });
          break;
        case "renew":
          value = renewGitSweepLease(db, input.project, input.holder);
          break;
        case "release":
          releaseGitSweepLease(db, input.project, input.holder);
          break;
      }
      port.postMessage({ value });
    } catch (error) {
      port.postMessage({ error: error instanceof Error ? error.message : String(error) });
    }
  });
}, false);
