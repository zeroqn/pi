import {
  getHarness2
} from "./index-0h2mkab2.js";
import {
  log2
} from "./index-qhr6z99h.js";

// src/dreamer/bounded-session-reader.ts
import { closeSync, opendirSync, openSync, readSync } from "node:fs";
import { open, opendir } from "node:fs/promises";
import { join } from "node:path";
import { setImmediate as yieldToHost } from "node:timers/promises";
var MAX_ENTRY_BYTES = 1024 * 1024;
var OVERSIZED_HEAD_BYTES = 64 * 1024;
var OVERSIZED_TAIL_BYTES = 4 * 1024;

class OversizedLine {
  head = Buffer.alloc(0);
  tail = Buffer.alloc(0);
  bytes = 0;
  append(piece) {
    this.bytes += piece.length;
    if (this.head.length < OVERSIZED_HEAD_BYTES) {
      this.head = Buffer.concat([
        this.head,
        piece.subarray(0, OVERSIZED_HEAD_BYTES - this.head.length)
      ]);
    }
    const joined = Buffer.concat([this.tail, piece]);
    this.tail = Buffer.from(joined.subarray(Math.max(0, joined.length - OVERSIZED_TAIL_BYTES)));
    return this;
  }
  stub() {
    const head = this.head.toString("utf8");
    const tail = this.tail.toString("utf8");
    const type = /^\{"type":"([^"\\]+)"/.exec(head)?.[1];
    if (!type)
      return "";
    const messageAt = head.indexOf('"message":{');
    const entryHead = messageAt >= 0 ? head.slice(0, messageAt) : head;
    const stub = {
      type,
      magicContextOmittedBytes: this.bytes
    };
    const id = /"id":"([^"\\]+)"/.exec(entryHead)?.[1];
    if (id)
      stub.id = id;
    const parent = /"parentId":(?:null|"([^"\\]+)")/.exec(entryHead);
    if (parent)
      stub.parentId = parent[1] ?? null;
    const timestamp = /"timestamp":"([^"\\]+)"/.exec(entryHead)?.[1];
    if (timestamp)
      stub.timestamp = timestamp;
    if (type === "message" && messageAt >= 0) {
      const messageHead = head.slice(messageAt);
      const role = /^"message":\{"role":"([^"\\]+)"/.exec(messageHead)?.[1];
      if (role) {
        const message = { role, content: [] };
        const toolCallId = /"toolCallId":"([^"\\]+)"/.exec(messageHead)?.[1];
        if (toolCallId)
          message.toolCallId = toolCallId;
        const toolName = /"toolName":"([^"\\]+)"/.exec(messageHead)?.[1];
        if (toolName)
          message.toolName = toolName;
        const stopReason = lastMatch(tail, /"stopReason":"([^"\\]+)"/g);
        if (stopReason)
          message.stopReason = stopReason;
        const messageTime = lastMatch(tail, /"timestamp":(\d+)/g);
        if (messageTime)
          message.timestamp = Number(messageTime);
        stub.message = message;
      }
    }
    return JSON.stringify(stub);
  }
}
function lastMatch(text, pattern) {
  let last;
  for (const match of text.matchAll(pattern))
    last = match[1];
  return last;
}

