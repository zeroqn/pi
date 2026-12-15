import {
  TOKEN_BUDGET_TOOL_REFUSAL
} from "./index-bvh4s59h.js";
import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  log2
} from "./index-70z4rh9k.js";
import"./index-wgycedrj.js";
import {
  setStoragePrivatePermissionEnforcement
} from "./index-76n1gvtq.js";
import {
  resolveProjectIdentityForSession
} from "./index-8zsv1bkh.js";
import"./index-9r2s0xqh.js";
import"./index-yztr7672.js";
import {
  openDatabase2
} from "./index-h3xx4qer.js";
import"./index-qkhcb8y0.js";
import"./index-8sqebjzk.js";
import"./index-h940bz1d.js";
import"./index-xts8b178.js";
import"./index-t97z2f0z.js";
import"./index-jgjtxten.js";
import"./index-h24vb78r.js";
import"./index-427jm5wb.js";
import"./index-135e8hvg.js";
import"./index-n0zjvs3h.js";
import"./index-9y26fa9e.js";
import {
  loadPiConfig,
  ensureProjectRegisteredFromPiDirectory,
  resolvePiHarnessKind,
  reportSubagentStartupError,
  registerMagicContextTools
} from "./index-fz8s1m8y.js";
import"./index-76thw0eq.js";
import"./index-gmkfe4qf.js";
import"./index-7qej9cc4.js";
import"./index-0ng3ezp0.js";
import"./index-4hjdgz4a.js";
import"./index-vc90mn49.js";
import"./index-p27jecha.js";
import"./index-a4c8md5v.js";
import"./index-9p40dgkm.js";
import"./index-adyefjym.js";
import"./index-fh60yzxp.js";
import"./index-2pcep89s.js";
import"./index-ek1qkbq5.js";
import"./index-700aw035.js";
import"./index-smvqvra4.js";
import"./index-6x556c2q.js";
import"./index-5x8vdn79.js";
import"./index-ps4nnqkg.js";
import"./index-wh5pbna6.js";
import"./index-x80r988g.js";
import"./index-sa93prss.js";
import"./index-mwnj1y5s.js";
import"./index-8pvrpt4w.js";
import"./index-k0r17kst.js";
import"./index-3qcrcegr.js";
import"./index-k4axa5te.js";

// src/subagent-entry.ts
import { readFileSync } from "node:fs";
var SUBAGENT_DREAMER_ACTIONS_FLAG = "magic-context-dreamer-actions";
var openedDb;
function magicContextSubagentExtension(pi) {
  let startupComplete = false;
  let startupError;
  let failureReported = false;
  const reportStartupFailure = async () => {
    if (failureReported)
      return;
    failureReported = true;
    await reportSubagentStartupError(startupError ?? "Magic Context child startup did not complete");
  };
  pi.on("context", async () => {
    if (startupComplete)
      return;
    try {
      await reportStartupFailure();
    } finally {
      process.exit(1);
    }
  });
  setHarness2(resolvePiHarnessKind());
  pi.registerFlag(SUBAGENT_DREAMER_ACTIONS_FLAG, {
    description: "Register ctx_memory with dreamer actions for Magic Context subagents.",
    type: "boolean",
    default: false
  });
  const budgetGuardFile = process.env.MAGIC_CONTEXT_SUBAGENT_BUDGET_GUARD_FILE;
  if (budgetGuardFile) {
    pi.on("tool_call", () => {
      try {
        if (readFileSync(budgetGuardFile, "utf8") === "finalize") {
          return { block: true, reason: TOKEN_BUDGET_TOOL_REFUSAL };
        }
      } catch {
        return { block: true, reason: TOKEN_BUDGET_TOOL_REFUSAL };
      }
      return;
    });
  }
  pi.on("session_start", async () => {
    try {
      const directory = process.cwd();
      const { config: cfg, registrationPromptSurface } = loadPiConfig({
        cwd: directory
      });
      setStoragePrivatePermissionEnforcement(cfg.storage.enforce_private_permissions);
      const db = openDatabase2();
      if (!db) {
        throw new Error("storage open failed; refusing to start without Magic Context tools");
      }
      openedDb = db;
      await ensureProjectRegisteredFromPiDirectory(directory, db);
      const dreamerActionsEnabled = pi.getFlag(SUBAGENT_DREAMER_ACTIONS_FLAG) === true;
      registerMagicContextTools(pi, {
        rerankConnectionFile: cfg.subc?.connection_file,
        rerankConfig: cfg.rerank,
        db,
        ensureProjectRegistered: ensureProjectRegisteredFromPiDirectory,
        resolveProjectIdentity: (ctx) => resolveProjectIdentityForSession(ctx.cwd, cfg.allow_home_project),
        memoryToolEnabled: dreamerActionsEnabled,
        allowDreamerActions: dreamerActionsEnabled,
        sessionScopedToolsDisabled: true,
        todowriteEnabled: cfg.todowrite.enabled,
        todowriteCommandEnabled: false,
        promptSurface: registrationPromptSurface
      });
      log2(`[pi-subagent] registered tools: ctx_search${dreamerActionsEnabled ? ", ctx_memory" : ""}${cfg.todowrite.enabled ? ", todowrite" : ""}` + ` (ctx_note/ctx_expand omitted: --no-session child;` + ` memory=${cfg.memory.enabled}, embedding=${cfg.embedding.provider !== "off"},` + ` git_commits=${cfg.memory.git_commit_indexing.enabled}, dreamer_actions=${dreamerActionsEnabled})`);
      startupComplete = true;
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      startupError = `Magic Context child startup failed: ${message}`;
      log2(`[pi-subagent] startup failed: ${message}`);
      process.exitCode = 1;
      await reportStartupFailure();
      throw err;
    }
  });
  pi.on("session_shutdown", () => {
    if (openedDb) {
      try {
        openedDb.close();
      } catch {}
      openedDb = undefined;
    }
  });
}
export {
  magicContextSubagentExtension as default
};
