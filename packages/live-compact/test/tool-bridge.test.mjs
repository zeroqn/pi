import assert from "node:assert/strict";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { registerHooks } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import piLiveCompact from "../src/extension.js";
import { rememberOriginal } from "../src/shadow.mjs";
import { textOf } from "../src/plan.mjs";

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith(".") || specifier.startsWith("/")) && !/\.[a-zA-Z0-9]+$/.test(specifier)) {
      const base = specifier.startsWith("/")
        ? specifier
        : resolve(dirname(fileURLToPath(context.parentURL)), specifier);
      for (const ext of [".ts", ".js", ".mjs"]) {
        if (existsSync(base + ext)) return nextResolve(specifier + ext, context);
      }
    }
    return nextResolve(specifier, context);
  },
});
const { gatherToolBridge } = await import("../../../builtins/tool-bridge/src/adapter.ts");

const OWNERS_SYMBOL = Symbol.for("pi-tool-bridge:owners");
const text = (value) => [{ type: "text", text: value }];
const call = (id, name = "bash") => ({ type: "toolCall", id, name, arguments: {} });
const raw = "numbered line\n".repeat(6000);

function setup(t, env = {}) {
  const root = mkdtempSync(join(tmpdir(), "lc-bridge-"));
  const shadow = join(root, "vault");
  const log = join(root, "events");
  const initial = { ...process.env };
  for (const key of Object.keys(initial)) if (key.startsWith("PI_LIVE_COMPACT_")) delete process.env[key];
  for (const [key, value] of Object.entries({ SHADOW: shadow, LOG: log, ...env })) {
    process.env["PI_LIVE_COMPACT_" + key] = value;
  }
  const hooks = {};
  const tools = {};
  piLiveCompact({
    on(name, handler) { hooks[name] = handler; },
    registerTool(tool) { tools[tool.name] = tool; },
    getAllTools: () => [],
    getCommands: () => [],
  });
  const entries = [];
  const ctx = {
    model: { id: "glm-5.3-flash", api: "openai-completions" },
    getContextUsage: () => ({ tokens: 198000, contextWindow: 200000 }),
    sessionManager: {
      getSessionId: () => "bridge-root",
      getEntries: () => [],
      isPersisted: () => true,
      buildSessionProjection: () => ({ entries }),
    },
  };
  const add = (id, message) => entries.push({ sourceEntry: { id }, messages: [message] });
  const user = (id) => add(id, { role: "user", content: id });
  const assistant = (id, content) => add(id, { role: "assistant", content });
  const result = (id, content, name = "bash") => add("res" + id, {
    role: "toolResult", toolCallId: id, toolName: name, content, isError: false,
  });
  const round = (id, content = text(raw)) => {
    assistant(id, [call(id)]);
    result(id, content);
  };
  const notice = () => hooks.context({ messages: entries.flatMap((entry) => entry.messages) }, ctx)?.messages.at(-1)?.content;
  const publication = () => globalThis[OWNERS_SYMBOL]?.get("pi-live-compact");
  t.after(() => {
    hooks.session_shutdown?.({}, ctx);
    for (const key of Object.keys(process.env)) if (key.startsWith("PI_LIVE_COMPACT_")) delete process.env[key];
    for (const [key, value] of Object.entries(initial)) if (key.startsWith("PI_LIVE_COMPACT_")) process.env[key] = value;
    rmSync(root, { recursive: true, force: true });
  });
  return { root, shadow, log, hooks, tools, entries, ctx, add, user, assistant, result, round, notice, publication };
}

function history(f) {
  f.user("old");
  f.round("item0");
  f.user("current");
}

test("publishes live_compact_context and default-on recall through tool-bridge before session_start", (t) => {
  const f = setup(t);
  const slot = globalThis[OWNERS_SYMBOL];
  assert.ok(slot instanceof Map);
  const publication = slot.get("pi-live-compact");
  assert.ok(publication);
  assert.equal(publication.owner, "live-compact");
  assert.equal(publication.apiVersion, 1);

  const entries = publication.catalogue(f.ctx);
  assert.deepEqual(entries.map((entry) => entry.name), ["live_compact_context", "live_compact_recall"]);
  for (const entry of entries) {
    assert.equal(typeof entry.description, "string");
    assert.equal(typeof entry.snippet, "string");
    assert.equal(typeof entry.parameters, "object");
  }

  const gathered = gatherToolBridge(f.ctx);
  const names = gathered.tools
    .filter((tool) => tool.owner === "live-compact")
    .map((tool) => tool.entry.name);
  assert.deepEqual(names, ["live_compact_context", "live_compact_recall"]);
});

test("omits live_compact_recall from tool-bridge when PI_LIVE_COMPACT_RECALL=0", (t) => {
  const f = setup(t, { RECALL: "0" });
  assert.deepEqual(f.publication().catalogue(f.ctx).map((entry) => entry.name),
    ["live_compact_context"]);
  const names = gatherToolBridge(f.ctx).tools
    .filter((tool) => tool.owner === "live-compact")
    .map((tool) => tool.entry.name);
  assert.deepEqual(names, ["live_compact_context"]);
});

