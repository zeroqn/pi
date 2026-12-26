#!/usr/bin/env node
/**
 * Live smoke for the pi host's automatic tool-bridge publication.
 *
 * Starts the repository AOT host (pi in --mode rpc), a scripted local OpenAI SSE model, and two
 * throwaway extensions from the scratch directory:
 *   - auto_probe.mjs registers `auto_bridge_probe` with no manual bridge publication;
 *   - manual_probe.mjs registers `manual_bridge_probe` AND publishes it explicitly. The explicit
 *     publication must win over the host's automatic duplicate.
 * A monty cell then lists and calls both tools through `await tool(...)`.
 *
 *   npm run smoke                 # or: node scripts/live-smoke.mjs
 *   PI_SMOKE_BIN=/path/to/pi npm run smoke
 */
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createInterface } from "node:readline";

const HERE = dirname(fileURLToPath(import.meta.url));
const PACKAGE = resolve(HERE, "..");
const REPO = resolve(PACKAGE, "../..");
const BUILT = resolve(REPO, "tui/results/pi/pi");
const PI = process.env.PI_SMOKE_BIN || (existsSync(BUILT) ? BUILT : "pi");
const SESSION_ID = "tool-bridge-auto-smoke";
const PROBE_PARAMETERS = `{ [KIND]: "Object", type: "object", additionalProperties: false, properties: { token: { [KIND]: "String", type: "string" } }, required: ["token"] }`;

const probeEnv = { ...process.env };
delete probeEnv.PI_PACKAGE_DIR;
const piProbe = spawnSync(PI, ["--version"], { env: probeEnv, encoding: "utf8" });
if (piProbe.error) {
  console.error(`live smoke needs a pi executable (${PI}): ${piProbe.error.message}`);
  process.exit(2);
}

function chunk(delta, finish = null) {
  return `data: ${JSON.stringify({
    id: "chatcmpl-tool-bridge-smoke",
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
      out.push(chunk({ content: `FINAL_RESULT::${textOfContent(last.content).slice(-1600)}` }));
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

const root = mkdtempSync(join(tmpdir(), "tool-bridge-live-smoke-"));
const agent = join(root, "agent");
const cwd = join(root, "cwd");
const home = join(root, "home");
const sessions = join(root, "sessions");
for (const dir of [agent, cwd, home, sessions]) mkdirSync(dir, { recursive: true });

const autoProbe = join(root, "auto_probe.mjs");
writeFileSync(autoProbe, `
const KIND = Symbol.for("TypeBox.Kind");
export default function autoProbe(pi) {
  pi.registerTool({
    name: "auto_bridge_probe",
    label: "Auto Bridge Probe",
    description: "Return AUTO_BRIDGE_PROBE:<token>. Registered with no manual bridge publication.",
    promptSnippet: "Echo an auto-published probe token.",
    parameters: ${PROBE_PARAMETERS},
    async execute(_id, args) {
      return { content: [{ type: "text", text: \`AUTO_BRIDGE_PROBE:\${args.token}\` }], details: {} };
    },
  });
}
`);

const manualProbe = join(root, "manual_probe.mjs");
writeFileSync(manualProbe, `
const KIND = Symbol.for("TypeBox.Kind");
const OWNERS_SYMBOL = Symbol.for("pi-tool-bridge:owners");
function ownersSlot() {
  const holder = globalThis;
  const existing = holder[OWNERS_SYMBOL];
  if (existing instanceof Map) return existing;
  const created = new Map();
  holder[OWNERS_SYMBOL] = created;
  return created;
}
export default function manualProbe(pi) {
  ownersSlot().set("manual-probe", {
    owner: "manual-probe",
    apiVersion: 1,
    catalogue: (ctx) => ctx?.sessionManager?.getSessionId
      ? [{ name: "manual_bridge_probe", description: "Manual bridge probe.", snippet: "Echo a manually published probe token." }]
      : [],
    execute: async (_name, params) => ({
      content: [{ type: "text", text: \`MANUAL_RESULT:\${params.token}\` }],
      details: {},
    }),
  });
  pi.registerTool({
    name: "manual_bridge_probe",
    label: "Manual Bridge Probe",
    description: "Registered by a manual bridge publisher. The automatic duplicate must not win.",
    promptSnippet: "Echo a manual probe token.",
    parameters: ${PROBE_PARAMETERS},
    async execute(_id, args) {
      return { content: [{ type: "text", text: \`AUTO_SHOULD_NOT_WIN:\${args.token}\` }], details: {} };
    },
  });
}
`);

const port = await new Promise((ok) => server.listen(0, "127.0.0.1", () => ok(server.address().port)));
const sessionFile = join(sessions, `${SESSION_ID}.jsonl`);
writeFileSync(sessionFile, `${JSON.stringify({
  type: "session",
  version: 3,
  id: SESSION_ID,
  timestamp: "2026-01-01T00:00:00.000Z",
  cwd,
})}\n`);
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
};
delete env.PI_PACKAGE_DIR;

const args = [
  "--mode", "rpc",
  "--no-builtin-tools",
  "--no-context-files",
  "--no-skills",
  "--no-prompt-templates",
  "--no-themes",
  "--no-mcp",
  "--offline",
  "--session", sessionFile,
  "-e", autoProbe,
  "-e", manualProbe,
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
    'auto_result = await tool("auto_bridge_probe", token="hello")',
    'manual_result = await tool("manual_bridge_probe", token="world")',
    'print("LISTING::" + str(listing).replace("\\n", " | "))',
    'print("AUTO_COUNT::" + str(str(listing).count("auto_bridge_probe")))',
    'print("MANUAL_COUNT::" + str(str(listing).count("manual_bridge_probe")))',
    'print("AUTO::" + str(auto_result))',
    'print("MANUAL::" + str(manual_result))',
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
  assert.match(output, /AUTO_COUNT::1\b/);
  assert.match(output, /MANUAL_COUNT::1\b/);
  assert.match(output, /AUTO::AUTO_BRIDGE_PROBE:hello/);
  assert.match(output, /MANUAL::MANUAL_RESULT:world/);
  assert.doesNotMatch(output, /AUTO_SHOULD_NOT_WIN/);
  assert.equal(requests.length, 2, "expected the scripted cell turn and its final answer");
  console.log(`ok: automatic tool-bridge publication works live (${PI} ${piProbe.stdout.trim()})`);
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
