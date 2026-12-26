#!/usr/bin/env node
/**
 * Live smoke for the code-mode cell route to live-compact's tools.
 *
 * Starts a real `pi` host with code-mode, host-bridge, tool-bridge and this package, drives a
 * scripted local OpenAI SSE model that emits one `python` toolCall, and asserts that a monty cell
 * can list and call `live_compact_context` and `live_compact_recall` through `await tool(...)`.
 *
 *   npm run smoke                 # or: node test/live-smoke.mjs
 *   PI_SMOKE_BIN=/path/to/pi npm run smoke
 */
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createInterface } from "node:readline";
import { rememberOriginal } from "../src/shadow.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const PACKAGE = resolve(HERE, "..");
const REPO = resolve(PACKAGE, "../..");
const PI = process.env.PI_SMOKE_BIN || "pi";
const SESSION_ID = "smoke-session";
const ARCHIVE_TEXT = "SMOKE_ARCHIVE_TEXT\nsecond line";

const piProbe = spawnSync(PI, ["--version"], { encoding: "utf8" });
if (piProbe.error) {
  console.error(`live smoke needs a pi executable (${PI}): ${piProbe.error.message}`);
  process.exit(2);
}

function chunk(delta, finish = null) {
  return `data: ${JSON.stringify({
    id: "chatcmpl-smoke",
    object: "chat.completion.chunk",
    created: 0,
    model: "fake-model",
    choices: [{ index: 0, delta, finish_reason: finish }],
  })}\n\n`;
}

function textOfContent(content) {
  if (typeof content === "string") return content;
  if (Array.isArray(content)) {
    return content.map((part) => (typeof part === "string" ? part : part?.text ?? "")).join("");
  }
  return "";
}

function cellCode(messages) {
  for (let index = messages.length - 1; index >= 0; index--) {
    if (messages[index]?.role !== "user") continue;
    const text = textOfContent(messages[index].content);
    const at = text.indexOf("RUN_CELL:");
    if (at >= 0) return text.slice(at + "RUN_CELL:".length).trim();
  }
  return null;
}

const requests = [];
const server = createServer((req, res) => {
  if (req.method === "GET") {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end(JSON.stringify({ object: "list", data: [{ id: "fake-model", object: "model" }] }));
    return;
  }
  const bodyParts = [];
  req.on("data", (part) => bodyParts.push(part));
  req.on("end", () => {
    const body = JSON.parse(Buffer.concat(bodyParts).toString("utf8") || "{}");
    requests.push(body);
    const messages = body.messages ?? [];
    const last = messages.at(-1);
    const out = [chunk({ role: "assistant", content: "" })];
    if (last?.role === "tool") {
      out.push(chunk({ content: `FINAL_RESULT::${textOfContent(last.content).slice(-1200)}` }));
      out.push(chunk({}, "stop"));
    } else {
      const code = cellCode(messages);
      if (code) {
        const args = JSON.stringify({ code });
        out.push(chunk({ tool_calls: [{
          index: 0,
          id: `call_${requests.length}`,
          type: "function",
          function: { name: "python", arguments: "" },
        }] }));
        out.push(chunk({ tool_calls: [{ index: 0, function: { arguments: args } }] }));
        out.push(chunk({}, "tool_calls"));
      } else {
        out.push(chunk({ content: "NO_CELL" }));
        out.push(chunk({}, "stop"));
      }
    }
    out.push("data: [DONE]\n\n");
    res.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-cache" });
    res.end(out.join(""));
  });
});

const root = mkdtempSync(join(tmpdir(), "lc-live-smoke-"));
const agent = join(root, "agent");
const cwd = join(root, "cwd");
const home = join(root, "home");
const sessions = join(root, "sessions");
const shadow = join(root, "shadow");
for (const dir of [agent, cwd, home, sessions]) mkdirSync(dir, { recursive: true });
const port = await new Promise((ok) => server.listen(0, "127.0.0.1", () => ok(server.address().port)));

const sessionFile = join(sessions, `${SESSION_ID}.jsonl`);
writeFileSync(sessionFile, `${JSON.stringify({
  type: "session",
  version: 3,
  id: SESSION_ID,
  timestamp: "2026-01-01T00:00:00.000Z",
  cwd,
})}\n`);
const stored = rememberOriginal({
  targetId: "ingress:smoke",
  toolCallId: "ingress:smoke",
  toolName: "bash",
  archiveKind: "ingress",
  text: ARCHIVE_TEXT,
}, SESSION_ID, shadow);
assert.equal(stored.status, "stored");

writeFileSync(join(agent, "models.json"), JSON.stringify({ providers: { fakeprov: {
  name: "Fake",
  baseUrl: `http://127.0.0.1:${port}/v1`,
  api: "openai-completions",
  apiKey: "test",
  models: [{ id: "fake-model", name: "Fake", contextWindow: 128000, maxTokens: 8192 }],
} } }));
writeFileSync(join(agent, "settings.json"), JSON.stringify({
  defaultProvider: "fakeprov",
  defaultModel: "fake-model",
  extensions: [],
}));

