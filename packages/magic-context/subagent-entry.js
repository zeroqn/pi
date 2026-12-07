import {
  TOKEN_BUDGET_TOOL_REFUSAL
} from "./index-be9nckb2.js";
import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  log2
} from "./index-8a1v6dpg.js";
import {
  setStoragePrivatePermissionEnforcement
} from "./index-fdtxzpcr.js";
import {
  resolveProjectIdentityForSession
} from "./index-w60m06xv.js";
import"./index-g4gysp81.js";
import {
  openDatabase2
} from "./index-21g2kh8g.js";
import"./index-d9pcb883.js";
import"./index-8sqebjzk.js";
import"./index-nwba42wf.js";
import"./index-x2n261wp.js";
import"./index-rada968n.js";
import"./index-9je0prqb.js";
import"./index-14ap5sgs.js";
import"./index-zghwww7w.js";
import"./index-135e8hvg.js";
import"./index-n0zjvs3h.js";
import"./index-phrr9kny.js";
import"./index-9y26fa9e.js";
import {
  loadPiConfig,
  ensureProjectRegisteredFromPiDirectory,
  resolvePiHarnessKind,
  reportSubagentStartupError,
  registerMagicContextTools
} from "./index-g563qyjk.js";
import"./index-40jz300z.js";
import"./index-eknm95y4.js";
import"./index-r9n8m7m6.js";
import"./index-m983pnt6.js";
import"./index-gjffyta1.js";
import"./index-e1bdtc0t.js";
import"./index-9p40dgkm.js";
import"./index-7wt5twre.js";
import"./index-fh60yzxp.js";
import"./index-y27rmx9n.js";
import"./index-47s9kzt3.js";
import"./index-8d65ad61.js";
import"./index-wgqt0hne.js";
import"./index-6x556c2q.js";
import"./index-pts43gxa.js";
import"./index-7p9cbeqr.js";
import"./index-8jp3xcrk.js";
import"./index-gkx6z583.js";
import"./index-qjpebrsw.js";
import"./index-4st397h6.js";
import"./index-15pjbegg.js";
import"./index-hs0bva4h.js";
import"./index-cmv3ywnn.js";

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
