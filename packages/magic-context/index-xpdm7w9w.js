import {
  getHarness2
} from "./index-0h2mkab2.js";
import {
  getMagicContextStorageDir,
  log2
} from "./index-qhr6z99h.js";
import {
  inRootAsyncContext2
} from "./index-etbwptek.js";

// ../plugin/src/shared/storage-permissions.ts
import { randomBytes } from "node:crypto";
import {
  chmodSync,
  closeSync,
  constants,
  createWriteStream,
  fstatSync,
  fsyncSync,
  lstatSync,
  mkdirSync,
  openSync,
  readdirSync,
  readlinkSync,
  readSync,
  realpathSync,
  renameSync,
  rmdirSync,
  rmSync,
  symlinkSync,
  writeFileSync,
  writeSync
} from "node:fs";
import { open as openAsync, writeFile as writeFileAsync } from "node:fs/promises";
import { homedir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";

// ../plugin/src/shared/rpc-utils.ts
import { execFile, execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

// ../plugin/src/shared/pi-executable.ts
var PI_IMAGE_NAMES = new Set(["pi", "pi.cmd", "omp", "oh-my-pi"]);
function piHarnessKindFromExecutable(value) {
  const executable = (value ?? "").trim().replace(/^['"]|['"]$/g, "").replaceAll("\\", "/").split("/").at(-1)?.toLowerCase().replace(/\.(?:exe|cmd)$/, "");
  if (!executable || !PI_IMAGE_NAMES.has(executable))
    return;
  return executable === "pi" ? "pi" : "omp";
}

// ../plugin/src/shared/project-directory-key.ts
import path from "node:path";
function projectDirectoryKey(directory) {
  const slashed = directory.replaceAll("\\", "/").replace(/^\/\/\?\/UNC\//i, "//").replace(/^\/\/\?\//, "");
  if (/^[a-z]:\//i.test(slashed) || slashed.startsWith("//")) {
    return path.win32.normalize(slashed).replaceAll("\\", "/").replace(/\/$/, "").toLowerCase();
  }
  return path.resolve(directory);
}
function sameProjectDirectory(a, b) {
  if (a.length === 0 || b.length === 0)
    return false;
  return projectDirectoryKey(a) === projectDirectoryKey(b);
}

// ../plugin/src/shared/rpc-utils.ts
var ownRpcServerInstanceIds = new Set;
function isOwnRpcServerRecord(record) {
  return record.pid === process.pid && record.instance_id !== undefined && ownRpcServerInstanceIds.has(record.instance_id);
}
function isPidAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0)
    return "dead";
  if (rpcIdentityPlatform === "win32")
    return readWindowsProcess(pid).state;
  try {
    rpcIdentityProcessKill(pid, 0);
    return "alive";
  } catch (error) {
    return error.code === "ESRCH" ? "dead" : "inconclusive";
  }
}
var RPC_IDENTITY_SKEW_TOLERANCE_MS = 120000;
var LINUX_CLOCK_TICKS_PER_SECOND = 100;
var PS_PROBE_TIMEOUT_MS = 1000;
var WINDOWS_CIM_PROBE_TIMEOUT_MS = 5000;
var WINDOWS_PROCESS_SNAPSHOT_TTL_MS = 2000;
var MAX_ANCESTOR_WALK_DEPTH = 16;
var OPEN_CODE_COMMAND_MARKERS = ["opencode", "node", "bun", "electron"];
var WINDOWS_CIM_COMMAND = "Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine,@{Name='CreationDate';Expression={if ($_.CreationDate) { $_.CreationDate.ToUniversalTime().ToString('o') } else { $null }}} | ConvertTo-Json -Compress";
var PROCESS_LIST_MAX_BUFFER_BYTES = 8 * 1024 * 1024;
var PI_HARNESS_ARC_MARKERS = [
  "pi-coding-agent",
  "oh-my-pi",
  "@oh-my-pi",
  "cljs/dist",
  "dist/bundle/cli"
];
var rpcIdentityReadFileSync = readFileSync;
var rpcIdentityExecFileSync = execFileSync;
var rpcIdentityProcessKill = process.kill;
var rpcProcessListExecFileSync = execFileSync;
var rpcIdentityPlatform = process.platform;
var rpcIdentityNowMs = () => Date.now();
function parseLinuxProcessStartTime(statContent, uptimeContent) {
  const closingCommandName = statContent.lastIndexOf(")");
  if (closingCommandName < 0)
    return null;
  const statFields = statContent.slice(closingCommandName + 1).trim().split(/\s+/);
  const startTimeTicks = Number(statFields[19]);
  const uptimeSeconds = Number(uptimeContent.trim().split(/\s+/)[0]);
  if (!Number.isFinite(startTimeTicks) || startTimeTicks < 0 || !Number.isFinite(uptimeSeconds) || uptimeSeconds < 0) {
    return null;
  }
  const processStartTime = rpcIdentityNowMs() - uptimeSeconds * 1000 + startTimeTicks / LINUX_CLOCK_TICKS_PER_SECOND * 1000;
  return Number.isFinite(processStartTime) ? processStartTime : null;
}
function readLinuxProcessStartTime(pid) {
  try {
    const statContent = String(rpcIdentityReadFileSync(`/proc/${pid}/stat`, "utf8"));
    const uptimeContent = String(rpcIdentityReadFileSync("/proc/uptime", "utf8"));
    return parseLinuxProcessStartTime(statContent, uptimeContent);
  } catch {
    return null;
  }
}
function readPsProcessStartTime(pid) {
  try {
    const output = rpcIdentityExecFileSync("ps", ["-p", String(pid), "-o", "lstart="], {
      encoding: "utf8",
      timeout: PS_PROBE_TIMEOUT_MS,
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true
    });
    const processStartTime = Date.parse(String(output).trim());
    return Number.isFinite(processStartTime) ? processStartTime : null;
  } catch {
    return null;
  }
}
function readProcessStartTime(pid) {
  if (!Number.isInteger(pid) || pid <= 0)
    return null;
  return rpcIdentityPlatform === "linux" ? readLinuxProcessStartTime(pid) : rpcIdentityPlatform === "win32" ? readWindowsProcessStartTime(pid) : readPsProcessStartTime(pid);
}
function readProcessProbeEvidence(pid) {
  return {
    startTime: readProcessStartTime(pid),
    commandLine: readProcessCommand(pid)
  };
}
function readCachedWindowsImageName(pid) {
  return rpcIdentityPlatform === "win32" ? windowsProcessFactsCache?.get(pid)?.imageName ?? null : null;
}
var windowsProcessFactsCache = null;
var windowsProcessSnapshotCache = null;
function rememberWindowsProcessFacts(facts) {
  windowsProcessFactsCache = new Map(facts.map((fact) => [fact.pid, fact]));
}
function parseCsvLine(line) {
  const fields = [];
  let field = "";
  let quoted = false;
  for (let index = 0;index < line.length; index += 1) {
    const character = line[index];
    if (character === '"') {
      if (quoted && line[index + 1] === '"') {
        field += '"';
        index += 1;
      } else {
        quoted = !quoted;
      }
    } else if (character === "," && !quoted) {
      fields.push(field);
      field = "";
    } else {
      field += character;
    }
  }
  if (quoted)
    return null;
  fields.push(field);
  return fields;
}
function parseTasklistOutput(output) {
  const entries = [];
  for (const rawLine of output.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line)
      continue;
    const fields = parseCsvLine(line);
    if (!fields)
      continue;
    if (fields[1]?.trim().toLowerCase() === "pid") {
      continue;
    }
    const pid = Number(fields[1]);
    if (!Number.isInteger(pid) || pid <= 0 || !fields[0])
      continue;
    entries.push({ pid, command: fields[0] });
  }
  return entries;
}
function readWindowsProcess(pid) {
  try {
    const output = rpcIdentityExecFileSync("tasklist", ["/FO", "CSV", "/NH", "/FI", `PID eq ${pid}`], {
      encoding: "utf8",
      timeout: PS_PROBE_TIMEOUT_MS,
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true
    });
    const entries = parseTasklistOutput(String(output));
    if (entries === null)
      return { state: "inconclusive" };
    const process2 = entries.find((entry) => entry.pid === pid);
    return process2 ? { state: "alive", command: process2.command } : { state: "dead" };
  } catch {
    return { state: "inconclusive" };
  }
}
function readWindowsProcessStartTime(pid) {
  const cached = windowsProcessFactsCache?.get(pid);
  if (cached)
    return cached.startTime;
  const snapshot = tryReadWindowsCimSnapshot(rpcIdentityExecFileSync);
  if (!snapshot)
    return null;
  rememberWindowsProcessFacts(snapshot.facts);
  return windowsProcessFactsCache?.get(pid)?.startTime ?? null;
}
function readLinuxProcessCommand(pid) {
  try {
    return String(rpcIdentityReadFileSync(`/proc/${pid}/cmdline`, "utf8"));
  } catch {
    return null;
  }
}
function readPsProcessCommand(pid) {
  try {
    const output = rpcIdentityExecFileSync("ps", ["-p", String(pid), "-o", "command="], {
      encoding: "utf8",
      timeout: PS_PROBE_TIMEOUT_MS,
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true
    });
    return String(output);
  } catch {
    return null;
  }
}
function readProcessCommand(pid) {
  if (!Number.isInteger(pid) || pid <= 0)
    return null;
  if (rpcIdentityPlatform === "linux")
    return readLinuxProcessCommand(pid);
  if (rpcIdentityPlatform === "win32") {
    const cached = windowsProcessFactsCache?.get(pid);
    if (cached?.commandLine)
      return cached.commandLine;
    return readWindowsProcess(pid).command ?? null;
  }
  return readPsProcessCommand(pid);
}
function executableName(token) {
  return (token ?? "").replace(/^['"]|['"]$/g, "").split("/").at(-1) ?? "";
}
function commandTokens(command) {
  return command.toLowerCase().replaceAll("\\", "/").replaceAll("\x00", " ").split(/\s+/).map((token) => token.replace(/^['"]|['"]$/g, "")).filter(Boolean);
}
function commandHasOpenCodeExecutable(tokens) {
  return tokens.findIndex((token) => {
    const executable = executableName(token).replace(/\.(?:exe|cmd)$/, "");
    return executable === "opencode" || executable.endsWith("/opencode");
  });
}
function commandHasPiExecutable(tokens) {
  for (let index = 0;index < tokens.length; index += 1) {
    const executable = executableName(tokens[index]).replace(/\.(?:exe|cmd)$/, "");
    if (piHarnessKindFromExecutable(executable) !== undefined)
      return true;
    if (["node", "bun", "deno"].includes(executable)) {
      const script = executableName(tokens[index + 1]).replace(/\.(?:exe|cmd)$/, "");
      if (["pi", "pi.js", "pi.mjs", "pi.cjs"].includes(script) || tokens[index + 1]?.includes("pi-coding-agent")) {
        return true;
      }
    }
  }
  return false;
}
function classifyProcessKind(command) {
  if (!command)
    return "process";
  const tokens = commandTokens(command);
  const openCodeIndex = commandHasOpenCodeExecutable(tokens);
  if (openCodeIndex >= 0) {
    const args = tokens.slice(openCodeIndex + 1);
    if (args.some((token) => token === "serve" || token === "--serve" || token.startsWith("--serve="))) {
      return "OpenCode server";
    }
    return "OpenCode instance (TUI/CLI)";
  }
  return commandHasPiExecutable(tokens) ? "Pi" : "process";
}
function commandLooksLikeOpenCode(command) {
  const normalized = command.toLowerCase();
  return OPEN_CODE_COMMAND_MARKERS.some((marker) => normalized.includes(marker));
}
var RPC_HOST_PROCESS_MARKERS = [
  "opencode",
  "openchamber",
  "ck-mc",
  "magic-context",
  "cortexkit",
  "electron",
  "node",
  "bun",
  "deno",
  "pi-coding-agent",
  "oh-my-pi"
];
function processCannotBeRpcHost(evidence) {
  const texts = [evidence.imageName, evidence.commandLine].filter((text) => typeof text === "string" && text.trim().length > 0);
  if (texts.length === 0)
    return false;
  for (const text of texts) {
    const normalized = text.toLowerCase();
    if (RPC_HOST_PROCESS_MARKERS.some((marker) => normalized.includes(marker)))
      return false;
    const tokens = commandTokens(text);
    if (commandHasPiExecutable(tokens))
      return false;
    if (tokens.some((token) => piHarnessKindFromExecutable(token) !== undefined))
      return false;
  }
  return true;
}
function isPidIdentityPlausible(record, evidence) {
  if (!Number.isInteger(record.pid) || record.pid <= 0)
    return "implausible";
  if (Number.isFinite(record.started_at) && record.started_at > 0) {
    const processStartTime = evidence ? evidence.startTime : readProcessStartTime(record.pid);
    if (processStartTime !== null) {
      return processStartTime <= record.started_at + RPC_IDENTITY_SKEW_TOLERANCE_MS ? "plausible" : "implausible";
    }
    const identity = evidence ?? {
      commandLine: readProcessCommand(record.pid),
      imageName: readCachedWindowsImageName(record.pid)
    };
    return processCannotBeRpcHost(identity) ? "implausible" : "inconclusive";
  }
  const command = evidence ? evidence.commandLine : rpcIdentityPlatform === "linux" ? readLinuxProcessCommand(record.pid) : rpcIdentityPlatform === "win32" ? readWindowsProcess(record.pid).command ?? null : readPsProcessCommand(record.pid);
  if (command === null)
    return "inconclusive";
  if (commandLooksLikeOpenCode(command))
    return "plausible";
  return processCannotBeRpcHost({ commandLine: command, imageName: evidence?.imageName }) ? "implausible" : "inconclusive";
}
function commandLooksLikePiImage(command) {
  const tokens = commandTokens(command);
  const first = executableName(tokens[0]).replace(/\.(?:exe|cmd)$/, "");
  return PI_IMAGE_NAMES.has(first);
}
function commandHasPiHarnessArc(command) {
  const normalized = command.trim().toLowerCase().replaceAll("\\", "/").replaceAll("\x00", " ");
  if (!normalized)
    return false;
  const tokens = commandTokens(command);
  if (tokens.length === 0)
    return false;
  const hasArc = PI_HARNESS_ARC_MARKERS.some((marker) => normalized.includes(marker));
  const first = executableName(tokens[0]).replace(/\.(?:exe|cmd)$/, "");
  if (hasArc && ["pi", "omp", "oh-my-pi", "node", "bun", "deno", "cmd"].includes(first)) {
    return true;
  }
  if (hasArc && PI_HARNESS_ARC_MARKERS.some((marker) => tokens[0].includes(marker))) {
    return true;
  }
  if (["node", "bun", "deno"].includes(first)) {
    const script = executableName(tokens[1]).replace(/\.(?:exe|cmd)$/, "");
    if (["pi", "pi.js", "pi.mjs", "pi.cjs"].includes(script))
      return true;
    if (hasArc)
      return true;
  }
  return false;
}
function execProcessList(exec, file, args, timeout = PS_PROBE_TIMEOUT_MS) {
  return String(exec(file, [...args], {
    encoding: "utf8",
    timeout,
    maxBuffer: PROCESS_LIST_MAX_BUFFER_BYTES,
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true
  }));
}
function parseWindowsCreationDate(value) {
  if (value !== null && typeof value === "object" && "value" in value) {
    return parseWindowsCreationDate(value.value);
  }
  if (typeof value === "number" && Number.isFinite(value)) {
    return value > 1000000000000 ? value : value * 1000;
  }
  if (typeof value !== "string")
    return null;
  const trimmed = value.trim();
  if (!trimmed)
    return null;
  const wmi = /^(\d{4})(\d{2})(\d{2})(\d{2})(\d{2})(\d{2})\.(\d{6})([+-])(\d{3})$/.exec(trimmed);
  if (wmi) {
    const utcMs = Date.UTC(Number(wmi[1]), Number(wmi[2]) - 1, Number(wmi[3]), Number(wmi[4]), Number(wmi[5]), Number(wmi[6]), Number(wmi[7]) / 1000);
    if (!Number.isFinite(utcMs))
      return null;
    const offsetMinutes = Number(wmi[9]);
    const sign = wmi[8] === "+" ? 1 : -1;
    return utcMs - sign * offsetMinutes * 60000;
  }
  const dotNet = /^\/Date\((-?\d+)\)\/$/.exec(trimmed);
  if (dotNet) {
    const milliseconds = Number(dotNet[1]);
    return Number.isFinite(milliseconds) ? milliseconds : null;
  }
  const parsed = Date.parse(trimmed);
  return Number.isFinite(parsed) ? parsed : null;
}
function parseWindowsCimOutput(output) {
  const trimmed = output.trim();
  if (!trimmed)
    return null;
  const bracket = trimmed.indexOf("[");
  const brace = trimmed.indexOf("{");
  const start = Math.min(bracket === -1 ? Number.POSITIVE_INFINITY : bracket, brace === -1 ? Number.POSITIVE_INFINITY : brace);
  if (!Number.isFinite(start))
    return null;
  let parsed;
  try {
    parsed = JSON.parse(trimmed.slice(start));
  } catch {
    return null;
  }
  if (parsed == null)
    return null;
  const rows = Array.isArray(parsed) ? parsed : [parsed];
  const facts = [];
  for (const row of rows) {
    if (!row || typeof row !== "object")
      continue;
    const record = row;
    const pid = Number(record.ProcessId);
    if (!Number.isInteger(pid) || pid <= 0)
      continue;
    const parentRaw = record.ParentProcessId;
    const parentPid = parentRaw == null || parentRaw === "" ? Number.NaN : Number(parentRaw);
    const commandLine = typeof record.CommandLine === "string" ? record.CommandLine : null;
    facts.push({
      pid,
      parentPid: Number.isInteger(parentPid) && parentPid > 0 ? parentPid : null,
      commandLine,
      imageName: typeof record.Name === "string" ? record.Name : commandLine ? executableName(commandTokens(commandLine)[0]) : null,
      startTime: parseWindowsCreationDate(record.CreationDate)
    });
  }
  return facts.length > 0 ? facts : null;
}
function snapshotFromFacts(facts, source) {
  const parentByPid = new Map;
  for (const fact of facts) {
    if (fact.parentPid != null)
      parentByPid.set(fact.pid, fact.parentPid);
  }
  return { facts, parentByPid, source };
}
function tryReadWindowsCimSnapshot(exec) {
  try {
    const output = execProcessList(exec, "powershell", ["-NoProfile", "-Command", WINDOWS_CIM_COMMAND], WINDOWS_CIM_PROBE_TIMEOUT_MS);
    const facts = parseWindowsCimOutput(output);
    return facts ? snapshotFromFacts(facts, "cim") : null;
  } catch {
    return null;
  }
}
function tryReadWindowsTasklistSnapshot() {
  try {
    const output = execProcessList(rpcProcessListExecFileSync, "tasklist", [
      "/FO",
      "CSV",
      "/NH"
    ]);
    const entries = parseTasklistOutput(output);
    if (entries === null)
      return null;
    const facts = entries.map((entry) => ({
      pid: entry.pid,
      parentPid: null,
      commandLine: null,
      imageName: entry.command,
      startTime: null
    }));
    return snapshotFromFacts(facts, "tasklist");
  } catch {
    return null;
  }
}
function readPosixProcessSnapshot() {
  const output = execProcessList(rpcProcessListExecFileSync, "ps", ["-axo", "pid=,command="]);
  const facts = [];
  for (const line of output.split(/\r?\n/)) {
    const match = /^\s*(\d+)\s+(.+)$/.exec(line);
    if (!match)
      continue;
    const pid = Number(match[1]);
    if (!Number.isInteger(pid) || pid <= 0)
      continue;
    facts.push({
      pid,
      parentPid: null,
      commandLine: match[2],
      imageName: executableName(commandTokens(match[2])[0]),
      startTime: null
    });
  }
  return snapshotFromFacts(facts, "ps");
}
function readPosixParentPid(pid) {
  try {
    const output = execProcessList(rpcProcessListExecFileSync, "ps", [
      "-o",
      "ppid=",
      "-p",
      String(pid)
    ]);
    const match = /^\s*(\d+)\s*$/.exec(output);
    if (!match)
      return null;
    const ppid = Number(match[1]);
    return Number.isInteger(ppid) && ppid > 0 ? ppid : null;
  } catch {
    return null;
  }
}
function collectAncestorPids(selfPid, parentByPid, probeParents = true) {
  const ancestors = new Set;
  let current = selfPid;
  for (let depth = 0;depth < MAX_ANCESTOR_WALK_DEPTH; depth += 1) {
    let ppid = null;
    if (parentByPid.has(current)) {
      ppid = parentByPid.get(current) ?? null;
    } else if (rpcIdentityPlatform !== "win32" && probeParents) {
      ppid = readPosixParentPid(current);
      if (ppid == null && current === process.pid && process.ppid > 0) {
        ppid = process.ppid;
      }
    } else if (current === process.pid && process.ppid > 0) {
      ppid = process.ppid;
    } else {
      break;
    }
    if (ppid == null || ppid <= 0 || ppid === current || ancestors.has(ppid))
      break;
    ancestors.add(ppid);
    current = ppid;
  }
  return ancestors;
}
function classifyLivePiSnapshot(snapshot, probeParents = true) {
  const ancestors = collectAncestorPids(process.pid, snapshot.parentByPid, probeParents);
  const processIds = new Set;
  const inconclusivePids = new Set;
  const skippedAncestorPids = [];
  for (const fact of snapshot.facts) {
    if (fact.pid === process.pid)
      continue;
    const command = fact.commandLine ?? fact.imageName ?? "";
    const looksLikeHarness = commandHasPiHarnessArc(command) || commandLooksLikePiImage(command);
    if (!looksLikeHarness)
      continue;
    if (ancestors.has(fact.pid)) {
      skippedAncestorPids.push(fact.pid);
      log2(`[magic-context] Pi process scan: skipping ancestor PID ${fact.pid} (session launcher shim)`);
      continue;
    }
    if (commandHasPiHarnessArc(command)) {
      processIds.add(fact.pid);
      continue;
    }
    inconclusivePids.add(fact.pid);
    log2(`[magic-context] Pi process scan: PID ${fact.pid} command line is ambiguous (image-name or missing Pi/OMP arc); treating as inconclusive`);
  }
  skippedAncestorPids.sort((left, right) => left - right);
  const verified = [...processIds].sort((left, right) => left - right);
  const inconclusive = [...inconclusivePids].sort((left, right) => left - right);
  if (verified.length === 0 && inconclusive.length > 0) {
    return {
      state: "inconclusive",
      processIds: [],
      inconclusivePids: inconclusive,
      ...skippedAncestorPids.length > 0 ? { skippedAncestorPids } : {}
    };
  }
  return {
    state: "known",
    processIds: verified,
    ...inconclusive.length > 0 ? { inconclusivePids: inconclusive } : {},
    ...skippedAncestorPids.length > 0 ? { skippedAncestorPids } : {}
  };
}
function inspectLivePiProcesses() {
  if (false) {}
  try {
    if (rpcIdentityPlatform === "win32") {
      const now = rpcIdentityNowMs();
      const cached = windowsProcessSnapshotCache;
      const snapshot = cached && now >= cached.at && now - cached.at < WINDOWS_PROCESS_SNAPSHOT_TTL_MS ? cached.snapshot : tryReadWindowsCimSnapshot(rpcProcessListExecFileSync) ?? tryReadWindowsTasklistSnapshot();
      if (!snapshot) {
        return {
          state: "unreadable",
          processIds: [],
          error: "process list unavailable"
        };
      }
      if (snapshot !== cached?.snapshot)
        windowsProcessSnapshotCache = { snapshot, at: now };
      rememberWindowsProcessFacts(snapshot.facts);
      return classifyLivePiSnapshot(snapshot);
    }
    return classifyLivePiSnapshot(readPosixProcessSnapshot());
  } catch (error) {
    return {
      state: "unreadable",
      processIds: [],
      error: error instanceof Error ? error.message : String(error)
    };
  }
}
function parseRpcPortFile(content, fallbackPid = 0) {
  const trimmed = content.trim();
  if (!trimmed)
    return null;
  if (trimmed.startsWith("{")) {
    try {
      const parsed = JSON.parse(trimmed);
      const port = Number(parsed.port);
      const pid = Number(parsed.pid);
      const startedAt = Number(parsed.started_at);
      if (!isValidPort(port) || !Number.isInteger(pid) || pid <= 0)
        return null;
      return {
        port,
        pid,
        started_at: Number.isFinite(startedAt) ? startedAt : 0,
        kind: typeof parsed.kind === "string" ? parsed.kind : undefined,
        harness: typeof parsed.harness === "string" ? parsed.harness : undefined,
        token: typeof parsed.token === "string" ? parsed.token : undefined,
        instance_id: typeof parsed.instance_id === "string" ? parsed.instance_id : undefined
      };
    } catch {
      return null;
    }
  }
  const port = Number.parseInt(trimmed, 10);
  if (!isValidPort(port))
    return null;
  return { port, pid: fallbackPid, started_at: 0 };
}
function isValidPort(port) {
  return Number.isInteger(port) && port > 0 && port <= 65535;
}
function snapshotEvidence(fact) {
  return {
    startTime: fact?.startTime ?? null,
    commandLine: fact?.commandLine ?? fact?.imageName ?? null,
    ...fact?.imageName ? { imageName: fact.imageName } : {}
  };
}
function execProcessListAsync(file, args, timeout) {
  return new Promise((resolve, reject) => {
    execFile(file, args, { encoding: "utf8", timeout, windowsHide: true, maxBuffer: 8 * 1024 * 1024 }, (error, stdout) => {
      if (error)
        reject(error);
      else
        resolve(stdout);
    });
  });
}
var asyncProcessExec = execProcessListAsync;
var asyncInspection;
var asyncInspectionExpires = 0;
var lastAsyncSnapshot = null;
function inspectProcessesAsync(forceFresh = false) {
  if (!forceFresh && asyncInspection && rpcIdentityNowMs() < asyncInspectionExpires)
    return asyncInspection;
  asyncInspectionExpires = Number.POSITIVE_INFINITY;
  asyncInspection = (async () => {
    let snapshot = null;
    try {
      if (rpcIdentityPlatform === "win32") {
        try {
          const output = await asyncProcessExec("powershell", ["-NoProfile", "-Command", WINDOWS_CIM_COMMAND], WINDOWS_CIM_PROBE_TIMEOUT_MS);
          const facts = parseWindowsCimOutput(output);
          if (facts)
            snapshot = snapshotFromFacts(facts, "cim");
        } catch {}
        if (!snapshot) {
          const entries = parseTasklistOutput(await asyncProcessExec("tasklist", ["/FO", "CSV", "/NH"], PS_PROBE_TIMEOUT_MS));
          if (entries)
            snapshot = snapshotFromFacts(entries.map(({ pid, command }) => ({
              pid,
              parentPid: null,
              commandLine: null,
              imageName: command,
              startTime: null
            })), "tasklist");
        }
      } else {
        const output = await asyncProcessExec("ps", ["-axo", "pid=,ppid=,lstart=,command="], PS_PROBE_TIMEOUT_MS);
        const facts = [];
        for (const line of output.split(/\r?\n/)) {
          const match = /^\s*(\d+)\s+(\d+)\s+(\S+\s+\S+\s+\d+\s+\d+:\d+:\d+\s+\d+)\s+(.+)$/.exec(line);
          if (!match)
            continue;
          const startTime = Date.parse(match[3]);
          facts.push({
            pid: Number(match[1]),
            parentPid: Number(match[2]),
            commandLine: match[4],
            imageName: null,
            startTime: Number.isFinite(startTime) ? startTime : null
          });
        }
        snapshot = facts.length > 0 ? snapshotFromFacts(facts, "ps") : null;
      }
    } catch {}
    const fresh = snapshot !== null;
    if (snapshot)
      lastAsyncSnapshot = snapshot;
    else
      snapshot = lastAsyncSnapshot;
    const byPid = new Map(snapshot?.facts.map((fact) => [fact.pid, fact]));
    return {
      pi: snapshot ? classifyLivePiSnapshot(snapshot, false) : { state: "unreadable", processIds: [] },
      ...fresh && snapshot ? { processSnapshot: { source: snapshot.source, facts: snapshot.facts } } : {},
      evidence: (pid) => snapshotEvidence(byPid.get(pid)),
      liveness: (pid) => byPid.has(pid) ? "alive" : fresh ? "dead" : "inconclusive"
    };
  })().finally(() => {
    asyncInspectionExpires = rpcIdentityNowMs() + WINDOWS_PROCESS_SNAPSHOT_TTL_MS;
  });
  return asyncInspection;
}
function inspectWindowsProcessesSync() {
  const snapshot = tryReadWindowsCimSnapshot(rpcProcessListExecFileSync) ?? tryReadWindowsTasklistSnapshot();
  const byPid = new Map(snapshot?.facts.map((fact) => [fact.pid, fact]));
  return {
    pi: snapshot ? classifyLivePiSnapshot(snapshot) : { state: "unreadable", processIds: [] },
    ...snapshot ? { processSnapshot: { source: snapshot.source, facts: snapshot.facts } } : {},
    evidence: (pid) => snapshotEvidence(byPid.get(pid)),
    liveness: (pid) => byPid.has(pid) ? "alive" : snapshot ? "dead" : "inconclusive"
  };
}

// ../plugin/src/shared/storage-permissions.ts
var enforcePrivateStoragePermissions = true;
var STORAGE_PERMISSIONS_POLICY_VERSION = 1;
var STORAGE_PERMISSIONS_MARKER = `.storage-permissions-v${STORAGE_PERMISSIONS_POLICY_VERSION}`;
var STORAGE_PERMISSIONS_MARKER_BYTES = Buffer.from(`${STORAGE_PERMISSIONS_POLICY_VERSION}
`);
var STORAGE_PERMISSIONS_MARKER_MAX_AGE_MS = 24 * 60 * 60000;
var LEGACY_FENCE_TEMP_MIN_AGE_MS = 10 * 60000;
var LEGACY_IMPORT_TEMP_NAME = /^(?:context\.db|models)\.importing-([1-9]\d*)\.[a-f0-9]{12}\.tmp(?:-(?:journal|wal|shm))?$/;
var MAGIC_CONTEXT_STORAGE_ENTRIES = [
  "context.db",
  "context.db-wal",
  "context.db-shm",
  "context.db-journal",
  "store.db",
  "store.db-wal",
  "store.db-shm",
  "store.db-journal",
  LEGACY_IMPORT_TEMP_NAME,
  STORAGE_PERMISSIONS_MARKER,
  "models",
  "logs",
  "backups",
  "config-backups",
  "lkg-recovery-fences",
  "token-counts",
  "rpc",
  "project-identities",
  "heap-snapshots",
  "host-profiler",
  "pi-served-array-digests",
  "pi-served-array-bodies",
  "pi-served-tag-numbers",
  "window-reports.jsonl",
  "window-reports.jsonl.1",
  /^(?:last_announced_version|last-update-check\.json|pending-plugin-update\.json|model-context-limits-(?:opencode|opencode2)\.json)(?:\.[1-9]\d*\.[a-f0-9]{12}\.tmp)?$/,
  /^identity-merge-backup-[A-Za-z0-9]{6}$/,
  /^context\.db\.bak-\d{4}-\d{2}-\d{2}T\d{2}-\d{2}-\d{2}-\d{3}Z$/,
  /^context\.db\.corrupt-(?:backup|original)-\d{8}T\d{9}Z(?:-[1-9]\d{0,3})?(?:-wal|-shm)?$/,
  /^context\.db\.recovering-\d{8}T\d{9}Z-[1-9]\d*(?:-[1-9]\d{0,3})?(?:\.(?:count-source|recover-source|(?:fresh\.)?db)(?:-wal|-shm)?|\.sql)$/
];
var HOST_LOG_ENTRIES = [/^magic-context\.log(?:\.|$)/, /^historian$/];
var COMMONLY_NAMED_FOLDERS = new Map([
  ["models", []],
  ["logs", [/^magic-context\.(?:.*\.)?log(?:\.|$)/]],
  ["logs/opencode", HOST_LOG_ENTRIES],
  ["logs/opencode2", HOST_LOG_ENTRIES],
  ["logs/pi", HOST_LOG_ENTRIES],
  ["logs/omp", HOST_LOG_ENTRIES],
  [
    "backups",
    [/^(?:git-fts-map-[A-Za-z0-9]{6}|(?:repair-history|single-store)-\d{4}-\d{2}-.*Z)$/]
  ],
  ["config-backups", [/\.?(?:user|project-[a-f0-9]{12})\.(?:s\d{20}\..*|lock)$/]],
  ["heap-snapshots", [/^\d{4}-\d{2}-.*Z-\d+\.heapsnapshot$/]],
  ["rpc", [/^[a-f0-9]{16}$/]],
  ["project-identities", [/^[a-f0-9]{64}\.json(?:\.|$)/]]
]);
var storagePermissionRoots = new Set;
function invalidateStoragePermissionMarkers(directory) {
  for (let current = resolve(directory);; current = dirname(current)) {
    const marker = join(current, STORAGE_PERMISSIONS_MARKER);
    try {
      rmSync(marker, { force: true });
    } catch (error) {
      const stat = lstatSync(marker, { throwIfNoEntry: false });
      if (stat?.isFile() || !stat && error.code !== "EROFS") {
        throw error;
      }
    }
    if (storagePermissionRoots.has(current) || dirname(current) === current)
      return;
  }
}
function setStoragePrivatePermissionEnforcement(enforce) {
  enforcePrivateStoragePermissions = enforce;
  if (enforce || process.platform === "win32")
    return;
  for (const root of storagePermissionRoots) {
    try {
      rmSync(join(root, STORAGE_PERMISSIONS_MARKER), { force: true });
    } catch {}
  }
}
function shouldEnforcePrivateStoragePermissions() {
  return enforcePrivateStoragePermissions;
}
function ensureStorageDirectorySync(directory, forcePrivate = false, recursive = true) {
  const privateMode = forcePrivate || shouldEnforcePrivateStoragePermissions();
  mkdirSync(directory, {
    recursive,
    ...privateMode ? { mode: 448 } : {}
  });
}
function ensurePrivateStorageDirectorySync(directory) {
  ensureStorageDirectorySync(directory, true);
  const stat = lstatSync(directory);
  if (!stat.isDirectory() || stat.isSymbolicLink())
    throw new Error("Private storage directory is not a real directory");
  if (process.platform !== "win32") {
    if ((stat.mode & 511) !== 448)
      invalidateStoragePermissionMarkers(directory);
    chmodSync(directory, 448);
  }
}
function writeStorageFileSync(filePath, content, options = {}) {
  const { forcePrivate = false, ...writeOptions } = options;
  const privateMode = forcePrivate || shouldEnforcePrivateStoragePermissions();
  writeFileSync(filePath, content, {
    ...writeOptions,
    ...privateMode ? { mode: 384 } : {}
  });
}
function writeStorageFileAtomicSync(filePath, content, forcePrivate = false) {
  ensureStorageDirectorySync(dirname(filePath), forcePrivate);
  const tempPath = `${filePath}.${process.pid}.${randomBytes(6).toString("hex")}.tmp`;
  try {
    writeStorageFileSync(tempPath, content, { flag: "wx", forcePrivate });
    renameSync(tempPath, filePath);
  } catch (error) {
    rmSync(tempPath, { force: true });
    throw error;
  }
}
function syncStorageDirectorySync(directory) {
  const fd = openSync(directory, "r");
  try {
    fsyncSync(fd);
  } finally {
    closeSync(fd);
  }
}
function writeStorageFileDurableAtomicSync(filePath, content, afterTempSync, tempPath = `${filePath}.${process.pid}.${randomBytes(12).toString("hex")}.tmp`) {
  const directory = dirname(filePath);
  ensurePrivateStorageDirectorySync(directory);
  let fd;
  try {
    fd = openStorageFileSync(tempPath, "wx", true);
    writeFileSync(fd, content, "utf8");
    fsyncSync(fd);
    closeSync(fd);
    fd = undefined;
    afterTempSync?.();
    renameSync(tempPath, filePath);
    syncStorageDirectorySync(directory);
    syncStorageDirectorySync(dirname(directory));
  } finally {
    if (fd !== undefined)
      closeSync(fd);
    rmSync(tempPath, { force: true });
  }
}
function copyStorageFileSync(sourcePath, destinationPath, forcePrivate = false) {
  ensureStorageDirectorySync(dirname(destinationPath), forcePrivate);
  const privateMode = forcePrivate || shouldEnforcePrivateStoragePermissions();
  const sourceFd = openSync(sourcePath, "r");
  let destinationFd;
  try {
    destinationFd = openSync(destinationPath, "wx", privateMode ? 384 : 438);
    const buffer = Buffer.allocUnsafe(1024 * 1024);
    for (;; ) {
      const bytesRead = readSync(sourceFd, buffer, 0, buffer.length, null);
      if (bytesRead === 0)
        break;
      let offset = 0;
      while (offset < bytesRead) {
        offset += writeSync(destinationFd, buffer, offset, bytesRead - offset);
      }
    }
  } catch (error) {
    if (destinationFd !== undefined)
      rmSync(destinationPath, { force: true });
    throw error;
  } finally {
    closeSync(sourceFd);
    if (destinationFd !== undefined)
      closeSync(destinationFd);
  }
}
function copyStorageTreeSync(sourcePath, destinationPath, forcePrivate = false) {
  const stat = lstatSync(sourcePath);
  if (stat.isSymbolicLink()) {
    ensureStorageDirectorySync(dirname(destinationPath), forcePrivate);
    symlinkSync(readlinkSync(sourcePath), destinationPath);
    return;
  }
  if (!stat.isDirectory()) {
    copyStorageFileSync(sourcePath, destinationPath, forcePrivate);
    return;
  }
  ensureStorageDirectorySync(destinationPath, forcePrivate);
  for (const entry of readdirSync(sourcePath)) {
    copyStorageTreeSync(join(sourcePath, entry), join(destinationPath, entry), forcePrivate);
  }
}
function openStorageFileSync(filePath, flags, forcePrivate = false) {
  ensureStorageDirectorySync(dirname(filePath), forcePrivate);
  const privateMode = forcePrivate || shouldEnforcePrivateStoragePermissions();
  return openSync(filePath, flags, privateMode ? 384 : 438);
}
async function writeStorageFileAsync(filePath, content, forcePrivate = false) {
  const privateMode = forcePrivate || shouldEnforcePrivateStoragePermissions();
  ensureStorageDirectorySync(dirname(filePath), privateMode);
  await writeFileAsync(filePath, content, privateMode ? { mode: 384 } : undefined);
}
async function writeStorageFileHandleAsync(handle, content) {
  await handle.writeFile(content);
}
async function createStorageFileHandleAsync(filePath, flags, forcePrivate = false) {
  const privateMode = forcePrivate || shouldEnforcePrivateStoragePermissions();
  return openAsync(filePath, flags, privateMode ? 384 : undefined);
}
function readStoragePermissionCertificate(marker) {
  const fd = openSync(marker, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const stat = fstatSync(fd);
    const age = Date.now() - Math.floor(stat.mtimeMs);
    if (!stat.isFile() || (stat.mode & 4095) !== 384 || stat.uid !== process.getuid?.() || stat.size !== STORAGE_PERMISSIONS_MARKER_BYTES.length || age < 0 || age >= STORAGE_PERMISSIONS_MARKER_MAX_AGE_MS) {
      return;
    }
    const buffer = Buffer.alloc(STORAGE_PERMISSIONS_MARKER_BYTES.length + 1);
    const bytesRead = readSync(fd, buffer, 0, buffer.length, 0);
    if (bytesRead === STORAGE_PERMISSIONS_MARKER_BYTES.length && buffer.subarray(0, bytesRead).equals(STORAGE_PERMISSIONS_MARKER_BYTES)) {
      return stat;
    }
  } finally {
    closeSync(fd);
  }
}
function isStorageEntryName(name) {
  return MAGIC_CONTEXT_STORAGE_ENTRIES.some((entry) => typeof entry === "string" ? entry === name : entry.test(name));
}
function linkedRootSkip(root, rootStat, entries) {
  const parent = dirname(root);
  if (root === parent)
    return "filesystem-root";
  try {
    if (root === realpathSync(homedir()))
      return "home-folder";
  } catch (error) {
    if (error.code !== "ENOENT")
      throw error;
  }
  if (lstatSync(parent).dev !== rootStat.dev)
    return "mount-point";
  const foreign = entries.filter((name) => name !== ".DS_Store" && !isStorageEntryName(name));
  return foreign.length > 0 ? foreign.length : undefined;
}
function visitOwnEntries(root, entries, visit) {
  const visitCommonFolder = (name, own) => {
    const folder = join(root, name);
    let children;
    try {
      if (!lstatSync(folder).isDirectory())
        return false;
      children = readdirSync(folder).filter((child) => child !== ".DS_Store");
    } catch {
      return false;
    }
    let onlyOurs = children.length > 0;
    for (const child of children) {
      const nested = COMMONLY_NAMED_FOLDERS.get(`${name}/${child}`);
      if (nested)
        onlyOurs = visitCommonFolder(`${name}/${child}`, nested) && onlyOurs;
      else if (own.some((pattern) => pattern.test(child)))
        visit(join(folder, child), true);
      else
        onlyOurs = false;
    }
    if (onlyOurs)
      visit(folder, false);
    return onlyOurs;
  };
  for (const name of entries) {
    if (!isStorageEntryName(name))
      continue;
    const common = COMMONLY_NAMED_FOLDERS.get(name);
    if (common)
      visitCommonFolder(name, common);
    else
      visit(join(root, name), true);
  }
}
function tightenStorageTreeSync(directory, dbPath = join(directory, "context.db")) {
  if (process.platform === "win32") {
    return { tightened: 0, failures: 0 };
  }
  const enforce = shouldEnforcePrivateStoragePermissions();
  const startupPath = resolve(directory);
  let root = startupPath;
  let rootStat;
  let rootLink;
  let linkedEntries;
  let skipped;
  try {
    rootStat = lstatSync(root);
  } catch {
    if (enforce)
      return { tightened: 0, failures: 1 };
  }
  if (rootStat?.isSymbolicLink()) {
    try {
      root = realpathSync(startupPath);
      rootStat = lstatSync(root);
      if (rootStat.isDirectory() && enforce) {
        linkedEntries = readdirSync(root);
        skipped = linkedRootSkip(root, rootStat, linkedEntries);
      }
    } catch (error) {
      if (!enforce)
        return { tightened: 0, failures: 0 };
      const failure = error.code ?? String(error);
      return { tightened: 0, failures: 1, rootLink: { path: startupPath, failure } };
    }
    if (!rootStat.isDirectory()) {
      if (!enforce)
        return { tightened: 0, failures: 0 };
      return {
        tightened: 0,
        failures: 1,
        rootLink: {
          path: startupPath,
          failure: "not a directory",
          nonDirectoryTarget: root
        }
      };
    }
    rootLink = { path: startupPath, target: root, ...skipped !== undefined && { skipped } };
    dbPath = join(root, basename(dbPath));
    storagePermissionRoots.add(startupPath);
  }
  const marker = join(root, STORAGE_PERMISSIONS_MARKER);
  let tightened = 0;
  let failures = 0;
  let keptLegacyTemp = false;
  const removeMarker = () => {
    try {
      rmSync(marker, { force: true });
      return true;
    } catch {
      return false;
    }
  };
  if (!enforce) {
    storagePermissionRoots.add(root);
    if (!removeMarker())
      failures++;
    return { tightened, failures, ...rootLink && { rootLink } };
  }
  if (!rootStat?.isDirectory())
    return { tightened, failures: 1 };
  storagePermissionRoots.add(root);
  let certificate;
  let discardMarker = false;
  try {
    if (skipped === undefined) {
      certificate = readStoragePermissionCertificate(marker);
      discardMarker = certificate === undefined;
    }
  } catch (error) {
    discardMarker = error.code !== "ENOENT";
  }
  let markerRemoved;
  const fenceDirectory = join(root, "lkg-recovery-fences");
  const visit = (entryPath, recursive = true, optional = false, stat) => {
    try {
      stat ??= lstatSync(entryPath);
    } catch (error) {
      if (!optional || error.code !== "ENOENT")
        failures++;
      return;
    }
    if (entryPath === root && !stat.isDirectory()) {
      failures++;
      return;
    }
    if (stat.isSymbolicLink())
      return;
    if (entryPath === marker && !stat.isDirectory())
      return;
    if (!certificate && dirname(entryPath) === fenceDirectory) {
      const name = basename(entryPath);
      const legacyTemp = stat.isFile() && /^.+\.json\..+\.tmp$/.test(name);
      if (legacyTemp) {
        const publisherPid = /^.+\.json\.([1-9]\d*)\.[a-f0-9]{24}\.tmp$/.exec(name)?.[1];
        if (Date.now() - stat.mtimeMs <= LEGACY_FENCE_TEMP_MIN_AGE_MS || publisherPid && isPidAlive(Number(publisherPid)) !== "dead") {
          keptLegacyTemp = true;
        } else {
          try {
            rmSync(entryPath, { force: true });
          } catch {
            failures++;
          }
          return;
        }
      }
      if (stat.isDirectory() && name.endsWith(".json.locks")) {
        try {
          lstatSync(entryPath.slice(0, -".locks".length));
        } catch (error) {
          if (error.code === "ENOENT") {
            try {
              rmdirSync(entryPath);
              return;
            } catch (cleanupError) {
              const code = cleanupError.code;
              if (code === "ENOENT")
                return;
              if (code !== "ENOTEMPTY" && code !== "EEXIST")
                failures++;
            }
          } else
            failures++;
        }
      }
    }
    const mode = stat.isDirectory() ? 448 : 384;
    if ((stat.mode & 63) !== 0 || (stat.mode & 511) !== mode) {
      if (certificate) {
        markerRemoved ??= removeMarker();
      }
      try {
        chmodSync(entryPath, mode);
        tightened++;
      } catch {
        failures++;
      }
    }
    if (!recursive || !stat.isDirectory())
      return;
    let entries;
    try {
      entries = (entryPath === root ? linkedEntries : undefined) ?? readdirSync(entryPath);
    } catch {
      failures++;
      return;
    }
    for (const entry of entries) {
      if (entryPath === root && linkedEntries && markerRemoved && entry === STORAGE_PERMISSIONS_MARKER)
        continue;
      visit(join(entryPath, entry));
    }
  };
  if (skipped !== undefined && linkedEntries) {
    visitOwnEntries(root, linkedEntries, visit);
    return { tightened, failures, rootLink };
  }
  if (certificate) {
    visit(root, false, false, rootStat);
    visit(dbPath, false, true);
    visit(`${dbPath}-wal`, false, true);
    visit(`${dbPath}-shm`, false, true);
    visit(join(root, "models"), true, true);
    visit(join(root, "logs"), true, true);
    if (markerRemoved !== undefined) {
      certificate = undefined;
      visit(root);
      if (!markerRemoved && !removeMarker())
        failures++;
    } else if (failures > 0) {
      if (!removeMarker())
        failures++;
    } else {
      let markerChanged;
      try {
        const current = lstatSync(marker);
        markerChanged = current.dev !== certificate.dev || current.ino !== certificate.ino || current.ctimeMs !== certificate.ctimeMs;
      } catch (error) {
        markerChanged = true;
        discardMarker = error.code !== "ENOENT";
      }
      if (markerChanged) {
        certificate = undefined;
        visit(root);
        if (discardMarker && !removeMarker())
          failures++;
      }
    }
  } else {
    visit(root, true, false, rootStat);
    if (discardMarker && !removeMarker())
      failures++;
    if (failures === 0 && !keptLegacyTemp) {
      try {
        writeStorageFileSync(marker, STORAGE_PERMISSIONS_MARKER_BYTES, {
          flag: "wx"
        });
      } catch (error) {
        if (error.code !== "EEXIST")
          failures++;
      }
    }
  }
  return { tightened, failures, ...rootLink && { rootLink } };
}

// ../plugin/src/hooks/magic-context/read-session-formatting.ts
import * as nodeCrypto from "node:crypto";
import { existsSync, readFileSync as readFileSync2, realpathSync as realpathSync2, statSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir as homedir2 } from "node:os";
import { dirname as dirname2, join as join3, resolve as resolve2, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// ../plugin/src/features/magic-context/token-count-sidecar.ts
import { AsyncLocalStorage } from "node:async_hooks";
import { createHash } from "node:crypto";
import {
  closeSync as closeSync2,
  constants as constants2,
  fstatSync as fstatSync2,
  lstatSync as lstatSync2,
  openSync as openSync2,
  readdirSync as readdirSync2,
  readSync as readSync2,
  unlinkSync,
  utimesSync
} from "node:fs";
import { join as join2 } from "node:path";
var VERSION = 1;
var MAGIC = Buffer.from("MCTC", "ascii");
var HEADER_BYTES = 56;
var RECORD_BYTES = 20;
var MAX_ENTRIES = 1e5;
var MAX_BYTES = HEADER_BYTES + MAX_ENTRIES * RECORD_BYTES;
var MAX_SESSIONS = 4;
var WRITE_UNITS = 256 * 1024;
var DAY_MS = 24 * 60 * 60 * 1000;
var FILE_NAME = /^[a-f0-9]{32}\.counts(?:\.[1-9]\d*\.[a-f0-9]{12}\.tmp)?$/;
var countsByPath = new Map;
var passScope = new AsyncLocalStorage;
function hashString(text) {
  return createHash("sha256").update(text, "utf16le").digest("hex").slice(0, 32);
}
function sidecarPath(directory, sessionId, harness) {
  return join2(directory, `${hashString(`${harness}\x00${sessionId}`)}.counts`);
}
function ownsDirectory(directory) {
  const stat = lstatSync2(directory);
  return stat.isDirectory() && (process.platform === "win32" || (stat.mode & 63) === 0);
}
function payloadDigest(data) {
  return createHash("sha256").update(data).digest().subarray(0, 16);
}
function readTable(state, identity) {
  let fd;
  try {
    if (!ownsDirectory(state.directory))
      return;
    fd = openSync2(state.path, constants2.O_RDONLY | constants2.O_NOFOLLOW | constants2.O_NONBLOCK);
    const stat = fstatSync2(fd);
    const bytes = stat.size;
    if (!stat.isFile() || process.platform !== "win32" && (stat.mode & 63) !== 0 || bytes < HEADER_BYTES || bytes > MAX_BYTES || (bytes - HEADER_BYTES) % RECORD_BYTES !== 0)
      return;
    const data = Buffer.allocUnsafe(bytes);
    let offset = 0;
    while (offset < bytes) {
      const read = readSync2(fd, data, offset, bytes - offset, offset);
      if (!read)
        return;
      offset += read;
    }
    if (!data.subarray(0, 4).equals(MAGIC) || data.readUInt32LE(4) !== VERSION || data.toString("hex", 8, 40) !== identity || !payloadDigest(data.subarray(HEADER_BYTES)).equals(data.subarray(40, HEADER_BYTES)))
      return;
    const table = new Map;
    for (let at = HEADER_BYTES;at < bytes; at += RECORD_BYTES) {
      const key = data.toString("hex", at, at + 16);
      if (table.has(key))
        return;
      table.set(key, data.readUInt32LE(at + 16));
    }
    state.mtime = stat.mtimeMs;
    return table;
  } catch {} finally {
    if (fd !== undefined) {
      try {
        closeSync2(fd);
      } catch {}
    }
  }
}
function writeTable(state) {
  const { directory, path, table, identity } = state;
  if (!table || !identity || !table.size)
    return;
  try {
    ensurePrivateStorageDirectorySync(directory);
    const data = Buffer.allocUnsafe(HEADER_BYTES + table.size * RECORD_BYTES);
    MAGIC.copy(data);
    data.writeUInt32LE(VERSION, 4);
    data.write(identity, 8, "hex");
    let offset = HEADER_BYTES;
    for (const [hash, tokens] of table) {
      data.write(hash, offset, "hex");
      data.writeUInt32LE(tokens, offset + 16);
      offset += RECORD_BYTES;
    }
    payloadDigest(data.subarray(HEADER_BYTES)).copy(data, 40);
    writeStorageFileAtomicSync(path, data, true);
    state.mtime = Date.now();
  } catch {}
}
function removeFile(path) {
  try {
    unlinkSync(path);
  } catch {}
}
function withTokenCountSidecar(sessionId, run) {
  if (!sessionId)
    return run();
  const directory = join2(getMagicContextStorageDir(), "token-counts");
  const path = sidecarPath(directory, sessionId, getHarness2());
  const state = countsByPath.get(path) ?? { directory, path };
  countsByPath.delete(path);
  countsByPath.set(path, state);
  if (countsByPath.size > MAX_SESSIONS) {
    const oldest = countsByPath.keys().next().value;
    if (oldest !== undefined) {
      const retired = countsByPath.get(oldest);
      if (retired) {
        if (retired.timer)
          clearImmediate(retired.timer);
        retired.table = undefined;
      }
      countsByPath.delete(oldest);
    }
  }
  return passScope.run({ state, open: true, encodedUnits: 0 }, run);
}
function countWithTokenSidecar(text, getIdentity, encode) {
  const pass = passScope.getStore();
  if (!pass?.open || countsByPath.get(pass.state.path) !== pass.state)
    return encode();
  const identity = getIdentity();
  if (!identity)
    return encode();
  const state = pass.state;
  if (state.identity !== identity || !state.table) {
    state.identity = identity;
    state.mtime = undefined;
    state.table = readTable(state, identity) ?? new Map;
  }
  const table = state.table;
  const key = hashString(text);
  const cached = table.get(key);
  if (cached !== undefined) {
    table.delete(key);
    table.set(key, cached);
    return cached;
  }
  const count = encode();
  if (count <= 4294967295) {
    pass.encodedUnits += text.length;
    if (table.size === MAX_ENTRIES) {
      state.table = new Map([...table].slice(MAX_ENTRIES / 10));
    }
    state.table?.set(key, count);
  }
  return count;
}
function finishTokenCountSidecar(served) {
  const pass = passScope.getStore();
  if (!pass?.open)
    return;
  pass.open = false;
  const { state } = pass;
  if (!served || countsByPath.get(state.path) !== state)
    return;
  state.writePending ||= pass.encodedUnits >= WRITE_UNITS;
  if (state.timer || !state.writePending && !(state.mtime && Date.now() - state.mtime > DAY_MS))
    return;
  state.timer = inRootAsyncContext2(() => setImmediate(() => {
    state.timer = undefined;
    if (countsByPath.get(state.path) !== state)
      return;
    if (state.writePending) {
      state.writePending = false;
      writeTable(state);
      return;
    }
    try {
      if (!ownsDirectory(state.directory) || !lstatSync2(state.path).isFile())
        return;
      const now = new Date;
      utimesSync(state.path, now, now);
      state.mtime = now.getTime();
    } catch {
      state.mtime = undefined;
    }
  }));
  state.timer.unref();
}
function removeTokenCountSidecar(sessionId, harness) {
  const directory = join2(getMagicContextStorageDir(), "token-counts");
  let remove = false;
  try {
    remove = ownsDirectory(directory);
  } catch {}
  const owners = harness === undefined ? ["opencode", "opencode2", "pi", "omp"] : [harness];
  for (const owner of owners) {
    const path = sidecarPath(directory, sessionId, owner);
    const retired = countsByPath.get(path);
    if (retired) {
      if (retired.timer)
        clearImmediate(retired.timer);
      retired.table = undefined;
    }
    countsByPath.delete(path);
    if (remove)
      removeFile(path);
  }
}
var lastSweep;
function sweepTokenCountSidecars(now = Date.now()) {
  const directory = join2(getMagicContextStorageDir(), "token-counts");
  if (lastSweep?.directory === directory && now - lastSweep.at < DAY_MS)
    return;
  lastSweep = { directory, at: now };
  try {
    if (!ownsDirectory(directory))
      return;
    for (const entry of readdirSync2(directory)) {
      if (!FILE_NAME.test(entry))
        continue;
      const path = join2(directory, entry);
      try {
        const stat = lstatSync2(path);
        if (stat.isFile() && now - stat.mtimeMs > 30 * DAY_MS)
          removeFile(path);
      } catch {}
    }
  } catch {}
}

// ../plugin/src/shared/commit-detection.ts
var COMMIT_VERB_PATTERN = /\b(?:commit(?:ted|ting|s)?|cherry-?pick(?:ed|ing|s)?|merge[ds]?|merging|rebas(?:e|ed|es|ing))\b/i;
var SHORT_HASH = /(?<![\p{L}\p{M}\p{N}_./\\@#-])[0-9a-f]{7,12}(?![\p{L}\p{M}\p{N}_/\\@#-])/giu;
var SENTENCE_END = /^\.[\p{Pe}\p{Pf}"'`]*(?:\*\*)?(?:\s|$)/u;
function* commitHashMentions(text) {
  if (!COMMIT_VERB_PATTERN.test(text))
    return;
  for (const match of text.matchAll(SHORT_HASH)) {
    const hash = match[0];
    if (!/[a-f]/i.test(hash))
      continue;
    const end = match.index + hash.length;
    if (text[end] === "." && !SENTENCE_END.test(text.slice(end)))
      continue;
    yield hash.toLowerCase();
  }
}
function textMentionsRecentCommit(text) {
  return !commitHashMentions(text).next().done;
}

// ../plugin/src/shared/internal-initiator-marker.ts
var OMO_INTERNAL_INITIATOR_MARKER = "<!-- OMO_INTERNAL_INITIATOR -->";

// ../plugin/src/shared/system-directive.ts
var SYSTEM_DIRECTIVE_PREFIX = "[SYSTEM DIRECTIVE: MAGIC-CONTEXT";
function isSystemDirective(text) {
  return text.trimStart().startsWith(SYSTEM_DIRECTIVE_PREFIX);
}
function removeSystemReminders(text) {
  return removeNestedBlocks(text, ["system-reminder"]).trim();
}
function removeNestedBlocks(text, names) {
  const tags = new RegExp(`<(/?)(${names.join("|")})(?:\\s[^<>]*?)?\\s*(/?)>`, "gi");
  const stack = [];
  let end = 0;
  let result = "";
  for (const match of text.matchAll(tags)) {
    if (stack.length === 0)
      result += text.slice(end, match.index);
    const name = match[2].toLowerCase();
    if (match[1]) {
      if (stack[stack.length - 1] === name)
        stack.pop();
    } else if (!match[3])
      stack.push(name);
    end = match.index + match[0].length;
  }
  if (stack.length === 0)
    result += text.slice(end);
  return result;
}

// ../plugin/src/hooks/magic-context/token-count-exact.ts
var NO_RANK = 4294967295;
var LONG_PIECE_BYTES = 256;
var MERGE_CACHE_GENERATION = 50000;
function hasInternals(tokenizer) {
  const value = tokenizer;
  return !!value && value.patternRegex instanceof RegExp && value.patternRegex.global && typeof value.stringRankEncoder === "object" && value.stringRankEncoder !== null && Array.isArray(value.binaryFirstByteIndex);
}
var textEncoder = new TextEncoder;
var textDecoder = new TextDecoder("utf-8");
function isValidUtf8(bytes) {
  let index = 0;
  while (index < bytes.length) {
    const first = bytes[index];
    let size = 0;
    let codePoint = 0;
    if (first <= 127) {
      size = 1;
      codePoint = first;
    } else if ((first & 224) === 192) {
      size = 2;
      codePoint = first & 31;
      if (first <= 193)
        return false;
    } else if ((first & 240) === 224) {
      size = 3;
      codePoint = first & 15;
    } else if ((first & 248) === 240) {
      size = 4;
      codePoint = first & 7;
      if (first > 244)
        return false;
    } else
      return false;
    if (index + size > bytes.length)
      return false;
    for (let offset = 1;offset < size; offset += 1) {
      const byte = bytes[index + offset];
      if ((byte & 192) !== 128)
        return false;
      codePoint = codePoint << 6 | byte & 63;
    }
    if (size === 2 && codePoint < 128)
      return false;
    if (size === 3 && codePoint < 2048)
      return false;
    if (size === 4 && codePoint < 65536)
      return false;
    if (codePoint >= 55296 && codePoint <= 57343)
      return false;
    if (codePoint > 1114111)
      return false;
    index += size;
  }
  return true;
}
function binarySearchBytes(sorted, key) {
  let low = 0;
  let high = sorted.length - 1;
  while (low <= high) {
    const mid = low + high >>> 1;
    const midKey = sorted[mid][0];
    let compare = 0;
    const shared = Math.min(midKey.length, key.length);
    for (let index = 0;index < shared; index += 1) {
      compare = midKey[index] - key[index];
      if (compare !== 0)
        break;
    }
    if (compare === 0)
      compare = midKey.length - key.length;
    if (compare === 0)
      return sorted[mid][1];
    if (compare < 0)
      low = mid + 1;
    else
      high = mid - 1;
  }
  return -1;
}
function rankOf(tokenizer, slice) {
  if (isValidUtf8(slice)) {
    const rank = tokenizer.stringRankEncoder[textDecoder.decode(slice)];
    if (rank !== undefined)
      return rank;
  }
  const bucket = tokenizer.binaryFirstByteIndex[slice[0]];
  if (bucket !== null && bucket !== undefined) {
    const rank = binarySearchBytes(bucket, slice);
    if (rank !== -1)
      return rank;
  }
  return NO_RANK;
}
function mergeByScanning(tokenizer, bytes) {
  const starts = [];
  const ranks = [];
  const pairRank = (index) => {
    const end = starts[index + 2];
    return end === undefined ? NO_RANK : rankOf(tokenizer, bytes.subarray(starts[index], end));
  };
  for (let index = 0;index <= bytes.length; index += 1)
    starts.push(index);
  for (let index = 0;index < starts.length; index += 1)
    ranks.push(pairRank(index));
  while (starts.length > 1) {
    let minRank = NO_RANK;
    let minIndex = -1;
    for (let index = 0;index < ranks.length - 1; index += 1) {
      if (ranks[index] < minRank) {
        minRank = ranks[index];
        minIndex = index;
      }
    }
    if (minIndex === -1)
      break;
    starts.splice(minIndex + 1, 1);
    ranks.splice(minIndex, 1);
    ranks[minIndex] = pairRank(minIndex);
    if (minIndex > 0)
      ranks[minIndex - 1] = pairRank(minIndex - 1);
  }
  const tokens = [];
  for (let index = 0;index < starts.length - 1; index += 1) {
    const rank = rankOf(tokenizer, bytes.subarray(starts[index], starts[index + 1]));
    if (rank !== NO_RANK)
      tokens.push(rank);
  }
  return tokens;
}
function mergeWithHeap(tokenizer, bytes) {
  const length = bytes.length;
  const next = new Int32Array(length + 1);
  const prev = new Int32Array(length + 1);
  const alive = new Uint8Array(length + 1).fill(1);
  const rank = new Float64Array(length + 1).fill(NO_RANK);
  for (let index = 0;index <= length; index += 1) {
    next[index] = index + 1;
    prev[index] = index - 1;
  }
  const heapRank = [];
  const heapAt = [];
  const less = (a, b) => heapRank[a] < heapRank[b] || heapRank[a] === heapRank[b] && heapAt[a] < heapAt[b];
  const swap = (a, b) => {
    [heapRank[a], heapRank[b]] = [heapRank[b], heapRank[a]];
    [heapAt[a], heapAt[b]] = [heapAt[b], heapAt[a]];
  };
  const push = (value, at) => {
    heapRank.push(value);
    heapAt.push(at);
    let child = heapRank.length - 1;
    while (child > 0) {
      const parent = child - 1 >> 1;
      if (!less(child, parent))
        break;
      swap(child, parent);
      child = parent;
    }
  };
  const pop = () => {
    const last = heapRank.length - 1;
    swap(0, last);
    heapRank.pop();
    heapAt.pop();
    let parent = 0;
    for (;; ) {
      const left = parent * 2 + 1;
      const right = left + 1;
      let smallest = parent;
      if (left < heapRank.length && less(left, smallest))
        smallest = left;
      if (right < heapRank.length && less(right, smallest))
        smallest = right;
      if (smallest === parent)
        break;
      swap(parent, smallest);
      parent = smallest;
    }
  };
  const pairRank = (at) => {
    const middle = next[at];
    if (middle >= length)
      return NO_RANK;
    return rankOf(tokenizer, bytes.subarray(at, next[middle]));
  };
  const update = (at) => {
    rank[at] = pairRank(at);
    if (rank[at] !== NO_RANK)
      push(rank[at], at);
  };
  for (let at = 0;at < length; at += 1)
    update(at);
  while (heapRank.length > 0) {
    const value = heapRank[0];
    const at = heapAt[0];
    pop();
    if (!alive[at] || rank[at] !== value)
      continue;
    const removed = next[at];
    alive[removed] = 0;
    next[at] = next[removed];
    prev[next[removed]] = at;
    update(at);
    if (at > 0)
      update(prev[at]);
  }
  const tokens = [];
  for (let at = 0;at < length; at = next[at]) {
    const value = rankOf(tokenizer, bytes.subarray(at, next[at]));
    if (value !== NO_RANK)
      tokens.push(value);
  }
  return tokens;
}
var mergeCaches = new WeakMap;
var mergedPieces = 0;
function mergePiece(tokenizer, piece) {
  let cache = mergeCaches.get(tokenizer);
  if (!cache) {
    cache = { current: new Map, previous: new Map };
    mergeCaches.set(tokenizer, cache);
  }
  let tokens = cache.current.get(piece);
  if (tokens)
    return tokens;
  tokens = cache.previous.get(piece);
  if (!tokens) {
    const bytes = textEncoder.encode(piece);
    mergedPieces += 1;
    tokens = bytes.length > LONG_PIECE_BYTES ? mergeWithHeap(tokenizer, bytes) : mergeByScanning(tokenizer, bytes);
  }
  if (cache.current.size >= MERGE_CACHE_GENERATION) {
    cache.previous = cache.current;
    cache.current = new Map;
  }
  cache.current.set(piece, tokens);
  return tokens;
}
function encodeTokensExactly(tokenizer, text) {
  if (!hasInternals(tokenizer)) {
    return tokenizer.encode(text, "all");
  }
  if (text.length < 10) {
    const direct = tokenizer.stringRankEncoder[text];
    if (direct !== undefined)
      return [direct];
  }
  const tokens = [];
  const regex = tokenizer.patternRegex;
  regex.lastIndex = 0;
  for (let match = regex.exec(text);match !== null; match = regex.exec(text)) {
    const piece = match[0];
    const direct = tokenizer.stringRankEncoder[piece];
    if (direct !== undefined) {
      tokens.push(direct);
      continue;
    }
    for (const token of mergePiece(tokenizer, piece))
      tokens.push(token);
  }
  return tokens;
}
function countTokensExactly(tokenizer, text) {
  return encodeTokensExactly(tokenizer, text).length;
}

// ../plugin/src/hooks/magic-context/read-session-formatting.ts
var MAX_COMMITS_PER_BLOCK = 5;
function hasMeaningfulUserText2(parts) {
  for (const part of parts) {
    if (part === null || typeof part !== "object")
      continue;
    const candidate = part;
    if (candidate.type !== "text" || typeof candidate.text !== "string")
      continue;
    if (candidate.ignored === true)
      continue;
    const cleaned = removeSystemReminders(candidate.text).replace(OMO_INTERNAL_INITIATOR_MARKER, "").trim();
    if (!cleaned)
      continue;
    if (isSystemDirective(cleaned))
      continue;
    return true;
  }
  return false;
}
function extractTexts2(parts) {
  const texts = [];
  for (const part of parts) {
    if (part === null || typeof part !== "object")
      continue;
    const p = part;
    if (p.type === "text" && typeof p.text === "string" && p.text.trim().length > 0) {
      texts.push(p.text.trim());
    }
  }
  return texts;
}
function extractToolResultBodyTokens2(parts) {
  let tokens = 0;
  for (const part of parts) {
    if (part === null || typeof part !== "object")
      continue;
    const p = part;
    if (p.type !== "tool")
      continue;
    const state = p.state;
    if (!state || typeof state !== "object")
      continue;
    const body = state.output ?? state.error;
    if (body === undefined)
      continue;
    const text = typeof body === "string" ? body : JSON.stringify(body);
    tokens += Math.ceil(text.length / 4);
  }
  return tokens;
}
function hasCompletedToolCall2(parts) {
  return parts.some((part) => {
    if (part === null || typeof part !== "object")
      return false;
    const p = part;
    if (p.type !== "tool" || typeof p.tool !== "string")
      return false;
    const state = p.state;
    return !!state && typeof state === "object" && state.status === "completed";
  });
}
function extractToolCallSummaries2(parts) {
  const summaries = [];
  for (const part of parts) {
    if (part === null || typeof part !== "object")
      continue;
    const p = part;
    if (p.type !== "tool" || typeof p.tool !== "string")
      continue;
    const state = p.state;
    if (!state || typeof state !== "object")
      continue;
    const input = state.input;
    const metadata = state.metadata;
    const description = input && typeof input.description === "string" && input.description || metadata && typeof metadata.description === "string" && metadata.description;
    const toolName = p.tool;
    const keyArg = extractKeyArg(toolName, input);
    if (description) {
      summaries.push(keyArg && keyArg !== description ? `TC: ${description} — ${keyArg}` : `TC: ${description}`);
      continue;
    }
    summaries.push(keyArg ? `TC: ${toolName}(${keyArg})` : `TC: ${toolName}`);
  }
  return summaries;
}
var COMMAND_ARG_MAX_CHARS = 200;
function extractKeyArg(_toolName, input) {
  if (!input)
    return null;
  if (typeof input.filePath === "string")
    return truncateArg(input.filePath);
  if (typeof input.path === "string")
    return truncateArg(input.path);
  if (typeof input.pattern === "string")
    return truncateArg(input.pattern);
  if (typeof input.query === "string")
    return truncateArg(input.query);
  if (typeof input.symbol === "string")
    return input.symbol;
  if (typeof input.module === "string")
    return input.module;
  if (typeof input.action === "string")
    return input.action;
  if (typeof input.command === "string") {
    return truncateArg(normalizeText2(input.command), COMMAND_ARG_MAX_CHARS);
  }
  return null;
}
function truncateArg(value, maxLen = 60) {
  if (value.length <= maxLen)
    return value;
  return `${value.slice(0, maxLen)}…`;
}
var TOKENIZER_PACKAGE_DIRS = [
  ["@cortexkit", "opencode-magic-context"],
  ["@cortexkit", "pi-magic-context"]
];
var tokenizer;
var tokenizerLoadAttempted = false;
var tokenizerSyncAttempted = false;
var tokenizerLoadPromise;
var tokenizerWarningSent = false;
var tokenizerEncodingPath;
var tokenizerImplementationPath;
var tokenizerExactIdentity;
var tokenizerSerializedTableBytes;
function tokenizerPackageRoots() {
  const cwd = process.cwd();
  const openCodeCache = join3(process.env.XDG_CACHE_HOME || join3(homedir2(), ".cache"), "opencode");
  const candidates = [];
  const probeRoot = (root) => {
    for (const packageDir of TOKENIZER_PACKAGE_DIRS) {
      candidates.push(join3(root, "node_modules", ...packageDir, "node_modules", "ai-tokenizer"));
    }
    candidates.push(join3(root, "node_modules", "ai-tokenizer"));
  };
  for (const root of [cwd, openCodeCache]) {
    probeRoot(root);
  }
  const pushAncestors = (startDir) => {
    let ancestor = startDir;
    while (true) {
      candidates.push(join3(ancestor, "node_modules", "ai-tokenizer"));
      const parent = dirname2(ancestor);
      if (parent === ancestor)
        break;
      ancestor = parent;
    }
  };
  pushAncestors(process.argv[1] ? dirname2(resolve2(process.argv[1])) : cwd);
  const ownDir = dirname2(fileURLToPath(new URL(import.meta.url)));
  pushAncestors(ownDir);
  probeRoot(join3(homedir2(), ".omp", "plugins"));
  return [...new Set(candidates)];
}
function packageImportTarget(value) {
  if (typeof value === "string")
    return value;
  if (!value || typeof value !== "object")
    return;
  const conditions = value;
  return packageImportTarget(conditions.import) ?? packageImportTarget(conditions.default);
}
function findTokenizerImportPaths() {
  for (const packageRoot of tokenizerPackageRoots()) {
    const packageJsonPath = join3(packageRoot, "package.json");
    if (!existsSync(packageJsonPath))
      continue;
    try {
      const packageJson = JSON.parse(readFileSync2(packageJsonPath, "utf8"));
      const tokenizerTarget = packageImportTarget(packageJson.exports?.["."]) ?? (typeof packageJson.module === "string" ? packageJson.module : undefined) ?? (typeof packageJson.main === "string" ? packageJson.main : undefined);
      const encodingTarget = packageImportTarget(packageJson.exports?.["./encoding/claude"]);
      if (!tokenizerTarget || !encodingTarget)
        continue;
      return {
        tokenizerPath: realpathSync2(join3(packageRoot, tokenizerTarget)),
        encodingPath: realpathSync2(join3(packageRoot, encodingTarget))
      };
    } catch {}
  }
  return;
}
function constructTokenizer(tokenizerModule, claudeEncoding) {
  const typedModule = tokenizerModule;
  const Tokenizer = typedModule.default ?? typedModule.Tokenizer;
  if (!Tokenizer) {
    throw new Error("ai-tokenizer does not expose a Tokenizer constructor");
  }
  return new Tokenizer(claudeEncoding);
}
function loadTokenizer() {
  const requireFromThisModule = createRequire(import.meta.url);
  const encodingSpecifier = "ai-tokenizer/encoding/" + "claude";
  tokenizerEncodingPath = requireFromThisModule.resolve(encodingSpecifier);
  tokenizerExactIdentity = undefined;
  tokenizerSerializedTableBytes = undefined;
  const active = constructTokenizer(requireFromThisModule("ai-" + "tokenizer"), requireFromThisModule(encodingSpecifier));
  try {
    tokenizerImplementationPath = requireFromThisModule.resolve("ai-" + "tokenizer");
  } catch {
    tokenizerImplementationPath = undefined;
  }
  return active;
}
async function loadTokenizerFromInstalledPackage() {
  const installedPaths = findTokenizerImportPaths();
  if (!installedPaths) {
    throw new Error("ai-tokenizer was not found under the project, runtime, or OpenCode cache node_modules roots");
  }
  const [tokenizerModule, claudeEncoding] = await Promise.all([
    import(pathToFileURL(installedPaths.tokenizerPath).href),
    import(pathToFileURL(installedPaths.encodingPath).href)
  ]);
  tokenizerEncodingPath = installedPaths.encodingPath;
  tokenizerImplementationPath = installedPaths.tokenizerPath;
  tokenizerExactIdentity = undefined;
  tokenizerSerializedTableBytes = undefined;
  return constructTokenizer(tokenizerModule, claudeEncoding);
}
function warnTokenizerFallback(error) {
  if (tokenizerWarningSent)
    return;
  tokenizerWarningSent = true;
  const reason = error instanceof Error ? error.message : String(error);
  log2("[magic-context] ai-tokenizer is unavailable; using approximate character-based token counts for this process. Token budgets, persisted per-message counts, and protected-tail/compartment boundaries may be less accurate until restart:", reason);
}
async function preloadTokenizer2() {
  if (tokenizer)
    return true;
  if (tokenizerLoadAttempted)
    return false;
  if (tokenizerLoadPromise)
    return tokenizerLoadPromise;
  tokenizerLoadPromise = (async () => {
    try {
      if (tokenizerSyncAttempted) {
        tokenizer = await loadTokenizerFromInstalledPackage();
      } else {
        try {
          tokenizer = loadTokenizer();
        } catch {
          tokenizer = await loadTokenizerFromInstalledPackage();
        }
      }
      tokenizerLoadAttempted = true;
      return true;
    } catch (error) {
      tokenizerLoadAttempted = true;
      warnTokenizerFallback(error);
      return false;
    } finally {
      tokenizerLoadPromise = undefined;
    }
  })();
  return tokenizerLoadPromise;
}
function getTokenizer() {
  if (tokenizer || tokenizerLoadAttempted)
    return tokenizer;
  if (tokenizerSyncAttempted)
    return;
  tokenizerSyncAttempted = true;
  try {
    tokenizer = loadTokenizer();
  } catch {}
  return tokenizer;
}
function estimateTokensHeuristically(text) {
  return Math.ceil(text.length / 3.5);
}
var TOKEN_ESTIMATOR_SAMPLE = 'Coverage check: const windows = chunk(text, 0x1f, 512); // ok? "naïve" café 日本語 <EOT> 3.14159 ->  done.';
var estimatorFingerprintTokenizer;
var estimatorFingerprint = "";
function getTokenEstimatorFingerprint2() {
  const activeTokenizer = getTokenizer();
  if (!activeTokenizer) {
    return `heuristic:${estimateTokensHeuristically(TOKEN_ESTIMATOR_SAMPLE)}`;
  }
  if (estimatorFingerprintTokenizer === activeTokenizer)
    return estimatorFingerprint;
  let fingerprint;
  try {
    fingerprint = `tokenizer:${activeTokenizer.encode(TOKEN_ESTIMATOR_SAMPLE, "all").length}`;
  } catch {
    fingerprint = "tokenizer:sample-unencodable";
  }
  estimatorFingerprintTokenizer = activeTokenizer;
  estimatorFingerprint = fingerprint;
  return fingerprint;
}
function hasTokenizerForFit2() {
  return getTokenizer() !== undefined;
}
function tokenCountUsesByteBound2(text) {
  return text.length > 1024 * 1024 || /[\p{L}\p{N}]{16385}/u.test(text);
}
function exactTokenizerIdentity() {
  if (tokenizerExactIdentity !== undefined)
    return tokenizerExactIdentity ?? undefined;
  tokenizerExactIdentity = null;
  if (!tokenizerImplementationPath || !tokenizerEncodingPath)
    return;
  try {
    const digest = nodeCrypto.createHash("sha256").update("magic-context-exact-claude-v1\x00");
    const pending = [tokenizerImplementationPath, tokenizerEncodingPath];
    const root = `${dirname2(realpathSync2(tokenizerImplementationPath))}${sep}`;
    const visited = new Set;
    let bytes = 0;
    while (pending.length) {
      const entry = pending.pop();
      if (!entry)
        continue;
      const path = realpathSync2(entry);
      if (visited.has(path))
        continue;
      if (!path.startsWith(root) || visited.size >= 32)
        return;
      visited.add(path);
      bytes += statSync(path).size;
      if (bytes > 16 * 1024 * 1024)
        return;
      const source = readFileSync2(path, "utf8");
      digest.update(`${source.length}:`).update(source);
      for (const match of source.matchAll(/(?:require\(|\bfrom\s+|\bimport\()\s*["'](\.\.?\/[^"']+)["']/g)) {
        if (match[1])
          pending.push(resolve2(dirname2(path), match[1]));
      }
    }
    tokenizerExactIdentity = digest.digest("hex");
    return tokenizerExactIdentity;
  } catch {
    return;
  }
}
function estimateTokens2(text, scope) {
  if (!text)
    return 0;
  const activeTokenizer = getTokenizer();
  if (!activeTokenizer)
    return estimateTokensHeuristically(text);
  try {
    return scope === "session" ? countWithTokenSidecar(text, exactTokenizerIdentity, () => countTokensExactly(activeTokenizer, text)) : countTokensExactly(activeTokenizer, text);
  } catch (error) {
    tokenizer = undefined;
    tokenizerLoadAttempted = true;
    warnTokenizerFallback(error);
    return estimateTokensHeuristically(text);
  }
}
var LITERAL_MEMO_KEY_UNITS = 64;
var isWellFormed = String.prototype.isWellFormed;
var memoKeyHashers = {
  bun: typeof Bun === "undefined" ? undefined : Bun.hash,
  once: nodeCrypto.hash
};
function compactTokenCountKey(text, hashers = memoKeyHashers) {
  if (text.length <= LITERAL_MEMO_KEY_UNITS)
    return text.startsWith("\x00") ? `\x00${text}` : text;
  const prefix = `\x00${text.length}:`;
  if (isWellFormed?.call(text)) {
    const { bun, once } = hashers;
    if (bun) {
      return `${prefix}${bun.xxHash3(text).toString(36)}:${bun.wyhash(text).toString(36)}`;
    }
    if (once)
      return `${prefix}${once("sha256", text, "base64url")}`;
  }
  return `${prefix}${nodeCrypto.createHash("sha256").update(text, "utf16le").digest("base64url")}`;
}
function createTokenCountMemo2(maxEntries, maxBytes, scope, compactKeys = false, currentTokenizer = getTokenizer) {
  const counts = new Map;
  let bytes = 0;
  const entryBytes = (key) => (compactKeys ? 96 : 0) + key.length * 2;
  return (text) => {
    const key = compactKeys ? compactTokenCountKey(text) : text;
    const cached = counts.get(key);
    if (cached && cached.tokenizer === currentTokenizer())
      return cached.tokens;
    const tokens = estimateTokens2(text, scope);
    const cost = entryBytes(key);
    if (cached) {
      bytes -= cost;
      counts.delete(key);
    }
    if (cost <= maxBytes) {
      while (counts.size >= maxEntries || bytes + cost > maxBytes) {
        const oldest = counts.keys().next().value;
        if (oldest === undefined)
          break;
        bytes -= entryBytes(oldest);
        counts.delete(oldest);
      }
      counts.set(key, { tokenizer: currentTokenizer(), tokens });
      bytes += cost;
    }
    return tokens;
  };
}
var estimateMemoizedSessionTokens2 = createTokenCountMemo2(500000, 128 * 1024 * 1024, "session", true);
var promptTokenCounts = new Map;
var promptTokenCountBytes = 0;
var PROMPT_TOKEN_COUNT_BYTES = 8 * 1024 * 1024;
function estimateFixedPromptTokens2(text) {
  const activeTokenizer = getTokenizer();
  const cached = promptTokenCounts.get(text);
  if (cached && cached.tokenizer === activeTokenizer) {
    promptTokenCounts.delete(text);
    promptTokenCounts.set(text, cached);
    return cached.tokens;
  }
  const tokens = estimateTokens2(text);
  if (cached) {
    promptTokenCountBytes -= text.length * 2;
    promptTokenCounts.delete(text);
  }
  if (text.length * 2 <= PROMPT_TOKEN_COUNT_BYTES) {
    while (promptTokenCounts.size >= 64 || promptTokenCountBytes + text.length * 2 > PROMPT_TOKEN_COUNT_BYTES) {
      const oldest = promptTokenCounts.keys().next().value;
      if (oldest === undefined)
        break;
      promptTokenCountBytes -= oldest.length * 2;
      promptTokenCounts.delete(oldest);
    }
    promptTokenCounts.set(text, { tokenizer: getTokenizer(), tokens });
    promptTokenCountBytes += text.length * 2;
  }
  return tokens;
}
function normalizeText2(text) {
  return text.replace(/\s+/g, " ").trim();
}
function compactRole2(role) {
  if (role === "assistant")
    return "A";
  if (role === "user")
    return "U";
  return role.slice(0, 1).toUpperCase() || "M";
}
function formatBlock2(block) {
  const range = block.startOrdinal === block.endOrdinal ? `[${block.startOrdinal}]` : `[${block.startOrdinal}-${block.endOrdinal}]`;
  const commitSuffix = block.commitHashes.length > 0 ? ` commits: ${block.commitHashes.join(", ")}` : "";
  return `${range} ${block.role}:${commitSuffix} ${block.parts.join(" / ")}`;
}
function extractCommitHashes2(textParts) {
  const hashes = new Set;
  for (const text of textParts) {
    for (const hash of commitHashMentions(text)) {
      hashes.add(hash);
      if (hashes.size === MAX_COMMITS_PER_BLOCK)
        return [...hashes];
    }
  }
  return [...hashes];
}
function mergeCommitHashes2(existing, next) {
  if (next.length === 0 || existing.length >= MAX_COMMITS_PER_BLOCK)
    return existing;
  const merged = [...existing];
  for (const hash of next) {
    if (merged.includes(hash))
      continue;
    merged.push(hash);
    if (merged.length >= MAX_COMMITS_PER_BLOCK)
      break;
  }
  return merged;
}

export { piHarnessKindFromExecutable, projectDirectoryKey, sameProjectDirectory, isOwnRpcServerRecord, isPidAlive, readProcessStartTime, readProcessProbeEvidence, classifyProcessKind, isPidIdentityPlausible, inspectLivePiProcesses, parseRpcPortFile, inspectProcessesAsync, inspectWindowsProcessesSync, LEGACY_IMPORT_TEMP_NAME, setStoragePrivatePermissionEnforcement, shouldEnforcePrivateStoragePermissions, ensureStorageDirectorySync, ensurePrivateStorageDirectorySync, writeStorageFileSync, writeStorageFileAtomicSync, syncStorageDirectorySync, writeStorageFileDurableAtomicSync, copyStorageTreeSync, writeStorageFileAsync, writeStorageFileHandleAsync, createStorageFileHandleAsync, tightenStorageTreeSync, withTokenCountSidecar, finishTokenCountSidecar, removeTokenCountSidecar, sweepTokenCountSidecars, textMentionsRecentCommit, OMO_INTERNAL_INITIATOR_MARKER, isSystemDirective, removeSystemReminders, removeNestedBlocks, hasMeaningfulUserText2, extractTexts2, extractToolResultBodyTokens2, hasCompletedToolCall2, extractToolCallSummaries2, preloadTokenizer2, getTokenEstimatorFingerprint2, hasTokenizerForFit2, tokenCountUsesByteBound2, estimateTokens2, createTokenCountMemo2, estimateMemoizedSessionTokens2, estimateFixedPromptTokens2, normalizeText2, compactRole2, formatBlock2, extractCommitHashes2, mergeCommitHashes2 };
