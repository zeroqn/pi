import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  Database2
} from "./index-wgycedrj.js";
import {
  isWorkerCloseMessage,
  exitOnWorkerClose
} from "./index-xts8b178.js";
import"./index-70z4rh9k.js";
import {
  tryInstallChunkScopeRepairTriggers
} from "./index-8zsv1bkh.js";
import"./index-76n1gvtq.js";
import"./index-7qej9cc4.js";
import"./index-8sqebjzk.js";
import"./index-h940bz1d.js";
import"./index-t97z2f0z.js";
import"./index-yztr7672.js";
import"./index-jgjtxten.js";
import {
  replaceCompartmentChunkEmbeddings2,
  recordChunkEmbedBackoff2,
  loadUnembeddedSessionChunkCandidates2,
  countUnembeddedSessionCompartments2
} from "./index-0ng3ezp0.js";
import {
  recordSessionProjectIdentity,
  acquireGitSweepLease,
  renewGitSweepLease,
  releaseGitSweepLease
} from "./index-adyefjym.js";
import"./index-9r2s0xqh.js";
import {
  LATEST_SUPPORTED_VERSION2,
  enforceSchemaFence2,
  applyContextJournalMode2
} from "./index-h3xx4qer.js";
import"./index-qkhcb8y0.js";
import"./index-h24vb78r.js";
import"./index-427jm5wb.js";
import"./index-135e8hvg.js";
import"./index-n0zjvs3h.js";
import {
  serveWorkerJobs
} from "./index-nypgv96r.js";

// ../plugin/src/features/magic-context/chunk-embedding-worker-job.ts
function runChunkEmbeddingWriter(workerData, port, observe) {
  setHarness2(workerData.harness);
  const db = new Database2(workerData.path);
  if (!enforceSchemaFence2(db, workerData.path, LATEST_SUPPORTED_VERSION2)) {
    db.close();
    throw new Error("chunk embedding writer rejected an unsupported store schema");
  }
  const timeout = workerData.job === "fts-reconciliation" ? 0 : Math.max(0, Math.floor(workerData.timeout));
  db.exec(`PRAGMA busy_timeout=${timeout}; PRAGMA foreign_keys=ON`);
  applyContextJournalMode2(db, workerData.path);
  if (!workerData.job)
    tryInstallChunkScopeRepairTriggers(db);
  let readers;
  let activeReconcile;
  let closing = false;
  const finishClose = () => {
    readers?.close();
    db.close();
  };
  const { closePort } = exitOnWorkerClose(port, finishClose, false, false);
  const close = () => {
    try {
      finishClose();
    } finally {
      closePort();
    }
  };
  port.on("message", async (input) => {
    if (isWorkerCloseMessage(input)) {
      if (closing)
        return;
      closing = true;
      if (activeReconcile)
        Atomics.store(activeReconcile, 0, 1);
      else
        close();
      return;
    }
    if (closing)
      return;
    try {
      let value;
      switch (input.kind) {
        case "reconcile": {
          activeReconcile = new Int32Array(input.input.cancelled);
          const { createReconciliationReaderPool, reconcileFtsPage } = await import("./message-index-reconcile-worker-czef0ryn.js");
          readers ??= createReconciliationReaderPool();
          value = await reconcileFtsPage(db, input.input, observe?.(input.input), readers);
          break;
        }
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
    } finally {
      if (input.kind === "reconcile") {
        activeReconcile = undefined;
        if (closing)
          close();
      }
    }
  });
}

// ../plugin/src/features/magic-context/chunk-embedding-write-worker.ts
serveWorkerJobs((data, port) => runChunkEmbeddingWriter(data, port), false);
