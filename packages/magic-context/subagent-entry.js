import {
  TOKEN_BUDGET_TOOL_REFUSAL
} from "./index-tmcjp9fp.js";
import {
  setHarness2
} from "./index-0h2mkab2.js";
import {
  log2
} from "./index-cmjan4v7.js";
import"./index-4wr4v5zx.js";
import {
  setStoragePrivatePermissionEnforcement
} from "./index-dwz6wm5p.js";
import {
  resolveProjectIdentityForSession
} from "./index-93epgnc4.js";
import"./index-4eaj0ndz.js";
import"./index-9r2s0xqh.js";
import"./index-3bqde3gk.js";
import {
  openDatabase2
} from "./index-5d7vprn8.js";
import"./index-9zffqaza.js";
import"./index-8sqebjzk.js";
import"./index-vt02ea9v.js";
import"./index-q04axt2a.js";
import"./index-2f35xa72.js";
import"./index-dp3qvrab.js";
import"./index-f1p6kbn8.js";
import"./index-c5tx64nk.js";
import"./index-135e8hvg.js";
import"./index-jpcm72zd.js";
import {
  loadPiConfig,
  ensureProjectRegisteredFromPiDirectory,
  resolvePiHarnessKind,
  reportSubagentStartupError,
  registerMagicContextTools
} from "./index-amefg037.js";
import"./index-70k9sk6g.js";
import"./index-0g4txf1t.js";
import"./index-v0428xk1.js";
import"./index-kvgcjgs8.js";
import"./index-1vkx1s1w.js";
import"./index-31ycrh92.js";
import"./index-m589hkwa.js";
import"./index-6bcv8qzx.js";
import"./index-hneeyvbs.js";
import"./index-q1fyt6af.js";
import"./index-p27jecha.js";
import"./index-b6dpc0yt.js";
import"./index-9p40dgkm.js";
import"./index-kr6x7nha.js";
import"./index-fh60yzxp.js";
import"./index-8napag78.js";
import"./index-3bp2ft7s.js";
import"./index-nc137rfa.js";
import"./index-66yefhbk.js";
import"./index-maez2hvn.js";
import"./index-90evmhmq.js";
import"./index-12sf9g1f.js";
import"./index-rs04az6j.js";
import"./index-t4xf86b3.js";
import"./index-wansg05j.js";
import"./index-vg8mytbr.js";
import"./index-zr3e97h1.js";
import"./index-ekadj5rp.js";
import"./index-thhvdp2y.js";
import"./index-q5zyg5z1.js";
import"./index-ymjsy742.js";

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
