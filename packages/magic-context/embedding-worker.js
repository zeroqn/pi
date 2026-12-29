import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  log2,
  flushLogger2
} from "./index-cmjan4v7.js";
import"./index-4wr4v5zx.js";
import {
  setStoragePrivatePermissionEnforcement
} from "./index-dwz6wm5p.js";
import"./index-0g4txf1t.js";
import"./index-kvgcjgs8.js";
import {
  serveEmbeddingWorker,
  resolveLocalEmbeddingWorkerRuntime,
  getLocalEmbeddingNativeMemoryStats,
  LocalEmbeddingProvider
} from "./index-hneeyvbs.js";

// ../plugin/src/features/magic-context/memory/embedding-worker.ts
import { parentPort, workerData } from "node:worker_threads";
setHarness2(workerData.harness);
setStoragePrivatePermissionEnforcement(workerData.enforcePrivateStoragePermissions !== false);
var unsafeNative = workerData.runtimePreference === "native" && resolveLocalEmbeddingWorkerRuntime("native") === "wasm";
if (unsafeNative)
  log2("[magic-context] native embedding worker teardown is unsafe on this Bun version; using WASM. Upgrade the host to Bun >=1.4.0 for native inference.");
var provider = new LocalEmbeddingProvider(workerData.model, workerData.maxInputTokens, workerData.dtype, unsafeNative ? "wasm" : workerData.runtimePreference);
if (parentPort)
  serveEmbeddingWorker(parentPort, provider, {
    batchSize: 2,
    stats: getLocalEmbeddingNativeMemoryStats,
    exit: () => {
      flushLogger2();
      process.exit(0);
    }
  });
