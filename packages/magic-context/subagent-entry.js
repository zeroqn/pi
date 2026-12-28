import {
  TOKEN_BUDGET_TOOL_REFUSAL
} from "./index-rakn825v.js";
import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  log2
} from "./index-qhr6z99h.js";
import"./index-etbwptek.js";
import {
  setStoragePrivatePermissionEnforcement
} from "./index-xpdm7w9w.js";
import {
  resolveProjectIdentityForSession
} from "./index-jxf36a16.js";
import"./index-fndv6b6g.js";
import"./index-9r2s0xqh.js";
import"./index-0zpzb7fm.js";
import {
  openDatabase2
} from "./index-p9akjqrw.js";
import"./index-1cztgrv9.js";
import"./index-8sqebjzk.js";
import"./index-202h96ff.js";
import"./index-bpk1yksg.js";
import"./index-dfw8wrrj.js";
import"./index-hg94gf8f.js";
import"./index-4cjjtrvv.js";
import"./index-9b6fwrpz.js";
import"./index-135e8hvg.js";
import"./index-jpcm72zd.js";
import {
  loadPiConfig,
  ensureProjectRegisteredFromPiDirectory,
  resolvePiHarnessKind,
  reportSubagentStartupError,
  registerMagicContextTools
} from "./index-01dvr73n.js";
import"./index-70k9sk6g.js";
import"./index-0g4txf1t.js";
import"./index-sfb3t3gv.js";
import"./index-e2m2z4j4.js";
import"./index-e4tm69ma.js";
import"./index-31ycrh92.js";
import"./index-hq4ap4nm.js";
import"./index-mrkt9m32.js";
import"./index-yp5gxq2p.js";
import"./index-md3pktfq.js";
import"./index-p27jecha.js";
import"./index-hv6ncskr.js";
import"./index-9p40dgkm.js";
import"./index-qfb09dex.js";
import"./index-fh60yzxp.js";
import"./index-1n8sef6j.js";
import"./index-3et83bnf.js";
import"./index-g8x4r014.js";
import"./index-56khnn5s.js";
import"./index-79jvnfb2.js";
import"./index-vbvybfwp.js";
import"./index-w02rvx85.js";
import"./index-7eyy0t0m.js";
import"./index-3qwcwvmw.js";
import"./index-re64by54.js";
import"./index-wk1rqstd.js";
import"./index-chthqrp3.js";
import"./index-h93jbpqr.js";
import"./index-nr68d18d.js";
import"./index-0vzff26r.js";
import"./index-9e42mfvc.js";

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