test("catalogue returns [] for another session and for a child session", (t) => {
  const f = setup(t);
  const publication = f.publication();
  assert.ok(publication.catalogue(f.ctx).length);
  const other = {
    ...f.ctx,
    sessionManager: { ...f.ctx.sessionManager, getSessionId: () => "bridge-other" },
  };
  assert.deepEqual(publication.catalogue(other), []);
  f.hooks.session_start({}, f.ctx);
  assert.deepEqual(publication.catalogue(other), []);
  const child = {
    ...f.ctx,
    sessionManager: {
      ...f.ctx.sessionManager,
      getEntries: () => [{ type: "custom", customType: "rlm-child", data: { depth: 1 } }],
    },
  };
  assert.deepEqual(publication.catalogue(child), []);
});

test("bridged read calls the registered tool's execute path", async (t) => {
  const f = setup(t);
  f.hooks.session_start({}, f.ctx);
  const stored = rememberOriginal({
    targetId: "ingress:bridge-read",
    toolCallId: "ingress:bridge-read",
    toolName: "bash",
    archiveKind: "ingress",
    text: "bridged archive line",
  }, "bridge-root", f.shadow);
  assert.equal(stored.status, "stored");
  const response = await f.publication().execute("live_compact_context",
    { action: "read", target: "ingress:bridge-read" }, f.ctx);
  assert.match(textOf(response.content), /bridged archive line/);
  assert.equal(response.details.toolCallId, "ingress:bridge-read");
});

test("bridged recall retrieves archived output through tool-bridge by default", async (t) => {
  const f = setup(t);
  f.hooks.session_start({}, f.ctx);
  const stored = rememberOriginal({
    targetId: "ingress:bridge-recall",
    toolCallId: "ingress:bridge-recall",
    toolName: "bash",
    archiveKind: "ingress",
    text: "bridged recall line",
  }, "bridge-root", f.shadow);
  assert.equal(stored.status, "stored");
  const response = await f.publication().execute("live_compact_recall",
    { toolCallId: "ingress:bridge-recall" }, f.ctx);
  assert.match(textOf(response.content), /bridged recall line/);
});

test("bridged fold queues and commits at turn_end using a python outer call id", async (t) => {
  const f = setup(t, { LOCAL_CUT: "0" });
  f.hooks.session_start({}, f.ctx);
  history(f);
  assert.match(f.notice(), /ritem0/);

  const assistantMessage = {
    role: "assistant",
    content: [call("py-call", "python")],
    usage: { input: 100, cacheRead: 300, output: 125 },
  };
  f.add("py-assistant", assistantMessage);

  const publication = f.publication();
  const response = await publication.execute("live_compact_context", {
    action: "fold",
    changes: [{ start_id: "ritem0", text: "Completed prior work." }],
  }, f.ctx);
  assert.equal(response.details.boundary, "turn_end");
  assert.equal(response.details.queued.length, 1);

  const resultMessage = {
    role: "toolResult",
    toolCallId: "py-call",
    toolName: "python",
    content: response.content,
    isError: false,
  };
  f.add("py-result", resultMessage);

  const drafts = f.hooks.turn_end({
    outcome: "completed",
    turnIndex: 2,
    messageEntryId: "py-assistant",
    message: assistantMessage,
    entries: [],
    toolResultEntryIds: ["py-result"],
    context: { contextEntries: f.entries },
  }, f.ctx).entries;
  assert.deepEqual(drafts.map((draft) => draft.targetId), ["item0", "resitem0"]);
  assert.match(textOf(drafts[0].replacement.content), /^Completed prior work\./);
  assert.equal(drafts[1].replacement, null);

  for (const draft of drafts) {
    const entry = f.entries.find((candidate) => candidate.sourceEntry.id === draft.targetId);
    entry.messages = draft.replacement ? [{ ...entry.messages[0], content: draft.replacement.content }] : [];
  }
  assert.deepEqual(f.hooks.session_before_compact({
    reason: "threshold",
    branchEntries: [{ type: "message", message: assistantMessage }],
  }, f.ctx), { cancel: true });
});

test("bridged fold still rejects multiple outer tool calls", async (t) => {
  const f = setup(t, { LOCAL_CUT: "0" });
  f.hooks.session_start({}, f.ctx);
  history(f);
  assert.match(f.notice(), /ritem0/);
  f.add("py-assistant", {
    role: "assistant",
    content: [call("py-call-1", "python"), call("py-call-2", "bash")],
  });
  await assert.rejects(f.publication().execute("live_compact_context", {
    action: "fold",
    changes: [{ start_id: "ritem0", text: "Completed prior work." }],
  }, f.ctx), /Fold must be called alone/);
});