const env = {
  ...process.env,
  PI_CODING_AGENT_DIR: agent,
  HOME: home,
  XDG_CONFIG_HOME: join(root, "config"),
  XDG_DATA_HOME: join(root, "data"),
  PI_OFFLINE: "1",
  PI_LIVE_COMPACT_SHADOW: shadow,
  PI_LIVE_COMPACT_LOG: join(root, "events.jsonl"),
};
delete env.PI_LIVE_COMPACT_RECALL;

const args = [
  "--mode", "rpc",
  "--no-extensions",
  "--no-builtin-tools",
  "--no-context-files",
  "--no-skills",
  "--no-prompt-templates",
  "--no-themes",
  "--no-mcp",
  "--offline",
  "--agent-dir", agent,
  "--session", sessionFile,
  "-e", join(REPO, "builtins/code-mode/index.ts"),
  "-e", join(REPO, "builtins/host-bridge/index.ts"),
  "-e", join(REPO, "builtins/tool-bridge/index.ts"),
  "-e", join(PACKAGE, "index.js"),
];
const child = spawn(PI, args, { cwd, env, stdio: ["pipe", "pipe", "pipe"], detached: true });
let stderr = "";
child.stderr.on("data", (data) => { stderr += data.toString(); });

const lines = [];
const waiters = [];
let spawnError;
child.on("error", (error) => { spawnError = error; });
createInterface({ input: child.stdout }).on("line", (line) => {
  lines.push(line);
  let event;
  try { event = JSON.parse(line); } catch { return; }
  for (const waiter of [...waiters]) {
    if (!waiter.predicate(event)) continue;
    waiters.splice(waiters.indexOf(waiter), 1);
    waiter.resolve(event);
  }
});

function waitFor(predicate, timeout, label) {
  for (const line of lines) {
    try {
      const event = JSON.parse(line);
      if (predicate(event)) return Promise.resolve(event);
    } catch { /* non-JSON line */ }
  }
  return new Promise((resolvePromise, rejectPromise) => {
    const waiter = { predicate, resolve: undefined, timer: undefined };
    waiter.timer = setTimeout(() => {
      const index = waiters.indexOf(waiter);
      if (index >= 0) waiters.splice(index, 1);
      const cause = spawnError ? `\nspawn error: ${spawnError.message}` : "";
      rejectPromise(new Error(
        `timeout waiting for ${label}${cause}\nstderr:\n${stderr}\nstdout tail:\n${lines.slice(-12).join("\n")}`,
      ));
    }, timeout);
    const done = resolvePromise;
    waiter.resolve = (event) => { clearTimeout(waiter.timer); done(event); };
    waiters.push(waiter);
  });
}

function send(message) {
  child.stdin.write(`${JSON.stringify(message)}\n`);
}

let failure;
try {
  send({ id: "state", type: "get_state" });
  const state = await waitFor((event) => event.type === "response" && event.id === "state", 20000, "get_state");
  assert.equal(state.success, true);

  const code = [
    'listing = await tool()',
    'context = await tool("live_compact_context", action="read", target="ingress:smoke")',
    'recall = await tool("live_compact_recall", toolCallId="ingress:smoke")',
    'print("LISTING::" + str(listing).replace("\\n", " | "))',
    'print("CONTEXT::" + str(context))',
    'print("RECALL::" + str(recall))',
  ].join("\n");
  send({ id: "prompt", type: "prompt", message: `RUN_CELL: ${code}` });
  await waitFor((event) => event.type === "agent_settled", 60000, "agent_settled");

  const entries = readFileSync(sessionFile, "utf8").trim().split("\n")
    .map((line) => { try { return JSON.parse(line); } catch { return null; } });
  const toolResults = entries.filter((entry) =>
    entry?.type === "message" && entry.message?.role === "toolResult" && entry.message?.toolName === "python");
  assert.equal(toolResults.length, 1, "expected one python tool result");
  assert.equal(toolResults[0].message.isError, false);
  const output = textOfContent(toolResults[0].message.content);
  assert.match(output, /LISTING::/);
  assert.match(output, /live_compact_context/);
  assert.match(output, /live_compact_recall/);
  assert.match(output, /CONTEXT::/);
  assert.match(output, /RECALL::/);
  assert.match(output, /SMOKE_ARCHIVE_TEXT/);
  assert.equal(requests.length, 2, "expected the scripted cell turn and its final answer");
  console.log("ok: live-compact tools are callable from a monty code-mode cell");
} catch (error) {
  failure = error;
} finally {
  try { process.kill(-child.pid, "SIGTERM"); } catch { /* already gone */ }
  await Promise.race([
    new Promise((done) => child.once("exit", done)),
    new Promise((done) => setTimeout(done, 2000)),
  ]);
  if (child.exitCode === null) {
    try { process.kill(-child.pid, "SIGKILL"); } catch { /* already gone */ }
  }
  await new Promise((done) => server.close(done));
  rmSync(root, { recursive: true, force: true });
}

if (failure) {
  console.error(failure instanceof Error ? failure.message : String(failure));
  if (stderr) console.error(`pi stderr:\n${stderr}`);
  process.exit(1);
}
