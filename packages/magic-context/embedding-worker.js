import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  log2,
  flushLogger2
} from "./index-70z4rh9k.js";
import"./index-wgycedrj.js";
import {
  setStoragePrivatePermissionEnforcement
} from "./index-76n1gvtq.js";
import"./index-76thw0eq.js";
import"./index-7qej9cc4.js";
import {
  serveEmbeddingWorker,
  resolveLocalEmbeddingWorkerRuntime,
  getLocalEmbeddingNativeMemoryStats,
  LocalEmbeddingProvider
} from "./index-4hjdgz4a.js";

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
