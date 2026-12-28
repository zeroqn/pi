import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  Database2
} from "./index-etbwptek.js";
import {
  isWorkerCloseMessage,
  exitOnWorkerClose
} from "./index-bpk1yksg.js";
import"./index-qhr6z99h.js";
import {
  tryInstallChunkScopeRepairTriggers
} from "./index-jxf36a16.js";
import"./index-xpdm7w9w.js";
import"./index-e2m2z4j4.js";
import"./index-8sqebjzk.js";
import"./index-202h96ff.js";
import"./index-dfw8wrrj.js";
import"./index-0zpzb7fm.js";
import"./index-hg94gf8f.js";
import"./index-e4tm69ma.js";
import"./index-9b6fwrpz.js";
import"./index-0g4txf1t.js";
import"./index-jpcm72zd.js";
import"./index-rakn825v.js";
import"./index-31ycrh92.js";
import"./index-hq4ap4nm.js";
import {
  replaceCompartmentChunkEmbeddings2,
  recordChunkEmbedBackoff2,
  loadUnembeddedSessionChunkCandidates2,
  countUnembeddedSessionCompartments2
} from "./index-mrkt9m32.js";
import {
  acquireGitSweepLease,
  renewGitSweepLease,
  releaseGitSweepLease,
  recordSessionProjectIdentity
} from "./index-qfb09dex.js";
import"./index-fndv6b6g.js";
import"./index-9r2s0xqh.js";
import {
  LATEST_SUPPORTED_VERSION2,
  enforceSchemaFence2,
  applyContextJournalMode2
} from "./index-p9akjqrw.js";
import"./index-1cztgrv9.js";
import"./index-4cjjtrvv.js";
import"./index-135e8hvg.js";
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
          const { createReconciliationReaderPool, reconcileFtsPage } = await import("./message-index-reconcile-worker-n6fmhyfp.js");
          readers ??= createReconciliationReaderPool();
          value = await reconcileFtsPage(db, input.input, observe?.(input.input), readers);
          break;
        }
        case "remove-undone": {
          activeReconcile = new Int32Array(input.input.cancelled);
          const { removeUndoneFtsRows } = await import("./message-index-reconcile-worker-n6fmhyfp.js");
          value = await removeUndoneFtsRows(db, input.input);
          break;
        }
        case "sweep": {
          activeReconcile = new Int32Array(input.input.cancelled);
          const { createReconciliationReaderPool, sweepFtsPage } = await import("./message-index-reconcile-worker-n6fmhyfp.js");
          readers ??= createReconciliationReaderPool();
          value = await sweepFtsPage(db, input.input, readers);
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
      if (input.kind === "reconcile" || input.kind === "remove-undone" || input.kind === "sweep") {
        activeReconcile = undefined;
        if (closing)
          close();
      }
    }
  });
}

// ../plugin/src/features/magic-context/chunk-embedding-write-worker.ts
serveWorkerJobs((data, port) => runChunkEmbeddingWriter(data, port), false);
