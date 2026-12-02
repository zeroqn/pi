import {
  TOKEN_BUDGET_TOOL_REFUSAL
} from "./index-1z41geac.js";
import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  log2
} from "./index-tm11k42a.js";
import"./index-dnp1jjar.js";
import {
  setStoragePrivatePermissionEnforcement
} from "./index-3ntft6aw.js";
import {
  resolveProjectIdentityForSession
} from "./index-5957tzc8.js";
import"./index-jv46qfsq.js";
import {
  openDatabase2
} from "./index-nww87k9p.js";
import"./index-3bb24eb6.js";
import"./index-8sqebjzk.js";
import"./index-m3gn3wpr.js";
import"./index-x2n261wp.js";
import"./index-8w2yar9b.js";
import"./index-d54780tz.js";
import"./index-s863qdwd.js";
import"./index-g1581e4f.js";
import"./index-135e8hvg.js";
import"./index-n0zjvs3h.js";
import"./index-svzkk03s.js";
import"./index-4knyh1kt.js";
import {
  loadPiConfig,
  ensureProjectRegisteredFromPiDirectory,
  resolvePiHarnessKind,
  reportSubagentStartupError,
  registerMagicContextTools
} from "./index-p2t4trmz.js";
import"./index-vcegxfwg.js";
import"./index-zwhxt0rc.js";
import"./index-c43phwmn.js";
import"./index-5svm4z5q.js";
import"./index-e2kwj9ha.js";
import"./index-8k6k3dfq.js";
import"./index-9p40dgkm.js";
import"./index-9z59sma1.js";
import"./index-yhzhdp3m.js";
import"./index-f76n28x8.js";
import"./index-cfrr56rt.js";
import"./index-6qs52ema.js";
import"./index-1xjqk8mz.js";
import"./index-6x556c2q.js";
import"./index-y2egy0fk.js";
import"./index-hnassz8v.js";
import"./index-8d2z6503.js";
import"./index-s07z4xfw.js";
import"./index-0w1cq1z8.js";
import"./index-dgxfbvxr.js";
import"./index-xyn3kb6a.js";
import"./index-v5sgfwkt.js";
import"./index-1ts77n1b.js";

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