class LineDecoder {
  pending = Buffer.alloc(0);
  oversized = null;
  *append(buffer) {
    const bytes = buffer.length;
    let start = 0;
    for (let i = 0;i < bytes; i++) {
      if (buffer[i] !== 10)
        continue;
      const piece = buffer.subarray(start, i);
      if (this.oversized) {
        yield this.oversized.append(piece).stub();
        this.oversized = null;
      } else if (this.pending.length + piece.length > MAX_ENTRY_BYTES) {
        yield new OversizedLine().append(this.pending).append(piece).stub();
      } else {
        yield Buffer.concat([this.pending, piece]).toString("utf8");
      }
      this.pending = Buffer.alloc(0);
      start = i + 1;
    }
    const rest = buffer.subarray(start, bytes);
    if (this.oversized) {
      this.oversized.append(rest);
    } else if (this.pending.length + rest.length > MAX_ENTRY_BYTES) {
      this.oversized = new OversizedLine().append(this.pending).append(rest);
      this.pending = Buffer.alloc(0);
    } else {
      this.pending = Buffer.concat([this.pending, rest]);
    }
  }
  *finish() {
    if (this.oversized)
      yield this.oversized.stub();
    else if (this.pending.length)
      yield this.pending.toString("utf8");
  }
}
function* lines(path) {
  const fd = openSync(path, "r");
  const buffer = Buffer.alloc(64 * 1024);
  const decoder = new LineDecoder;
  try {
    while (true) {
      const bytes = readSync(fd, buffer, 0, buffer.length, null);
      if (bytes === 0)
        break;
      yield* decoder.append(buffer.subarray(0, bytes));
    }
    yield* decoder.finish();
  } finally {
    closeSync(fd);
  }
}
async function* asyncLines(path) {
  const file = await open(path, "r");
  const buffer = Buffer.alloc(64 * 1024);
  const decoder = new LineDecoder;
  try {
    while (true) {
      const { bytesRead } = await file.read(buffer, 0, buffer.length, null);
      if (bytesRead === 0)
        break;
      yield* decoder.append(buffer.subarray(0, bytesRead));
      await yieldToHost();
    }
    yield* decoder.finish();
  } finally {
    await file.close();
  }
}
function record(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? value : {};
}
async function* asyncSessionEntries(path) {
  for await (const line of asyncLines(path)) {
    try {
      yield JSON.parse(line);
    } catch {}
  }
}
async function* asyncSessionFiles(directory, nested, onOpenError) {
  let dir;
  try {
    dir = await opendir(directory);
  } catch (error) {
    onOpenError?.(error);
    return;
  }
  for await (const entry of dir) {
    const path = join(directory, entry.name);
    if (entry.isFile() && entry.name.endsWith(".jsonl"))
      yield path;
    else if (nested && entry.isDirectory())
      yield* asyncSessionFiles(path, false);
  }
}
async function* asyncSessionHeaders(directory, nested, onOpenError) {
  for await (const path of asyncSessionFiles(directory, nested, onOpenError)) {
    try {
      for await (const line of asyncLines(path)) {
        const header = record(JSON.parse(line));
        if (header.type === "session")
          yield { ...header, path };
        break;
      }
    } catch {}
  }
}

