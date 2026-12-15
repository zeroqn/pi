import {
  TOKEN_BUDGET_TOOL_REFUSAL
} from "./index-xs9tva4y.js";
import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  log2
} from "./index-8a1v6dpg.js";
import {
  setStoragePrivatePermissionEnforcement
} from "./index-6axsaksd.js";
import {
  resolveProjectIdentityForSession
} from "./index-mhc35099.js";
import"./index-3xffdsbn.js";
import {
  openDatabase2
} from "./index-v7ym8bc3.js";
import"./index-d9pcb883.js";
import"./index-8sqebjzk.js";
import"./index-hd5t8m45.js";
import"./index-x2n261wp.js";
import"./index-nz9t31vx.js";
import"./index-3b2qzrwe.js";
import"./index-dkpdz275.js";
import"./index-ysa1r32p.js";
import"./index-135e8hvg.js";
import"./index-n0zjvs3h.js";
import"./index-72kc5vmj.js";
import"./index-9y26fa9e.js";
import {
  loadPiConfig,
  ensureProjectRegisteredFromPiDirectory,
  resolvePiHarnessKind,
  reportSubagentStartupError,
  registerMagicContextTools
} from "./index-jmsjeahs.js";
import"./index-40jz300z.js";
import"./index-2nzw4tzt.js";
import"./index-6sz6w4k1.js";
import"./index-z4bhw6b8.js";
import"./index-409kt8h3.js";
import"./index-h9n1zy7y.js";
import"./index-9p40dgkm.js";
import"./index-54yyyrks.js";
import"./index-fh60yzxp.js";
import"./index-k4tnxsh2.js";
import"./index-4mytttf1.js";
import"./index-65g06k2a.js";
import"./index-32bvwzax.js";
import"./index-6x556c2q.js";
import"./index-5s2rhme2.js";
import"./index-rjkqxxes.js";
import"./index-5mm9sdcy.js";
import"./index-er4sz9eq.js";
import"./index-b674cvme.js";
import"./index-bmgrnb9p.js";
import"./index-m7xwr9sv.js";
import"./index-nvrb7gt4.js";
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