// src/dreamer/pi-session-history.ts
import { readdir, readFile, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { basename as basename2, join as join3, resolve as resolve2 } from "node:path";
import { fileURLToPath } from "node:url";

// src/dreamer/pi-session-api.ts
import { existsSync, readFileSync, realpathSync, statSync } from "node:fs";
import {
  basename,
  dirname,
  extname,
  join as join2,
  relative,
  resolve,
  sep
} from "node:path";
import { pathToFileURL } from "node:url";
var PI_CODING_AGENT_MODULE = "@earendil-works/pi-coding-agent";
var OMP_CODING_AGENT_MODULE = "@oh-my-pi/pi-coding-agent";
var CODING_AGENT_MODULES = [
  PI_CODING_AGENT_MODULE,
  OMP_CODING_AGENT_MODULE
];
var CODING_AGENT_MODULE_LABEL = CODING_AGENT_MODULES.join(" or ");
var CODING_AGENT_PACKAGE_NAMES = new Set(CODING_AGENT_MODULES);
function isCodingAgentPackageName(name) {
  return typeof name === "string" && CODING_AGENT_PACKAGE_NAMES.has(name);
}
var SCRIPT_ENTRY_PATTERN = /\.(mjs|cjs|mts|cts|js|ts|tsx|jsx)$/i;
var TS_ENTRY_PATTERN = /\.(mts|cts|ts|tsx)$/i;
function isScriptEntry(filePath) {
  return SCRIPT_ENTRY_PATTERN.test(filePath) || extname(filePath) === "";
}
function readManifest(pkgJsonPath) {
  try {
    const pkg = JSON.parse(readFileSync(pkgJsonPath, "utf8"));
    return pkg && typeof pkg === "object" ? pkg : null;
  } catch {
    return null;
  }
}
function isCompiledBunBinary() {
  if (!process.versions.bun) {
    return false;
  }
  const exe = basename(process.execPath).toLowerCase();
  return exe !== "bun" && exe !== "bun.exe";
}
function resolveRunningEntry() {
  const argv1 = process.argv[1];
  if (argv1 && existsSync(argv1) && statSync(argv1).isFile()) {
    const real = realpathSync(argv1);
    if (isScriptEntry(real)) {
      return real;
    }
  }
  return null;
}
function findPackageRoot(startDir) {
  let dir = startDir;
  while (dir !== dirname(dir)) {
    const pkg = readManifest(join2(dir, "package.json"));
    if (isCodingAgentPackageName(pkg?.name)) {
      if (basename(dir) === "dist") {
        const parentDir = dirname(dir);
        const parentPkg = readManifest(join2(parentDir, "package.json"));
        if (parentPkg?.name === pkg.name) {
          return { dir: parentDir, pkg: parentPkg };
        }
      }
      return { dir, pkg };
    }
    dir = dirname(dir);
  }
  return null;
}
function resolveExportsTarget(target) {
  if (typeof target === "string") {
    return target;
  }
  if (Array.isArray(target)) {
    for (const item of target) {
      const resolved = resolveExportsTarget(item);
      if (resolved !== undefined) {
        return resolved;
      }
    }
    return;
  }
  if (target && typeof target === "object") {
    const conditions = target;
    for (const condition of ["import", "node", "default"]) {
      if (condition in conditions) {
        const resolved = resolveExportsTarget(conditions[condition]);
        if (resolved !== undefined) {
          return resolved;
        }
      }
    }
  }
  return;
}
function resolveManifestEntry(found) {
  const pkg = found.pkg;
  const entryRel = resolveExportsTarget(pkg.exports?.["."]) ?? (typeof pkg.module === "string" ? pkg.module : undefined) ?? (typeof pkg.main === "string" ? pkg.main : undefined);
  if (!entryRel) {
    throw new Error(`No ESM entry found in ${found.dir}/package.json`);
  }
  if (!entryRel.startsWith("./")) {
    throw new Error(`Invalid entry "${entryRel}" in ${found.dir}/package.json: targets must start with "./"`);
  }
  const root = resolve(found.dir);
  const resolved = resolve(root, entryRel);
  if (resolved !== root && !resolved.startsWith(root + sep)) {
    throw new Error(`Invalid entry "${entryRel}" in ${found.dir}/package.json: target escapes the package root`);
  }
  return resolved;
}
function toSourceEntry(entryPath, pkgDir) {
  const rel = relative(pkgDir, entryPath);
  const srcRel = rel.replace(/^dist[/\\]/, "src/").replace(/\.mjs$/, ".mts").replace(/\.cjs$/, ".cts").replace(/\.jsx$/, ".tsx").replace(/\.js$/, ".ts");
  if (srcRel === rel) {
    return null;
  }
  return join2(pkgDir, srcRel);
}
var defaultLoaders = [
  {
    name: "Resolve from running Pi binary entry",
    load: async () => {
      if (isCompiledBunBinary()) {
        throw new Error("Running inside a compiled Bun binary: pi-coding-agent is embedded in the executable and argv[1] is a user CLI argument, so there is no on-disk package entry to resolve");
      }
      const entry = resolveRunningEntry() ?? process.execPath;
      if (!entry) {
        throw new Error("Neither process.argv[1] nor process.execPath is available");
      }
      const found = findPackageRoot(dirname(entry));
      if (!found) {
        throw new Error(`Could not locate ${CODING_AGENT_MODULE_LABEL} package.json from ${entry}`);
      }
      const entryPath = resolveManifestEntry(found);
      if (TS_ENTRY_PATTERN.test(entry)) {
        const srcEntry = toSourceEntry(entryPath, found.dir);
        if (!srcEntry && TS_ENTRY_PATTERN.test(entryPath) && existsSync(entryPath)) {
          return await import(pathToFileURL(entryPath).href);
        }
        if (srcEntry && existsSync(srcEntry)) {
          return await import(pathToFileURL(srcEntry).href);
        }
        throw new Error(`Pi is running from TypeScript source (${entry}) but no source counterpart of ${entryPath} exists; refusing to load possibly stale build output`);
      }
      return await import(pathToFileURL(entryPath).href);
    }
  },
  {
    name: "Bare import",
    load: async () => await import(/* @vite-ignore */ "@earendil-works/pi-coding-agent")
  },
  {
    name: "Bare import (OMP)",
    load: async () => await import(/* @vite-ignore */ "@oh-my-pi/pi-coding-agent")
  }
];
var cachedModulePromise = null;
async function resolvePiCodingAgentModule(loaders) {
  if (cachedModulePromise) {
    return cachedModulePromise;
  }
  const activeLoaders = loaders ?? defaultLoaders;
  const promise = (async () => {
    const errors = [];
    for (const loader of activeLoaders) {
      try {
        return await loader.load();
      } catch (err) {
        errors.push(err);
      }
    }
    throw new Error(`Failed to resolve a Pi/OMP coding-agent module (${CODING_AGENT_MODULE_LABEL}) via all strategies:
` + errors.map((e, i) => `  - ${activeLoaders[i].name}: ${e.message || e}`).join(`
`) + `
Likely cause: symlinked or nonstandard install layout.`);
  })();
  cachedModulePromise = promise;
  promise.catch(() => {
    if (cachedModulePromise === promise) {
      cachedModulePromise = null;
    }
  });
  return promise;
}
async function loadDefaultPiSessionApi(loaders) {
  let mod;
  try {
    mod = await resolvePiCodingAgentModule(loaders);
  } catch (error) {
    const { createFilePiSessionApi } = await import("./pi-session-history-as0489e9.js");
    return createFilePiSessionApi(error);
  }
  const listSessions = mod.SessionManager?.listAll;
  if (typeof listSessions !== "function") {
    throw new Error("Pi session APIs unavailable: expected SessionManager.listAll on pi-coding-agent");
  }
  const loadEntriesFromFile = mod.loadEntriesFromFile ?? ((filePath) => {
    const content = readFileSync(filePath, "utf8");
    return mod.parseSessionEntries?.(content) ?? [];
  });
  return {
    listSessions: listSessions.bind(mod.SessionManager),
    loadEntriesFromFile
  };
}

// src/dreamer/pi-session-history.ts
var SESSION_FOLDER = "sessions";
var reportedMissingSessionDirs = new Set;
function normalizePiPath(input) {
  if (process.platform === "win32" && !input.startsWith("//") && !input.includes("\\")) {
    const drive = /^\/(?:mnt\/|cygdrive\/)?([a-z])(?:\/(.*))?$/i.exec(input);
    if (drive)
      return `${drive[1].toUpperCase()}:\\${drive[2]?.replaceAll("/", "\\") ?? ""}`;
  }
  if (input === "~")
    return homedir();
  if (input.startsWith("~/") || process.platform === "win32" && input.startsWith("~\\")) {
    return join3(homedir(), input.slice(2));
  }
  return input.startsWith("file://") ? fileURLToPath(input) : input;
}
function fileHistoryDirectory(sdkError) {
  if (getHarness2() !== "pi")
    throw sdkError;
  const override = process.env.PI_CODING_AGENT_DIR;
  return join3(override ? normalizePiPath(override) : join3(homedir(), ".pi", "agent"), SESSION_FOLDER);
}
async function readHistoryRoot(directory) {
  try {
    return await readdir(directory, { withFileTypes: true });
  } catch (error) {
    const code = error.code ?? "UNKNOWN";
    if (code === "ENOENT") {
      log2("[pi-session-history] Pi history folder 'sessions' does not exist; no sessions found");
      return [];
    }
    const failure = new Error(`Could not read Pi history folder 'sessions' (${code})`);
    log2("[pi-session-history] Could not read Pi history folder 'sessions'", {
      code
    });
    throw failure;
  }
}
async function* sessionCandidates(directory, nested) {
  const children = await readHistoryRoot(directory);
  if (!nested) {
    for (const entry of children) {
      if (entry.name.endsWith(".jsonl"))
        yield join3(directory, entry.name);
    }
    return;
  }
  for (const entry of children) {
    if (!entry.isDirectory() && !entry.isSymbolicLink())
      continue;
    const projectDir = join3(directory, entry.name);
    let names;
    try {
      names = await readdir(projectDir);
    } catch {
      continue;
    }
    for (const name of names) {
      if (name.endsWith(".jsonl"))
        yield join3(projectDir, name);
    }
  }
}
function messageActivityTime(entry) {
  if (entry.type !== "message")
    return 0;
  const message = entry.message;
  if (!message || typeof message !== "object" || !("content" in message) || !("role" in message) || message.role !== "user" && message.role !== "assistant")
    return 0;
  if ("timestamp" in message && typeof message.timestamp === "number")
    return message.timestamp;
  return typeof entry.timestamp === "string" ? Date.parse(entry.timestamp) || 0 : 0;
}
async function* fileSessionHeaders(directory, nested, includeActivity) {
  for await (const path of sessionCandidates(directory, nested)) {
    try {
      const stats = await stat(path);
      if (!stats.isFile())
        continue;
      let header;
      let activity = 0;
      for await (const raw of asyncSessionEntries(path)) {
        if (!raw)
          continue;
        const entry = raw;
        if (!header) {
          if (entry.type !== "session")
            break;
          header = {
            ...entry,
            path,
            cwd: typeof entry.cwd === "string" ? entry.cwd : ""
          };
          if (!includeActivity)
            break;
        } else {
          activity = Math.max(activity, messageActivityTime(entry));
        }
      }
      if (header)
        yield { header, activity, stats };
    } catch {}
  }
}
async function* piSessionHeaders2(sessionDir) {
  const explicitDir = sessionDir === undefined && getHarness2() === "pi" ? process.env.PI_CODING_AGENT_SESSION_DIR : sessionDir;
  if (explicitDir) {
    const directory = resolve2(normalizePiPath(explicitDir));
    yield* asyncSessionHeaders(directory, false, (error) => {
      if (error.code === "ENOENT" && !reportedMissingSessionDirs.has(directory)) {
        reportedMissingSessionDirs.add(directory);
        log2("[pi-session-history] The explicit Pi session directory does not exist; no sessions found");
      }
    });
    return;
  }
  let sdk;
  try {
    sdk = await resolvePiCodingAgentModule();
  } catch (error) {
    for await (const { header } of fileSessionHeaders(fileHistoryDirectory(error), true, false))
      yield header;
    return;
  }
  if (sdk.getAgentDir)
    yield* asyncSessionHeaders(join3(sdk.getAgentDir(), SESSION_FOLDER), true);
}
function modifiedTime(header, activity, stats) {
  if (activity > 0)
    return activity;
  const created = typeof header.timestamp === "string" ? Date.parse(header.timestamp) : NaN;
  return Number.isNaN(created) ? stats.mtimeMs : created;
}
function createFilePiSessionApi2(sdkError) {
  const historyRoot = fileHistoryDirectory(sdkError);
  return {
    async listSessions(sessionDir) {
      const sessions = [];
      for await (const { header, activity, stats } of fileSessionHeaders(sessionDir ? normalizePiPath(sessionDir) : historyRoot, !sessionDir, true)) {
        sessions.push({
          ...header,
          path: header.path,
          modified: modifiedTime(header, activity, stats),
          mtimeMs: stats.mtimeMs
        });
      }
      return sessions.sort((a, b) => b.modified - a.modified || b.mtimeMs - a.mtimeMs || basename2(b.path).localeCompare(basename2(a.path)));
    },
    async loadEntriesFromFile(path) {
      const entries = [];
      for (const line of (await readFile(path, "utf8")).trim().split(`
`)) {
        try {
          entries.push(JSON.parse(line));
        } catch {}
      }
      return entries;
    }
  };
}

export { lines, asyncLines, asyncSessionEntries, loadDefaultPiSessionApi, piSessionHeaders2, createFilePiSessionApi2 };
