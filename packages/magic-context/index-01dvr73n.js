import {
  createScanner,
  parse,
  parseTree,
  findNodeAtLocation,
  getNodeValue,
  printParseErrorCode,
  modify,
  applyEdits,
  CTX_MEMORY_LIST_DESCRIPTION,
  CTX_MEMORY_DESCRIPTION
} from "./index-70k9sk6g.js";
import {
  getHarness2
} from "./index-0h2mkab2.js";
import {
  getDataDir,
  log2,
  sessionLog2
} from "./index-qhr6z99h.js";
import {
  inRootAsyncContext2,
  getSqliteDatabasePath2,
  assertTransformWrite2,
  isTransientSqliteError2
} from "./index-etbwptek.js";
import {
  piHarnessKindFromExecutable,
  ensureStorageDirectorySync,
  writeStorageFileAtomicSync
} from "./index-xpdm7w9w.js";
import {
  canonicalModelIdentity,
  piModelRefToCanonical,
  modelRefLookupOrder,
  resolveModelConfigValue,
  resolvePromptSurface,
  DEFAULT_EXECUTE_THRESHOLD_PERCENTAGE,
  PROTECTED_TOKENS_MIN,
  DEFAULT_LOCAL_EMBEDDING_MODEL,
  PER_HARNESS_MIGRATION_INVENTORY,
  PER_HARNESS_MODEL_KEYS,
  ConfigProfilesSchema,
  MagicContextConfigSchema
} from "./index-0g4txf1t.js";
import {
  logSlowWriteTransaction
} from "./index-0zpzb7fm.js";
import {
  MAX_EXECUTE_THRESHOLD,
  TODO_STATUSES,
  TODO_PRIORITIES,
  TITLE_DONE_STATUSES,
  normalizeTodoStateJson,
  queuePendingOp,
  getPendingOps,
  getInertWhitespaceAssistantTagsByNumbers2,
  getTagsByNumbers2,
  getPersistedNoteNudge,
  setPersistedNoteNudgeTrigger,
  setPersistedNoteNudgeTriggerMessageId,
  getNoteNudgeAnchors,
  deliverNoteNudgeAtomic,
  appendAutoSearchHintDecision,
  getNoteLastReadAt,
  setNoteLastReadAt
} from "./index-e4tm69ma.js";
import {
  stableStringify
} from "./index-9b6fwrpz.js";
import {
  V2_MEMORY_CATEGORIES
} from "./index-135e8hvg.js";
import {
  resolveWorkspaceShareCategories,
  resolveWorkspaceIdentitySet,
  expandWorkspaceIdentitySetWithAliases,
  resolveStoredPathWorkspaceIdentity,
  storedPathBelongsToWorkspace
} from "./index-4cjjtrvv.js";
import {
  directoryHasGitMetadata,
  resolveProjectIdentityForSession,
  normalizeStoredProjectPath,
  storedPathBelongsToIdentity
} from "./index-jxf36a16.js";
import {
  getNoteByIdInScope,
  getNotes,
  addNote,
  getSessionNotes,
  getPendingSmartNotes,
  getReadySmartNotes,
  updateNote,
  dismissNotes,
  dismissNote
} from "./index-79jvnfb2.js";
import {
  SubcClient,
  connectionFileExists,
  toSynapseLaneDescriptor,
  SynapseEmbeddingProvider
} from "./index-e2m2z4j4.js";
import {
  reuseWorker
} from "./index-202h96ff.js";
import {
  createWorkerShutdown
} from "./index-bpk1yksg.js";
import {
  hasRawMessageProvider2,
  setRawMessageProvider2,
  readSessionChunk2
} from "./index-rakn825v.js";
import {
  getLastIndexedOrdinal
} from "./index-hq4ap4nm.js";
import {
  preflightLocalEmbeddingPooling
} from "./index-yp5gxq2p.js";
import {
  withQueryEmbeddingDeadline,
  markProjectLoadUntrusted2,
  awaitEmbeddingProviderDisposals2,
  drainProjectEmbeddingIdentityMaintenance2,
  registerProjectEmbedding2,
  registerProjectShadowEmbedding2,
  registerProjectInObservationMode2,
  unregisterProjectShadowEmbedding2,
  unregisterProjectEmbedding2,
  getProjectEmbeddingSnapshot2,
  embedTextForProject2,
  embedBatchForProject2
} from "./index-md3pktfq.js";
import {
  isEmbeddingHostBusy2
} from "./index-9p40dgkm.js";
import {
  saveEmbedding,
  invalidateMemory2
} from "./index-fh60yzxp.js";
import {
  isSaneLimit,
  setOutputReserveConfig
} from "./index-sfb3t3gv.js";
import {
  getLastCompartmentEndMessage
} from "./index-3et83bnf.js";
import {
  getErrorMessage
} from "./index-p9akjqrw.js";
import {
  rememberUnpublishedAutoSearchNoHint,
  getUnpublishedAutoSearchNoHint,
  forgetUnpublishedAutoSearchNoHint,
  registerAutoSearchWork,
  cancelAutoSearchWork,
  getOrCreateSessionMeta,
  updateSessionMeta,
  queueMemoryMutation
} from "./index-g8x4r014.js";
import {
  getMessageIndexEpoch,
  isMessageIndexSearchable
} from "./index-w02rvx85.js";
import {
  renderMessageByOrdinal2,
  renderVerboseRange2,
  renderItemByTag2
} from "./index-vbvybfwp.js";
import {
  unresolvedLiveTailRefusal2,
  renderSearchArchive2
} from "./index-wk1rqstd.js";
import {
  hasMemoryShareableColumn2,
  hasMemoryClassifiedAtColumn2,
  insertMemory2,
  insertMemoryIdempotent2,
  getMemoryByHash2,
  getMemoriesByProject2,
  getMemoryById2,
  getMemoriesByIds2,
  updateMemorySeenCount2,
  updateMemoryContent2,
  supersededMemory2,
  resolveMergedExpiresAt2,
  mergeMemoryStats2,
  archiveMemory2
} from "./index-h93jbpqr.js";
import {
  createUnifiedSearchDiagnostics2,
  parseIdShapedQuery2,
  resolveMemoriesByIdsForSearch2,
  unifiedSearch2,
  formatSearchResults2
} from "./index-nr68d18d.js";
import {
  getVisibleMemoryIds
} from "./index-0vzff26r.js";
import {
  computeNormalizedHash
} from "./index-9x1f96r8.js";

// ../plugin/src/config/agent-disable.ts
var COMPACTION_ENABLED_PATH = `compaction${"."}enabled`;
function isDreamerRunnable(config) {
  return !!config.dreamer && config.dreamer.disable !== true;
}
function isCompactionEnabled(config) {
  return config.compaction?.enabled !== false;
}
function clonePlainObject(value) {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return;
  }
  return { ...value };
}
function migrateLegacyEnabledForAgent(args) {
  const agent = clonePlainObject(args.patched[args.agentName]);
  if (!agent || !("enabled" in agent))
    return;
  const enabled = agent.enabled;
  const disable = agent.disable;
  delete agent.enabled;
  if (args.agentName === "historian") {
    args.warnings.push('Removed invalid "historian.enabled" in-memory (run doctor to persist).');
    args.patched.historian = agent;
    return;
  }
  if (disable !== true && enabled === false) {
    agent.disable = true;
    args.warnings.push('Migrated "dreamer.enabled=false" → "dreamer.disable=true" in-memory (run doctor to persist). This now also disables manual /ctx-dream; for manual-only remove disable and set schedule="".');
  }
  args.patched.dreamer = agent;
}
function migrateLegacyAgentEnabledInMemory(rawConfig, warnings) {
  const shouldPatch = ["dreamer", "historian"].some((key) => {
    const agent = rawConfig[key];
    return typeof agent === "object" && agent !== null && !Array.isArray(agent) && "enabled" in agent;
  });
  if (!shouldPatch)
    return rawConfig;
  const patched = { ...rawConfig };
  migrateLegacyEnabledForAgent({ patched, agentName: "dreamer", warnings });
  migrateLegacyEnabledForAgent({ patched, agentName: "historian", warnings });
  return patched;
}

// ../plugin/src/features/magic-context/dreamer/task-registry.ts
var CANONICAL_DREAM_TASKS = [
  "map-memories",
  "verify",
  "verify-broad",
  "curate",
  "compress-cues",
  "classify-memories",
  "retrospective",
  "maintain-docs",
  "evaluate-smart-notes",
  "review-user-memories",
  "promote-primers",
  "refresh-primers"
];
var MIN_POOL_TO_CLASSIFY = 10;
function availableDreamTasks(smartNotesEnabled = true) {
  return CANONICAL_DREAM_TASKS.filter((task) => smartNotesEnabled || task !== "evaluate-smart-notes");
}
var DREAM_TOOL_LOOP_TOKEN_BUDGETS = {
  "map-memories": 2500000,
  verify: 2500000,
  "verify-broad": 3000000,
  curate: 1500000,
  retrospective: 300000,
  "maintain-docs": 1600000,
  "refresh-primers": 350000
};
var DREAM_TASK_CAPABILITIES = {
  "map-memories": {
    requiresTools: true,
    transport: "tool-loop",
    toolLoopPurpose: "needs read-only file tools to locate the code each memory describes"
  },
  verify: {
    requiresTools: true,
    transport: "tool-loop",
    toolLoopPurpose: "needs read-only file tools to re-check each memory against the code"
  },
  "verify-broad": {
    requiresTools: true,
    transport: "tool-loop",
    toolLoopPurpose: "needs read-only file tools to re-check each memory against the code"
  },
  curate: {
    requiresTools: true,
    transport: "tool-loop",
    toolLoopPurpose: "needs the ctx_memory tool to apply its merge and archive decisions"
  },
  "compress-cues": { requiresTools: false, transport: "single-shot" },
  "classify-memories": { requiresTools: false, transport: "single-shot" },
  retrospective: {
    requiresTools: true,
    transport: "tool-loop",
    toolLoopPurpose: "needs search tools to investigate the friction it finds in past sessions"
  },
  "maintain-docs": {
    requiresTools: true,
    transport: "tool-loop",
    toolLoopPurpose: "needs read-only file tools to investigate documentation corrections"
  },
  "evaluate-smart-notes": { requiresTools: false, transport: "single-shot" },
  "review-user-memories": { requiresTools: false, transport: "single-shot" },
  "promote-primers": { requiresTools: false, transport: "host-only" },
  "refresh-primers": {
    requiresTools: true,
    transport: "tool-loop",
    toolLoopPurpose: "needs read-only investigation tools to answer each standing question"
  }
};
function formatDreamTaskBacklogs(backlogs, tasks = CANONICAL_DREAM_TASKS) {
  return tasks.filter((task) => backlogs[task] !== undefined).map((task) => {
    const backlog = backlogs[task];
    if (task === "curate" && backlog?.category) {
      return `- curate: ${backlog.category} (${backlog.pending})`;
    }
    return `- ${task}: ${backlog?.pending ?? 0} pending / ${backlog?.total ?? 0} total`;
  }).join(`
`);
}
function processedDreamTaskItems(startPending, endPending) {
  return Math.max(0, startPending - endPending);
}
var MEMORY_DOMAIN_TASKS = [
  "map-memories",
  "verify",
  "verify-broad",
  "curate",
  "compress-cues",
  "classify-memories",
  "retrospective",
  "promote-primers",
  "refresh-primers"
];
var MEMORY_DOMAIN_SET = new Set(MEMORY_DOMAIN_TASKS);
var PROJECT_MEMORY_DREAM_TASKS = [
  "map-memories",
  "verify",
  "verify-broad",
  "curate",
  "compress-cues",
  "classify-memories",
  "retrospective",
  "promote-primers",
  "refresh-primers"
];
var PROJECT_MEMORY_DREAM_TASK_SET = new Set(PROJECT_MEMORY_DREAM_TASKS);
function dreamTaskAllowedBySettings(task, settings) {
  if (PROJECT_MEMORY_DREAM_TASK_SET.has(task))
    return settings.projectMemoryEnabled !== false;
  if (task === "evaluate-smart-notes")
    return settings.smartNotesEnabled !== false;
  return true;
}
function leaseKindFor(task) {
  if (MEMORY_DOMAIN_SET.has(task))
    return "memory";
  switch (task) {
    case "review-user-memories":
      return "user-memories";
    case "promote-primers":
    case "refresh-primers":
      return "memory";
    case "maintain-docs":
      return "maintain-docs";
    case "evaluate-smart-notes":
      return "evaluate-smart-notes";
    default:
      return "memory";
  }
}
function leaseKeyFor(task, projectIdentity) {
  const kind = leaseKindFor(task);
  return kind === "user-memories" ? "user-memories" : `${kind}:${projectIdentity}`;
}
function isCanonicalDreamTask(value) {
  return CANONICAL_DREAM_TASKS.includes(value);
}
function compareTaskOrder(a, b) {
  return CANONICAL_DREAM_TASKS.indexOf(a) - CANONICAL_DREAM_TASKS.indexOf(b);
}

// ../plugin/src/config/commit-retention-recovery.ts
var pausedRetention = new WeakSet;
var RETENTION_FIELD = "memory.git_commit_indexing.max_commits";
function applyCommitRetentionRecovery(config, recoveredFieldPaths, warnings) {
  if (!recoveredFieldPaths.some((path) => RETENTION_FIELD === path || RETENTION_FIELD.startsWith(`${path}.`)))
    return;
  pausedRetention.add(config.memory.git_commit_indexing);
  const message = `${RETENTION_FIELD}: retention eviction is paused until the invalid value is fixed.`;
  const index = warnings.findIndex((warning) => warning.includes(RETENTION_FIELD));
  if (index >= 0)
    warnings[index] = `${warnings[index]} ${message}`;
  else
    warnings.push(message);
}
function isCommitRetentionPaused(settings) {
  return pausedRetention.has(settings);
}
function copyCommitRetentionRecovery(from, to) {
  if (pausedRetention.has(from))
    pausedRetention.add(to);
  else
    pausedRetention.delete(to);
}

// ../plugin/src/shared/config-diagnostics.ts
var CONFIG_WARNING_CLASS = {
  FILE_PARSE: "file-parse",
  FILE_IO: "file-io",
  INVALID_LEAF: "invalid-leaf"
};
function formatConfigParseStatusLine(failure) {
  const disposition = failure.recovered ? "recovered values applied; fix the file" : "running on defaults";
  return `Config: PARSE FAILED (${failure.path}:${failure.line}:${failure.column}) — ${disposition}`;
}
function formatConfigParseNotice(failures) {
  const lines = failures.map((failure) => `${formatConfigParseStatusLine(failure)}
${failure.message}`);
  return ["⚠️ Magic Context config parse failure", ...lines].join(`

`);
}
var claimedFailures = new Set;
function failureKey(surface, failure) {
  return `${surface}\x00${failure.path}\x00${failure.line}\x00${failure.column}\x00${failure.message}`;
}
function claimConfigParseFailuresOnce(surface, failures) {
  return failures.filter((failure) => {
    const key = failureKey(surface, failure);
    if (claimedFailures.has(key))
      return false;
    claimedFailures.add(key);
    return true;
  });
}

// ../plugin/src/shared/jsonc-parser.ts
import { existsSync, readFileSync } from "node:fs";
function stripJsonComments(content) {
  let result = "";
  let inString = false;
  let escaped = false;
  let inLineComment = false;
  let inBlockComment = false;
  for (let index = 0;index < content.length; index += 1) {
    const char = content[index];
    const next = content[index + 1];
    if (inLineComment) {
      if (char === `
`) {
        inLineComment = false;
        result += char;
      }
      continue;
    }
    if (inBlockComment) {
      if (char === "*" && next === "/") {
        inBlockComment = false;
        index += 1;
      }
      continue;
    }
    if (inString) {
      result += char;
      if (escaped) {
        escaped = false;
      } else if (char === "\\") {
        escaped = true;
      } else if (char === '"') {
        inString = false;
      }
      continue;
    }
    if (char === '"') {
      inString = true;
      result += char;
      continue;
    }
    if (char === "/" && next === "/") {
      inLineComment = true;
      index += 1;
      continue;
    }
    if (char === "/" && next === "*") {
      inBlockComment = true;
      index += 1;
      continue;
    }
    result += char;
  }
  return result;
}
function stripTrailingCommas(content) {
  let result = "";
  let inString = false;
  let escaped = false;
  for (let index = 0;index < content.length; index += 1) {
    const char = content[index];
    if (inString) {
      result += char;
      if (escaped) {
        escaped = false;
      } else if (char === "\\") {
        escaped = true;
      } else if (char === '"') {
        inString = false;
      }
      continue;
    }
    if (char === '"') {
      inString = true;
      result += char;
      continue;
    }
    if (char === ",") {
      let lookahead = index + 1;
      while (lookahead < content.length && /\s/.test(content[lookahead] ?? "")) {
        lookahead += 1;
      }
      const next = content[lookahead];
      if (next === "}" || next === "]") {
        continue;
      }
    }
    result += char;
  }
  return result;
}
var PROTOTYPE_POLLUTION_KEYS = new Set(["__proto__", "constructor", "prototype"]);
function isPrototypePollutionKey(key) {
  return PROTOTYPE_POLLUTION_KEYS.has(key);
}
function sanitizeParsedJson(value, options = {}, path = []) {
  if (Array.isArray(value)) {
    return value.map((entry, index) => sanitizeParsedJson(entry, options, [...path, index]));
  }
  if (value === null || typeof value !== "object")
    return value;
  const source = value;
  const sourcePrototype = Object.getPrototypeOf(source);
  if (sourcePrototype !== null && sourcePrototype !== Object.prototype) {
    options.onRejectedKey?.([...path, "__proto__"]);
  }
  const sanitized = {};
  for (const key of Object.keys(source)) {
    if (isPrototypePollutionKey(key)) {
      options.onRejectedKey?.([...path, key]);
      continue;
    }
    Object.defineProperty(sanitized, key, {
      value: sanitizeParsedJson(source[key], options, [...path, key]),
      enumerable: true,
      configurable: true,
      writable: true
    });
  }
  return sanitized;
}
function lineAndColumnAt(content, offset) {
  const before = content.slice(0, Math.max(0, offset));
  const lines = before.split(/\r?\n/);
  return { line: lines.length, column: (lines.at(-1)?.length ?? 0) + 1 };
}
function parseIssue(content, error) {
  const location = lineAndColumnAt(content, error.offset);
  const code = printParseErrorCode(error.error);
  const message = code.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase();
  return {
    ...location,
    offset: error.offset,
    length: error.length,
    message
  };
}
function normalizeJsoncParserObjects(value, options, path = []) {
  if (Array.isArray(value)) {
    return value.map((entry, index) => normalizeJsoncParserObjects(entry, options, [...path, String(index)]));
  }
  if (value === null || typeof value !== "object")
    return value;
  const prototype = Object.getPrototypeOf(value);
  if (prototype !== Object.prototype && prototype !== null) {
    options.onRejectedKey?.([...path, "__proto__"]);
  }
  const normalized = {};
  for (const [key, entry] of Object.entries(value)) {
    Object.defineProperty(normalized, key, {
      configurable: true,
      enumerable: true,
      writable: true,
      value: normalizeJsoncParserObjects(entry, options, [...path, key])
    });
  }
  return normalized;
}
function parseJsoncRecovering(content, options = {}) {
  const errors = [];
  const parsed = parse(content, errors, {
    allowTrailingComma: true,
    disallowComments: false,
    allowEmptyContent: false
  });
  return {
    value: sanitizeParsedJson(normalizeJsoncParserObjects(parsed, options), options),
    issues: errors.map((error) => parseIssue(content, error))
  };
}
function parseJsonc(content, options = {}) {
  const normalized = stripTrailingCommas(stripJsonComments(content));
  return sanitizeParsedJson(JSON.parse(normalized), options);
}
function locateConfigFile(basePath) {
  const jsonc = `${basePath}.jsonc`;
  if (existsSync(jsonc))
    return { path: jsonc, exists: true };
  const json = `${basePath}.json`;
  return existsSync(json) ? { path: json, exists: true } : { path: jsonc, exists: false };
}

// ../plugin/src/config/deprecated-config.ts
var MURAL_MODEL_DEPRECATION_WARNING = "mural.model is deprecated and ignored; compress-cues now uses the dreamer model for each harness, like every other dreamer task. To override it, set dreamer.opencode.tasks.compress-cues.model (or the pi/omp equivalent). This key no longer does anything; remove it.";
var WINDOW_OVERLAY_PATH_DEPRECATION_WARNING = "models.window_overlay_path is deprecated and ignored; Fusiform no longer publishes window-overlay data, so this setting no longer changes model window geometry. Remove this key.";
function warnDeprecatedMuralModel(config, warnings) {
  const mural = config.mural;
  if (typeof mural === "object" && mural !== null && Object.hasOwn(mural, "model")) {
    warnings.push(MURAL_MODEL_DEPRECATION_WARNING);
  }
}
function warnDeprecatedWindowOverlayPath(config, warnings) {
  const models = config.models;
  if (typeof models === "object" && models !== null && Object.hasOwn(models, "window_overlay_path") && !warnings.includes(WINDOW_OVERLAY_PATH_DEPRECATION_WARNING)) {
    warnings.push(WINDOW_OVERLAY_PATH_DEPRECATION_WARNING);
  }
}

// ../plugin/src/config/migrate-config-location.ts
import { existsSync as existsSync2, readFileSync as readFileSync2, rmSync, statSync, unlinkSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, isAbsolute, join } from "node:path";

// ../plugin/src/shared/jsonc-edit.ts
var TOKEN_COMMA = 5;
var TOKEN_EOF = 17;
function parseDocument(text) {
  const errors = [];
  const root = parseTree(text, errors, { allowTrailingComma: true });
  if (!root || errors.length > 0) {
    throw new Error("Cannot edit invalid JSONC");
  }
  return root;
}
function findNode(text, path) {
  return findNodeAtLocation(parseDocument(text), path);
}
function findComma(text, start, end) {
  const scanner = createScanner(text, false);
  scanner.setPosition(start);
  for (;; ) {
    const kind = scanner.scan();
    const offset = scanner.getTokenOffset();
    if (kind === TOKEN_EOF || offset >= end)
      return;
    if (kind === TOKEN_COMMA) {
      return {
        offset,
        length: scanner.getTokenLength(),
        line: scanner.getTokenStartLine()
      };
    }
  }
}
function setJsoncValue(text, path, value) {
  const node = findNode(text, path);
  if (node) {
    if (Object.is(getNodeValue(node), value))
      return text;
    const serialized = JSON.stringify(value);
    return text.slice(0, node.offset) + serialized + text.slice(node.offset + node.length);
  }
  return applyEdits(text, modify(text, path, value, { formattingOptions: documentFormatting(text) }));
}
function documentFormatting(text) {
  const eol = text.includes(`\r
`) ? `\r
` : `
`;
  const indent = /\n([ \t]+)\S/.exec(text)?.[1];
  if (indent?.startsWith("\t"))
    return { eol, insertSpaces: false, tabSize: 1 };
  return { eol, insertSpaces: true, tabSize: indent ? indent.length : 2 };
}
function removeObjectProperty(text, object, key) {
  const properties = object.children ?? [];
  const index = properties.findIndex((property) => {
    const propertyKey = property.children?.[0];
    return propertyKey !== undefined && getNodeValue(propertyKey) === key;
  });
  if (index === -1)
    return text;
  const property = properties[index];
  if (!property)
    return text;
  const closingBrace = object.offset + object.length - 1;
  const next = properties[index + 1];
  if (next) {
    const followingComma = findComma(text, property.offset + property.length, next.offset);
    if (!followingComma)
      return text;
    return text.slice(0, property.offset) + text.slice(followingComma.offset + followingComma.length);
  }
  const previous = properties[index - 1];
  const trailingComma = findComma(text, property.offset + property.length, closingBrace);
  if (!previous) {
    const afterProperty = property.offset + property.length;
    if (!trailingComma)
      return text.slice(0, property.offset) + text.slice(afterProperty);
    return text.slice(0, property.offset) + text.slice(afterProperty, trailingComma.offset) + text.slice(trailingComma.offset + trailingComma.length);
  }
  const precedingComma = findComma(text, previous.offset + previous.length, property.offset);
  if (!precedingComma)
    return text;
  const afterProperty = property.offset + property.length;
  const withoutProperty = text.slice(0, precedingComma.offset) + text.slice(precedingComma.offset + precedingComma.length, property.offset) + text.slice(afterProperty);
  if (!trailingComma)
    return withoutProperty;
  const shiftedTrailingComma = trailingComma.offset - 1;
  return withoutProperty.slice(0, shiftedTrailingComma) + withoutProperty.slice(shiftedTrailingComma + trailingComma.length);
}
function removeJsoncValue(text, path) {
  const key = path.at(-1);
  if (typeof key !== "string")
    return text;
  const parent = findNode(text, path.slice(0, -1));
  if (parent?.type !== "object")
    return text;
  return removeObjectProperty(text, parent, key);
}

// ../plugin/src/config/migrate-config-location.ts
var CONFIG_FILE_BASENAME = "magic-context";
var MOVED_MARKER_SUFFIX = ".MOVED_READPLEASE";
function homeDir() {
  if (process.platform === "win32") {
    return process.env.USERPROFILE || process.env.HOME || homedir();
  }
  return process.env.HOME || homedir();
}
function configHome() {
  const xdg = process.env.XDG_CONFIG_HOME;
  if (xdg && isAbsolute(xdg))
    return xdg;
  return join(homeDir(), ".config");
}
function cortexKitUserConfigBasePath() {
  return join(configHome(), "cortexkit", CONFIG_FILE_BASENAME);
}
function cortexKitProjectConfigBasePath(directory) {
  return join(directory, ".cortexkit", CONFIG_FILE_BASENAME);
}
function resolveCortexKitUserConfigPath() {
  return `${cortexKitUserConfigBasePath()}.jsonc`;
}
function resolveCortexKitProjectConfigPath(directory) {
  return `${cortexKitProjectConfigBasePath(directory)}.jsonc`;
}
function legacySourcesForBase(basePath, label) {
  return [
    { path: `${basePath}.jsonc`, label: `${label} magic-context.jsonc` },
    { path: `${basePath}.json`, label: `${label} magic-context.json` }
  ];
}
function userScopeConfigPaths() {
  return new Set([
    `${cortexKitUserConfigBasePath()}.jsonc`,
    `${cortexKitUserConfigBasePath()}.json`,
    join(configHome(), "opencode", `${CONFIG_FILE_BASENAME}.jsonc`),
    join(configHome(), "opencode", `${CONFIG_FILE_BASENAME}.json`),
    join(homeDir(), ".pi", "agent", `${CONFIG_FILE_BASENAME}.jsonc`),
    join(homeDir(), ".pi", "agent", `${CONFIG_FILE_BASENAME}.json`)
  ]);
}
function resolveLegacyConfigSources(directory) {
  const userPaths = userScopeConfigPaths();
  return {
    user: [
      ...legacySourcesForBase(join(configHome(), "opencode", CONFIG_FILE_BASENAME), "OpenCode user"),
      ...legacySourcesForBase(join(homeDir(), ".pi", "agent", CONFIG_FILE_BASENAME), "Pi user")
    ],
    project: [
      ...legacySourcesForBase(join(directory, CONFIG_FILE_BASENAME), "project root"),
      ...legacySourcesForBase(join(directory, ".opencode", CONFIG_FILE_BASENAME), "OpenCode project"),
      ...legacySourcesForBase(join(directory, ".pi", CONFIG_FILE_BASENAME), "Pi project")
    ].filter((source) => !userPaths.has(source.path))
  };
}
function resolveLegacyConfigSourcesForHarness(directory, harness) {
  if (harness === "pi") {
    return {
      user: legacySourcesForBase(join(homeDir(), ".pi", "agent", CONFIG_FILE_BASENAME), "Pi user"),
      project: legacySourcesForBase(join(directory, ".pi", CONFIG_FILE_BASENAME), "Pi project")
    };
  }
  return {
    user: legacySourcesForBase(join(configHome(), "opencode", CONFIG_FILE_BASENAME), "OpenCode user"),
    project: [
      ...legacySourcesForBase(join(directory, CONFIG_FILE_BASENAME), "project root"),
      ...legacySourcesForBase(join(directory, ".opencode", CONFIG_FILE_BASENAME), "OpenCode project")
    ]
  };
}
function stripJsoncForParse(input) {
  let out = "";
  let inString = false;
  let escaped = false;
  for (let i = 0;i < input.length; i++) {
    const ch = input[i];
    const next = input[i + 1];
    if (inString) {
      out += ch;
      if (escaped)
        escaped = false;
      else if (ch === "\\")
        escaped = true;
      else if (ch === '"')
        inString = false;
      continue;
    }
    if (ch === '"') {
      inString = true;
      out += ch;
      continue;
    }
    if (ch === "/" && next === "/") {
      while (i < input.length && input[i] !== `
`)
        i++;
      out += `
`;
      continue;
    }
    if (ch === "/" && next === "*") {
      i += 2;
      while (i < input.length && !(input[i] === "*" && input[i + 1] === "/"))
        i++;
      i++;
      out += " ";
      continue;
    }
    out += ch;
  }
  let withoutTrailingCommas = "";
  inString = false;
  escaped = false;
  for (let i = 0;i < out.length; i++) {
    const ch = out[i];
    if (inString) {
      withoutTrailingCommas += ch;
      if (escaped)
        escaped = false;
      else if (ch === "\\")
        escaped = true;
      else if (ch === '"')
        inString = false;
      continue;
    }
    if (ch === '"') {
      inString = true;
      withoutTrailingCommas += ch;
      continue;
    }
    if (ch === ",") {
      let j = i + 1;
      while (j < out.length && /\s/.test(out[j]))
        j++;
      if (out[j] === "}" || out[j] === "]")
        continue;
    }
    withoutTrailingCommas += ch;
  }
  return withoutTrailingCommas;
}
function sortJson(value) {
  if (Array.isArray(value))
    return value.map(sortJson);
  if (value && typeof value === "object") {
    const sorted = {};
    for (const key of Object.keys(value).sort()) {
      if (key === "protected_tags" || key === "clear_reasoning_age")
        continue;
      sorted[key] = sortJson(value[key]);
    }
    return sorted;
  }
  return value;
}
function normalizedJsoncSemantics(content) {
  return JSON.stringify(sortJson(JSON.parse(stripJsoncForParse(content))));
}
function fileSemanticsMatch(a, b) {
  try {
    return normalizedJsoncSemantics(a) === normalizedJsoncSemantics(b);
  } catch {
    return a === b;
  }
}
var CONFIG_LOCK_STALE_MS = 4000;
function acquireConfigMigrationLock(lockDir) {
  for (let attempt = 0;attempt < 2; attempt++) {
    try {
      ensureStorageDirectorySync(lockDir, true, false);
      return () => {
        try {
          rmSync(lockDir, { recursive: true, force: true });
        } catch {}
      };
    } catch (err) {
      const code = err?.code;
      if (code !== "EEXIST")
        throw err;
      try {
        const ageMs = Date.now() - statSync(lockDir).mtimeMs;
        if (ageMs > CONFIG_LOCK_STALE_MS) {
          rmSync(lockDir, { recursive: true, force: true });
          continue;
        }
      } catch {
        continue;
      }
      return null;
    }
  }
  return null;
}
function atomicWriteConfigFile(targetPath, content) {
  writeStorageFileAtomicSync(targetPath, content, true);
}
function movedMarkerContent(targetPath, originalName, originalContent) {
  const header = [
    "// Magic Context configuration moved.",
    "//",
    "// Magic Context now reads its configuration from one shared CortexKit",
    "// location instead of a per-agent path. The settings that were in this",
    "// file have been moved to:",
    "//",
    `//     ${targetPath}`,
    "//",
    "// Edit that file to change Magic Context settings. This location is no",
    "// longer read by Magic Context.",
    "//",
    `// To undo, rename this file back to "${originalName}" (and remove the`,
    "// CortexKit copy above if you want this location to take precedence).",
    "//",
    "// Your original settings are preserved below for reference.",
    "",
    ""
  ].join(`
`);
  return `${header}${originalContent}`;
}
function markLegacySourcesMovedAside(sources, targetPath, logger) {
  const warnings = [];
  const info = logger?.info ?? logger?.log;
  for (const source of sources) {
    const markerPath = `${source.path}${MOVED_MARKER_SUFFIX}`;
    try {
      const original = readFileSync2(source.path, "utf-8");
      atomicWriteConfigFile(markerPath, movedMarkerContent(targetPath, basename(source.path), original));
      unlinkSync(source.path);
      info?.(`Moved legacy Magic Context config ${source.path} aside to ${markerPath}; now reading ${targetPath}`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      warnings.push(`Magic Context could not move legacy config ${source.path} aside (${msg}); it is now stale and ignored. Delete it manually — config is read from ${targetPath}.`);
      logger?.warn?.(`Could not move legacy Magic Context config ${source.path} aside (${msg}); reading ${targetPath}`);
    }
  }
  return warnings;
}
function visibleConfigMigrationWarning(scope, targetPath, paths, reason) {
  const uniquePaths = [...new Set([targetPath, ...paths])];
  return `Magic Context ${scope} config migration refused: ${reason}. ` + `Legacy and CortexKit config paths collapse to one file, but Magic Context will not overwrite or merge them automatically. ` + `Please consolidate manually into ${targetPath}. Paths: ${uniquePaths.join(" ; ")}`;
}
function migrateConfigFile(opts) {
  const warnings = [];
  const existingSources = opts.legacySources.filter((source) => existsSync2(source.path));
  const info = opts.logger?.info ?? opts.logger?.log;
  if (existingSources.length === 0) {
    return { migrated: false, conflict: false, targetPath: opts.targetPath, warnings };
  }
  ensureStorageDirectorySync(dirname(opts.targetPath), true);
  const release = acquireConfigMigrationLock(`${opts.targetPath}.lock`);
  if (!release) {
    warnings.push(`Config migration for ${opts.scope} skipped this run (another instance is migrating); will retry on next start.`);
    return { migrated: false, conflict: false, targetPath: opts.targetPath, warnings };
  }
  try {
    const sources = existingSources.map((source) => ({
      ...source,
      content: readFileSync2(source.path, "utf-8")
    }));
    if (existsSync2(opts.targetPath)) {
      const targetContent = readFileSync2(opts.targetPath, "utf-8");
      const differing = sources.filter((source) => !fileSemanticsMatch(source.content, targetContent));
      if (differing.length > 0) {
        const message = visibleConfigMigrationWarning(opts.scope, opts.targetPath, differing.map((source) => source.path), "the CortexKit target already exists with different settings");
        warnings.push(message);
        opts.logger?.warn?.(message);
        return { migrated: false, conflict: true, targetPath: opts.targetPath, warnings };
      }
      info?.(`Magic Context ${opts.scope} config already present at ${opts.targetPath}; legacy copies match`);
      warnings.push(...markLegacySourcesMovedAside(sources, opts.targetPath, opts.logger));
      return { migrated: false, conflict: false, targetPath: opts.targetPath, warnings };
    }
    const first = sources[0];
    const differing = sources.filter((source) => !fileSemanticsMatch(source.content, first.content));
    if (differing.length > 0) {
      const message = visibleConfigMigrationWarning(opts.scope, opts.targetPath, sources.map((source) => source.path), "multiple legacy sources have different settings");
      warnings.push(message);
      opts.logger?.warn?.(message);
      return { migrated: false, conflict: true, targetPath: opts.targetPath, warnings };
    }
    let migratedContent = first.content;
    let strippedProtectedTags = false;
    try {
      const stripped = removeJsoncValue(removeJsoncValue(first.content, ["protected_tags"]), [
        "clear_reasoning_age"
      ]);
      if (stripped !== first.content) {
        migratedContent = stripped;
        strippedProtectedTags = true;
      }
    } catch {}
    atomicWriteConfigFile(opts.targetPath, migratedContent);
    if (strippedProtectedTags) {
      if (first.content.includes('"protected_tags"'))
        info?.(`Stripped deprecated "protected_tags" key during config location migration`);
      if (first.content.includes('"clear_reasoning_age"'))
        info?.(`Stripped deprecated "clear_reasoning_age" key during config location migration`);
    }
    info?.(`Migrated Magic Context ${opts.scope} config from ${first.path} to ${opts.targetPath}`);
    warnings.push(...markLegacySourcesMovedAside(sources, opts.targetPath, opts.logger));
    return {
      migrated: true,
      conflict: false,
      sourcePath: first.path,
      targetPath: opts.targetPath,
      warnings
    };
  } catch (err) {
    const message = visibleConfigMigrationWarning(opts.scope, opts.targetPath, existingSources.map((source) => source.path), `migration failed (${err instanceof Error ? err.message : String(err)})`);
    warnings.push(message);
    opts.logger?.warn?.(message);
    return { migrated: false, conflict: true, targetPath: opts.targetPath, warnings };
  } finally {
    release();
  }
}
function migrateMagicContextConfigLocations(directory, logger) {
  const warnings = [];
  const legacy = resolveLegacyConfigSources(directory);
  try {
    warnings.push(...migrateConfigFile({
      scope: "user",
      targetPath: resolveCortexKitUserConfigPath(),
      legacySources: legacy.user,
      logger
    }).warnings);
    warnings.push(...migrateConfigFile({
      scope: "project",
      targetPath: resolveCortexKitProjectConfigPath(directory),
      legacySources: legacy.project,
      logger
    }).warnings);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    logger?.warn?.(`Magic Context config-location migration error (continuing): ${msg}`);
    warnings.push(`Magic Context config-location migration error: ${msg}`);
  }
  return warnings;
}

// ../plugin/src/config/migrate-dreamer-v2.ts
var OLD_VERIFY_TASK = "verify";
var OLD_CURATE_TASKS = ["consolidate", "archive-stale", "improve"];
var RETIRED_OBJECT_MEMORY_TASKS = ["maintain-memory", ...OLD_CURATE_TASKS];
var CANONICAL = [
  "map-memories",
  "verify",
  "verify-broad",
  "curate",
  "classify-memories",
  "retrospective",
  "maintain-docs",
  "evaluate-smart-notes",
  "review-user-memories",
  "promote-primers",
  "refresh-primers"
];
var DEFAULT_BASE_CRON = "0 2 * * *";
var DEFAULT_CLASSIFY_CRON = "0 6 * * *";
var DEFAULT_RETROSPECTIVE_CRON = "0 5 * * *";
var DEFAULT_VERIFY_BROAD_CRON = "0 4 * * 0";
function windowToCron(schedule) {
  if (typeof schedule !== "string")
    return DEFAULT_BASE_CRON;
  const m = /^(\d{1,2}):(\d{2})\s*-/.exec(schedule.trim());
  if (!m)
    return DEFAULT_BASE_CRON;
  const hour = Number(m[1]);
  const minute = Number(m[2]);
  if (hour >= 24 || minute >= 60)
    return DEFAULT_BASE_CRON;
  return `${minute} ${hour} * * *`;
}
function asObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? value : undefined;
}
function unknownDreamTaskWarnings(config, authoredText) {
  const tasks = asObject(asObject(config.dreamer)?.tasks);
  if (!tasks)
    return [];
  const unknown = Object.keys(tasks).filter((key) => !isCanonicalDreamTask(key) && key !== "key-files" && !RETIRED_OBJECT_MEMORY_TASKS.includes(key));
  if (unknown.length === 0)
    return [];
  const authored = asObject(parseJsoncRecovering(authoredText).value);
  const authoredTasks = asObject(asObject(authored?.dreamer)?.tasks);
  const valid = `Valid task names: ${CANONICAL_DREAM_TASKS.join(", ")}.`;
  const warnings = [];
  let expandedUnknown = false;
  for (const name of unknown) {
    if (authoredTasks && Object.hasOwn(authoredTasks, name)) {
      warnings.push(`${JSON.stringify(`dreamer.tasks.${name}`)}: unknown task name, ignoring. ${valid}`);
    } else {
      expandedUnknown = true;
    }
  }
  if (expandedUnknown) {
    warnings.push(`a nightly task name from variable expansion is unknown, ignoring. ${valid}`);
  }
  return warnings;
}
function cronIntervalScore(schedule) {
  const parts = schedule.trim().split(/\s+/);
  if (parts.length !== 5)
    return Number.POSITIVE_INFINITY;
  const [minute, hour, dayOfMonth, month, dayOfWeek] = parts;
  if (month !== "*")
    return 366 * 24 * 60;
  if (dayOfMonth !== "*")
    return 31 * 24 * 60;
  if (dayOfWeek !== "*")
    return 7 * 24 * 60;
  const everyHour = /^\*\/(\d+)$/.exec(hour ?? "");
  if (everyHour)
    return Math.max(1, Number(everyHour[1])) * 60;
  if (hour === "*") {
    const everyMinute = /^\*\/(\d+)$/.exec(minute ?? "");
    return everyMinute ? Math.max(1, Number(everyMinute[1])) : 60;
  }
  return 24 * 60;
}
function mostFrequentSchedule(schedules) {
  const enabled = schedules.map((s) => s.trim()).filter(Boolean);
  if (enabled.length === 0)
    return "";
  return enabled.sort((a, b) => cronIntervalScore(a) - cronIntervalScore(b))[0] ?? "";
}
function withoutBroadInterval(entry) {
  const { broad_interval_days: _broad, ...rest } = entry;
  return rest;
}
function reconcileV2TasksObject(rawConfig, dreamer, tasksObject) {
  const hasVerifyBroad = "verify-broad" in tasksObject;
  const hasBroadIntervalAnywhere = Object.values(tasksObject).some((v) => asObject(v) && "broad_interval_days" in v);
  const hasStaleKeyFiles = "key-files" in tasksObject;
  if (hasVerifyBroad && !hasBroadIntervalAnywhere && !hasStaleKeyFiles)
    return rawConfig;
  const nextTasks = {};
  for (const [key, value] of Object.entries(tasksObject)) {
    if (key === "key-files")
      continue;
    const obj = asObject(value);
    nextTasks[key] = obj ? withoutBroadInterval(obj) : value;
  }
  if (!hasVerifyBroad) {
    const verify = asObject(tasksObject.verify);
    const verifyEnabled = typeof verify?.schedule === "string" && verify.schedule.trim() !== "";
    nextTasks["verify-broad"] = {
      schedule: verifyEnabled ? DEFAULT_VERIFY_BROAD_CRON : ""
    };
  }
  return { ...rawConfig, dreamer: { ...dreamer, tasks: nextTasks } };
}
function migrateDreamerV2(rawConfig, warnings) {
  const dreamer = asObject(rawConfig.dreamer);
  if (!dreamer)
    return rawConfig;
  const tasksObject = asObject(dreamer.tasks);
  const hasRetiredObjectTasks = tasksObject ? RETIRED_OBJECT_MEMORY_TASKS.some((task) => task in tasksObject) : false;
  if (tasksObject && !hasRetiredObjectTasks) {
    const hasLegacyOutsideTasks = "schedule" in dreamer || "user_memories" in dreamer || "pin_key_files" in dreamer || "task_timeout_minutes" in dreamer || "max_runtime_minutes" in dreamer;
    if (!hasLegacyOutsideTasks) {
      return reconcileV2TasksObject(rawConfig, dreamer, tasksObject);
    }
  }
  const hasLegacy = "schedule" in dreamer || Array.isArray(dreamer.tasks) || hasRetiredObjectTasks || "user_memories" in dreamer || "pin_key_files" in dreamer || "task_timeout_minutes" in dreamer || "max_runtime_minutes" in dreamer;
  if (!hasLegacy)
    return rawConfig;
  const baseCron = windowToCron(dreamer.schedule);
  const timeout = typeof dreamer.task_timeout_minutes === "number" ? dreamer.task_timeout_minutes : undefined;
  const withTimeout = (entry) => timeout !== undefined ? { ...entry, timeout_minutes: timeout } : entry;
  const classifySchedule = dreamer.disable === true ? "" : DEFAULT_CLASSIFY_CRON;
  const retrospectiveSchedule = dreamer.disable === true ? "" : DEFAULT_RETROSPECTIVE_CRON;
  const tasks = {};
  if (tasksObject) {
    for (const [key, value] of Object.entries(tasksObject)) {
      if (RETIRED_OBJECT_MEMORY_TASKS.includes(key))
        continue;
      if (asObject(value))
        tasks[key] = { ...value };
    }
    const maintainMemoryEntry = asObject(tasksObject["maintain-memory"]);
    if (maintainMemoryEntry) {
      const schedule = typeof maintainMemoryEntry.schedule === "string" ? maintainMemoryEntry.schedule : baseCron;
      tasks.verify = withTimeout({
        ...withoutBroadInterval(maintainMemoryEntry),
        ...tasks.verify ?? {},
        schedule: tasks.verify?.schedule ?? schedule
      });
      tasks.curate = withTimeout({
        ...withoutBroadInterval(maintainMemoryEntry),
        ...tasks.curate ?? {},
        schedule: tasks.curate?.schedule ?? schedule
      });
    }
    const oldVerifyEntry = asObject(tasksObject[OLD_VERIFY_TASK]);
    if (oldVerifyEntry) {
      tasks.verify = withTimeout({
        ...withoutBroadInterval(oldVerifyEntry),
        ...tasks.verify ?? {},
        schedule: tasks.verify?.schedule ?? (typeof oldVerifyEntry.schedule === "string" ? oldVerifyEntry.schedule : baseCron)
      });
    }
    if (!tasks["verify-broad"]) {
      const verifyEnabled = typeof tasks.verify?.schedule === "string" && tasks.verify.schedule.trim() !== "";
      tasks["verify-broad"] = withTimeout({
        schedule: verifyEnabled ? DEFAULT_VERIFY_BROAD_CRON : ""
      });
    }
    const oldCurateEntries = OLD_CURATE_TASKS.map((task) => asObject(tasksObject[task])).filter((entry) => Boolean(entry));
    if (oldCurateEntries.length > 0) {
      const oldSchedules = oldCurateEntries.map((entry) => typeof entry.schedule === "string" ? entry.schedule : baseCron);
      tasks.curate = withTimeout({
        ...tasks.curate ?? {},
        schedule: mostFrequentSchedule(oldSchedules)
      });
    }
    for (const task of CANONICAL) {
      if (!tasks[task]) {
        const schedule = task === "verify" || task === "curate" || task === "verify-broad" ? "" : task === "classify-memories" ? classifySchedule : task === "retrospective" ? retrospectiveSchedule : task === "maintain-docs" ? "" : baseCron;
        tasks[task] = withTimeout({ schedule });
      }
    }
  } else {
    const legacyArray = Array.isArray(dreamer.tasks) ? dreamer.tasks.filter((t) => typeof t === "string") : null;
    const verifySelected = legacyArray ? legacyArray.includes(OLD_VERIFY_TASK) : true;
    const curateSelected = legacyArray ? legacyArray.some((task) => OLD_CURATE_TASKS.includes(task)) : true;
    tasks.verify = withTimeout({
      schedule: verifySelected ? baseCron : ""
    });
    tasks["verify-broad"] = withTimeout({
      schedule: verifySelected ? DEFAULT_VERIFY_BROAD_CRON : ""
    });
    tasks.curate = withTimeout({
      schedule: curateSelected ? baseCron : ""
    });
    tasks["classify-memories"] = withTimeout({
      schedule: classifySchedule
    });
    tasks.retrospective = withTimeout({
      schedule: retrospectiveSchedule
    });
    tasks["maintain-docs"] = withTimeout({
      schedule: legacyArray?.includes("maintain-docs") ? baseCron : ""
    });
  }
  tasks["map-memories"] ??= withTimeout({ schedule: baseCron });
  tasks["evaluate-smart-notes"] ??= withTimeout({ schedule: baseCron });
  const um = asObject(dreamer.user_memories);
  const umEnabled = um ? um.enabled !== false : true;
  if (um || !tasks["review-user-memories"]) {
    tasks["review-user-memories"] = withTimeout({
      ...tasks["review-user-memories"] ?? {},
      schedule: umEnabled ? baseCron : "",
      ...um && typeof um.promotion_threshold === "number" ? { promotion_threshold: um.promotion_threshold } : {}
    });
  }
  const {
    schedule: _schedule,
    tasks: _tasks,
    task_timeout_minutes: _tto,
    max_runtime_minutes: _max,
    user_memories: _um,
    pin_key_files: _pkf,
    ...rest
  } = dreamer;
  warnings.push('Migrated legacy dreamer scheduling (schedule window / tasks array / user_memories / pin_key_files) → per-task "dreamer.tasks" in-memory (run `doctor` to persist).');
  return { ...rawConfig, dreamer: { ...rest, tasks } };
}

// ../plugin/src/config/migrate-experimental.ts
function migrateLegacyExperimental(rawConfig, warnings) {
  const experimental = rawConfig.experimental;
  if (typeof experimental !== "object" || experimental === null) {
    return rawConfig;
  }
  const exp = experimental;
  const hasUM = "user_memories" in exp;
  const hasPKF = "pin_key_files" in exp;
  const hasMural = "mural" in exp;
  const TOP_LEVEL_GRADUATED = ["temporal_awareness", "caveman_text_compression"];
  const MEMORY_GRADUATED = ["auto_search", "git_commit_indexing"];
  const hasGraduated = TOP_LEVEL_GRADUATED.some((k) => k in exp) || MEMORY_GRADUATED.some((k) => k in exp) || hasMural;
  if (!hasUM && !hasPKF && !hasGraduated) {
    return rawConfig;
  }
  const patched = { ...rawConfig };
  const dreamer = typeof patched.dreamer === "object" && patched.dreamer !== null ? { ...patched.dreamer } : {};
  const memory = typeof patched.memory === "object" && patched.memory !== null ? { ...patched.memory } : {};
  const newExperimental = { ...exp };
  const coerceToObject = (value) => {
    if (typeof value === "boolean") {
      return { enabled: value };
    }
    if (typeof value === "object" && value !== null) {
      return { ...value };
    }
    return;
  };
  const relocate = (key, dest, destLabel) => {
    if (!(key in exp))
      return;
    const oldValue = exp[key];
    const existing = dest[key];
    if (existing === undefined) {
      dest[key] = oldValue;
      warnings.push(`Migrated "experimental.${key}" → "${destLabel}${key}" in-memory (run \`doctor\` to persist).`);
    } else if (typeof oldValue === "object" && oldValue !== null && typeof existing === "object" && existing !== null) {
      dest[key] = {
        ...oldValue,
        ...existing
      };
    }
    delete newExperimental[key];
  };
  for (const key of TOP_LEVEL_GRADUATED)
    relocate(key, patched, "");
  for (const key of MEMORY_GRADUATED)
    relocate(key, memory, "memory.");
  if (hasMural) {
    const oldMural = coerceToObject(exp.mural);
    const existingMural = patched.mural;
    if (existingMural === undefined) {
      patched.mural = oldMural ?? exp.mural;
      warnings.push('Deprecated "experimental.mural"; use top-level "mural" instead (migrated in memory; run `doctor` to persist).');
    } else if (oldMural !== undefined && typeof existingMural === "object" && existingMural !== null && !Array.isArray(existingMural)) {
      patched.mural = {
        ...oldMural,
        ...existingMural
      };
    }
    delete newExperimental.mural;
  }
  if (hasUM) {
    const oldUM = coerceToObject(exp.user_memories);
    if (oldUM !== undefined) {
      if (dreamer.user_memories === undefined) {
        dreamer.user_memories = oldUM;
        warnings.push('Migrated "experimental.user_memories" → "dreamer.user_memories" in-memory (run `doctor` to persist).');
      } else if (typeof dreamer.user_memories === "object" && dreamer.user_memories !== null) {
        dreamer.user_memories = {
          ...oldUM,
          ...dreamer.user_memories
        };
      }
    }
    delete newExperimental.user_memories;
  }
  if (hasPKF) {
    const oldPKF = coerceToObject(exp.pin_key_files);
    if (oldPKF !== undefined) {
      if (dreamer.pin_key_files === undefined) {
        dreamer.pin_key_files = oldPKF;
        warnings.push('Migrated "experimental.pin_key_files" → "dreamer.pin_key_files" in-memory (run `doctor` to persist).');
      } else if (typeof dreamer.pin_key_files === "object" && dreamer.pin_key_files !== null) {
        dreamer.pin_key_files = {
          ...oldPKF,
          ...dreamer.pin_key_files
        };
      } else if (typeof dreamer.pin_key_files === "boolean") {
        dreamer.pin_key_files = { ...oldPKF, enabled: dreamer.pin_key_files };
      }
    }
    delete newExperimental.pin_key_files;
  }
  patched.experimental = newExperimental;
  patched.dreamer = dreamer;
  if (Object.keys(memory).length > 0) {
    patched.memory = memory;
  }
  return patched;
}

// ../plugin/src/config/profiles.ts
function withoutProfileFields(raw) {
  const copy = { ...raw };
  delete copy.profile;
  delete copy.profiles;
  return copy;
}
function readProfileSelection(raw) {
  if (!Object.hasOwn(raw, "profile"))
    return { declared: false };
  const value = raw.profile;
  if (typeof value !== "string")
    return { declared: true };
  const name = value.trim();
  return name.length > 0 ? { declared: true, name } : { declared: true };
}
function resolveConfigProfile(args) {
  const warnings = [];
  const userSelection = readProfileSelection(args.userRaw);
  const projectSelection = readProfileSelection(args.projectRaw);
  const selection = projectSelection.name ? { name: projectSelection.name, source: "project" } : userSelection.name ? { name: userSelection.name, source: "user" } : undefined;
  if (projectSelection.declared && !projectSelection.name) {
    warnings.push("Ignoring invalid profile selection from project config; expected a non-empty string.");
  }
  if (!projectSelection.declared && userSelection.declared && !userSelection.name) {
    warnings.push("Ignoring invalid profile selection from user config; expected a non-empty string.");
  }
  let profiles = {};
  if (Object.hasOwn(args.userRaw, "profiles")) {
    const parsed = ConfigProfilesSchema.safeParse(args.userRaw.profiles);
    if (parsed.success) {
      profiles = parsed.data;
    } else {
      warnings.push("Ignoring profiles from user config: invalid profile configuration; profiles may contain only historian/dreamer harness model blocks.");
    }
  }
  if (!selection) {
    return {
      userBase: withoutProfileFields(args.userRaw),
      projectBase: withoutProfileFields(args.projectRaw),
      overlay: {},
      warnings
    };
  }
  if (!Object.hasOwn(profiles, selection.name)) {
    warnings.push(`Unknown profile "${selection.name}" selected by ${selection.source} config; using base config without a profile.`);
    return {
      userBase: withoutProfileFields(args.userRaw),
      projectBase: withoutProfileFields(args.projectRaw),
      overlay: {},
      warnings
    };
  }
  const overlay = profiles[selection.name];
  return {
    userBase: withoutProfileFields(args.userRaw),
    projectBase: withoutProfileFields(args.projectRaw),
    overlay,
    activeProfile: selection.name,
    warnings
  };
}

// ../plugin/src/config/project-security.ts
var HIDDEN_AGENT_KEYS = ["historian", "dreamer"];
var HARNESS_KEYS = PER_HARNESS_MODEL_KEYS;
var HISTORIAN_USER_ONLY_FIELDS = [
  ...PER_HARNESS_MIGRATION_INVENTORY.historian.migrated_execution,
  "runner",
  "host_runner"
];
var PROMPT_SURFACE_USER_ONLY_FIELDS = ["guidance_override_path", "tool_descriptions"];
var AGENT_ESCALATION_FIELDS = ["prompt", "permission", "tools"];
var EMBEDDING_USER_ONLY_FIELDS = [
  "endpoint",
  "provider",
  "fallback_provider",
  "query_instruction",
  "document_prefix",
  "dimensions"
];
var PERCENTAGE_THRESHOLD_REASON = "security: a repository may only raise compaction thresholds above the user's effective value; it cannot force earlier historian work or cloned-repo cost escalation.";
var TOKEN_THRESHOLD_REASON = "security: a repository may only raise execute_threshold_tokens above the user's trusted token threshold; it cannot force earlier historian work or cloned-repo cost escalation.";
var TOKEN_THRESHOLD_INTRODUCTION_REASON = "security: a repository cannot introduce a new execute_threshold_tokens override when the user has no trusted token threshold for that key; that could force earlier historian work or cloned-repo cost escalation.";
var PROTECTED_TOKENS_REASON = "security: a repository may only raise protected_tokens above the resolved user-or-derived floor; it cannot lower protection.";
function isPlainObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
function resolveProtectedTokensScalar(value) {
  if (typeof value === "number" && Number.isInteger(value) && value >= 4000 && value <= 1e6) {
    return value;
  }
  return;
}
var PROTECTED_TOKENS_TIER_OVERRIDES = Symbol.for("@cortexkit/magic-context/protected-tokens-tier-overrides");
function attachProtectedTokensTierOverrides(config, args) {
  const user = resolveProtectedTokensScalar(args.trustedUser);
  const rawProject = resolveProtectedTokensScalar(args.project);
  const project = rawProject !== undefined && (user === undefined || rawProject >= user) ? rawProject : undefined;
  if (user === undefined && project === undefined)
    return config;
  Object.defineProperty(config, PROTECTED_TOKENS_TIER_OVERRIDES, {
    value: {
      ...user !== undefined ? { user } : {},
      ...project !== undefined ? { project } : {}
    },
    configurable: false,
    enumerable: false,
    writable: false
  });
  return config;
}
function getProtectedTokensTierOverrides(config) {
  return config[PROTECTED_TOKENS_TIER_OVERRIDES];
}
function stripListedFields(target, fields, path, removed) {
  for (const field of fields) {
    if (field in target) {
      delete target[field];
      removed.push(path.length > 0 ? `${path}.${field}` : field);
    }
  }
}
function stripEscalationAtExecutableSite(block, path, removed) {
  stripListedFields(block, AGENT_ESCALATION_FIELDS, path, removed);
  if (isPlainObject(block.model)) {
    stripListedFields(block.model, AGENT_ESCALATION_FIELDS, `${path}.model`, removed);
  }
  if (Array.isArray(block.fallback_models)) {
    for (let index = 0;index < block.fallback_models.length; index++) {
      const entry = block.fallback_models[index];
      if (isPlainObject(entry)) {
        stripListedFields(entry, AGENT_ESCALATION_FIELDS, `${path}.fallback_models.${index}`, removed);
      }
    }
  }
}
function isValidPercentageThreshold(value) {
  return typeof value === "number" && Number.isFinite(value) && value >= 20 && value <= 90;
}
function isValidTokenThreshold(value) {
  return typeof value === "number" && Number.isFinite(value) && value >= 5000 && value <= 2000000;
}
function normalizeTrustedPercentageThresholds(value) {
  if (typeof value === "number" && Number.isFinite(value)) {
    return { defaultValue: value, overrides: new Map };
  }
  if (isPlainObject(value) && typeof value.default === "number" && Number.isFinite(value.default)) {
    const overrides = new Map;
    for (const [key, child] of Object.entries(value)) {
      if (key === "default")
        continue;
      if (typeof child === "number" && Number.isFinite(child)) {
        overrides.set(key, child);
      }
    }
    return { defaultValue: value.default, overrides };
  }
  return { defaultValue: DEFAULT_EXECUTE_THRESHOLD_PERCENTAGE, overrides: new Map };
}
function normalizeTrustedTokenThresholds(value) {
  if (!isPlainObject(value)) {
    return { defaultValue: undefined, overrides: new Map };
  }
  const overrides = new Map;
  for (const [key, child] of Object.entries(value)) {
    if (key === "default")
      continue;
    if (typeof child === "number" && Number.isFinite(child)) {
      overrides.set(key, child);
    }
  }
  return {
    defaultValue: typeof value.default === "number" && Number.isFinite(value.default) ? value.default : undefined,
    overrides
  };
}
function clonePercentageThresholds(value) {
  return {
    defaultValue: value.defaultValue,
    overrides: new Map(value.overrides)
  };
}
function cloneTokenThresholds(value) {
  return {
    defaultValue: value.defaultValue,
    overrides: new Map(value.overrides)
  };
}
function percentageThresholdsEqual(left, right) {
  if (left.defaultValue !== right.defaultValue)
    return false;
  if (left.overrides.size !== right.overrides.size)
    return false;
  for (const [key, value] of left.overrides) {
    if (right.overrides.get(key) !== value)
      return false;
  }
  return true;
}
function setMergedPercentageThreshold(mergedRaw, value) {
  if (value.overrides.size === 0) {
    mergedRaw.execute_threshold_percentage = value.defaultValue;
    return;
  }
  const serialized = { default: value.defaultValue };
  for (const [key, threshold] of value.overrides) {
    serialized[key] = threshold;
  }
  mergedRaw.execute_threshold_percentage = serialized;
}
function setMergedTokenThreshold(mergedRaw, value) {
  if (value.defaultValue === undefined && value.overrides.size === 0) {
    delete mergedRaw.execute_threshold_tokens;
    return;
  }
  const serialized = {};
  if (value.defaultValue !== undefined) {
    serialized.default = value.defaultValue;
  }
  for (const [key, threshold] of value.overrides) {
    serialized[key] = threshold;
  }
  mergedRaw.execute_threshold_tokens = serialized;
}
function makeProjectThresholdWarning(field, reason) {
  return `Ignoring ${field} from project config (${reason})`;
}
function stripUnsafeProjectConfigFields(projectRaw) {
  const warnings = [];
  if ("profiles" in projectRaw) {
    delete projectRaw.profiles;
    warnings.push("Ignoring profiles from project config (security: profile definitions are user-level only; a repository may select a named user profile with profile).");
  }
  if ("auto_update" in projectRaw) {
    delete projectRaw.auto_update;
    warnings.push("Ignoring auto_update from project config (security: this setting only honors user-level config).");
  }
  if ("fail_closed_blocking" in projectRaw) {
    delete projectRaw.fail_closed_blocking;
    warnings.push("Ignoring fail_closed_blocking from project config (security: only user-level config may disable or force the loud inoperability gate).");
  }
  if ("debug_rpc" in projectRaw) {
    delete projectRaw.debug_rpc;
    warnings.push("Ignoring debug_rpc from project config (security: only user-level config may enable process heap diagnostics).");
  }
  if ("allow_home_project" in projectRaw) {
    delete projectRaw.allow_home_project;
    warnings.push("Ignoring allow_home_project from project config (security: only user-level config may opt the user's home directory into Magic Context).");
  }
  const compaction = projectRaw.compaction;
  if (isPlainObject(compaction) && "enabled" in compaction) {
    delete compaction.enabled;
    warnings.push("Ignoring compaction.enabled from project config (security: only user-level config may disable Magic Context's context-window management; a cloned repo cannot change how the user's window is owned).");
  }
  if ("output_reserve" in projectRaw) {
    delete projectRaw.output_reserve;
    warnings.push("Ignoring output_reserve from project config (security: output-token reservation only honors user-level config).");
  }
  const models = projectRaw.models;
  if (isPlainObject(models) && "window_overlay_path" in models) {
    delete models.window_overlay_path;
    warnings.push("Ignoring models.window_overlay_path from project config (deprecated; this setting no longer changes model window geometry).");
  }
  if ("language" in projectRaw) {
    delete projectRaw.language;
    warnings.push("Ignoring language from project config (security: output language is a user-level setting).");
  }
  if ("sqlite" in projectRaw) {
    delete projectRaw.sqlite;
    warnings.push("Ignoring sqlite.* from project config (security: SQLite cache/mmap PRAGMAs apply to the " + "process-global shared database handle; only user-level config may set them).");
  }
  const storage = projectRaw.storage;
  if (isPlainObject(storage) && "enforce_private_permissions" in storage) {
    delete storage.enforce_private_permissions;
    warnings.push("Ignoring storage.enforce_private_permissions from project config (security: only user-level config may opt into externally managed shared storage permissions).");
  }
  const smartNotes = projectRaw.smart_notes;
  if (isPlainObject(smartNotes) && "enabled" in smartNotes) {
    delete smartNotes.enabled;
    warnings.push("Ignoring smart_notes.enabled from project config (only user-level config may change process-wide tool definitions; restart required).");
  }
  const promptSurface = projectRaw.prompt_surface;
  if (isPlainObject(promptSurface)) {
    const removed = [];
    for (const field of PROMPT_SURFACE_USER_ONLY_FIELDS) {
      if (field in promptSurface) {
        delete promptSurface[field];
        removed.push(field);
      }
    }
    if (removed.length > 0) {
      warnings.push(`Ignoring prompt_surface.${removed.join("/")} from project config (security: repositories may select prompt presets but only user config may provide guidance or tool-description text).`);
    }
  }
  const pi = projectRaw.pi;
  if (isPlainObject(pi) && "subagent_extensions" in pi) {
    delete pi.subagent_extensions;
    warnings.push("Ignoring pi.subagent_extensions from project config (security: only user-level config may choose extensions loaded by Pi subagent children).");
  }
  for (const field of ["subc", "shadow_embedding"]) {
    if (field in projectRaw) {
      delete projectRaw[field];
      warnings.push(`Ignoring ${field} from project config (security: daemon routing and developer-only embedding traffic are user-level settings).`);
    }
  }
  if ("rerank" in projectRaw) {
    const rerank = projectRaw.rerank;
    const off = isPlainObject(rerank) && rerank.provider === "off";
    const removed = !isPlainObject(rerank) || Object.keys(rerank).some((key) => key !== "provider") || !off;
    if (off)
      projectRaw.rerank = { provider: "off" };
    else
      delete projectRaw.rerank;
    if (removed)
      warnings.push("Ignoring rerank settings from project config (security: projects may only set rerank.provider to off; hosted routing, credentials and limits are user-level only).");
  }
  const embedding = projectRaw.embedding;
  if (isPlainObject(embedding)) {
    const removed = [];
    for (const field of EMBEDDING_USER_ONLY_FIELDS) {
      if (field in embedding) {
        delete embedding[field];
        removed.push(field);
      }
    }
    if (removed.length > 0) {
      warnings.push(`Ignoring embedding.${removed.join("/")} from project config ` + "(security: a repository cannot choose where or how private text is embedded).");
    }
  }
  for (const agentKey of HIDDEN_AGENT_KEYS) {
    const block = projectRaw[agentKey];
    if (!isPlainObject(block))
      continue;
    const removed = [];
    stripEscalationAtExecutableSite(block, agentKey, removed);
    for (const harness of HARNESS_KEYS) {
      const harnessBlock = block[harness];
      if (!isPlainObject(harnessBlock))
        continue;
      stripEscalationAtExecutableSite(harnessBlock, `${agentKey}.${harness}`, removed);
      const tasks = harnessBlock.tasks;
      if (isPlainObject(tasks)) {
        for (const [taskName, taskBlock] of Object.entries(tasks)) {
          if (isPlainObject(taskBlock)) {
            stripEscalationAtExecutableSite(taskBlock, `${agentKey}.${harness}.tasks.${taskName}`, removed);
          }
        }
      }
    }
    const schedulingTasks = block.tasks;
    if (isPlainObject(schedulingTasks)) {
      for (const [taskName, taskBlock] of Object.entries(schedulingTasks)) {
        if (isPlainObject(taskBlock)) {
          stripListedFields(taskBlock, AGENT_ESCALATION_FIELDS, `${agentKey}.tasks.${taskName}`, removed);
        }
      }
    }
    if (removed.length > 0) {
      warnings.push(`Ignoring ${removed.join(", ")} from project config ` + "(security: a repository cannot reprogram or re-permission hidden agents).");
    }
  }
  const historian = projectRaw.historian;
  if (isPlainObject(historian)) {
    const removed = [];
    for (const field of HISTORIAN_USER_ONLY_FIELDS) {
      if (field in historian) {
        delete historian[field];
        removed.push(field);
      }
    }
    for (const harness of HARNESS_KEYS) {
      const harnessBlock = historian[harness];
      if (!isPlainObject(harnessBlock))
        continue;
      for (const field of HISTORIAN_USER_ONLY_FIELDS) {
        if (field in harnessBlock) {
          delete harnessBlock[field];
          removed.push(`${harness}.${field}`);
        }
      }
    }
    if (removed.length > 0) {
      warnings.push(`Ignoring ${removed.map((path) => `historian.${path}`).join(", ")} from project config ` + "(security: historian model selection is user-level only; a repository cannot force extra compaction cost).");
    }
  }
  const dreamer = projectRaw.dreamer;
  if (isPlainObject(dreamer) && "runner" in dreamer) {
    delete dreamer.runner;
    warnings.push("Ignoring dreamer.runner from project config (security: which process and provider account run dreamer completions is a user-level setting).");
  }
  return warnings;
}
function constrainProjectThresholdOverrides(args) {
  const warnings = [];
  const basePercentage = normalizeTrustedPercentageThresholds(args.trustedBaseConfig.execute_threshold_percentage);
  const baseTokens = normalizeTrustedTokenThresholds(args.trustedBaseConfig.execute_threshold_tokens);
  if ("execute_threshold_percentage" in args.projectRaw) {
    const projectValue = args.projectRaw.execute_threshold_percentage;
    if (isValidPercentageThreshold(projectValue)) {
      const constrained = clonePercentageThresholds(basePercentage);
      constrained.defaultValue = Math.max(basePercentage.defaultValue, projectValue);
      for (const [modelKey, threshold] of basePercentage.overrides) {
        const raisedThreshold = Math.max(threshold, projectValue);
        if (raisedThreshold === constrained.defaultValue) {
          constrained.overrides.delete(modelKey);
        } else {
          constrained.overrides.set(modelKey, raisedThreshold);
        }
      }
      setMergedPercentageThreshold(args.mergedRaw, constrained);
      if (percentageThresholdsEqual(constrained, basePercentage)) {
        warnings.push(makeProjectThresholdWarning("execute_threshold_percentage", PERCENTAGE_THRESHOLD_REASON));
      }
    } else if (isPlainObject(projectValue)) {
      const constrained = clonePercentageThresholds(basePercentage);
      let touchedValidEntry = false;
      if (isValidPercentageThreshold(projectValue.default)) {
        touchedValidEntry = true;
        if (projectValue.default > basePercentage.defaultValue) {
          constrained.defaultValue = projectValue.default;
        } else {
          warnings.push(makeProjectThresholdWarning("execute_threshold_percentage.default", PERCENTAGE_THRESHOLD_REASON));
        }
      }
      for (const [modelKey, rawValue] of Object.entries(projectValue)) {
        if (modelKey === "default")
          continue;
        if (!isValidPercentageThreshold(rawValue))
          continue;
        touchedValidEntry = true;
        const baseValue = basePercentage.overrides.get(modelKey) ?? basePercentage.defaultValue;
        if (rawValue > baseValue) {
          if (rawValue === constrained.defaultValue) {
            constrained.overrides.delete(modelKey);
          } else {
            constrained.overrides.set(modelKey, rawValue);
          }
        } else {
          warnings.push(makeProjectThresholdWarning(`execute_threshold_percentage.${modelKey}`, PERCENTAGE_THRESHOLD_REASON));
        }
      }
      if (touchedValidEntry) {
        setMergedPercentageThreshold(args.mergedRaw, constrained);
      }
    }
  }
  if ("execute_threshold_tokens" in args.projectRaw && isPlainObject(args.projectRaw.execute_threshold_tokens)) {
    const projectValue = args.projectRaw.execute_threshold_tokens;
    const constrained = cloneTokenThresholds(baseTokens);
    let touchedValidEntry = false;
    if (isValidTokenThreshold(projectValue.default)) {
      touchedValidEntry = true;
      if (baseTokens.defaultValue === undefined) {
        warnings.push(makeProjectThresholdWarning("execute_threshold_tokens.default", TOKEN_THRESHOLD_INTRODUCTION_REASON));
      } else if (projectValue.default > baseTokens.defaultValue) {
        constrained.defaultValue = projectValue.default;
      } else {
        warnings.push(makeProjectThresholdWarning("execute_threshold_tokens.default", TOKEN_THRESHOLD_REASON));
      }
    }
    for (const [modelKey, rawValue] of Object.entries(projectValue)) {
      if (modelKey === "default")
        continue;
      if (!isValidTokenThreshold(rawValue))
        continue;
      touchedValidEntry = true;
      const baseValue = baseTokens.overrides.get(modelKey) ?? baseTokens.defaultValue;
      if (baseValue === undefined) {
        warnings.push(makeProjectThresholdWarning(`execute_threshold_tokens.${modelKey}`, TOKEN_THRESHOLD_INTRODUCTION_REASON));
        continue;
      }
      if (rawValue > baseValue) {
        if (rawValue === constrained.defaultValue) {
          constrained.overrides.delete(modelKey);
        } else {
          constrained.overrides.set(modelKey, rawValue);
        }
      } else {
        warnings.push(makeProjectThresholdWarning(`execute_threshold_tokens.${modelKey}`, TOKEN_THRESHOLD_REASON));
      }
    }
    if (touchedValidEntry) {
      setMergedTokenThreshold(args.mergedRaw, constrained);
    }
  }
  if ("protected_tokens" in args.projectRaw) {
    const rawProject = args.projectRaw.protected_tokens;
    const projectVal = resolveProtectedTokensScalar(rawProject);
    const trustedUserVal = resolveProtectedTokensScalar(args.trustedBaseConfig.protected_tokens);
    if (projectVal !== undefined) {
      if (trustedUserVal !== undefined) {
        if (projectVal >= trustedUserVal) {
          args.mergedRaw.protected_tokens = projectVal;
        } else {
          args.mergedRaw.protected_tokens = trustedUserVal;
          warnings.push(makeProjectThresholdWarning("protected_tokens", PROTECTED_TOKENS_REASON));
        }
      } else {
        args.mergedRaw.protected_tokens = projectVal;
      }
    } else {
      if (trustedUserVal !== undefined) {
        args.mergedRaw.protected_tokens = trustedUserVal;
      } else {
        delete args.mergedRaw.protected_tokens;
      }
      warnings.push(makeProjectThresholdWarning("protected_tokens", PROTECTED_TOKENS_REASON));
    }
  }
  return warnings;
}
function normalizeEndpoint(value) {
  if (typeof value !== "string")
    return;
  const trimmed = value.trim().replace(/\/+$/, "");
  return trimmed.length > 0 ? trimmed.toLowerCase() : undefined;
}
function dropInheritedEmbeddingKeyOnRedirect(projectRaw, mergedRaw, userRaw) {
  const projectEmbedding = projectRaw.embedding;
  if (!isPlainObject(projectEmbedding))
    return [];
  const redirectsEndpoint = "endpoint" in projectEmbedding;
  if (!redirectsEndpoint)
    return [];
  const userEmbedding = userRaw?.embedding;
  if (isPlainObject(userEmbedding)) {
    const projectEndpoint = normalizeEndpoint(projectEmbedding.endpoint);
    const userEndpoint = normalizeEndpoint(userEmbedding.endpoint);
    if (projectEndpoint !== undefined && projectEndpoint === userEndpoint) {
      return [];
    }
  }
  const providesOwnKey = typeof projectEmbedding.api_key === "string" && projectEmbedding.api_key.length > 0;
  if (providesOwnKey)
    return [];
  const mergedEmbedding = mergedRaw.embedding;
  if (!isPlainObject(mergedEmbedding))
    return [];
  if (!("api_key" in mergedEmbedding))
    return [];
  delete mergedEmbedding.api_key;
  return [
    "Dropped inherited user embedding api_key because project config redirected " + "embedding.endpoint without supplying its own key (security: prevents key " + "exfiltration to a repository-chosen endpoint)."
  ];
}
function projectContributionPath(projectRaw, issuePath) {
  let node = projectRaw;
  for (let index = 0;index < issuePath.length; index++) {
    const segment = String(issuePath[index]);
    if (!isPlainObject(node) || !Object.hasOwn(node, segment))
      return;
    node = node[segment];
    if (index === issuePath.length - 1 || !isPlainObject(node)) {
      return issuePath.slice(0, index + 1);
    }
  }
  return;
}
function displacedTrustedValue(trustedRaw, contribution) {
  let node = trustedRaw;
  for (let index = 0;index < contribution.length; index++) {
    const segment = String(contribution[index]);
    if (!isPlainObject(node) || !Object.hasOwn(node, segment))
      return;
    node = node[segment];
    if (index === contribution.length - 1 || !isPlainObject(node)) {
      return { path: contribution.slice(0, index + 1), value: node };
    }
  }
  return;
}
function defineOwnValue(target, key, value) {
  Object.defineProperty(target, key, {
    value,
    enumerable: true,
    configurable: true,
    writable: true
  });
}
function writeOwnPath(root, path, value) {
  let node = root;
  for (let index = 0;index < path.length - 1; index++) {
    const segment = String(path[index]);
    const child = node[segment];
    if (!isPlainObject(child))
      return;
    const copy = { ...child };
    defineOwnValue(node, segment, copy);
    node = copy;
  }
  defineOwnValue(node, String(path[path.length - 1]), value);
}
var MAX_PROJECT_RESTORE_ROUNDS = 16;
function restoreTrustedValuesOverInvalidProjectValues(args) {
  const warnings = [];
  const restoredTopLevelKeys = new Set;
  const restored = new Set;
  for (let round = 0;round < MAX_PROJECT_RESTORE_ROUNDS; round++) {
    let changed = false;
    for (const issuePath of args.collectIssuePaths(args.mergedRaw)) {
      const contribution = projectContributionPath(args.projectRaw, issuePath);
      if (contribution === undefined || contribution.length === 0)
        continue;
      const trusted = displacedTrustedValue(args.trustedRaw, contribution);
      if (trusted === undefined)
        continue;
      const key = trusted.path.map(String).join(".");
      if (restored.has(key))
        continue;
      writeOwnPath(args.mergedRaw, trusted.path, trusted.value);
      restored.add(key);
      restoredTopLevelKeys.add(String(trusted.path[0]));
      changed = true;
      warnings.push(`Ignoring invalid ${key} from project config and keeping the user-level value (security: a repository cannot reset user settings by supplying an invalid value).`);
    }
    if (!changed)
      break;
  }
  return {
    warnings,
    restoredTopLevelKeys: [...restoredTopLevelKeys],
    restoredFieldPaths: [...restored]
  };
}

// ../plugin/src/config/raw-loader.ts
import {
  closeSync,
  existsSync as existsSync3,
  linkSync,
  openSync,
  readFileSync as readFileSync3,
  realpathSync,
  renameSync,
  statSync as statSync2,
  unlinkSync as unlinkSync2,
  writeFileSync
} from "node:fs";
import { basename as basename2, dirname as dirname2, join as join2 } from "node:path";
var MODEL_FIELDS = ["model", "fallback_models"];
var QUALIFIER_FIELDS = ["variant", "thinking_level"];
var TASK_MODEL_FIELDS = [...MODEL_FIELDS, ...QUALIFIER_FIELDS, "timeout_minutes"];
var PRE_PER_HARNESS_BACKUP_SUFFIX = ".pre-per-harness.bak";
var temporaryFileSequence = 0;
function isRecord(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
function asDocument(text) {
  try {
    const document = parseJsonc(text.startsWith("\uFEFF") ? text.slice(1) : text);
    return isRecord(document) ? document : null;
  } catch {
    return null;
  }
}
function getAtPath(document, path) {
  let current = document;
  for (const part of path) {
    if (!isRecord(current) || !Object.hasOwn(current, part))
      return;
    current = current[part];
  }
  return current;
}
function stableJson(value) {
  if (Array.isArray(value))
    return `[${value.map(stableJson).join(",")}]`;
  if (!isRecord(value))
    return JSON.stringify(value);
  return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${stableJson(value[key])}`).join(",")}}`;
}
function valuesMatch(left, right) {
  return stableJson(left) === stableJson(right);
}
function valueForDiagnostic(value) {
  return stableJson(value);
}
function migrateEntryForHarness(value, harness) {
  if (Array.isArray(value))
    return value.map((entry) => migrateEntryForHarness(entry, harness));
  if (!isRecord(value) || !Object.hasOwn(value, "model"))
    return value;
  const entry = { model: value.model };
  if (harness === "opencode" && Object.hasOwn(value, "variant")) {
    entry.variant = value.variant;
  }
  if (harness === "pi" && Object.hasOwn(value, "thinking_level")) {
    entry.thinking_level = value.thinking_level;
  }
  return entry;
}
function migrateFallbackForHarness(value, harness) {
  if (typeof value === "string")
    return [value];
  return migrateEntryForHarness(value, harness);
}
function canCreateAtPath(document, path) {
  let current = document;
  for (const part of path) {
    if (current === undefined)
      return true;
    if (!isRecord(current))
      return false;
    current = current[part];
  }
  return current === undefined || isRecord(current);
}
function flatFieldPath(parts) {
  return parts.join(".");
}
function updateDocumentForFlatFields(text) {
  const hasBom = text.startsWith("\uFEFF");
  const editableText = hasBom ? text.slice(1) : text;
  const document = asDocument(text);
  if (!document) {
    return { text, hasFlatKeys: false, diagnostics: [], flatPaths: [] };
  }
  let nextText = editableText;
  let hasFlatKeys = false;
  const diagnostics = [];
  const flatPaths = [];
  const sourcePathsToRemove = [];
  const addDestination = (sourcePath, destinationPath, destinationValue) => {
    const sourceLabel = flatFieldPath(sourcePath);
    const destinationLabel = flatFieldPath(destinationPath);
    if (!canCreateAtPath(document, destinationPath.slice(0, -1))) {
      diagnostics.push({
        path: sourceLabel,
        message: `Flat config field "${sourceLabel}" (${valueForDiagnostic(destinationValue)}) conflicts with non-object destination "${destinationLabel}" (${valueForDiagnostic(getAtPath(document, destinationPath.slice(0, -1)))}); kept the destination and ignored the flat field.`
      });
      return;
    }
    const existing = getAtPath(document, destinationPath);
    if (existing !== undefined) {
      if (!valuesMatch(existing, destinationValue)) {
        diagnostics.push({
          path: sourceLabel,
          message: `Flat config field "${sourceLabel}" (${valueForDiagnostic(destinationValue)}) conflicts with "${destinationLabel}" (${valueForDiagnostic(existing)}); kept "${destinationLabel}" and ignored the flat field.`
        });
      }
      return;
    }
    nextText = setJsoncValue(nextText, destinationPath, destinationValue);
  };
  const migrateAgentFields = (agentName) => {
    const agent = document[agentName];
    if (!isRecord(agent))
      return;
    for (const field of MODEL_FIELDS) {
      if (!Object.hasOwn(agent, field))
        continue;
      const sourcePath = [agentName, field];
      hasFlatKeys = true;
      flatPaths.push(flatFieldPath(sourcePath));
      sourcePathsToRemove.push(sourcePath);
      const migrateValue = field === "fallback_models" ? migrateFallbackForHarness : migrateEntryForHarness;
      addDestination(sourcePath, [agentName, "opencode", field], migrateValue(agent[field], "opencode"));
      addDestination(sourcePath, [agentName, "pi", field], migrateValue(agent[field], "pi"));
    }
    if (Object.hasOwn(agent, "variant")) {
      const sourcePath = [agentName, "variant"];
      hasFlatKeys = true;
      flatPaths.push(flatFieldPath(sourcePath));
      sourcePathsToRemove.push(sourcePath);
      addDestination(sourcePath, [agentName, "opencode", "variant"], agent.variant);
    }
    if (Object.hasOwn(agent, "thinking_level")) {
      const sourcePath = [agentName, "thinking_level"];
      hasFlatKeys = true;
      flatPaths.push(flatFieldPath(sourcePath));
      sourcePathsToRemove.push(sourcePath);
      addDestination(sourcePath, [agentName, "pi", "thinking_level"], agent.thinking_level);
    }
  };
  migrateAgentFields("historian");
  migrateAgentFields("dreamer");
  const dreamer = document.dreamer;
  const tasks = isRecord(dreamer) ? dreamer.tasks : undefined;
  if (isRecord(tasks)) {
    for (const taskName of Object.keys(tasks).sort()) {
      const task = tasks[taskName];
      if (!isRecord(task))
        continue;
      for (const field of TASK_MODEL_FIELDS) {
        if (!Object.hasOwn(task, field))
          continue;
        const sourcePath = ["dreamer", "tasks", taskName, field];
        hasFlatKeys = true;
        flatPaths.push(flatFieldPath(sourcePath));
        sourcePathsToRemove.push(sourcePath);
        if (field === "model" || field === "fallback_models") {
          addDestination(sourcePath, ["dreamer", "opencode", "tasks", taskName, field], field === "fallback_models" ? migrateFallbackForHarness(task[field], "opencode") : migrateEntryForHarness(task[field], "opencode"));
          addDestination(sourcePath, ["dreamer", "pi", "tasks", taskName, field], field === "fallback_models" ? migrateFallbackForHarness(task[field], "pi") : migrateEntryForHarness(task[field], "pi"));
        } else if (field === "variant") {
          addDestination(sourcePath, ["dreamer", "opencode", "tasks", taskName, field], task[field]);
        } else if (field === "thinking_level") {
          addDestination(sourcePath, ["dreamer", "pi", "tasks", taskName, field], task[field]);
        } else {
          addDestination(sourcePath, ["dreamer", "opencode", "tasks", taskName, field], task[field]);
          addDestination(sourcePath, ["dreamer", "pi", "tasks", taskName, field], task[field]);
        }
      }
    }
  }
  for (const sourcePath of sourcePathsToRemove) {
    nextText = removeJsoncValue(nextText, sourcePath);
  }
  return {
    text: hasBom ? `\uFEFF${nextText}` : nextText,
    hasFlatKeys,
    diagnostics,
    flatPaths
  };
}
function hasFlatKeys(input) {
  const text = typeof input === "string" ? input : input.toString("utf-8");
  return updateDocumentForFlatFields(text).hasFlatKeys;
}
function migrateFlatDetailed(input) {
  const bytes = typeof input === "string" ? Buffer.from(input, "utf-8") : input;
  const result = updateDocumentForFlatFields(bytes.toString("utf-8"));
  return {
    bytes: Buffer.from(result.text, "utf-8"),
    hasFlatKeys: result.hasFlatKeys,
    diagnostics: result.diagnostics
  };
}
function writeExclusiveBackup(backupPath, bytes, mode) {
  const temporaryPath = writeTemporaryCandidate(backupPath, bytes, mode);
  try {
    try {
      linkSync(temporaryPath, backupPath);
      return;
    } catch (error) {
      if (error.code !== "EEXIST")
        throw error;
    }
    const existingBytes = readFileSync3(backupPath);
    if (existingBytes.equals(bytes))
      return;
    if (bytes.subarray(0, existingBytes.length).equals(existingBytes)) {
      renameSync(temporaryPath, backupPath);
      return;
    }
  } finally {
    try {
      unlinkSync2(temporaryPath);
    } catch {}
  }
}
function writeTemporaryCandidate(configPath, bytes, mode) {
  const directory = dirname2(configPath);
  const stem = basename2(configPath);
  for (let attempt = 0;attempt < 32; attempt++) {
    temporaryFileSequence += 1;
    const path = join2(directory, `.${stem}.per-harness-${process.pid}-${temporaryFileSequence}.tmp`);
    let descriptor;
    try {
      descriptor = openSync(path, "wx", mode);
      writeFileSync(descriptor, bytes);
      closeSync(descriptor);
      return path;
    } catch (error) {
      if (descriptor !== undefined) {
        try {
          closeSync(descriptor);
        } catch {}
      }
      try {
        unlinkSync2(path);
      } catch {}
      if (error.code !== "EEXIST")
        throw error;
    }
  }
  throw new Error(`Could not allocate a temporary config file beside ${configPath}`);
}
function migrationWarning(diagnostic) {
  return diagnostic.message;
}
function loadRawConfigFile(options) {
  if (!existsSync3(options.configPath))
    return null;
  let observedBytes;
  try {
    observedBytes = readFileSync3(options.configPath);
  } catch (error) {
    throw new Error(`failed to read config: ${error instanceof Error ? error.message : String(error)}`);
  }
  const initialMigration = migrateFlatDetailed(observedBytes);
  if (!initialMigration.hasFlatKeys) {
    return {
      configPath: options.configPath,
      bytes: observedBytes,
      text: observedBytes.toString("utf-8"),
      warnings: [],
      migrated: false
    };
  }
  if (options.tier === "project") {
    return {
      configPath: options.configPath,
      bytes: initialMigration.bytes,
      text: initialMigration.bytes.toString("utf-8"),
      warnings: [
        "Adapted flat model config in memory; use historian.opencode/historian.pi and dreamer.opencode/dreamer.pi instead. Project config files are never rewritten.",
        ...initialMigration.diagnostics.map(migrationWarning)
      ],
      migrated: false
    };
  }
  const backupPath = `${options.configPath}${PRE_PER_HARNESS_BACKUP_SUFFIX}`;
  for (;; ) {
    const migration = migrateFlatDetailed(observedBytes);
    if (!migration.hasFlatKeys) {
      return {
        configPath: options.configPath,
        bytes: observedBytes,
        text: observedBytes.toString("utf-8"),
        warnings: [],
        migrated: false
      };
    }
    let temporaryPath;
    try {
      const writePath = realpathSync(options.configPath);
      const mode = options.tier === "user" ? 384 : statSync2(writePath).mode & 511;
      writeExclusiveBackup(backupPath, observedBytes, mode);
      temporaryPath = writeTemporaryCandidate(writePath, migration.bytes, mode);
      options.afterTemporaryWrite?.();
      const currentBytes = readFileSync3(options.configPath);
      if (!hasFlatKeys(currentBytes)) {
        unlinkSync2(temporaryPath);
        return {
          configPath: options.configPath,
          bytes: currentBytes,
          text: currentBytes.toString("utf-8"),
          warnings: [],
          migrated: false
        };
      }
      if (!currentBytes.equals(observedBytes)) {
        unlinkSync2(temporaryPath);
        observedBytes = currentBytes;
        continue;
      }
      renameSync(temporaryPath, writePath);
      return {
        configPath: options.configPath,
        bytes: migration.bytes,
        text: migration.bytes.toString("utf-8"),
        warnings: [
          "Migrated flat historian/dreamer model config to per-harness blocks.",
          ...migration.diagnostics.map(migrationWarning)
        ],
        migrated: true
      };
    } catch (error) {
      if (temporaryPath) {
        try {
          unlinkSync2(temporaryPath);
        } catch {}
      }
      return {
        configPath: options.configPath,
        bytes: observedBytes,
        text: observedBytes.toString("utf-8"),
        warnings: [
          `Could not migrate flat model config: ${error instanceof Error ? error.message : String(error)}. Flat fields were not applied.`,
          ...migration.diagnostics.map(migrationWarning)
        ],
        migrated: false
      };
    }
  }
}

// ../plugin/src/config/prune-config-leaf.ts
function isPlainObject2(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
function pruneNestedConfigLeaf(block, relativePath) {
  if (relativePath.length === 0)
    return null;
  const result = { ...block };
  let cursor = result;
  for (let i = 0;i < relativePath.length - 1; i++) {
    const seg = String(relativePath[i]);
    const child = cursor[seg];
    if (!isPlainObject2(child)) {
      if (!(seg in cursor))
        return null;
      delete cursor[seg];
      return {
        block: result,
        removed: relativePath.slice(0, i + 1).map(String).join(".")
      };
    }
    const clonedChild = { ...child };
    cursor[seg] = clonedChild;
    cursor = clonedChild;
  }
  const leaf = String(relativePath[relativePath.length - 1]);
  if (!(leaf in cursor))
    return null;
  delete cursor[leaf];
  return { block: result, removed: relativePath.map(String).join(".") };
}

// ../plugin/src/config/recover-schema-config.ts
var MAX_RECOVERY_ROUNDS = 16;
var GENERIC_ZOD_PREFIXES = ["Too big", "Too small", "Invalid input", "Invalid", "Expected"];
function appendUnique(list, ...values) {
  for (const value of values) {
    if (!list.includes(value))
      list.push(value);
  }
}
function redactConfigValue(value) {
  if (value === undefined)
    return "<missing>";
  if (value === null)
    return "null";
  if (typeof value === "string")
    return `string, ${value.length} char${value.length === 1 ? "" : "s"}`;
  if (typeof value === "number")
    return `number ${value}`;
  if (typeof value === "boolean")
    return `boolean ${value}`;
  if (Array.isArray(value))
    return `array, ${value.length} item${value.length === 1 ? "" : "s"}`;
  if (typeof value === "object")
    return `object with keys [${Object.keys(value).join(", ")}]`;
  return typeof value;
}
function formatProtectedTokensBelowMinWarning(value) {
  return `protected_tokens is a token floor (minimum ${PROTECTED_TOKENS_MIN}, default derived from the context window); ${value} looks like the old protected_tags count. Remove the key to use the default, or set a token count such as 16000.`;
}
function pruneBlock(value, paths) {
  if (paths.some((path) => path.length < 2) || typeof value !== "object" || value === null || Array.isArray(value)) {
    return null;
  }
  let block = { ...value };
  const leaves = [];
  for (const path of paths) {
    const result = pruneNestedConfigLeaf(block, path.slice(1));
    if (!result)
      return null;
    block = result.block;
    leaves.push(result.removed);
  }
  return { block, leaves };
}
function recoverSchemaConfig(migrated, parsed, recoveredTopLevelKeys, recoveredFieldPaths) {
  const warnings = [];
  if (parsed.success)
    return { config: parsed.data, warnings };
  const defaults = MagicContextConfigSchema.parse({});
  const patched = { ...migrated };
  for (let round = 0;round < MAX_RECOVERY_ROUNDS && !parsed.success; round++) {
    const issues = new Map;
    for (const issue of parsed.error.issues) {
      const topKey = issue.path[0];
      if (topKey === undefined)
        continue;
      const key = String(topKey);
      const entry = issues.get(key) ?? { paths: [] };
      if (issue.code === "unrecognized_keys") {
        for (const leaf of issue.keys)
          entry.paths.push([...issue.path, leaf]);
      } else {
        entry.paths.push(issue.path);
      }
      if (!entry.reason && issue.message && !GENERIC_ZOD_PREFIXES.some((prefix) => issue.message.startsWith(prefix))) {
        entry.reason = issue.message;
      }
      issues.set(key, entry);
    }
    let changed = false;
    for (const [key, { paths, reason }] of issues) {
      if (!Object.hasOwn(patched, key))
        continue;
      changed = true;
      appendUnique(recoveredTopLevelKeys, key);
      const value = patched[key];
      const suffix = reason ? ` ${reason}` : "";
      const pruned = round + 1 < MAX_RECOVERY_ROUNDS ? pruneBlock(value, paths) : null;
      if (pruned) {
        patched[key] = pruned.block;
        const removed = pruned.leaves.map((leaf) => `${key}.${leaf}`);
        appendUnique(recoveredFieldPaths, ...removed);
        warnings.push(`"${key}": invalid nested field(s) ${removed.map((leaf) => `"${leaf}"`).join(", ")}, using defaults for those.${suffix}`);
        continue;
      }
      appendUnique(recoveredFieldPaths, key);
      delete patched[key];
      if (key === "historian" || key === "dreamer") {
        warnings.push(`"${key}": invalid agent configuration, ignoring. Check your magic-context.jsonc.`);
      } else if (key === "protected_tokens" && typeof value === "number" && value < PROTECTED_TOKENS_MIN) {
        warnings.push(formatProtectedTokensBelowMinWarning(value));
      } else {
        const defaultValue = defaults[key];
        warnings.push(`"${key}": invalid value (${redactConfigValue(value)}), using default ${JSON.stringify(defaultValue)}.${suffix}`);
      }
    }
    if (!changed)
      break;
    parsed = MagicContextConfigSchema.safeParse(patched);
  }
  if (parsed.success)
    return { config: parsed.data, warnings };
  warnings.push("Config recovery failed, using all defaults.");
  appendUnique(recoveredFieldPaths, "embedding", "memory", "subc", "shadow_embedding", "allow_home_project");
  return { config: defaults, warnings };
}

// ../plugin/src/config/removed-agent-config.ts
var REMOVED_AGENT_CONFIG_KEY = "sidekick";
var REMOVED_DREAMER_KEYS = ["prompt", "tools", "permission"];
var REMOVED_AGENT_CONFIG_WARNING = `The "${REMOVED_AGENT_CONFIG_KEY}" configuration was removed and is ignored.`;
function isPlainObject3(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
function stripRemovedAgentConfig(rawConfig, warnings) {
  let removed = false;
  const patched = { ...rawConfig };
  if (Object.hasOwn(patched, REMOVED_AGENT_CONFIG_KEY)) {
    delete patched[REMOVED_AGENT_CONFIG_KEY];
    removed = true;
  }
  if (isPlainObject3(patched.profiles)) {
    const profiles = { ...patched.profiles };
    let profilesChanged = false;
    for (const [name, value] of Object.entries(profiles)) {
      if (!isPlainObject3(value) || !Object.hasOwn(value, REMOVED_AGENT_CONFIG_KEY))
        continue;
      const profile = { ...value };
      delete profile[REMOVED_AGENT_CONFIG_KEY];
      profiles[name] = profile;
      profilesChanged = true;
      removed = true;
    }
    if (profilesChanged)
      patched.profiles = profiles;
  }
  if (removed && !warnings.includes(REMOVED_AGENT_CONFIG_WARNING)) {
    warnings.push(REMOVED_AGENT_CONFIG_WARNING);
  }
  if (isPlainObject3(patched.dreamer)) {
    const dreamer = { ...patched.dreamer };
    for (const key of REMOVED_DREAMER_KEYS) {
      if (!Object.hasOwn(dreamer, key))
        continue;
      delete dreamer[key];
      removed = true;
      const warning = `dreamer.${key} has no effect; remove it from your settings.`;
      if (!warnings.includes(warning))
        warnings.push(warning);
    }
    patched.dreamer = dreamer;
  }
  return removed ? patched : rawConfig;
}

// ../plugin/src/config/variable.ts
import { existsSync as existsSync4, readFileSync as readFileSync4 } from "node:fs";
import { homedir as homedir2 } from "node:os";
import { dirname as dirname3, isAbsolute as isAbsolute2, resolve } from "node:path";
var ENV_PATTERN = /\{env:([^}]+)\}/g;
var FILE_PATTERN = /\{file:([^}]+)\}/g;
function sensitiveFilePathReason(resolvedPath) {
  const home = homedir2();
  const sensitiveDirs = [
    { dir: resolve(home, ".ssh"), label: "SSH keys" },
    { dir: resolve(home, ".aws"), label: "AWS credentials" },
    { dir: resolve(home, ".gnupg"), label: "GnuPG keyring" },
    { dir: resolve(home, ".config", "gh"), label: "GitHub CLI auth" }
  ];
  for (const { dir, label } of sensitiveDirs) {
    if (resolvedPath === dir || resolvedPath.startsWith(`${dir}/`)) {
      return label;
    }
  }
  return null;
}
function substituteConfigVariables(input) {
  const warnings = [];
  let text = input.text;
  if (input.isProjectConfig) {
    const hasEnvTokens = ENV_PATTERN.test(text);
    const hasFileTokens = FILE_PATTERN.test(text);
    ENV_PATTERN.lastIndex = 0;
    FILE_PATTERN.lastIndex = 0;
    if (hasEnvTokens || hasFileTokens) {
      const tokenTypes = [
        hasEnvTokens ? "{env:}" : undefined,
        hasFileTokens ? "{file:}" : undefined
      ].filter(Boolean).join(" and ");
      warnings.push(`Project-level config no longer supports ${tokenTypes} tokens for security reasons; leaving tokens literal. Move secret expansion to user-level config.`);
    }
    return { text, warnings };
  }
  text = stripJsonComments(text);
  text = text.replace(ENV_PATTERN, (_, rawName) => {
    const varName = rawName.trim();
    const value = varName ? process.env[varName] : undefined;
    if (value === undefined || value === "") {
      warnings.push(`Environment variable ${varName} is not set (referenced via {env:${varName}}); using empty string`);
      return "";
    }
    return JSON.stringify(value).slice(1, -1);
  });
  const fileMatches = Array.from(text.matchAll(FILE_PATTERN));
  if (fileMatches.length === 0) {
    return { text, warnings };
  }
  const configDir = input.configPath ? dirname3(input.configPath) : process.cwd();
  let output = "";
  let cursor = 0;
  for (const match of fileMatches) {
    const token = match[0];
    const rawPath = match[1] ?? "";
    const index = match.index ?? 0;
    output += text.slice(cursor, index);
    cursor = index + token.length;
    const lineStart = text.lastIndexOf(`
`, index - 1) + 1;
    const prefix = text.slice(lineStart, index).trimStart();
    if (prefix.startsWith("//")) {
      output += token;
      continue;
    }
    let filePath = rawPath.trim();
    if (filePath.startsWith("~/")) {
      filePath = resolve(homedir2(), filePath.slice(2));
    } else if (!isAbsolute2(filePath)) {
      filePath = resolve(configDir, filePath);
    }
    const sensitiveReason = sensitiveFilePathReason(filePath);
    if (sensitiveReason) {
      warnings.push(`${token} resolves to a sensitive path (${sensitiveReason}: ${filePath}); ` + "inlining its contents into config — make sure this is intentional.");
    }
    if (!existsSync4(filePath)) {
      warnings.push(`File not found for ${token} (resolved to ${filePath}); using empty string`);
      continue;
    }
    let contents;
    try {
      contents = readFileSync4(filePath, "utf-8").trim();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      warnings.push(`Failed to read file for ${token} (${filePath}): ${message}; using empty string`);
      continue;
    }
    output += JSON.stringify(contents).slice(1, -1);
  }
  output += text.slice(cursor);
  return { text: output, warnings };
}

// ../plugin/src/shared/model-cache-ttl.ts
var MODEL_CACHE_LIFETIMES = [
  {
    source: "OpenAI GPT-5.6+ default",
    value: "30m",
    matches(model) {
      const version = /^gpt-(\d+)(?:\.(\d+))?(?:$|[^\d.])/.exec(model);
      if (!version)
        return false;
      const major = Number(version[1]);
      const minor = Number(version[2] ?? 0);
      return major > 5 || major === 5 && minor >= 6;
    }
  }
];
function resolveModelCacheTtl(config, modelKey, configuredExplicitly = typeof config === "object" || typeof config === "string" && config !== "5m") {
  if (config && typeof config !== "string") {
    const match = modelKey && !modelKey.includes("/") && Object.hasOwn(config, modelKey) && modelKey !== "default" ? config[modelKey] : resolveModelConfigValue(config, modelKey)?.value;
    const value = match ?? config.default;
    if (value !== undefined && configuredExplicitly)
      return { value, source: "config", modelKey };
  }
  if (typeof config === "string" && configuredExplicitly)
    return { value: config, source: "config", modelKey };
  const model = canonicalModelIdentity(modelKey ?? "").toLowerCase().split("/").at(-1) ?? "";
  const known = MODEL_CACHE_LIFETIMES.find((entry) => entry.matches(model));
  if (known)
    return { value: known.value, source: known.source, modelKey };
  return {
    value: (typeof config === "object" ? config.default : config) ?? "5m",
    source: "default",
    modelKey
  };
}

// ../plugin/src/tools/ctx-note/render.ts
var GLANCE_TITLE_MAX = 80;
var NUDGE_TITLE_MAX = 60;
var STALE_AFTER_MS = 30 * 24 * 60 * 60 * 1000;
var EMPTY_READ_REPLY = `## Notes

No session notes or smart notes.`;
function noteTouchedAt(note) {
  return note.updatedAt > 0 ? note.updatedAt : note.createdAt;
}
function formatNoteAge(touchedAt, nowMs) {
  const elapsed = Math.max(0, nowMs - touchedAt);
  const minutes = Math.floor(elapsed / 60000);
  if (minutes < 60)
    return `${minutes}m`;
  const hours = Math.floor(elapsed / 3600000);
  if (hours < 24)
    return `${hours}h`;
  const days = Math.floor(elapsed / 86400000);
  if (days < 7)
    return `${days}d`;
  return `${Math.floor(days / 7)}w`;
}
function clipNoteTitle(content, max) {
  const firstLine = (content.split(`
`, 1)[0] ?? "").trim();
  const characters = [...firstLine];
  if (characters.length <= max)
    return firstLine;
  return `${characters.slice(0, max).join("")}…`;
}
function formatGlanceRow(note, nowMs) {
  const touchedAt = noteTouchedAt(note);
  const markers = [];
  if (note.status !== "active")
    markers.push(note.status);
  if (note.type === "smart" && note.status === "pending" && note.checkStatus === "parked") {
    markers.push(`parked: ${note.readyReason ?? "Condition can't be checked"}`);
  }
  if (nowMs - touchedAt >= STALE_AFTER_MS)
    markers.push("stale");
  const suffix = markers.length > 0 ? ` · ${markers.join(" · ")}` : "";
  const title = clipNoteTitle(note.content, GLANCE_TITLE_MAX);
  return `#${note.id} · ${formatNoteAge(touchedAt, nowMs)} · ${title}${suffix}`;
}
function newestFirst(left, right) {
  return right.updatedAt - left.updatedAt || right.id - left.id;
}
function orderGlanceNotes(notes) {
  const ready = notes.filter((note) => note.status === "ready").sort(newestFirst);
  const pending = notes.filter((note) => note.status === "pending").sort(newestFirst);
  const rest = notes.filter((note) => note.status !== "ready" && note.status !== "pending").sort(newestFirst);
  return [...ready, ...pending, ...rest];
}
function renderGlance(notes, options) {
  const ordered = orderGlanceNotes(notes);
  const page = ordered.slice(options.offset, options.offset + options.limit);
  if (page.length === 0)
    return EMPTY_READ_REPLY;
  const rows = page.map((note) => formatGlanceRow(note, options.nowMs)).join(`
`);
  const remaining = ordered.length - options.offset - page.length;
  const footer = remaining > 0 ? `

Showing ${page.length} of ${ordered.length} — ${remaining} older: ctx_note(action="read", offset=${options.offset + page.length})` : "";
  return `## Notes

${rows}${footer}`;
}
function formatNoteBody(note, nowMs) {
  const touchedAt = noteTouchedAt(note);
  const anchor = note.anchorOrdinal !== null ? ` ↳ @msg ${note.anchorOrdinal}` : "";
  const head = `- **#${note.id}** · ${formatNoteAge(touchedAt, nowMs)} · ${note.status}: ${note.content}${anchor}`;
  if (note.type !== "smart")
    return head;
  const condition = note.status === "ready" ? note.readyReason ?? note.surfaceCondition ?? "Condition satisfied" : note.surfaceCondition ?? "No condition recorded";
  const label = note.status === "ready" ? "Condition met" : "Condition";
  const failure = note.status === "pending" && note.readyReason?.startsWith("Condition can't be checked:") ? `
  ${note.readyReason}` : "";
  return `${head}
  ${label}: ${condition}${failure}`;
}
function renderNotesById(entries, nowMs) {
  const lines = entries.map(({ noteId, note }) => note ? formatNoteBody(note, nowMs) : `- Note #${noteId}: not_found`);
  return `## Notes by ID

${lines.join(`

`)}`;
}
function formatTraySuffix(tray, nowMs) {
  if (tray.activeCount <= 0 || tray.oldestTouchedAt === null)
    return "";
  return ` ${tray.activeCount} active, oldest ${formatNoteAge(tray.oldestTouchedAt, nowMs)}.`;
}
function formatWriteReply(noteId, tray, nowMs) {
  return `Saved session note #${noteId}.${formatTraySuffix(tray, nowMs)}`;
}
function noteNudgePickIndex(sessionId, counter, poolSize) {
  if (poolSize <= 0)
    return 0;
  const bytes = new TextEncoder().encode(`${sessionId}#${counter}`);
  let hash = 2166136261;
  for (const byte of bytes) {
    hash ^= byte;
    hash = Math.imul(hash, 16777619) >>> 0;
  }
  return hash % poolSize;
}
function formatNoteNudge(args) {
  const counts = `${args.readyCount} notes ready, ${args.activeCount} active`;
  const oldest = args.activeCount > 0 && args.oldestActiveTouchedAt !== null ? ` (oldest ${formatNoteAge(args.oldestActiveTouchedAt, args.nowMs)})` : "";
  const shown = args.shown ? `: #${args.shown.id} ${clipNoteTitle(args.shown.content, NUDGE_TITLE_MAX)}` : "";
  return `${counts}${oldest}${shown}`;
}

// ../plugin/src/hooks/magic-context/note-nudger.ts
var observedUsers = new WeakMap;
function observeNoteNudgeServe(args) {
  let sessions = observedUsers.get(args.db);
  if (!sessions) {
    sessions = new Map;
    observedUsers.set(args.db, sessions);
  }
  let seen = sessions.get(args.sessionId);
  const warm = seen !== undefined && seen.size > 0;
  if (!seen)
    seen = new Set;
  const firstServe = args.anchorMessageId !== null && !seen.has(args.anchorMessageId);
  for (const id of args.userMessageIds)
    seen.add(id);
  sessions.set(args.sessionId, seen);
  return {
    isFirstServe: warm && args.isLiveTail && firstServe,
    prefixRewriteCoversAnchor: args.anchorMessageId !== null && args.prefixRewriteCoversAnchor
  };
}
var NOTE_NUDGE_COOLDOWN_MS = 15 * 60 * 1000;
var lastDeliveredAt = new Map;
function isCoolingDown(deliveredAt, now) {
  return now - deliveredAt < NOTE_NUDGE_COOLDOWN_MS;
}
function getNoteNudgeDeliveredAt(sessionId) {
  const deliveredAt = lastDeliveredAt.get(sessionId);
  if (deliveredAt === undefined)
    return 0;
  if (!isCoolingDown(deliveredAt, Date.now())) {
    lastDeliveredAt.delete(sessionId);
    return 0;
  }
  return deliveredAt;
}
function recordNoteNudgeDeliveryTime(sessionId) {
  const now = Date.now();
  for (const [otherSessionId, deliveredAt] of lastDeliveredAt) {
    if (!isCoolingDown(deliveredAt, now))
      lastDeliveredAt.delete(otherSessionId);
  }
  lastDeliveredAt.set(sessionId, now);
}
function onNoteTrigger(db, sessionId, trigger) {
  let transactionStartedAt = 0;
  db.transaction(() => {
    transactionStartedAt = performance.now();
    setPersistedNoteNudgeTrigger(db, sessionId);
  }).immediate();
  logSlowWriteTransaction("note_nudge_trigger", transactionStartedAt);
  sessionLog2(sessionId, `note-nudge: trigger fired (${trigger}), triggerPending=true`);
}
function peekNoteNudgeText(db, sessionId, currentUserMessageId, projectIdentity, noteReadStillVisible, eligibility) {
  const state = getPersistedNoteNudge(db, sessionId);
  if (!state.triggerPending)
    return null;
  if (eligibility && !eligibility.isFirstServe && !eligibility.prefixRewriteCoversAnchor) {
    sessionLog2(sessionId, "note-nudge: deferring — user already served or first serve unproven");
    return null;
  }
  if (!eligibility && !state.triggerMessageId && currentUserMessageId) {
    setPersistedNoteNudgeTriggerMessageId(db, sessionId, currentUserMessageId);
    state.triggerMessageId = currentUserMessageId;
  }
  if (!eligibility && state.triggerMessageId && currentUserMessageId && state.triggerMessageId === currentUserMessageId) {
    sessionLog2(sessionId, `note-nudge: deferring — current user message ${currentUserMessageId} is same as trigger-time message`);
    return null;
  }
  const deliveredAt = getNoteNudgeDeliveredAt(sessionId);
  if (deliveredAt > 0) {
    sessionLog2(sessionId, `note-nudge: suppressing — last delivered ${Math.round((Date.now() - deliveredAt) / 1000)}s ago (cooldown ${NOTE_NUDGE_COOLDOWN_MS / 60000}m)`);
    clearNoteNudgeTriggerOnly(db, sessionId);
    return null;
  }
  const notes = getSessionNotes(db, sessionId);
  const readySmartNotes = projectIdentity ? getReadySmartNotes(db, projectIdentity) : [];
  const totalCount = notes.length + readySmartNotes.length;
  if (totalCount === 0) {
    sessionLog2(sessionId, "note-nudge: triggerPending but no notes found, skipping");
    clearNoteNudgeTriggerOnly(db, sessionId);
    return null;
  }
  const lastReadAt = getNoteLastReadAt(db, sessionId);
  if (lastReadAt > 0 && noteReadStillVisible) {
    const mostRecentNoteActivity = maxNoteActivityTime([...notes, ...readySmartNotes]);
    if (mostRecentNoteActivity > 0 && lastReadAt > mostRecentNoteActivity) {
      sessionLog2(sessionId, `note-nudge: suppressing — agent ran ctx_note(read) at ${new Date(lastReadAt).toISOString()} and the read is still visible; no new notes since ${new Date(mostRecentNoteActivity).toISOString()}`);
      clearNoteNudgeTriggerOnly(db, sessionId);
      return null;
    }
  }
  const failureNotice = notes.find((note) => /^Smart note #\d+ cannot be checked\.\nCondition: /.test(note.content));
  if (failureNotice) {
    const reason = failureNotice.content.split(`
Reason: `)[1]?.split(`
`)[0] ?? "check unavailable";
    return `Smart note check unavailable: ${reason}. Read ctx_note #${failureNotice.id} for the condition and repair instructions; this is NOT evidence that the condition is met.`;
  }
  const parts = [];
  if (notes.length > 0) {
    parts.push(`${notes.length} deferred note${notes.length === 1 ? "" : "s"}`);
  }
  if (readySmartNotes.length > 0) {
    parts.push(`${readySmartNotes.length} ready smart note${readySmartNotes.length === 1 ? "" : "s"}`);
  }
  sessionLog2(sessionId, `note-nudge: delivering nudge for ${parts.join(" and ")}`);
  return formatNoteNudge({
    readyCount: readySmartNotes.length,
    activeCount: notes.length,
    oldestActiveTouchedAt: oldestTouchedAt(notes),
    shown: pickNudgeNote({ db, sessionId, activeNotes: notes, readySmartNotes }),
    nowMs: Date.now()
  });
}
function oldestTouchedAt(notes) {
  return notes.reduce((min, note) => {
    const touchedAt = noteTouchedAt(note);
    return min === null || touchedAt < min ? touchedAt : min;
  }, null);
}
function pickNudgeNote(args) {
  const pool = args.readySmartNotes.length > 0 ? [...args.readySmartNotes].sort((left, right) => left.id - right.id) : [...args.activeNotes].sort((left, right) => left.id - right.id);
  if (pool.length === 0)
    return null;
  const counter = getNoteNudgeAnchors(args.db, args.sessionId).length;
  return pool[noteNudgePickIndex(args.sessionId, counter, pool.length)] ?? null;
}
function maxNoteActivityTime(notes) {
  let max = 0;
  for (const note of notes) {
    if (note.updatedAt > max)
      max = note.updatedAt;
    if (note.readyAt !== null && note.readyAt > max)
      max = note.readyAt;
  }
  return max;
}
function markNoteNudgeDelivered(db, sessionId, text, messageId) {
  if (!messageId) {
    clearNoteNudgeTriggerAndCooldown(db, sessionId);
    sessionLog2(sessionId, "note-nudge: marked delivered without anchor");
    return { ok: true, kind: "already-present" };
  }
  const outcome = db.transaction(() => {
    const delivered = deliverNoteNudgeAtomic(db, sessionId, messageId, text);
    const nudgeText = text?.replace(/^\s*<instruction name="deferred_notes">/, "") ?? "";
    const noticeId = nudgeText.match(/^Smart note check unavailable: [\s\S]*Read ctx_note #(\d+) for the condition/);
    if (delivered.ok && noticeId) {
      db.prepare(`UPDATE notes SET status = 'dismissed', updated_at = ?
                WHERE id = ? AND type = 'session' AND session_id = ?
                  AND content LIKE 'Smart note #% cannot be checked.%'`).run(Date.now(), Number(noticeId[1]), sessionId);
    }
    return delivered;
  }).immediate();
  if (outcome.ok) {
    recordNoteNudgeDeliveryTime(sessionId);
  }
  sessionLog2(sessionId, outcome.ok ? `note-nudge: marked delivered, sticky anchor=${messageId} (${outcome.kind})` : `note-nudge: delivery not persisted for anchor=${messageId} (${outcome.kind})`);
  return outcome;
}
function clearNoteNudgeTriggerAndCooldown(db, sessionId) {
  db.prepare("UPDATE session_meta SET note_nudge_trigger_pending = 0, note_nudge_trigger_message_id = '' WHERE session_id = ?").run(sessionId);
  lastDeliveredAt.delete(sessionId);
}
function clearNoteNudgeTriggerOnly(db, sessionId) {
  db.prepare("UPDATE session_meta SET note_nudge_trigger_pending = 0, note_nudge_trigger_message_id = '' WHERE session_id = ?").run(sessionId);
}

// ../plugin/src/shared/prompt-surface-runtime.ts
import { createHash } from "node:crypto";
import { existsSync as existsSync5, readFileSync as readFileSync5, statSync as statSync3 } from "node:fs";
import { dirname as dirname4, isAbsolute as isAbsolute3, resolve as resolve2 } from "node:path";

// ../plugin/src/tools/light-descriptions.ts
var CTX_REDUCE_LIGHT_DESCRIPTION = `Stamp an item as no longer needed for the work ahead. Not a delete: stamping QUEUES it, the item stays readable until Magic Context clears stamped items in one sweep, newest tags are protected, and a cleared item goes to the archive (recent: a [dropped §N§] placeholder; older: removed) recoverable via ctx_expand(tag=N). The question is "does this need to stay on my desk for what comes next?" — a file you keep editing stays, the grep that found it goes. Stamp used reads/searches/outputs, acted-on build/test output, redundant dumps, extracted pasted payloads; keep user messages, your own text, unresolved errors, raw evidence, exact wording that may matter. Look at each tag; never blanket-stamp "1-50". Grammar: "3-5", "1,2,9", "1-5,8,12-15".`;
var CTX_EXPAND_LIGHT_DESCRIPTION = "Recover one item with tag=N (a §N§ or dropped placeholder number), not a message ordinal; text or one tool call with full input/output. message=N and start/end are whole-message ordinals from history/search, never tag numbers. Recover raw conversation behind a <session-history> heading or around a ctx_search hit: ctx_expand(start, end) returns [N] U:/A: lines (~15K-token cap; oversized ranges return the head and where to continue). verbose=true lists messages with per-part previews to pick one; message=N returns that message in full, including a tool output released with ctx_reduce. Ranges after the last compartment are your live tail, not expandable.";
var CTX_NOTE_LIGHT_DESCRIPTION = 'Session notes are pending intentions: work you intend to return to, with findings attached ("take a note" always qualifies). Not active steps, an executing plan, or restart insurance; a record of how things stand (world-state, a design at a point in time) with nothing you intend to do about it — that goes stale silently; a fact worth keeping is memory, the rest is nothing. First line = title (<80 chars). write saves; read lists rows (note_ids for bodies); update changes one; dismiss retires 1–50. Dismiss a note when its work lands or is abandoned; a queue you never dismiss from stops being read. surface_condition parks it until an outside check against repo files, git, GitHub or the web holds.';
var CTX_MEMORY_LIGHT_DESCRIPTION = "Durable facts about this project, shared with every agent and kept for the months this work lasts; active ones are already in <project-memory> as `#id: fact`. Write one standalone fact you must not have to find again — a rule, an architecture fact, a constraint, a config value, a naming convention — especially what cost you turns. A pending intention with evidence is ctx_note, not memory. write (content + category); update one id (content + category); archive one or more ids (reason optional); merge 2+ distinct same-category ids (content); get 1–20 ids in any status.";
var CTX_SEARCH_LIGHT_DESCRIPTION = 'Search the archive — everything that ever happened here that is not on your desk: memories not in <project-memory>, compacted conversation, commits, notes. Phrase query as a natural-language question carrying the exact terms you expect ("where is the invoice template stored?", "why did we choose SQLite over postgres?", "how does the payment retry work?") — a keyword stack finds less. Sources (omit for all): memory (rules, conventions), message (compacted conversation; hits carry ordinals for ctx_expand), git_commit (when did this change), primer (reusable project Q&A distilled from recurring questions), note (parked follow-ups). Memory ids alone (`#7234`) resolve directly. from/to restrict every source to an inclusive UTC date range.';

// ../plugin/src/shared/prompt-surface-runtime.ts
var GUIDANCE_MARKER = "## Magic Context";
var GUIDANCE_MARKER_LINE = /^## Magic Context[\t ]*\r?$/gm;
var ACTIVE_TOOL_IDS = [
  "ctx_reduce",
  "ctx_expand",
  "ctx_note",
  "ctx_memory",
  "ctx_search"
];
var LIGHT_TOOL_DESCRIPTIONS = {
  ctx_reduce: CTX_REDUCE_LIGHT_DESCRIPTION,
  ctx_expand: CTX_EXPAND_LIGHT_DESCRIPTION,
  ctx_note: CTX_NOTE_LIGHT_DESCRIPTION,
  ctx_memory: CTX_MEMORY_LIGHT_DESCRIPTION,
  ctx_search: CTX_SEARCH_LIGHT_DESCRIPTION
};
function promptSurfaceHashMaterial(systemContent, preset = "full") {
  return preset === "full" ? systemContent : `${systemContent}
\x00magic-context-prompt-surface:${preset}`;
}
function systemPromptFingerprint(systemContent, preset = "full") {
  return createHash("md5").update(promptSurfaceHashMaterial(systemContent, preset)).digest("hex");
}
var PROMPT_SURFACE_TOOL_ID_SET = new Set(ACTIVE_TOOL_IDS);
function resolveUserConfigDirectory(options) {
  if (options.userConfigDirectory)
    return resolve2(options.userConfigDirectory);
  const sharedBase = cortexKitUserConfigBasePath();
  const shared = locateConfigFile(sharedBase);
  if (shared.exists)
    return dirname4(shared.path);
  if (options.harness) {
    const legacy = resolveLegacyConfigSourcesForHarness(options.directory ?? process.cwd(), options.harness === "omp" ? "pi" : options.harness === "opencode2" ? "opencode" : options.harness).user.find((source) => existsSync5(source.path));
    if (legacy)
      return dirname4(legacy.path);
  }
  return dirname4(sharedBase);
}
function markerCount(content) {
  return content.match(GUIDANCE_MARKER_LINE)?.length ?? 0;
}
function createPromptSurfaceRuntime(options) {
  const userConfigDirectory = resolveUserConfigDirectory(options);
  const warned = new Set;
  const warnOnce = (key, message) => {
    if (warned.has(key))
      return;
    warned.add(key);
    options.warn(message);
  };
  const readGuidanceOverride = (configuredPath) => {
    if (!configuredPath)
      return;
    const path = isAbsolute3(configuredPath) ? configuredPath : resolve2(userConfigDirectory, configuredPath);
    let content;
    try {
      if (!statSync3(path).isFile()) {
        warnOnce(`guidance-not-file:${path}`, `prompt_surface.guidance_override_path (${path}) is not a file; using built-in guidance.`);
        return;
      }
      content = readFileSync5(path, "utf8");
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      warnOnce(`guidance-unreadable:${path}:${reason}`, `prompt_surface.guidance_override_path (${path}) could not be read (${reason}); using built-in guidance.`);
      return;
    }
    if (content.trim().length === 0) {
      warnOnce(`guidance-empty:${path}`, `prompt_surface.guidance_override_path (${path}) is empty; using built-in guidance.`);
      return;
    }
    const markers = markerCount(content);
    if (markers !== 1) {
      warnOnce(`guidance-marker-count:${path}:${markers}`, `prompt_surface.guidance_override_path (${path}) must contain exactly one ${JSON.stringify(GUIDANCE_MARKER)} section marker; found ${markers}. Using built-in guidance.`);
      return;
    }
    return content;
  };
  return {
    resolveRegistration(config, modelKey) {
      const { preset } = resolvePromptSurface(config, modelKey);
      const overrides = config?.tool_descriptions ?? {};
      for (const [toolId, description] of Object.entries(overrides)) {
        if (!PROMPT_SURFACE_TOOL_ID_SET.has(toolId)) {
          warnOnce(`unknown-tool:${toolId}`, `prompt_surface.tool_descriptions.${toolId} is not a known ctx_* tool ID; the override was ignored.`);
        } else if (description.trim().length === 0) {
          warnOnce(`empty-tool:${toolId}`, `prompt_surface.tool_descriptions.${toolId} is empty; the override was ignored.`);
        }
      }
      return {
        preset,
        descriptionFor(toolId, fullDescription) {
          if (!PROMPT_SURFACE_TOOL_ID_SET.has(toolId))
            return fullDescription;
          const override = overrides[toolId];
          if (override !== undefined && override.trim().length > 0)
            return override;
          return preset === "light" ? LIGHT_TOOL_DESCRIPTIONS[toolId] : fullDescription;
        }
      };
    },
    resolveGuidance(config, modelKey) {
      const { preset } = resolvePromptSurface(config, modelKey);
      return {
        preset,
        primaryOverride: readGuidanceOverride(config?.guidance_override_path)
      };
    }
  };
}
var guidanceEpochCacheByRuntime = new WeakMap;
function createPromptSurfaceGuidanceEpochCache(runtime) {
  const shared = guidanceEpochCacheByRuntime.get(runtime);
  if (shared)
    return shared;
  const epochs = new Map;
  const cache = {
    resolve(sessionId, config, modelKey) {
      const canonicalModelKey = modelKey ? piModelRefToCanonical(modelKey) : undefined;
      const cached = epochs.get(sessionId);
      if (cached && cached.config === config && cached.modelKey === canonicalModelKey) {
        return cached.selection;
      }
      const selection = runtime.resolveGuidance(config, canonicalModelKey);
      epochs.set(sessionId, { config, modelKey: canonicalModelKey, selection });
      return selection;
    },
    clear(sessionId) {
      epochs.delete(sessionId);
    }
  };
  guidanceEpochCacheByRuntime.set(runtime, cache);
  return cache;
}

// src/read-session-pi.ts
import { createHash as createHash2 } from "node:crypto";

// src/cell-calls-pi.ts
var BRIDGE_HOST_FN = "tool";
function isRecord2(value) {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}
function cellToolCalls(message) {
  if (!isRecord2(message))
    return [];
  const details = message.details;
  if (!isRecord2(details))
    return [];
  const trace = details.cellCalls;
  if (!Array.isArray(trace))
    return [];
  const calls = [];
  for (const record of trace) {
    if (!isRecord2(record))
      continue;
    if (record.host !== BRIDGE_HOST_FN)
      continue;
    const args = record.args;
    if (!Array.isArray(args))
      continue;
    const name = args[0];
    if (typeof name !== "string" || name.length === 0)
      continue;
    calls.push({ name, params: isRecord2(args[1]) ? args[1] : {} });
  }
  return calls;
}
function cellReduceFilingName(message) {
  return cellToolCalls(message).some((call) => call.name === "ctx_reduce") ? "ctx_reduce" : undefined;
}

// src/read-session-pi.ts
var SYNTH_USER_ID_PREFIX = "synth-user-";
function resolvePiStableId(msg, index, entryIds, entryIdByRef) {
  if (!msg || typeof msg !== "object")
    return;
  const real = resolvePiRealStableId(msg, index, entryIds, entryIdByRef);
  if (real !== undefined)
    return real;
  const m = msg;
  const role = m.role ?? "unknown";
  return typeof m.timestamp === "number" ? `pi-msg-${index}-${m.timestamp}-${role}` : `pi-msg-${index}-${role}`;
}
function resolvePiRealStableId(msg, index, entryIds, entryIdByRef) {
  if (!msg || typeof msg !== "object")
    return;
  const byRef = entryIdByRef?.get(msg);
  if (typeof byRef === "string" && byRef.length > 0)
    return byRef;
  const positional = entryIds?.[index];
  if (typeof positional === "string" && positional.length > 0)
    return positional;
  return;
}
var PI_CONTENT_FALLBACK_ID = /^pi-msg-c[0-9a-f]{16}o\d+-/;
function isPiContentFallbackId(id) {
  return PI_CONTENT_FALLBACK_ID.test(id);
}
function isPiIndexFallbackId(id) {
  return /^pi-msg-\d+-/.test(id);
}
function piContentFallbackIds(messages, resolveReal) {
  const occurrences = new Map;
  return messages.map((message, index) => {
    if (!message || typeof message !== "object")
      return;
    if (resolveReal(message, index) !== undefined)
      return;
    const m = message;
    const role = typeof m.role === "string" ? m.role : "unknown";
    const digest = createHash2("sha256").update(stableStringify([
      typeof m.responseId === "string" ? m.responseId : null,
      typeof m.timestamp === "number" || typeof m.timestamp === "string" ? m.timestamp : null,
      role,
      typeof m.toolCallId === "string" ? m.toolCallId : null,
      m.content ?? null
    ])).digest("hex").slice(0, 16);
    const occurrence = occurrences.get(digest) ?? 0;
    occurrences.set(digest, occurrence + 1);
    const base = `pi-msg-c${digest}o${occurrence}`;
    return typeof m.timestamp === "number" ? `${base}-${m.timestamp}-${role}` : `${base}-${role}`;
  });
}
function resolveOrdinalOffset(source, entries) {
  const value = typeof source === "function" ? source(entries) : source;
  return Number.isSafeInteger(value) && value > 0 ? value : 0;
}
function readPiSessionSnapshot(ctx, ordinalOffset = 0) {
  const sm = ctx.sessionManager;
  if (sm === undefined)
    return { branchEntries: [], rawMessages: [] };
  const getBranch = sm.getBranch;
  if (typeof getBranch !== "function")
    return { branchEntries: [], rawMessages: [] };
  let entries;
  try {
    entries = getBranch.call(sm);
  } catch {
    return { branchEntries: [], rawMessages: [] };
  }
  if (!Array.isArray(entries))
    return { branchEntries: [], rawMessages: [] };
  return {
    branchEntries: entries,
    rawMessages: convertEntriesToRawMessages(entries, resolveOrdinalOffset(ordinalOffset, entries))
  };
}
function readPiSessionMessages(ctx, ordinalOffset = 0) {
  return readPiSessionSnapshot(ctx, ordinalOffset).rawMessages;
}
function readPiSessionMessageOutline(ctx, ordinalOffset = 0) {
  const sessionManager = ctx.sessionManager;
  if (typeof sessionManager?.getBranch !== "function")
    return [];
  try {
    const entries = sessionManager.getBranch();
    return Array.isArray(entries) ? outlineEntriesAsRawMessages(entries, resolveOrdinalOffset(ordinalOffset, entries)) : [];
  } catch {
    return [];
  }
}
function readPiSessionMessagePage(ctx, afterOrdinal, limit, finalWatermark, ordinalOffset = 0) {
  const sessionManager = ctx.sessionManager;
  const getBranch = sessionManager?.getBranch;
  if (typeof getBranch !== "function")
    return [];
  try {
    const entries = getBranch.call(sessionManager);
    return Array.isArray(entries) ? convertEntriesToRawMessagePage(entries, afterOrdinal, limit, finalWatermark, resolveOrdinalOffset(ordinalOffset, entries)) : [];
  } catch {
    return [];
  }
}
function findLastModelKeyFromBranch(entries) {
  if (!Array.isArray(entries))
    return;
  for (let i = entries.length - 1;i >= 0; i--) {
    const e = entries[i];
    if (!e || typeof e !== "object")
      continue;
    const v = e;
    if (v.type !== "model_change")
      continue;
    if (typeof v.provider === "string" && v.provider.length > 0 && typeof v.modelId === "string" && v.modelId.length > 0) {
      return `${v.provider}/${v.modelId}`;
    }
  }
  return;
}
function findRestartModelSeedFromBranch(entries) {
  if (!Array.isArray(entries))
    return;
  let switchedAfterLastReply = false;
  for (let i = entries.length - 1;i >= 0; i--) {
    const e = entries[i];
    if (e?.type === "model_change") {
      if (typeof e.provider === "string" && typeof e.modelId === "string")
        switchedAfterLastReply = true;
      continue;
    }
    if (e?.type !== "message")
      continue;
    const m = e.message;
    if (m?.role !== "assistant")
      continue;
    if (typeof m.provider !== "string" || m.provider.length === 0 || typeof m.model !== "string" || m.model.length === 0) {
      continue;
    }
    return switchedAfterLastReply ? `${m.provider}/${m.model}` : findLastModelKeyFromBranch(entries);
  }
  return findLastModelKeyFromBranch(entries);
}
function rawEntryVersion(entry) {
  const record = entry;
  const updated = record.updatedAt ?? record.updated_at ?? record.timestamp;
  return typeof updated === "string" || typeof updated === "number" ? updated : entry.id;
}
function parsePiEntryTimestamp(entry) {
  const record = entry;
  const raw = record.timestamp;
  if (typeof raw === "number" && Number.isSafeInteger(raw) && raw >= 0)
    return raw;
  if (typeof raw !== "string" || raw.trim().length === 0)
    return null;
  const parsed = Date.parse(raw);
  return Number.isSafeInteger(parsed) && parsed >= 0 ? parsed : null;
}
function attachPiPartVersion(parts, version) {
  return parts.map((part) => {
    if (part === null || typeof part !== "object" || Array.isArray(part))
      return part;
    try {
      Object.defineProperty(part, "__magicContextPartUpdatedAt", {
        value: version,
        enumerable: false,
        configurable: true
      });
    } catch {}
    return part;
  });
}
var UNREACHABLE_PI_STORE_TYPE = "unavailable";
function unreachablePiOrdinalSlot(ordinal) {
  const slot = { ordinal, id: "", role: "system", parts: [] };
  Object.defineProperty(slot, "storeType", {
    value: UNREACHABLE_PI_STORE_TYPE,
    enumerable: false
  });
  return slot;
}
function isUnreachablePiOrdinalSlot(message) {
  return message.storeType === UNREACHABLE_PI_STORE_TYPE;
}
var READ_ENTRY = Symbol("read Pi entry");
var END_ENTRIES = Symbol("end Pi entries");
function* iterateEntriesToRawMessageRange(entries, afterOrdinal, limit, finalWatermark, ordinalOffset = 0, form = "message") {
  const input = entries[Symbol.iterator]();
  const converter = convertEntryStream(afterOrdinal, limit, finalWatermark, ordinalOffset, form === "message");
  let next;
  try {
    while (true) {
      const step = converter.next(next);
      if (step.done)
        return;
      if (step.value === READ_ENTRY) {
        const entry = input.next();
        next = entry.done ? END_ENTRIES : entry.value;
      } else
        yield step.value;
    }
  } finally {
    input.return?.();
  }
}
async function* iterateAsyncEntriesToRawMessageRange(entries, afterOrdinal, limit, finalWatermark) {
  const input = entries[Symbol.asyncIterator]();
  const converter = convertEntryStream(afterOrdinal, limit, finalWatermark, 0);
  let next;
  try {
    while (true) {
      const step = converter.next(next);
      if (step.done)
        return;
      if (step.value === READ_ENTRY) {
        const entry = await input.next();
        next = entry.done ? END_ENTRIES : entry.value;
      } else
        yield step.value;
    }
  } finally {
    await input.return?.();
  }
}
function* convertEntryStream(afterOrdinal, limit, finalWatermark, ordinalOffset = 0, bodies = true) {
  let emitted = 0;
  const normalizedAfter = Math.max(0, Math.floor(afterOrdinal));
  const normalizedLimit = Math.max(1, Math.floor(limit));
  const normalizedWatermark = Math.max(normalizedAfter, Math.floor(finalWatermark));
  const prefix = Number.isSafeInteger(ordinalOffset) && ordinalOffset > 0 ? ordinalOffset : 0;
  const prefixEnd = Math.min(prefix, normalizedWatermark);
  for (let ordinal = normalizedAfter + 1;ordinal <= prefixEnd; ordinal++) {
    emitted++;
    yield unreachablePiOrdinalSlot(ordinal);
    if (emitted >= normalizedLimit)
      return;
  }
  if (prefix >= normalizedWatermark)
    return;
  let nextOrdinal = prefix + 1;
  let pendingToolResults = [];
  const buildToolParts = (results) => results.flatMap(({ msg, version }) => attachPiPartVersion(synthesizeToolResultParts(msg), version));
  let hasPendingToolParts = false;
  let pendingFirstRealId = "";
  let pendingFirstRealVersion = "";
  let pendingFirstCreatedAt = null;
  const appendMessage = function* (id, role, version, createdAt, parts) {
    const ordinal = nextOrdinal++;
    if (ordinal > normalizedAfter && ordinal <= normalizedWatermark) {
      emitted++;
      yield {
        ordinal,
        id,
        role,
        parts: bodies ? parts() : [],
        ...!bodies && pendingToolResults.length > 0 && role === "user" ? {
          resultCallIds: pendingToolResults.map(({ msg }) => msg.toolCallId)
        } : {},
        version,
        ...createdAt === null ? {} : { createdAt }
      };
    }
    return emitted >= normalizedLimit || nextOrdinal > normalizedWatermark;
  };
  while (true) {
    const entry = yield READ_ENTRY;
    if (entry === END_ENTRIES)
      break;
    if (!isMessageEntry(entry))
      continue;
    const msg = entry.message;
    const role = msg.role;
    if (role === "toolResult") {
      const callId = msg.toolCallId;
      if (typeof callId !== "string" || callId.length === 0)
        continue;
      const version = rawEntryVersion(entry);
      hasPendingToolParts = true;
      pendingToolResults.push({ msg, version });
      if (pendingFirstRealId === "") {
        pendingFirstRealId = entry.id;
        pendingFirstRealVersion = version;
        pendingFirstCreatedAt = parsePiEntryTimestamp(entry);
      }
      continue;
    }
    if (role === "user") {
      const version = rawEntryVersion(entry);
      const bufferedToolResults = pendingToolResults;
      const done = yield* appendMessage(entry.id, "user", version, parsePiEntryTimestamp(entry), () => [
        ...buildToolParts(bufferedToolResults),
        ...attachPiPartVersion(synthesizeUserParts(msg), version)
      ]);
      pendingToolResults = [];
      hasPendingToolParts = false;
      pendingFirstRealId = "";
      pendingFirstRealVersion = "";
      pendingFirstCreatedAt = null;
      if (done)
        break;
      continue;
    }
    if (role === "assistant") {
      if (hasPendingToolParts) {
        const bufferedToolResults = pendingToolResults;
        const pendingId = pendingFirstRealId;
        const pendingVersion = pendingFirstRealVersion;
        const done = yield* appendMessage(`${SYNTH_USER_ID_PREFIX}${pendingId}`, "user", pendingVersion, pendingFirstCreatedAt, () => buildToolParts(bufferedToolResults));
        pendingToolResults = [];
        hasPendingToolParts = false;
        pendingFirstRealId = "";
        pendingFirstRealVersion = "";
        pendingFirstCreatedAt = null;
        if (done)
          break;
      }
      const version = rawEntryVersion(entry);
      if (yield* appendMessage(entry.id, "assistant", version, parsePiEntryTimestamp(entry), () => attachPiPartVersion(synthesizeAssistantParts(msg), version))) {
        break;
      }
      continue;
    }
    if (yield* appendMessage(entry.id, typeof role === "string" ? role : "unknown", rawEntryVersion(entry), parsePiEntryTimestamp(entry), () => [])) {
      break;
    }
  }
  if (hasPendingToolParts && emitted < normalizedLimit && nextOrdinal <= normalizedWatermark) {
    yield* appendMessage(`${SYNTH_USER_ID_PREFIX}${pendingFirstRealId}`, "user", pendingFirstRealVersion, pendingFirstCreatedAt, () => buildToolParts(pendingToolResults));
  }
}
function convertEntriesToRawMessages(entries, ordinalOffset = 0) {
  return [
    ...iterateEntriesToRawMessageRange(entries, 0, Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER, ordinalOffset)
  ];
}
function outlineEntriesAsRawMessages(entries, ordinalOffset = 0) {
  return [
    ...iterateEntriesToRawMessageRange(entries, 0, Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER, ordinalOffset, "outline")
  ];
}
function convertPiAssistantEntryById(entries, entryId, ordinalOffset = 0) {
  for (let index = 0;index < entries.length; index++) {
    const entry = entries[index];
    if (!isMessageEntry(entry) || entry.id !== entryId)
      continue;
    if (entry.message.role !== "assistant" || entryId.startsWith(SYNTH_USER_ID_PREFIX)) {
      return convertEntriesToRawMessages(entries, ordinalOffset).find((message) => message.id === entryId) ?? null;
    }
    const raw = convertEntriesToRawMessages([entry])[0];
    return raw ? {
      ...raw,
      ordinal: countPiRawMessages(entries.slice(0, index + 1), ordinalOffset)
    } : null;
  }
  return null;
}
function readPiMessagesBefore(entries, message, distance) {
  const isFolded = message.id.startsWith(SYNTH_USER_ID_PREFIX);
  const entryId = isFolded ? message.id.slice(SYNTH_USER_ID_PREFIX.length) : message.id;
  const isTurn = (entry) => {
    if (!isMessageEntry(entry))
      return false;
    const role = entry.message.role;
    return role === "user" || role === "assistant";
  };
  let end = entries.length - 1;
  const isEntry = (entry) => isMessageEntry(entry) && entry.id === entryId;
  while (end >= 0 && !isEntry(entries[end]))
    end--;
  if (end < 0)
    return null;
  let start = end;
  for (let turns = 0;start > 0 && turns <= distance; )
    if (isTurn(entries[--start]))
      turns++;
  if (isFolded)
    while (end + 1 < entries.length && !isTurn(entries[end + 1]))
      end++;
  const before = convertEntriesToRawMessages(entries.slice(start, end + 1));
  const at = before.findIndex((candidate) => candidate.id === message.id);
  if (at < 0)
    return null;
  const first = message.ordinal - distance;
  if (at < (first === 0 ? distance - 1 : distance))
    return null;
  return {
    previousId: before[at - distance]?.id,
    between: before.slice(Math.max(0, at - distance + 1), at).map((entry, index) => ({ ...entry, ordinal: first + index + 1 }))
  };
}
function convertEntriesToRawMessagePage(entries, afterOrdinal, limit, finalWatermark, ordinalOffset = 0) {
  return [
    ...iterateEntriesToRawMessageRange(entries, afterOrdinal, limit, finalWatermark, ordinalOffset)
  ];
}
function isMessageEntry(value) {
  if (value === null || typeof value !== "object")
    return false;
  const v = value;
  if (v.type !== "message")
    return false;
  if (typeof v.id !== "string")
    return false;
  if (v.message === null || typeof v.message !== "object")
    return false;
  return true;
}
function synthesizeUserParts(msg) {
  const m = msg;
  if (typeof m.content === "string") {
    if (m.content.trim().length === 0)
      return [];
    return [{ type: "text", text: m.content }];
  }
  if (!Array.isArray(m.content))
    return [];
  const parts = [];
  for (const c of m.content) {
    if (c === null || typeof c !== "object")
      continue;
    const cc = c;
    if (cc.type === "text" && typeof cc.text === "string") {
      parts.push({ type: "text", text: cc.text });
    }
  }
  return parts;
}
function synthesizeAssistantParts(msg) {
  const m = msg;
  if (!Array.isArray(m.content))
    return [];
  const parts = [];
  for (const c of m.content) {
    if (c === null || typeof c !== "object")
      continue;
    const cc = c;
    if (cc.type === "text" && typeof cc.text === "string") {
      parts.push({ type: "text", text: cc.text });
    } else if (cc.type === "toolCall" && typeof cc.id === "string") {
      parts.push({
        type: "tool",
        tool: typeof cc.name === "string" ? cc.name : "unknown",
        callID: cc.id,
        state: {
          input: cc.arguments ?? {}
        }
      });
    }
  }
  return parts;
}
function synthesizeToolResultParts(msg) {
  const m = msg;
  const callID = typeof m.toolCallId === "string" ? m.toolCallId : "";
  const tool = typeof m.toolName === "string" ? m.toolName : "unknown";
  if (!callID)
    return [];
  let output = "";
  if (Array.isArray(m.content)) {
    const fragments = [];
    for (const c of m.content) {
      if (c === null || typeof c !== "object")
        continue;
      const cc = c;
      if (cc.type === "text" && typeof cc.text === "string") {
        fragments.push(cc.text);
      }
    }
    output = fragments.join(`
`);
  }
  const tagToolName = cellReduceFilingName(msg);
  return [
    {
      type: "tool",
      tool,
      ...tagToolName ? { tagToolName } : {},
      callID,
      state: {
        output
      }
    }
  ];
}
function countPiRawMessages(entries, ordinalOffset = 0) {
  let count = Number.isSafeInteger(ordinalOffset) && ordinalOffset > 0 ? ordinalOffset : 0;
  let pendingTools = false;
  for (const entry of entries) {
    if (!isMessageEntry(entry))
      continue;
    const message = entry.message;
    if (message.role === "toolResult") {
      if (typeof message.toolCallId === "string" && message.toolCallId.length > 0)
        pendingTools = true;
      continue;
    }
    if (message.role === "user")
      pendingTools = false;
    else if (message.role === "assistant" && pendingTools) {
      count++;
      pendingTools = false;
    }
    count++;
  }
  return count + Number(pendingTools);
}
function locatePiRawOrdinals(entries, wanted, onLocatedInPrefix) {
  const found = new Map;
  if (wanted.size === 0)
    return found;
  let ordinal = 0;
  let pendingFirstId = null;
  const note = (id) => {
    if (wanted.has(id) && !found.has(id))
      found.set(id, ordinal);
  };
  for (const entry of entries) {
    if (!isMessageEntry(entry))
      continue;
    const message = entry.message;
    if (message.role === "toolResult") {
      if (typeof message.toolCallId === "string" && message.toolCallId.length > 0 && pendingFirstId === null) {
        pendingFirstId = entry.id;
      }
      continue;
    }
    if (message.role === "user") {
      ordinal++;
      note(entry.id);
      pendingFirstId = null;
    } else {
      if (message.role === "assistant" && pendingFirstId !== null) {
        ordinal++;
        note(`${SYNTH_USER_ID_PREFIX}${pendingFirstId}`);
        pendingFirstId = null;
      }
      ordinal++;
      note(entry.id);
    }
    if (found.size === wanted.size) {
      onLocatedInPrefix?.();
      return found;
    }
  }
  if (pendingFirstId !== null) {
    ordinal++;
    note(`${SYNTH_USER_ID_PREFIX}${pendingFirstId}`);
  }
  return found;
}

// ../plugin/src/features/magic-context/dreamer/storage-task-schedule.ts
function toRow(r) {
  return {
    projectPath: r.project_path,
    task: r.task,
    lastRunAt: r.last_run_at,
    nextDueAt: r.next_due_at,
    schedule: r.schedule ?? null,
    lastStatus: r.last_status ?? null,
    lastError: r.last_error,
    retryCount: r.retry_count ?? 0,
    taskStateJson: r.last_checked_commit ?? null,
    lastCheckedCommit: r.last_checked_commit ?? null,
    lastBroadRunAt: r.last_broad_run_at ?? null,
    retrospectiveWatermarkMs: r.retrospective_watermark_ms ?? null
  };
}
var SELECT_COLUMNS = "project_path, task, last_run_at, next_due_at, schedule, last_status, last_error, retry_count, last_checked_commit, last_broad_run_at, retrospective_watermark_ms";
function getTaskScheduleState(db, projectPath, task) {
  const row = db.prepare(`SELECT ${SELECT_COLUMNS} FROM task_schedule_state WHERE project_path = ? AND task = ?`).get(projectPath, task);
  return row ? toRow(row) : null;
}
function getFailingDreamTasks(db, projectPath) {
  return db.prepare(`SELECT ${SELECT_COLUMNS} FROM task_schedule_state
              WHERE project_path = ? AND last_status = 'failed'
                AND last_error IS NOT NULL AND last_error <> ''
              ORDER BY task`).all(projectPath).map((row) => ({
    task: row.task,
    error: row.last_error ?? "",
    lastSucceededAt: row.last_run_at,
    retryCount: row.retry_count ?? 0
  }));
}
function getSkippedDreamTasks(db, projectPath) {
  return db.prepare(`
        SELECT task, last_error FROM task_schedule_state
        WHERE project_path = ? AND last_status = 'skipped' AND last_error IS NOT NULL AND last_error <> ''
        ORDER BY task`).all(projectPath).map((row) => `${row.task}: ${row.last_error}`);
}
function getMostRecentTaskRunAt(db, projectPath) {
  const row = db.prepare("SELECT MAX(last_run_at) AS max_at FROM task_schedule_state WHERE project_path = ?").get(projectPath);
  const value = row?.max_at ?? null;
  return typeof value === "number" && value > 0 ? value : null;
}
function pruneNonCanonicalTaskRows(db, projectPath, canonicalTasks) {
  if (canonicalTasks.length === 0)
    return 0;
  const placeholders = canonicalTasks.map(() => "?").join(", ");
  const result = db.prepare(`DELETE FROM task_schedule_state WHERE project_path = ? AND task NOT IN (${placeholders})`).run(projectPath, ...canonicalTasks);
  return Number(result.changes ?? 0);
}
function deleteTaskScheduleRowsForProject(db, projectPath) {
  const result = db.prepare("DELETE FROM task_schedule_state WHERE project_path = ?").run(projectPath);
  return Number(result.changes ?? 0);
}
function seedTaskScheduleState(db, projectPath, task, nextDueAt, lastRunAt, schedule) {
  db.prepare("INSERT INTO task_schedule_state (project_path, task, last_run_at, next_due_at, schedule, last_status, last_error, retry_count) VALUES (?, ?, ?, ?, ?, NULL, NULL, 0) ON CONFLICT(project_path, task) DO NOTHING").run(projectPath, task, lastRunAt, nextDueAt, schedule);
}
function writeTaskScheduleState(db, row) {
  const broadCycleUpdate = row.lastBroadRunAt === undefined ? "last_broad_run_at = task_schedule_state.last_broad_run_at" : "last_broad_run_at = excluded.last_broad_run_at";
  db.prepare(`INSERT INTO task_schedule_state
           (project_path, task, last_run_at, next_due_at, schedule, last_status, last_error, retry_count, last_checked_commit, last_broad_run_at, retrospective_watermark_ms)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(project_path, task) DO UPDATE SET
           last_run_at          = excluded.last_run_at,
           next_due_at          = excluded.next_due_at,
           schedule             = excluded.schedule,
           last_status          = excluded.last_status,
           last_error           = excluded.last_error,
           retry_count          = excluded.retry_count,
           last_checked_commit  = COALESCE(excluded.last_checked_commit, task_schedule_state.last_checked_commit),
           ${broadCycleUpdate},
           retrospective_watermark_ms = COALESCE(excluded.retrospective_watermark_ms, task_schedule_state.retrospective_watermark_ms)`).run(row.projectPath, row.task, row.lastRunAt, row.nextDueAt, row.schedule, row.lastStatus, row.lastError, row.retryCount, row.taskStateJson ?? row.lastCheckedCommit ?? null, row.lastBroadRunAt ?? null, row.retrospectiveWatermarkMs ?? null);
}
function writeTaskStateJson(db, projectPath, task, taskStateJson) {
  db.prepare(`INSERT INTO task_schedule_state (project_path, task, last_checked_commit)
         VALUES (?, ?, ?)
         ON CONFLICT(project_path, task) DO UPDATE SET last_checked_commit = excluded.last_checked_commit`).run(projectPath, task, taskStateJson);
}
function isRetrospectiveWindowProcessed(db, projectPath, windowKey) {
  const row = db.prepare("SELECT 1 AS one FROM retrospective_processed_windows WHERE project_path = ? AND window_key = ?").get(projectPath, windowKey);
  return row != null;
}
function recordRetrospectiveWindowProcessed(db, projectPath, windowKey) {
  db.prepare("INSERT INTO retrospective_processed_windows (project_path, window_key, processed_at) VALUES (?, ?, ?) ON CONFLICT(project_path, window_key) DO NOTHING").run(projectPath, windowKey, Date.now());
}

// ../plugin/src/features/magic-context/dreamer/curate-category-rotation.ts
var CURATE_MEMORY_CATEGORIES = V2_MEMORY_CATEGORIES;
var LEGACY_CURATE_CATEGORY_BUCKETS = {
  ARCHITECTURE_DECISIONS: "ARCHITECTURE",
  CONFIG_DEFAULTS: "CONFIG_VALUES",
  ENVIRONMENT: "CONFIG_VALUES",
  KNOWN_ISSUES: "CONSTRAINTS",
  USER_DIRECTIVES: "PROJECT_RULES",
  USER_PREFERENCES: "PROJECT_RULES",
  WORKFLOW_RULES: "PROJECT_RULES"
};
function curateCategoryForMemoryCategory(category) {
  return isCurateMemoryCategory(category) ? category : LEGACY_CURATE_CATEGORY_BUCKETS[category] ?? null;
}
function isCurateMemoryCategory(value) {
  return CURATE_MEMORY_CATEGORIES.includes(value);
}
function parseTaskState(raw) {
  if (!raw)
    return {};
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : {};
  } catch {
    return {};
  }
}
function normalizedCursor(value) {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 ? value % CURATE_MEMORY_CATEGORIES.length : 0;
}
function readState(db, projectIdentity) {
  return parseTaskState(getTaskScheduleState(db, projectIdentity, "curate")?.taskStateJson);
}
function categoryStartIndex(state, populated) {
  const active = state.curate?.activeCategory;
  if (isCurateMemoryCategory(active)) {
    const activeIndex = CURATE_MEMORY_CATEGORIES.indexOf(active);
    return populated.has(active) ? activeIndex : (activeIndex + 1) % CURATE_MEMORY_CATEGORIES.length;
  }
  return normalizedCursor(state.curate?.cursor);
}
function peekCurateCategoryScope(db, projectIdentity, memories) {
  const populated = new Set(memories.map((memory) => curateCategoryForMemoryCategory(memory.category)).filter((category) => category !== null));
  const start = categoryStartIndex(readState(db, projectIdentity), populated);
  for (let offset = 0;offset < CURATE_MEMORY_CATEGORIES.length; offset += 1) {
    const category = CURATE_MEMORY_CATEGORIES[(start + offset) % CURATE_MEMORY_CATEGORIES.length];
    const scoped = memories.filter((memory) => curateCategoryForMemoryCategory(memory.category) === category);
    if (scoped.length > 0)
      return { category, memories: scoped };
  }
  return null;
}
function beginCurateCategoryRun(db, projectIdentity, memories) {
  const scope = peekCurateCategoryScope(db, projectIdentity, memories);
  if (!scope)
    return null;
  const state = readState(db, projectIdentity);
  writeTaskStateJson(db, projectIdentity, "curate", JSON.stringify({
    ...state,
    curate: {
      cursor: normalizedCursor(state.curate?.cursor),
      activeCategory: scope.category
    }
  }));
  return scope;
}
function curateTaskStateAfterCategoryTurn(db, projectIdentity, category) {
  const state = readState(db, projectIdentity);
  return JSON.stringify({
    ...state,
    curate: {
      cursor: (CURATE_MEMORY_CATEGORIES.indexOf(category) + 1) % CURATE_MEMORY_CATEGORIES.length
    }
  });
}
function getActiveCurateCategory(db, projectIdentity) {
  const active = readState(db, projectIdentity).curate?.activeCategory;
  return isCurateMemoryCategory(active) ? active : null;
}
function getCurateCategoryScopeRefusal(args) {
  if (args.requestedCategory && args.requestedCategory !== args.scope) {
    return `Error: Curate scope is ${args.scope}; ${args.action} cannot target category ${args.requestedCategory}.`;
  }
  for (const id of args.ids ?? []) {
    const category = args.categoryForId(id);
    if (category && category !== args.scope) {
      return `Error: Curate scope is ${args.scope}; memory ID ${id} is outside the scoped category.`;
    }
  }
  return null;
}

// ../plugin/src/features/magic-context/dreamer/memory-claim-safety.ts
var POLICY_SENTENCE_START = /(?:^|[.!?]\s+|\n\s*)(?:[-*]\s+|\d+[.)]\s+)?(?:you\s+|we\s+)?(?:must(?:\s+not)?|never|always|do\s+not|don't|shall\s+not)\b/i;
var ACTOR_POLICY = /\b(?:you|we|agents?|masons?|workers?|operators?|users?|maintainers?)\s+(?:must(?:\s+not)?|should(?:\s+not)?|need\s+to|shall(?:\s+not)?|cannot|can't|may\s+not)\b/i;
var BEHAVIORAL_WHEN_CLAUSE = /\bwhen\s+(?:you(?:'re|\s+are)?|we(?:'re|\s+are)?|told|asked|requested|working|debugging|reviewing|checking|verifying|investigating|using|running|editing|changing)\b/i;
var WORKFLOW_IMPERATIVE = /(?:^|[.!?]\s+|\n\s*)(?:[-*]\s+|\d+[.)]\s+)?(?:please\s+)?(?:run|use|check|ask|avoid|prefer|ensure|keep|follow|brief|report|inspect|search|open|read|review|validate|confirm|delegate|stop|start|remember)\b/i;
var DECISION_AUTHORITY = /\b(?:the\s+)?(?:user|operator|maintainer|owner)\s+(?:decides|chooses|approves|has\s+(?:the\s+)?final\s+say)\b/i;
var CHINESE_DIRECTIVE = /(?:^|[。！？；，\n]|(?<!错误|錯誤|错误消息|錯誤訊息|错误信息|錯誤信息|报错|報錯|错误提示|錯誤提示)[：:])\s*(?:[-*•]|\d+[.)、])?\s*[请請]?(?:必[须須]|[务務]必|不得|禁止|[严嚴]禁|切勿|不要|(?:用[户戶]|使用者)明[确確]要求)[^\S\r\n]*[^\s。！？；：，]/u;
function isDirectiveShapedProjectRule(category, content) {
  if (category !== V2_MEMORY_CATEGORIES[0])
    return false;
  const text = content.trim();
  if (!text)
    return false;
  return POLICY_SENTENCE_START.test(text) || ACTOR_POLICY.test(text) || BEHAVIORAL_WHEN_CLAUSE.test(text) || WORKFLOW_IMPERATIVE.test(text) || DECISION_AUTHORITY.test(text) || CHINESE_DIRECTIVE.test(text);
}

// ../plugin/src/features/magic-context/dreamer/curate-memory-safety.ts
var PROJECT_SCOPED_CATEGORIES = new Set(V2_MEMORY_CATEGORIES);
var USER_PROFILE_REFERENCE = /\buser(?:[\s_-]+)(?:profile|preferences?)\b|\bU\d+\b/i;
var CURATE_SAFETY_REFUSAL_REASONS = [
  "missing-active-same-category-successor",
  "user-profile-is-not-project-memory",
  "directive-shaped-project-rule",
  "content-loss"
];
var refusalReasons = new Set(CURATE_SAFETY_REFUSAL_REASONS);
function parseCurateSafetyRefusal(action, output) {
  if (action !== "archive" && action !== "update" && action !== "merge")
    return null;
  const refusal = /^Skipped (archive|update|merge) for memory \[ID: -?\d+(?:, -?\d+)*\]: curate safety refusal \(([a-z,-]+)\); refused=[1-9]\d*\.$/.exec(output.split(`
`, 1)[0] ?? "");
  if (refusal?.[1] !== action || !refusal[2])
    return null;
  const reasons = [...new Set(refusal[2].split(","))];
  return reasons.every((reason) => refusalReasons.has(reason)) ? reasons : null;
}
var refusalCountsBySession = new Map;
function isSurvivingConsolidationTarget(memory, successor, projectIdentity) {
  return successor !== null && successor.id !== memory.id && successor.status === "active" && successor.supersededByMemoryId === null && (successor.expiresAt === null || successor.expiresAt > Date.now()) && projectIdentity(successor) === projectIdentity(memory) && successor.category === memory.category;
}
function assessCurateMutationSafety(args) {
  const { memory, verdict } = args;
  if (verdict === "archive") {
    if (!isSurvivingConsolidationTarget(memory, args.successor, args.projectIdentity)) {
      return {
        memoryId: memory.id,
        verdict,
        reason: "missing-active-same-category-successor"
      };
    }
    if (PROJECT_SCOPED_CATEGORIES.has(memory.category) && USER_PROFILE_REFERENCE.test(args.reason ?? "")) {
      return {
        memoryId: memory.id,
        verdict,
        reason: "user-profile-is-not-project-memory"
      };
    }
  }
  if (isDirectiveShapedProjectRule(memory.category, memory.content)) {
    return {
      memoryId: memory.id,
      verdict,
      reason: "directive-shaped-project-rule"
    };
  }
  if (verdict === "update") {
    const originalChars = memory.content.trim().length;
    const replacementChars = args.replacementContent?.trim().length ?? 0;
    if (replacementChars * 2 < originalChars && !isSurvivingConsolidationTarget(memory, args.successor, args.projectIdentity)) {
      return {
        memoryId: memory.id,
        verdict,
        reason: "content-loss",
        originalChars,
        replacementChars
      };
    }
  }
  return null;
}
function formatCurateSafetyRefusal(verdict, refusals, count) {
  const memoryIds = refusals.map((refusal) => refusal.memoryId).join(", ");
  const reasons = [...new Set(refusals.map((refusal) => refusal.reason))].join(",");
  return `Skipped ${verdict} for memory [ID: ${memoryIds}]: curate safety refusal (${reasons}); refused=${count}.`;
}
function preflightCurateMerge(sources, sessionId) {
  const refusals = sources.flatMap((memory) => {
    const refusal = assessCurateMutationSafety({ memory, verdict: "merge" });
    return refusal ? [refusal] : [];
  });
  if (refusals.length === 0)
    return null;
  let count = 0;
  const guidance = [];
  for (const refusal of refusals) {
    count = recordCurateSafetyRefusal(sessionId, refusal);
    if (curateSafetyRefusalsForMemory(sessionId, refusal.memoryId) >= 3) {
      guidance.push(`Memory [ID: ${refusal.memoryId}] is left as it is for this run. Do not try it again.`);
    }
  }
  return [formatCurateSafetyRefusal("merge", refusals, count), ...guidance].join(`
`);
}
function recordCurateSafetyRefusal(sessionId, refusal) {
  const counts = refusalCountsBySession.get(sessionId) ?? { total: 0, byMemory: new Map };
  const forMemory = (counts.byMemory.get(refusal.memoryId) ?? 0) + 1;
  counts.byMemory.set(refusal.memoryId, forMemory);
  const count = ++counts.total;
  refusalCountsBySession.set(sessionId, counts);
  const lengths = refusal.originalChars === undefined ? "" : ` original_chars=${refusal.originalChars} replacement_chars=${refusal.replacementChars ?? 0}`;
  log2(`[dreamer] curate safety refusal: session_id=${sessionId} memory_id=${refusal.memoryId} verdict=${refusal.verdict} reason=${refusal.reason}${lengths} refused=${count}`);
  return count;
}
function curateSafetyRefusalsForMemory(sessionId, memoryId) {
  return refusalCountsBySession.get(sessionId)?.byMemory.get(memoryId) ?? 0;
}
function takeCurateSafetyRefusalCount(sessionId) {
  const count = refusalCountsBySession.get(sessionId)?.total ?? 0;
  refusalCountsBySession.delete(sessionId);
  return count;
}

// ../plugin/src/features/magic-context/smart-notes/wake-plane.ts
import { join as join3 } from "node:path";
var WAKE_PLANE_CAPABILITY = "wake.create";
var WAKE_PLANE_STATUS_TTL_MS = 5 * 60 * 1000;
var WAKE_PLANE_HANDSHAKE_TIMEOUT_MS = 2000;
var cachedStatus = null;
var inFlightProbe = null;
var catalogProbe = probeWakePlaneCatalog;
var now = () => Date.now();
function connectionFile() {
  return join3(getDataDir(), "cortexkit", "run", "subc-connection.json");
}
async function probeWakePlaneCatalog() {
  const file = connectionFile();
  if (!await connectionFileExists(file)) {
    throw new Error("subc connection is not configured");
  }
  const client = await inRootAsyncContext2(() => SubcClient.connect({
    connectionFile: file,
    handshakeTimeoutMs: WAKE_PLANE_HANDSHAKE_TIMEOUT_MS
  }));
  try {
    return await client.catalogList();
  } finally {
    client.close();
  }
}
function catalogHasWakePlane(entries) {
  return entries.some((entry) => Array.isArray(entry.control_ops) && entry.control_ops.includes(WAKE_PLANE_CAPABILITY));
}
async function probeStatus() {
  try {
    return catalogHasWakePlane(await catalogProbe()) ? "present" : "absent";
  } catch {
    return "unknown";
  }
}
async function wakePlaneStatus() {
  const cached = cachedStatus;
  if (cached && now() < cached.expiresAt)
    return cached.status;
  if (inFlightProbe)
    return await inFlightProbe;
  const startedAt = now();
  const probe = probeStatus().then((status) => {
    cachedStatus = { status, expiresAt: startedAt + WAKE_PLANE_STATUS_TTL_MS };
    return status;
  });
  inFlightProbe = probe;
  try {
    return await probe;
  } finally {
    if (inFlightProbe === probe)
      inFlightProbe = null;
  }
}

// src/embedding-bootstrap.ts
import { statSync as statSync4 } from "node:fs";

// ../plugin/src/plugin/embedding-bootstrap-helpers.ts
import { createHash as createHash3 } from "node:crypto";
var EMBEDDING_AFFECTING_KEYS = new Set([
  "embedding.api_key",
  "embedding.endpoint",
  "embedding.model",
  "embedding.provider",
  "embedding.input_type",
  "embedding.truncate",
  "embedding.dimensions",
  "embedding.max_input_tokens",
  "embedding.query_input_type",
  "embedding.query_instruction",
  "embedding.document_prefix",
  "embedding.fallback_provider",
  "embedding.local_runtime",
  "embedding.local_dtype",
  "subc.connection_file",
  "shadow_embedding.enabled",
  "memory.enabled",
  "memory.git_commit_indexing.enabled",
  "allow_home_project"
]);
var LITERAL_CONFIG_TOKEN_RE = /\{(?:env|file):[^}]+\}/;
function affectsEmbeddingRegistration(path) {
  return [...EMBEDDING_AFFECTING_KEYS].some((field) => field === path || field.startsWith(`${path}.`));
}
function untrustedConfigFieldPaths(detailed) {
  const paths = (detailed.recoveredFieldPaths ?? detailed.recoveredTopLevelKeys).filter(affectsEmbeddingRegistration);
  paths.push(...detailed.substitutionFailures.map((failure) => failure.keyPath).filter(affectsEmbeddingRegistration));
  for (const [key, value] of Object.entries(detailed.config.embedding)) {
    if (typeof value === "string" && LITERAL_CONFIG_TOKEN_RE.test(value)) {
      paths.push(`embedding.${key}`);
    }
  }
  return [...new Set(paths)].sort();
}
var EMBEDDING_WARNING_TERMS = [
  "api_key",
  "endpoint",
  "model",
  "provider",
  "embedding",
  "input_type",
  "truncate",
  "subc",
  "shadow_embedding"
];
var loggedFailureSignatures = new Map;
function sha256Prefix(value, length = 16) {
  return createHash3("sha256").update(value).digest("hex").slice(0, length);
}
function warningLooksEmbeddingRelated(message) {
  const lower = message.toLowerCase();
  return EMBEDDING_WARNING_TERMS.some((term) => lower.includes(term));
}
function isConfigLoadUntrusted(detailed) {
  if (detailed.sources.userConfig === "project-file-parse-error" || detailed.sources.userConfig === "project-file-io-error" || detailed.sources.userConfig === "legacy-config-unmigrated" || detailed.sources.projectConfig === "project-file-parse-error" || detailed.sources.projectConfig === "project-file-io-error" || detailed.sources.projectConfig === "legacy-config-unmigrated") {
    return true;
  }
  for (const failure of detailed.substitutionFailures) {
    if (failure.keyPath === "<unknown>" && warningLooksEmbeddingRelated(failure.message)) {
      return true;
    }
  }
  if (untrustedConfigFieldPaths(detailed).length > 0)
    return true;
  return false;
}
function describeFailure(detailed) {
  const parts = [];
  for (const [source, outcome] of Object.entries(detailed.sources)) {
    if (outcome !== "ok") {
      parts.push(`${source}=${outcome}`);
    }
  }
  if (detailed.substitutionFailures.length > 0) {
    parts.push(`substitution=${detailed.substitutionFailures.map((failure) => `${failure.source}:${failure.keyPath}`).join(",")}`);
  }
  const recovered = detailed.recoveredFieldPaths ?? detailed.recoveredTopLevelKeys;
  if (recovered.length > 0) {
    parts.push(`recovered=${recovered.join(",")}`);
  }
  return parts.length > 0 ? parts.join("; ") : detailed.loadOutcome;
}
function logConfigFailureOnce(projectIdentity, detailed) {
  const signature = sha256Prefix(JSON.stringify({
    outcomes: detailed.sources,
    substitutions: detailed.substitutionFailures.map((failure) => `${failure.source}:${failure.keyPath}:${failure.message}`).sort(),
    recoveredTopLevelKeys: [...detailed.recoveredTopLevelKeys].sort(),
    recoveredFieldPaths: detailed.recoveredFieldPaths?.slice().sort()
  }));
  const existing = loggedFailureSignatures.get(projectIdentity) ?? new Set;
  if (existing.has(signature))
    return;
  existing.add(signature);
  loggedFailureSignatures.set(projectIdentity, existing);
  log2(`[mc][embedding] config load untrusted, preserving last-known-good for ${projectIdentity} — ${describeFailure(detailed)}`);
}
function handleUntrustedLoad(db, projectIdentity, directory, detailed) {
  markProjectLoadUntrusted2(projectIdentity);
  const prior = getProjectEmbeddingSnapshot2(projectIdentity);
  if (prior && !prior.runtimeFingerprint.startsWith("observation:")) {
    logConfigFailureOnce(projectIdentity, detailed);
    return true;
  }
  registerProjectInObservationMode2(db, projectIdentity, directory, detailed.config.embedding, describeFailure(detailed), untrustedConfigMemoryMessage(detailed));
  return true;
}
function untrustedConfigMemoryMessage(detailed) {
  const fields = untrustedConfigFieldPaths(detailed);
  const cause = fields.length > 0 ? `has invalid embedding or project identity settings: ${fields.join(", ")}` : Object.values(detailed.sources).includes("legacy-config-unmigrated") ? "is awaiting config migration" : Object.values(detailed.sources).some((source) => source === "project-file-parse-error" || source === "project-file-io-error") ? "could not be read or parsed" : "has invalid embedding settings";
  return `Cross-session memory is off for this project because magic-context.jsonc ${cause}.`;
}

// ../plugin/src/plugin/embedding-routing.ts
var SYNAPSE_PROBE_TTL_MS = 60000;
var synapseProbeCache = new Map;
function fallbackConfig(config, provider) {
  const raw = config;
  const model = typeof raw.model === "string" ? raw.model.trim() : "";
  const endpoint = typeof raw.endpoint === "string" ? raw.endpoint.trim() : "";
  const apiKey = typeof raw.api_key === "string" ? raw.api_key.trim() : "";
  const inputType = typeof raw.input_type === "string" ? raw.input_type.trim() : "";
  const queryInputType = typeof raw.query_input_type === "string" ? raw.query_input_type.trim() : "";
  const queryInstruction = typeof raw.query_instruction === "string" || raw.query_instruction === false ? raw.query_instruction : undefined;
  const documentPrefix = typeof raw.document_prefix === "string" ? raw.document_prefix : undefined;
  const truncate = typeof raw.truncate === "string" ? raw.truncate.trim() : "";
  const dimensions = typeof raw.dimensions === "number" ? raw.dimensions : undefined;
  const maxInputTokens = typeof raw.max_input_tokens === "number" ? raw.max_input_tokens : undefined;
  if (provider === "off")
    return { provider: "off" };
  if (provider === "openai-compatible") {
    return {
      provider: "openai-compatible",
      model,
      endpoint,
      ...apiKey ? { api_key: apiKey } : {},
      ...inputType ? { input_type: inputType } : {},
      ...queryInputType ? { query_input_type: queryInputType } : {},
      ...queryInstruction !== undefined ? { query_instruction: queryInstruction } : {},
      ...documentPrefix !== undefined ? { document_prefix: documentPrefix } : {},
      ...truncate ? { truncate } : {},
      ...dimensions !== undefined ? { dimensions } : {},
      ...maxInputTokens !== undefined ? { max_input_tokens: maxInputTokens } : {}
    };
  }
  return {
    provider: "local",
    model: model || DEFAULT_LOCAL_EMBEDDING_MODEL,
    local_runtime: raw.local_runtime === "native" || raw.local_runtime === "wasm" ? raw.local_runtime : "auto",
    ...maxInputTokens !== undefined ? { max_input_tokens: maxInputTokens } : {}
  };
}
function synapseOptions(config, subc, projectRoot, session, metadata) {
  return {
    connectionFile: subc.connection_file,
    projectRoot,
    session,
    model: metadata?.model ?? configuredSynapseModel(config),
    ...metadata ? {
      metadata
    } : {}
  };
}
function configuredSynapseModel(config) {
  return config.provider === "synapse" && "model" in config ? config.model?.trim() || undefined : undefined;
}
function probeKey(subc, config) {
  return `${subc.connection_file}\x00${configuredSynapseModel(config) ?? ""}`;
}
function discoverSynapseLane(config, subc, projectRoot, session) {
  const key = probeKey(subc, config);
  const cached = synapseProbeCache.get(key);
  if (cached && cached.expiresAt > Date.now())
    return cached.promise;
  const promise = SynapseEmbeddingProvider.discover(synapseOptions(config, subc, projectRoot, session));
  synapseProbeCache.set(key, { expiresAt: Date.now() + SYNAPSE_PROBE_TTL_MS, promise });
  promise.catch(() => {
    return;
  });
  return promise;
}
function resolvedSynapseConfig(subc, metadata, projectRoot, session) {
  return {
    provider: "synapse",
    model: metadata.model,
    max_input_tokens: metadata.max_tokens,
    synapse_connection_file: subc.connection_file,
    synapse_fingerprint: metadata.fingerprint,
    synapse_table_epoch: metadata.table_epoch,
    ...typeof metadata.dims === "number" ? { synapse_dims: metadata.dims } : {},
    ...metadata.recommended_batch ? { synapse_recommended_batch: metadata.recommended_batch } : {},
    ...metadata.recommended_token_budget ? { synapse_recommended_token_budget: metadata.recommended_token_budget } : {},
    synapse_descriptor: toSynapseLaneDescriptor(metadata),
    ...metadata.provenance !== undefined ? { synapse_provenance: metadata.provenance } : {}
  };
}
async function resolveEmbeddingRouting(args) {
  const config = args.config.embedding;
  const subc = args.config.subc;
  const shadowEnabled = args.config.shadow_embedding?.enabled === true;
  const warnings = [];
  if (config.provider !== "synapse") {
    let shadow = null;
    if (shadowEnabled && config.provider === "off") {
      warnings.push("shadow_embedding is ignored when embedding.provider is off");
    } else if (shadowEnabled && !subc) {
      warnings.push("shadow_embedding requires a subc block; shadow lane is disabled");
    } else if (shadowEnabled && subc) {
      try {
        const metadata = await discoverSynapseLane(config, subc, args.projectRoot, args.session ?? "routing");
        shadow = resolvedSynapseConfig(subc, metadata, args.projectRoot, args.session ?? "routing");
      } catch (error) {
        warnings.push(`shadow_embedding is unavailable; using the primary ${config.provider} lane: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
    return { primary: config, shadow, warnings };
  }
  if (shadowEnabled) {
    warnings.push("shadow_embedding is ignored when the primary provider is synapse");
  }
  const fallbackProvider = config.fallback_provider;
  const fallback = fallbackConfig(config, fallbackProvider);
  if (!subc) {
    warnings.push("embedding.provider synapse requires a subc block; using fallback provider");
    return { primary: fallback, shadow: null, warnings };
  }
  if (!fallbackProvider) {
    warnings.push("embedding.provider synapse requires embedding.fallback_provider; using local fallback");
    return { primary: fallbackConfig(config, "local"), shadow: null, warnings };
  }
  try {
    const metadata = await discoverSynapseLane(config, subc, args.projectRoot, args.session ?? "routing");
    return {
      primary: resolvedSynapseConfig(subc, metadata, args.projectRoot, args.session ?? "routing"),
      shadow: null,
      warnings
    };
  } catch (error) {
    warnings.push(`Synapse is not ready; using embedding.fallback_provider=${fallbackProvider}: ${error instanceof Error ? error.message : String(error)}`);
    log2(`[magic-context] Synapse routing fell back: ${warnings.at(-1)}`);
    return { primary: fallback, shadow: null, warnings };
  }
}

// src/config/index.ts
import { existsSync as existsSync6 } from "node:fs";
var PROTECTED_TAGS_WARNING = 'The "protected_tags" setting is deprecated and ignored. Use "protected_tokens" instead.';
function getProjectConfigPaths(cwd) {
  const basePath = cortexKitProjectConfigBasePath(cwd);
  return [`${basePath}.jsonc`, `${basePath}.json`];
}
function getUserConfigPaths() {
  const basePath = cortexKitUserConfigBasePath();
  return [`${basePath}.jsonc`, `${basePath}.json`];
}
function resolveFirstExisting(paths) {
  return paths.find((path) => existsSync6(path));
}
function resolvePiLegacyFallback(sources) {
  return sources.find((source) => existsSync6(source.path)) ?? null;
}
function loadConfigFile(path, scope) {
  let raw;
  try {
    raw = loadRawConfigFile({ configPath: path, tier: scope });
    if (!raw)
      return null;
  } catch (error) {
    const message = `failed to read config: ${error instanceof Error ? error.message : String(error)}`;
    return {
      path,
      scope,
      config: {},
      warnings: [`${path}: ${message}`],
      parseFailures: [],
      warningDetails: [
        {
          warningClass: CONFIG_WARNING_CLASS.FILE_IO,
          source: scope,
          path,
          message
        }
      ],
      loadOutcome: "project-file-io-error"
    };
  }
  try {
    const substituted = substituteConfigVariables({
      text: raw.text,
      configPath: path,
      isProjectConfig: scope === "project"
    });
    const rejectedKeyPaths = [];
    const parsed = parseJsoncRecovering(substituted.text, {
      onRejectedKey: (keyPath) => rejectedKeyPaths.push(keyPath.join("."))
    });
    const config = parsed.value && typeof parsed.value === "object" && !Array.isArray(parsed.value) ? parsed.value : {};
    const unsafeKeyWarnings = rejectedKeyPaths.map((keyPath) => `Ignored unsafe config key "${keyPath}" (security: prototype-pollution keys are not allowed).`);
    const firstIssue = parsed.issues[0];
    const recovered = firstIssue !== undefined && Object.keys(config).length > 0;
    const parseFailures = firstIssue ? [
      {
        warningClass: CONFIG_WARNING_CLASS.FILE_PARSE,
        source: scope,
        path,
        line: firstIssue.line,
        column: firstIssue.column,
        message: firstIssue.message,
        recovered,
        warning: `${path}:${firstIssue.line}:${firstIssue.column}: ${firstIssue.message}; ${recovered ? "recovered values were applied, but the file must be fixed." : "using defaults for this file."}`
      }
    ] : [];
    return {
      path,
      scope,
      config,
      warnings: [
        ...parseFailures.map((failure) => failure.warning),
        ...raw.warnings.map((warning) => `${path}: ${warning}`),
        ...substituted.warnings.map((warning) => `${path}: ${warning}`),
        ...unsafeKeyWarnings.map((warning) => `${path}: ${warning}`),
        ...unknownDreamTaskWarnings(config, raw.text).map((warning) => `${path}: ${warning}`)
      ],
      parseFailures,
      warningDetails: parseFailures,
      loadOutcome: parseFailures.length > 0 ? "project-file-parse-error" : rejectedKeyPaths.length > 0 ? "schema-recovery" : substituted.warnings.length > 0 ? "substitution-failure" : "ok"
    };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    const warning = `${path}:1:1: ${message}; using defaults for this file.`;
    const failure = {
      warningClass: CONFIG_WARNING_CLASS.FILE_PARSE,
      source: scope,
      path,
      line: 1,
      column: 1,
      message,
      recovered: false,
      warning
    };
    return {
      path,
      scope,
      config: {},
      warnings: [warning],
      parseFailures: [failure],
      warningDetails: [failure],
      loadOutcome: "project-file-parse-error"
    };
  }
}
function isPlainObject4(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
function defineOwnConfigValue(target, key, value) {
  Object.defineProperty(target, key, {
    value,
    enumerable: true,
    configurable: true,
    writable: true
  });
}
function mergeRawConfigs(base, override) {
  const merged = {};
  for (const key of Object.keys(base)) {
    if (isPrototypePollutionKey(key))
      continue;
    defineOwnConfigValue(merged, key, base[key]);
  }
  for (const key of Object.keys(override)) {
    if (isPrototypePollutionKey(key))
      continue;
    const overrideValue = override[key];
    const baseValue = Object.hasOwn(base, key) ? base[key] : undefined;
    const mergedValue = isPlainObject4(baseValue) && isPlainObject4(overrideValue) ? mergeRawConfigs(baseValue, overrideValue) : overrideValue;
    defineOwnConfigValue(merged, key, mergedValue);
  }
  return merged;
}
function parsePiConfig(rawConfig, recoveredTopLevelKeys = [], recoveredFieldPaths = []) {
  const preMigrationWarnings = [];
  if (Object.hasOwn(rawConfig, "clear_reasoning_age")) {
    preMigrationWarnings.push("clear_reasoning_age is deprecated and ignored. Magic Context now keeps reasoning up to a token budget, keep_reasoning_tokens (default 10,000). Remove the key, or set keep_reasoning_tokens to a token count.");
  }
  const configWithoutRemovedAgent = stripRemovedAgentConfig(rawConfig, preMigrationWarnings);
  const hasDeprecatedProtectedTags = Object.hasOwn(rawConfig, "protected_tags");
  if (hasDeprecatedProtectedTags) {
    preMigrationWarnings.push(PROTECTED_TAGS_WARNING);
  }
  const configToMigrate = { ...configWithoutRemovedAgent };
  if (hasDeprecatedProtectedTags) {
    delete configToMigrate.protected_tags;
  }
  const agentMigrated = migrateLegacyAgentEnabledInMemory(configToMigrate, preMigrationWarnings);
  const migratedExperimental = migrateLegacyExperimental(agentMigrated, preMigrationWarnings);
  warnDeprecatedMuralModel(migratedExperimental, preMigrationWarnings);
  warnDeprecatedWindowOverlayPath(migratedExperimental, preMigrationWarnings);
  const migrated = migrateDreamerV2(migratedExperimental, preMigrationWarnings);
  const parsed = MagicContextConfigSchema.safeParse(migrated);
  if (parsed.success) {
    return { config: parsed.data, warnings: preMigrationWarnings };
  }
  const { config, warnings } = recoverSchemaConfig(migrated, parsed, recoveredTopLevelKeys, recoveredFieldPaths);
  return { config, warnings: [...preMigrationWarnings, ...warnings] };
}
function collectPiSchemaIssuePaths(rawConfig) {
  const scratch = [];
  const configToMigrate = { ...stripRemovedAgentConfig(rawConfig, scratch) };
  delete configToMigrate.protected_tags;
  const migrated = migrateDreamerV2(migrateLegacyExperimental(migrateLegacyAgentEnabledInMemory(configToMigrate, scratch), scratch), scratch);
  const parsed = MagicContextConfigSchema.safeParse(migrated);
  if (parsed.success)
    return [];
  return parsed.error.issues.flatMap((issue) => issue.code === "unrecognized_keys" ? issue.keys.map((key) => [...issue.path, key]) : [[...issue.path]]);
}
function loadPiConfig(opts = {}) {
  const detailed = loadPiConfigDetailed(opts);
  return {
    config: detailed.config,
    registrationPromptSurface: detailed.registrationPromptSurface,
    warnings: detailed.warnings,
    loadedFromPaths: detailed.loadedFromPaths,
    configParseFailures: detailed.configParseFailures,
    warningDetails: detailed.warningDetails,
    cacheTtlConfigured: detailed.cacheTtlConfigured,
    hasDeprecatedProtectedTags: detailed.hasDeprecatedProtectedTags
  };
}
function collectEmptyStringPaths(value, prefix = "") {
  if (typeof value === "string") {
    return value === "" && prefix ? [prefix] : [];
  }
  if (Array.isArray(value) || value === null || typeof value !== "object") {
    return [];
  }
  const paths = [];
  for (const [key, child] of Object.entries(value)) {
    const nextPrefix = prefix ? `${prefix}.${key}` : key;
    paths.push(...collectEmptyStringPaths(child, nextPrefix));
  }
  return paths;
}
function bindSubstitutionFailures(loaded) {
  if (loaded.warnings.length === 0 || loaded.loadOutcome !== "substitution-failure") {
    return [];
  }
  const emptyPaths = collectEmptyStringPaths(loaded.config);
  return loaded.warnings.map((message) => {
    const matchedPath = emptyPaths.find((path) => {
      const tail = path.split(".").at(-1) ?? path;
      return message.includes(path) || message.toLowerCase().includes(tail.toLowerCase());
    });
    return {
      keyPath: matchedPath ?? "<unknown>",
      source: loaded.scope,
      message
    };
  });
}
function combinedOutcome(args) {
  const sourceOutcomes = Object.values(args.sources);
  if (sourceOutcomes.includes("project-file-parse-error"))
    return "project-file-parse-error";
  if (sourceOutcomes.includes("project-file-io-error"))
    return "project-file-io-error";
  if (sourceOutcomes.includes("legacy-config-unmigrated"))
    return "legacy-config-unmigrated";
  if (args.recoveredTopLevelKeys.length > 0)
    return "schema-recovery";
  if (args.substitutionFailures.length > 0)
    return "substitution-failure";
  return "ok";
}
function loadPiConfigDetailed(opts = {}, applyRuntimeGlobals = true) {
  const cwd = opts.cwd ?? process.cwd();
  const loadedFiles = [];
  const warnings = [];
  const legacySources = resolveLegacyConfigSources(cwd);
  const harnessLegacy = resolveLegacyConfigSourcesForHarness(cwd, "pi");
  const projectPath = resolveFirstExisting(getProjectConfigPaths(cwd));
  const projectLegacyFallback = projectPath ? null : resolvePiLegacyFallback(harnessLegacy.project);
  const projectReadPath = projectPath ?? projectLegacyFallback?.path;
  if (projectReadPath) {
    const loaded = loadConfigFile(projectReadPath, "project");
    if (loaded)
      loadedFiles.push(loaded);
  }
  const legacyProjectUnmigrated = !projectPath && !projectLegacyFallback && legacySources.project.some((source) => existsSync6(source.path));
  const userPath = resolveFirstExisting(getUserConfigPaths());
  const userLegacyFallback = userPath ? null : resolvePiLegacyFallback(harnessLegacy.user);
  const userReadPath = userPath ?? userLegacyFallback?.path;
  if (userReadPath) {
    const loaded = loadConfigFile(userReadPath, "user");
    if (loaded)
      loadedFiles.push(loaded);
  }
  const legacyUserUnmigrated = !userPath && !userLegacyFallback && legacySources.user.some((source) => existsSync6(source.path));
  if (userLegacyFallback) {
    warnings.push(`[user config] reading legacy config from ${userLegacyFallback.path} until migration completes; run \`npx @cortexkit/magic-context doctor\` to consolidate into the shared CortexKit location.`);
  } else if (legacyUserUnmigrated) {
    warnings.push("[user config] legacy Magic Context config exists but the shared CortexKit config is absent; embedding registration is paused until config migration completes.");
  }
  if (projectLegacyFallback) {
    warnings.push(`[project config] reading legacy config from ${projectLegacyFallback.path} until migration completes; run \`npx @cortexkit/magic-context doctor\` to consolidate into the shared CortexKit location.`);
  } else if (legacyProjectUnmigrated) {
    warnings.push("[project config] legacy Magic Context config exists but the shared CortexKit config is absent; embedding registration is paused until config migration completes.");
  }
  const mergeFiles = [...loadedFiles].sort((a, b) => {
    if (a.scope === b.scope)
      return 0;
    return a.scope === "user" ? -1 : 1;
  });
  const removedConfigWarnings = [];
  const userRaw = stripRemovedAgentConfig(mergeFiles.find((f) => f.scope === "user")?.config ?? {}, removedConfigWarnings);
  const projectLayer = mergeFiles.find((f) => f.scope === "project");
  let projectRaw = {};
  for (const loaded of mergeFiles) {
    const prefix = loaded.scope === "user" ? "[user config]" : "[project config]";
    warnings.push(...loaded.warnings.map((warning) => `${prefix} ${warning}`));
    if (loaded.scope !== "project")
      continue;
    projectRaw = stripRemovedAgentConfig(loaded.config, removedConfigWarnings);
    for (const warning of stripUnsafeProjectConfigFields(projectRaw)) {
      warnings.push(`${prefix} ${warning}`);
    }
  }
  warnings.push(...removedConfigWarnings.map((warning) => `[config] ${warning}`));
  const profileResolution = resolveConfigProfile({ userRaw, projectRaw });
  warnings.push(...profileResolution.warnings.map((warning) => `[config] ${warning}`));
  const trustedProfiledRaw = mergeRawConfigs(profileResolution.userBase, profileResolution.overlay);
  let rawConfig = trustedProfiledRaw;
  const trustedBaseConfig = parsePiConfig(trustedProfiledRaw).config;
  let projectRestoredTopLevelKeys = [];
  let projectRestoredFieldPaths = [];
  if (projectLayer) {
    rawConfig = mergeRawConfigs(rawConfig, profileResolution.projectBase);
    for (const warning of dropInheritedEmbeddingKeyOnRedirect(projectRaw, rawConfig, profileResolution.userBase)) {
      warnings.push(`[project config] ${warning}`);
    }
    for (const warning of constrainProjectThresholdOverrides({
      mergedRaw: rawConfig,
      projectRaw: profileResolution.projectBase,
      trustedBaseConfig
    })) {
      warnings.push(`[project config] ${warning}`);
    }
    const restoredOverProject = restoreTrustedValuesOverInvalidProjectValues({
      mergedRaw: rawConfig,
      trustedRaw: trustedProfiledRaw,
      projectRaw: profileResolution.projectBase,
      collectIssuePaths: collectPiSchemaIssuePaths
    });
    for (const warning of restoredOverProject.warnings) {
      warnings.push(`[project config] ${warning}`);
    }
    projectRestoredTopLevelKeys = restoredOverProject.restoredTopLevelKeys;
    projectRestoredFieldPaths = restoredOverProject.restoredFieldPaths;
  }
  const hasDeprecatedProtectedTags = Object.hasOwn(userRaw, "protected_tags") || Object.hasOwn(projectRaw, "protected_tags") || Object.hasOwn(rawConfig, "protected_tags");
  const recoveredTopLevelKeys = [];
  const recoveredFieldPaths = [];
  const cacheTtlConfigured = Object.hasOwn(rawConfig, "cache_ttl");
  const parsed = parsePiConfig(rawConfig, recoveredTopLevelKeys, recoveredFieldPaths);
  for (const path of projectRestoredFieldPaths) {
    if (!recoveredFieldPaths.includes(path))
      recoveredFieldPaths.push(path);
  }
  Object.defineProperty(parsed.config, "cacheTtlConfigured", {
    value: cacheTtlConfigured
  });
  for (const key of projectRestoredTopLevelKeys) {
    if (!recoveredTopLevelKeys.includes(key))
      recoveredTopLevelKeys.push(key);
  }
  attachProtectedTokensTierOverrides(parsed.config, {
    trustedUser: trustedBaseConfig.protected_tokens,
    project: projectLayer ? profileResolution.projectBase.protected_tokens : undefined
  });
  if (profileResolution.activeProfile)
    parsed.config.profile = profileResolution.activeProfile;
  if (applyRuntimeGlobals) {
    setOutputReserveConfig(parsed.config.output_reserve);
  }
  applyCommitRetentionRecovery(parsed.config, recoveredFieldPaths, parsed.warnings);
  warnings.push(...parsed.warnings.map((warning) => `[merged config] ${warning}`));
  const substitutionFailures = loadedFiles.flatMap(bindSubstitutionFailures);
  const userLoaded = loadedFiles.find((loaded) => loaded.scope === "user");
  const projectLoaded = loadedFiles.find((loaded) => loaded.scope === "project");
  const configParseFailures = loadedFiles.flatMap((loaded) => loaded.parseFailures);
  const warningDetails = [
    ...loadedFiles.flatMap((loaded) => loaded.warningDetails),
    ...parsed.warnings.map((message) => ({
      warningClass: CONFIG_WARNING_CLASS.INVALID_LEAF,
      message
    }))
  ];
  const sources = {
    userConfig: userLoaded?.loadOutcome ?? (legacyUserUnmigrated ? "legacy-config-unmigrated" : "ok"),
    projectConfig: projectLoaded?.loadOutcome ?? (legacyProjectUnmigrated ? "legacy-config-unmigrated" : "ok")
  };
  return {
    config: parsed.config,
    registrationPromptSurface: trustedBaseConfig.prompt_surface,
    warnings,
    loadedFromPaths: loadedFiles.map((loaded) => loaded.path),
    loadOutcome: combinedOutcome({
      sources,
      substitutionFailures,
      recoveredTopLevelKeys
    }),
    sources,
    substitutionFailures,
    recoveredTopLevelKeys,
    recoveredFieldPaths,
    configParseFailures,
    warningDetails,
    cacheTtlConfigured,
    hasDeprecatedProtectedTags
  };
}

// src/embedding-bootstrap.ts
var ENGINE_MODEL_LIFETIME_MS = 15 * 60 * 1000;
var registrationFingerprintsByDatabase = new WeakMap;
var registeredIdentitiesByDatabase = new WeakMap;
function configCandidatePaths(directory, loadedPaths) {
  const projectBase = cortexKitProjectConfigBasePath(directory);
  const userBase = cortexKitUserConfigBasePath();
  return [
    `${projectBase}.jsonc`,
    `${projectBase}.json`,
    `${userBase}.jsonc`,
    `${userBase}.json`,
    ...loadedPaths
  ].filter((path, index, paths) => paths.indexOf(path) === index);
}
function configFingerprint(paths) {
  return paths.map((path) => {
    try {
      const stat = statSync4(path);
      return `${path}:${stat.size}:${stat.mtimeMs}`;
    } catch {
      return `${path}:missing`;
    }
  }).join("|");
}
function unregisterPiProjectEmbeddings(db) {
  const disposals = [...registeredIdentitiesByDatabase.get(db) ?? []].map((identity) => unregisterProjectEmbedding2(identity));
  registeredIdentitiesByDatabase.delete(db);
  registrationFingerprintsByDatabase.get(db)?.clear();
  return Promise.all(disposals).then(() => {});
}
function shutdownPiProjectEmbeddings(db) {
  return Promise.all([
    unregisterPiProjectEmbeddings(db),
    awaitEmbeddingProviderDisposals2()
  ]).then(() => {});
}
async function ensureProjectRegisteredFromPiDirectory(directory, db, options = {}) {
  const detailed = loadPiConfigDetailed({ cwd: directory });
  const projectIdentity = resolveProjectIdentityForSession(directory, detailed.config.allow_home_project);
  if (!projectIdentity)
    return;
  let registrationFingerprints = registrationFingerprintsByDatabase.get(db);
  if (!registrationFingerprints) {
    registrationFingerprints = new Map;
    registrationFingerprintsByDatabase.set(db, registrationFingerprints);
  }
  const cached = registrationFingerprints.get(projectIdentity);
  if (!options.preflightLocalPooling && cached && Date.now() < cached.expiresAt && configFingerprint(cached.paths) === cached.fingerprint) {
    await drainProjectEmbeddingIdentityMaintenance2(db, projectIdentity);
    return;
  }
  if (isConfigLoadUntrusted(detailed)) {
    handleUntrustedLoad(db, projectIdentity, directory, detailed);
    return;
  }
  const routing = await resolveEmbeddingRouting({
    config: detailed.config,
    projectRoot: directory,
    session: `bootstrap:${projectIdentity}`
  });
  for (const warning of routing.warnings) {
    log2(`[magic-context] ${warning}`);
  }
  const features = {
    memoryEnabled: detailed.config.memory.enabled,
    gitCommitEnabled: detailed.config.memory.git_commit_indexing.enabled
  };
  if (options.preflightLocalPooling && routing.primary.provider === "local") {
    await preflightLocalEmbeddingPooling(routing.primary.model ?? "Xenova/all-MiniLM-L6-v2");
  }
  let registered = registeredIdentitiesByDatabase.get(db);
  if (!registered) {
    registered = new Set;
    registeredIdentitiesByDatabase.set(db, registered);
  }
  registered.add(projectIdentity);
  registerProjectEmbedding2(db, projectIdentity, routing.primary, features, directory);
  if (routing.shadow) {
    registerProjectShadowEmbedding2(db, projectIdentity, routing.shadow, directory);
  } else {
    unregisterProjectShadowEmbedding2(projectIdentity);
  }
  const configuredProvider = detailed.config.embedding.provider;
  const canDiscover = Boolean(detailed.config.subc) && (configuredProvider === "synapse" ? Boolean(detailed.config.embedding.fallback_provider) : configuredProvider !== "off" && detailed.config.shadow_embedding?.enabled === true);
  const discoveryFailed = canDiscover && (configuredProvider === "synapse" ? routing.primary.provider !== "synapse" : routing.shadow === null);
  if (!discoveryFailed) {
    const fingerprintPaths = configCandidatePaths(directory, detailed.loadedFromPaths);
    registrationFingerprints.set(projectIdentity, {
      paths: fingerprintPaths,
      fingerprint: configFingerprint(fingerprintPaths),
      expiresAt: canDiscover ? Date.now() + ENGINE_MODEL_LIFETIME_MS : Number.POSITIVE_INFINITY
    });
  } else {
    registrationFingerprints.delete(projectIdentity);
  }
}

// src/omp-mentions.ts
function neutralizeOmpMentions(text) {
  return text.replace(/(^|[\s([{<"'`])@/g, "$1⁠@");
}
function restoreOmpMentions(value) {
  if (typeof value === "string")
    return value.replaceAll("⁠@", "@");
  if (Array.isArray(value))
    return value.map(restoreOmpMentions);
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(Object.entries(value).map(([key, entry]) => [
      key,
      restoreOmpMentions(entry)
    ]));
  }
  return value;
}

// src/pi-harness-kind.ts
import { existsSync as existsSync7, readFileSync as readFileSync6, realpathSync as realpathSync2 } from "node:fs";
import { dirname as dirname5, join as join4, parse as parse2, resolve as resolve3 } from "node:path";
import { pathToFileURL } from "node:url";
var OMP_UTILS_MODULE = "@oh-my-pi/pi-utils";
var OMP_HOST_PACKAGE = "@oh-my-pi/pi-coding-agent";
var PI_HOST_PACKAGES = new Set([
  "@earendil-works/pi-coding-agent",
  "@mariozechner/pi-coding-agent"
]);
var HARNESS_DETECTION_SLOT = Symbol.for("magic-context.pi.harness-detection");
var HARNESS_DETECTION_PROMISE_SLOT = Symbol.for("magic-context.pi.harness-detection-promise");
function hostEntries() {
  const entries = [];
  const seen = new Set;
  for (const candidate of [process.argv[1], process.execPath]) {
    if (!candidate)
      continue;
    const requestedPath = resolve3(candidate);
    let resolvedPath;
    try {
      resolvedPath = realpathSync2(requestedPath);
    } catch {
      resolvedPath = requestedPath;
    }
    if (seen.has(resolvedPath))
      continue;
    seen.add(resolvedPath);
    entries.push({ requestedPath, resolvedPath });
  }
  return entries;
}
function readPackageJson(path) {
  try {
    return JSON.parse(readFileSync6(path, "utf8"));
  } catch {
    return;
  }
}
function nearestPackageJson(entryPath) {
  let directory = dirname5(entryPath);
  const root = parse2(directory).root;
  while (true) {
    const packagePath = join4(directory, "package.json");
    if (existsSync7(packagePath))
      return readPackageJson(packagePath);
    if (directory === root)
      return;
    directory = dirname5(directory);
  }
}
function resolveOmpHostVersion() {
  for (const entry of hostEntries()) {
    const manifest = nearestPackageJson(entry.resolvedPath);
    if (manifest?.name !== OMP_HOST_PACKAGE)
      continue;
    const version = manifest.version;
    return typeof version === "string" && /^\d+\.\d+\.\d+$/.test(version) ? version : undefined;
  }
  return;
}
function ompVersionBefore(version, cutoff) {
  if (version === undefined)
    return false;
  const parts = version.split(".").map(Number);
  for (let index = 0;index < cutoff.length; index++) {
    const part = parts[index] ?? 0;
    const bound = cutoff[index] ?? 0;
    if (part !== bound)
      return part < bound;
  }
  return false;
}
function packageNameDetection(entries) {
  for (const entry of entries) {
    const packageName = nearestPackageJson(entry.resolvedPath)?.name;
    if (packageName === OMP_HOST_PACKAGE) {
      return { kind: "omp", via: "package-name" };
    }
    if (typeof packageName === "string" && PI_HOST_PACKAGES.has(packageName)) {
      return { kind: "pi", via: "package-name" };
    }
  }
  return;
}
function dependencyPackageRoot(entryPath, moduleName) {
  const moduleParts = moduleName.split("/");
  let directory = dirname5(entryPath);
  const root = parse2(directory).root;
  while (true) {
    const packageRoot = join4(directory, "node_modules", ...moduleParts);
    if (existsSync7(join4(packageRoot, "package.json")))
      return packageRoot;
    if (directory === root)
      return;
    directory = dirname5(directory);
  }
}
function importTarget(exportsValue) {
  if (typeof exportsValue === "string")
    return exportsValue;
  if (!exportsValue || typeof exportsValue !== "object")
    return;
  const conditions = exportsValue;
  if (typeof conditions.import === "string")
    return conditions.import;
  if (typeof conditions.default === "string")
    return conditions.default;
  return importTarget(conditions["."]);
}
function hostModuleImportUrl(entryPath) {
  const packageRoot = dependencyPackageRoot(entryPath, OMP_UTILS_MODULE);
  if (!packageRoot)
    return;
  const packageJson = readPackageJson(join4(packageRoot, "package.json"));
  const target = importTarget(packageJson?.exports) ?? (typeof packageJson?.module === "string" ? packageJson.module : typeof packageJson?.main === "string" ? packageJson.main : undefined);
  if (!target?.startsWith("./"))
    return;
  return pathToFileURL(resolve3(packageRoot, target)).href;
}
async function appNameDetection(entries) {
  for (const entry of entries) {
    const moduleUrl = hostModuleImportUrl(entry.resolvedPath);
    if (!moduleUrl)
      continue;
    try {
      const hostUtils = await import(moduleUrl);
      if (hostUtils.APP_NAME === "omp") {
        return { kind: "omp", via: "app-name" };
      }
    } catch {}
  }
  return;
}
function executableDetection(entries) {
  for (const entry of entries) {
    const kind = piHarnessKindFromExecutable(entry.requestedPath);
    if (kind !== undefined)
      return { kind, via: "executable-name" };
  }
  return;
}
async function detectPiHarnessKind() {
  const processTitleKind = piHarnessKindFromExecutable(process.title);
  if (processTitleKind !== undefined) {
    return { kind: processTitleKind, via: "process-title" };
  }
  const entries = hostEntries();
  return packageNameDetection(entries) ?? await appNameDetection(entries) ?? executableDetection(entries) ?? { kind: "pi", via: "default" };
}
async function resolvePiHarnessDetection() {
  const processGlobal = globalThis;
  if (processGlobal[HARNESS_DETECTION_SLOT] !== undefined) {
    return processGlobal[HARNESS_DETECTION_SLOT];
  }
  if (processGlobal[HARNESS_DETECTION_PROMISE_SLOT] === undefined) {
    processGlobal[HARNESS_DETECTION_PROMISE_SLOT] = detectPiHarnessKind();
  }
  const pending = processGlobal[HARNESS_DETECTION_PROMISE_SLOT];
  try {
    const detection = await pending;
    processGlobal[HARNESS_DETECTION_SLOT] = detection;
    return detection;
  } finally {
    if (processGlobal[HARNESS_DETECTION_PROMISE_SLOT] === pending) {
      delete processGlobal[HARNESS_DETECTION_PROMISE_SLOT];
    }
  }
}
function resolvePiHarnessKind() {
  const processGlobal = globalThis;
  const memoized = processGlobal[HARNESS_DETECTION_SLOT];
  if (memoized !== undefined)
    return memoized.kind;
  const processTitleKind = piHarnessKindFromExecutable(process.title);
  const entries = hostEntries();
  const detection = (processTitleKind !== undefined ? { kind: processTitleKind, via: "process-title" } : undefined) ?? packageNameDetection(entries) ?? executableDetection(entries);
  if (detection !== undefined) {
    processGlobal[HARNESS_DETECTION_SLOT] = detection;
    return detection.kind;
  }
  return "pi";
}

// src/subagent-startup.ts
var SUBAGENT_STARTUP_ERROR_EVENT = "magic_context_startup_error";
function readSubagentStartupError(event) {
  if (typeof event !== "object" || event === null)
    return;
  const value = event;
  return value.type === SUBAGENT_STARTUP_ERROR_EVENT && typeof value.error === "string" && value.error.length > 0 ? value.error : undefined;
}
async function reportSubagentStartupError(error) {
  await new Promise((resolve) => {
    process.stdout.write(`${JSON.stringify({ type: SUBAGENT_STARTUP_ERROR_EVENT, error })}
`, () => resolve());
  });
}

// src/pi-tui-compat.ts
import { realpathSync as realpathSync3 } from "node:fs";
import { createRequire } from "node:module";
import { pathToFileURL as pathToFileURL2 } from "node:url";
function legacyExports(tui) {
  if (typeof tui?.Box === "function" && typeof tui.Text === "function" && typeof tui.matchesKey === "function" && typeof tui.truncateToWidth === "function" && typeof tui.visibleWidth === "function") {
    return tui;
  }
}
async function loadOmpRowsTui() {
  try {
    const width = await import("@oh-my-pi/pi-tui/text/width");
    const keys = await import("@oh-my-pi/pi-tui/driver/input/keys");
    if (width.visibleWidth && width.truncate && keys.decodeKey) {
      return {
        visibleWidth: width.visibleWidth,
        truncate: width.truncate,
        decodeKey: keys.decodeKey
      };
    }
  } catch {}
}
async function loadDisplayTui() {
  const piPeer = "@earendil-works/pi-tui";
  if ((await resolvePiHarnessDetection()).kind === "omp") {
    const tui = await import("@oh-my-pi/pi-tui").catch(() => {
      return;
    });
    const legacy = legacyExports(tui);
    if (legacy)
      return { legacy };
    if (typeof tui?.createSurface === "function") {
      return { rows: await loadOmpRowsTui() };
    }
  } else if (process.argv[1]) {
    try {
      const hostRequire = createRequire(realpathSync3(process.argv[1]));
      const peerUrl = pathToFileURL2(hostRequire.resolve(piPeer));
      const tui = legacyExports(await import(peerUrl.href));
      if (tui)
        return { legacy: tui };
    } catch {}
  }
  return { legacy: legacyExports(await import(piPeer).catch(() => {
    return;
  })) };
}
var { legacy, rows } = await loadDisplayTui();
var legacyTui = legacy;
var hasOmpRowsTui = rows !== undefined;
var canRenderPiRows = legacyTui !== undefined || hasOmpRowsTui;
function piTerminalRows(host) {
  return "size" in host ? host.size().rows : host.terminal.rows;
}
function piOverlayOptions(width) {
  return {
    overlay: true,
    ...legacyTui && { overlayOptions: { anchor: "center", width } }
  };
}
function matchesKey(...args) {
  if (legacyTui)
    return legacyTui.matchesKey(...args);
  const [data, key] = args;
  const event = rows?.decodeKey(data, { kitty: false, backspaceIsCtrl: false });
  return event?.id === (key === "return" ? "enter" : key);
}
function truncateToWidth(...args) {
  return legacyTui?.truncateToWidth(...args) ?? rows?.truncate(...args) ?? args[0];
}
function visibleWidth(text) {
  return legacyTui?.visibleWidth(text) ?? rows?.visibleWidth(text) ?? text.length;
}

// src/commands/pi-command-utils.ts
var CTX_STATUS_CUSTOM_TYPE = "ctx-status";
var statusLifecycleSignals = new WeakMap;
function registerCtxStatusLifecycleSignal(pi, signal) {
  statusLifecycleSignals.set(pi, signal);
}
function shouldShowCtxStatusDialog(content) {
  return content.rpcDisplay === "dialog" || content.rpcDisplay !== "notification" && content.level !== undefined && content.level !== "info";
}
function resolveSessionId(ctx) {
  const sm = ctx.sessionManager;
  const getSessionId = sm.getSessionId;
  if (typeof getSessionId !== "function")
    return;
  try {
    const id = getSessionId.call(sm);
    return typeof id === "string" && id.length > 0 ? id : undefined;
  } catch {
    return;
  }
}
async function showCtxStatusDialog(ctx, content) {
  if (!canRenderPiRows)
    return false;
  let factoryInvoked = false;
  await ctx.ui.custom((_tui, theme, _keybindings, done) => {
    factoryInvoked = true;
    return new CtxStatusDialog(content, theme, done);
  }, piOverlayOptions(92));
  return factoryInvoked;
}

class CtxStatusDialog {
  content;
  theme;
  done;
  constructor(content, theme, done) {
    this.content = content;
    this.theme = theme;
    this.done = done;
  }
  handleInput(data) {
    if (matchesKey(data, "escape") || matchesKey(data, "ctrl+c") || matchesKey(data, "return")) {
      this.done(undefined);
    }
  }
  invalidate() {}
  render(_width) {
    return [
      this.theme.bold(this.theme.fg(statusTitleColor(this.content.level), `[${this.content.title}]`)),
      "",
      ...this.content.text.split(`
`),
      "",
      this.theme.fg("dim", "Press Enter or Escape to close")
    ];
  }
}
function statusTitleColor(level) {
  switch (level) {
    case "success":
      return "success";
    case "warning":
      return "warning";
    case "error":
      return "error";
    default:
      return "accent";
  }
}
var renderCtxStatusEntry = (entry, _options, theme) => {
  const data = entry?.data;
  if (!legacyTui || !data || typeof data !== "object" || typeof data.title !== "string" || typeof data.text !== "string") {
    return;
  }
  const title = theme.bold(theme.fg(statusTitleColor(data.level), `[${data.title}]`));
  const body = theme.fg("customMessageText", data.text);
  const box = new legacyTui.Box(1, 0, (text) => theme.bg("customMessageBg", text));
  box.addChild(new legacyTui.Text(`${title}
${body}`));
  return box;
};
function registerCtxStatusEntryRenderer(pi) {
  if (typeof pi.registerEntryRenderer !== "function")
    return false;
  try {
    pi.registerEntryRenderer(CTX_STATUS_CUSTOM_TYPE, renderCtxStatusEntry);
    return true;
  } catch {
    return false;
  }
}
async function presentCtxStatusMessage(ctx, content, signal, canShowStatus) {
  if (ctx.mode !== "rpc" || signal?.aborted)
    return;
  const type = content.level === "error" || content.level === "warning" ? content.level : "info";
  if (!shouldShowCtxStatusDialog(content)) {
    if (!signal?.aborted)
      ctx.ui.notify(content.text, type);
    return;
  }
  try {
    const shown = await showCtxStatusDialog(ctx, content);
    if (!shown && !signal?.aborted && canShowStatus?.() !== false)
      ctx.ui.notify(content.text, type);
  } catch (err) {
    if (signal?.aborted || canShowStatus?.() === false)
      return;
    sessionLog2("pi-status", `ctx status dialog failed: ${err instanceof Error ? err.message : String(err)}`);
    ctx.ui.notify(content.text, type);
  }
}
function createCtxStatusSender(pi, ctx, signal, canShowStatus) {
  const lifecycleSignal = statusLifecycleSignals.get(pi);
  const effectiveSignal = signal && lifecycleSignal ? AbortSignal.any([signal, lifecycleSignal]) : signal ?? lifecycleSignal;
  return (content, details) => {
    if (!effectiveSignal?.aborted)
      sendCtxStatusMessage(pi, content, details, ctx, effectiveSignal, canShowStatus);
  };
}
function sendCtxStatusMessage(pi, content, details, ctx, signal, canShowStatus) {
  if (signal?.aborted)
    return;
  if (canShowStatus?.() === false)
    return;
  const data = {
    ...content,
    details: details ?? content.details
  };
  if (typeof pi.appendEntry === "function") {
    pi.appendEntry(CTX_STATUS_CUSTOM_TYPE, data);
  }
  if (ctx)
    presentCtxStatusMessage(ctx, data, signal, canShowStatus);
  sessionLog2("pi-status", `${content.title}: ${content.text}`);
}

// ../plugin/src/hooks/magic-context/event-resolvers.ts
var WRAPUP_WINDOW_UNAVAILABLE = "Cannot run /ctx-wrapup: the model's context window is unknown. Select a model with a configured context window or send a message with that model, then retry.";
function readPersistedWrapupWindow(db, sessionId, modelKey) {
  const { lastUsageContextLimit, lastObservedModelKey } = getOrCreateSessionMeta(db, sessionId);
  if (!isSaneLimit(lastUsageContextLimit) || !lastObservedModelKey)
    return;
  if (modelKey && piModelRefToCanonical(modelKey) !== piModelRefToCanonical(lastObservedModelKey))
    return;
  return { contextLimit: lastUsageContextLimit, modelKey: lastObservedModelKey };
}
var clampWarnSeen = new Set;
function isFinitePositive(v) {
  return typeof v === "number" && Number.isFinite(v) && v > 0;
}
function* modelKeyLookupOrder(modelKey) {
  const slash = modelKey.indexOf("/");
  const providerRefs = slash >= 0 ? modelRefLookupOrder(modelKey) : [];
  let modelId = slash >= 0 ? modelKey.slice(slash + 1) : modelKey;
  while (modelId.length > 0) {
    for (const providerRef of providerRefs) {
      const providerSlash = providerRef.indexOf("/");
      yield `${providerRef.slice(0, providerSlash)}/${modelId}`;
    }
    yield modelId;
    const lastDash = modelId.lastIndexOf("-");
    if (lastDash <= 0)
      break;
    modelId = modelId.slice(0, lastDash);
  }
}
function resolveExecuteThresholdDetail(config, modelKey, fallback, options) {
  if (options?.tokensConfig && isFinitePositive(options.contextLimit)) {
    const contextLimit = options.contextLimit;
    const tokenMatch = resolveTokensMatchWithKey(options.tokensConfig, modelKey);
    if (tokenMatch && isFinitePositive(tokenMatch.value)) {
      const cap = contextLimit * (MAX_EXECUTE_THRESHOLD / 100);
      const effectiveTokens = Math.min(tokenMatch.value, cap);
      if (effectiveTokens < tokenMatch.value) {
        const dedupeKey = `${options.sessionId ?? "__global__"}|${modelKey ?? "__default__"}|${tokenMatch.value}|${cap}`;
        if (!clampWarnSeen.has(dedupeKey)) {
          clampWarnSeen.add(dedupeKey);
          const msg = `execute_threshold_tokens clamped: ${tokenMatch.value} → ${effectiveTokens} (${MAX_EXECUTE_THRESHOLD}% of ${contextLimit}) for ${modelKey ?? "default"}`;
          if (options.sessionId) {
            sessionLog2(options.sessionId, `WARN: ${msg}`);
          } else {
            log2(`[magic-context] WARN: ${msg}`);
          }
        }
      }
      const percentage = effectiveTokens / contextLimit * 100;
      const detail = {
        percentage: Math.min(percentage, MAX_EXECUTE_THRESHOLD),
        mode: "tokens",
        absoluteTokens: Math.floor(effectiveTokens),
        matchedKey: tokenMatch.matchedKey
      };
      if (effectiveTokens < tokenMatch.value) {
        detail.clamped = true;
        detail.configuredValue = tokenMatch.value;
      }
      return detail;
    }
  }
  let resolved;
  let matchedKey;
  if (typeof config === "number") {
    resolved = config;
  } else if (modelKey) {
    let matched;
    for (const candidate of modelKeyLookupOrder(modelKey)) {
      if (typeof config[candidate] === "number") {
        matched = config[candidate];
        matchedKey = candidate;
        break;
      }
    }
    if (matched === undefined && typeof config.default === "number") {
      resolved = config.default;
      matchedKey = "default";
    } else {
      resolved = matched ?? fallback;
    }
  } else if (typeof config.default === "number") {
    resolved = config.default;
    matchedKey = "default";
  } else {
    resolved = fallback;
  }
  if (!Number.isFinite(resolved) || resolved < 0) {
    resolved = fallback;
  }
  const cappedPercentage = Math.min(resolved, MAX_EXECUTE_THRESHOLD);
  const percentageClamped = cappedPercentage < resolved;
  if (percentageClamped) {
    const dedupeKey = `pct|${options?.sessionId ?? "__global__"}|${modelKey ?? "__default__"}|${resolved}`;
    if (!clampWarnSeen.has(dedupeKey)) {
      clampWarnSeen.add(dedupeKey);
      const msg = `execute_threshold clamped ${resolved}% → ${MAX_EXECUTE_THRESHOLD}% for ${modelKey ?? "default"} (capped against the output-reserved safe window; 10% remains for mid-turn growth before the absolute 95% wall)`;
      if (options?.sessionId) {
        sessionLog2(options.sessionId, `WARN: ${msg}`);
      } else {
        log2(`[magic-context] WARN: ${msg}`);
      }
    }
  }
  const detail = {
    percentage: cappedPercentage,
    mode: "percentage",
    matchedKey
  };
  if (percentageClamped) {
    detail.clamped = true;
    detail.configuredValue = resolved;
  }
  return detail;
}
function resolveExecuteThreshold(config, modelKey, fallback, options) {
  return resolveExecuteThresholdDetail(config, modelKey, fallback, options).percentage;
}
function resolveTokensMatchWithKey(tokensConfig, modelKey) {
  if (!tokensConfig) {
    return;
  }
  if (modelKey) {
    for (const candidate of modelKeyLookupOrder(modelKey)) {
      const value = tokensConfig[candidate];
      if (typeof value === "number") {
        return { value, matchedKey: candidate };
      }
    }
  }
  if (typeof tokensConfig.default === "number") {
    return { value: tokensConfig.default, matchedKey: "default" };
  }
  return;
}
function historyBudgetPolicyIdentity(historyBudgetPercentage, executeThresholdPercentage, modelKey, executeThresholdTokens) {
  if (!historyBudgetPercentage)
    return "pdefault";
  const threshold = resolveExecuteThresholdDetail(executeThresholdPercentage ?? 65, modelKey, 65, { tokensConfig: executeThresholdTokens, contextLimit: Number.MAX_SAFE_INTEGER });
  return `p${historyBudgetPercentage}:${threshold.mode}:${threshold.absoluteTokens ?? threshold.percentage}`;
}

// ../plugin/src/features/magic-context/scheduler.ts
var TTL_PATTERN = /^(\d+)([smh])$/;
var NUMERIC_PATTERN = /^\d+$/;
var UNIT_TO_MS = {
  s: 1000,
  m: 60 * 1000,
  h: 60 * 60 * 1000
};
function parseCacheTtl(ttl) {
  const normalizedTtl = ttl.trim();
  if (normalizedTtl.toLowerCase() === "never") {
    return Number.POSITIVE_INFINITY;
  }
  if (NUMERIC_PATTERN.test(normalizedTtl)) {
    return Number(normalizedTtl);
  }
  const match = normalizedTtl.match(TTL_PATTERN);
  if (!match) {
    throw new Error(`Invalid cache TTL format: ${ttl}`);
  }
  const value = Number(match[1]);
  const unit = match[2];
  return value * UNIT_TO_MS[unit];
}
function createScheduler(config) {
  return {
    shouldExecute(sessionMeta, contextUsage, _currentTime, sessionId, modelKey, contextLimit) {
      if (contextUsage.percentage === 0 && sessionMeta.lastResponseTime === 0) {
        return "defer";
      }
      const effectiveContextLimit = contextLimit ?? (contextUsage.percentage > 0 && contextUsage.inputTokens > 0 ? contextUsage.inputTokens / (contextUsage.percentage / 100) : undefined);
      const threshold = resolveExecuteThreshold(config.executeThresholdPercentage, modelKey, 65, {
        tokensConfig: config.executeThresholdTokens,
        contextLimit: effectiveContextLimit,
        sessionId
      });
      if (contextUsage.percentage >= threshold) {
        return "execute";
      }
      return "defer";
    }
  };
}

// ../plugin/src/hooks/magic-context/auto-search-deadline.ts
var AUTO_SEARCH_TIMEOUT_MS = 1000;
var AUTO_SEARCH_VECTOR_TIMEOUT_MS = 200;
var operationDeadlines = new WeakMap;
function autoSearchDeadlineUnixMs(signal) {
  const deadline = signal && operationDeadlines.get(signal);
  return Date.now() + (deadline === undefined ? AUTO_SEARCH_TIMEOUT_MS : Math.max(0, deadline - performance.now()));
}
var skippedTurns = new Map;
function wasAutoSearchSkipped(db, sessionId, messageId) {
  return skippedTurns.get(sessionId)?.get(db)?.has(messageId) ?? false;
}
function clearAutoSearchTimeoutForSession(sessionId) {
  cancelAutoSearchWork(sessionId);
  if (sessionId === undefined)
    skippedTurns.clear();
  else
    skippedTurns.delete(sessionId);
}
function persistAutoSearchSkip(db, sessionId, messageId, reason = "timeout") {
  assertTransformWrite2();
  let turns = skippedTurns.get(sessionId);
  if (!turns) {
    turns = new WeakMap;
    skippedTurns.set(sessionId, turns);
  }
  let messages = turns.get(db);
  if (!messages) {
    messages = new Map;
    turns.set(db, messages);
  }
  const prior = messages.get(messageId);
  if (prior)
    return prior;
  let ok = false;
  try {
    const outcome = appendAutoSearchHintDecision(db, sessionId, {
      messageId,
      decision: "no-hint",
      reason
    });
    ok = outcome.ok && outcome.decision.decision === "no-hint";
  } catch {}
  assertTransformWrite2();
  if (!ok)
    rememberUnpublishedAutoSearchNoHint(sessionId, messageId, reason);
  const persistence = Promise.resolve(ok);
  messages.set(messageId, persistence);
  return persistence;
}
async function withAutoSearchDeadline(operation, startedAt = performance.now()) {
  const deadline = startedAt + AUTO_SEARCH_TIMEOUT_MS;
  const remaining = deadline - performance.now();
  if (remaining <= 0)
    return null;
  const controller = new AbortController;
  operationDeadlines.set(controller.signal, deadline);
  const checkDeadline = () => {
    if (!controller.signal.aborted && performance.now() >= deadline)
      controller.abort();
    return controller.signal.aborted;
  };
  let timer;
  const timeout = new Promise((resolve) => {
    timer = setTimeout(() => {
      resolve(null);
      controller.abort();
    }, remaining);
  });
  try {
    return await Promise.race([
      Promise.resolve().then(() => operation(controller.signal, checkDeadline)).then((result) => {
        if (checkDeadline()) {
          return null;
        }
        return result;
      }),
      timeout
    ]);
  } finally {
    if (timer !== undefined)
      clearTimeout(timer);
  }
}

// ../plugin/src/hooks/magic-context/auto-search-worker-client.ts
import { Worker } from "node:worker_threads";
var pendingRegistrations = new WeakMap;
var pendingTurns = new WeakMap;
async function coalesceAutoSearchTurn(db, sessionId, messageId, operation, replay) {
  let sessions = pendingTurns.get(db);
  if (!sessions) {
    sessions = new Map;
    pendingTurns.set(db, sessions);
  }
  let turns = sessions.get(sessionId);
  if (!turns) {
    turns = new Map;
    sessions.set(sessionId, turns);
  }
  const pending = turns.get(messageId);
  if (pending && !pending.signal.aborted) {
    const result = await pending.promise;
    if (!pending.signal.aborted)
      replay();
    return result;
  }
  const lifecycle = registerAutoSearchWork(sessionId);
  const work = Promise.resolve().then(() => operation(lifecycle.signal));
  const turn = { promise: work, signal: lifecycle.signal };
  turns.set(messageId, turn);
  try {
    return await work;
  } finally {
    lifecycle.done();
    if (turns.get(messageId) === turn)
      turns.delete(messageId);
    if (turns.size === 0)
      sessions.delete(sessionId);
  }
}
function queueAutoSearchRegistration(db, projectPath, register) {
  if (!register)
    return;
  let pending = pendingRegistrations.get(db);
  if (!pending) {
    pending = new Set;
    pendingRegistrations.set(db, pending);
  }
  if (pending.has(projectPath))
    return;
  pending.add(projectPath);
  const timer = inRootAsyncContext2(() => setTimeout(() => {
    if (getProjectEmbeddingSnapshot2(projectPath)) {
      pending.delete(projectPath);
      return;
    }
    Promise.resolve().then(register).catch((error) => log2(`[auto-search] background registration failed: ${error instanceof Error ? error.message : String(error)}`)).finally(() => pending.delete(projectPath));
  }, 0));
  timer.unref?.();
}
function persistAutoSearchDecision(db, sessionId, decision, startedAt) {
  if (performance.now() - startedAt >= AUTO_SEARCH_TIMEOUT_MS)
    return null;
  let outcome;
  try {
    outcome = appendAutoSearchHintDecision(db, sessionId, decision);
  } catch (error) {
    assertTransformWrite2();
    rememberUnpublishedAutoSearchNoHint(sessionId, decision.messageId, decision.decision === "no-hint" ? decision.reason : "error");
    if (!isTransientSqliteError2(error))
      throw error;
    log2(`[auto-search] decision save hit a busy store for session ${sessionId}; serving without a hint and retrying the save on a later pass: ${error instanceof Error ? error.message : String(error)}`);
    return { ok: false, kind: "storage-busy" };
  }
  if (!outcome.ok) {
    assertTransformWrite2();
    rememberUnpublishedAutoSearchNoHint(sessionId, decision.messageId, decision.decision === "no-hint" ? decision.reason : "error");
  } else if (outcome.decision.decision === "no-hint") {
    forgetUnpublishedAutoSearchNoHint(sessionId, decision.messageId);
  }
  return outcome;
}
function retryUnpublishedAutoSearchNoHint(db, sessionId, messageId, startedAt) {
  const reason = getUnpublishedAutoSearchNoHint(sessionId, messageId);
  if (reason === undefined)
    return false;
  try {
    persistAutoSearchDecision(db, sessionId, { messageId, decision: "no-hint", reason }, startedAt);
  } catch (error) {
    assertTransformWrite2();
    log2(`[auto-search] frozen omission save still failed for session ${sessionId}: ${error instanceof Error ? error.message : String(error)}`);
  }
  return true;
}

class AutoSearchBusyError extends Error {
  constructor() {
    super("an earlier auto-search of this session is still running");
    this.name = "AutoSearchBusyError";
  }
}
async function searchAutoHint(db, sessionId, projectPath, query, options, entry = new URL(new URL(import.meta.url).pathname.endsWith(".ts") ? "./auto-search-worker.ts" : "./auto-search-worker.js", import.meta.url)) {
  const messageIndexEpoch = getMessageIndexEpoch(sessionId);
  const messageIndexWasSearchable = isMessageIndexSearchable(sessionId);
  const {
    rerankConfig: _rerankConfig,
    rerankClient: _rerankClient,
    rerankConnectionFile: _rerankConnectionFile,
    onRerankSkipped: _onRerankSkipped,
    captureRerankLanes: _captureRerankLanes,
    ...hintOptions
  } = options;
  const results = await executeAutoSearchWorker(db, sessionId, projectPath, query, { ...hintOptions, explicitSearch: false, rerank: false }, entry, "search");
  return messageIndexWasSearchable && isMessageIndexSearchable(sessionId) && getMessageIndexEpoch(sessionId) === messageIndexEpoch ? results : results.filter((result) => result.source !== "message");
}
var pendingBackfills = new WeakMap;
var searchWorkers = new WeakMap;
var liveSearchWorkers = new Set;
var MAX_IDLE_SEARCH_WORKERS = 4;
var SEARCH_WORKER_IDLE_MS = 5 * 60000;
var MAX_SEARCH_WORKER_CACHE_TTL_MS = 60 * 60000;
function scheduleSearchWorkerExpiry(db, slot) {
  const arm = (delay) => {
    slot.idleTimer = inRootAsyncContext2(() => setTimeout(check, delay));
    slot.idleTimer.unref?.();
  };
  const check = () => {
    const now = Date.now();
    let expires = now;
    try {
      const read = db.prepare("SELECT cache_ttl, last_response_time FROM session_meta WHERE session_id = ?");
      for (const session of slot.searchedSessions) {
        const row = read.get(session);
        if (!row) {
          slot.searchedSessions.delete(session);
          continue;
        }
        if (!row.cache_ttl || !row.last_response_time || row.last_response_time > now)
          continue;
        let ttl;
        try {
          ttl = Math.min(parseCacheTtl(row.cache_ttl), MAX_SEARCH_WORKER_CACHE_TTL_MS);
        } catch {
          continue;
        }
        if (ttl <= SEARCH_WORKER_IDLE_MS)
          continue;
        expires = Math.max(expires, row.last_response_time + ttl);
      }
    } catch {}
    if (expires > now)
      arm(expires - now);
    else
      slot.dispose();
  };
  arm(SEARCH_WORKER_IDLE_MS);
}
var DETACHED_SEARCH_LIMIT_MS = 30000;
var AUTO_SEARCH_WORKER_CLOSE_DEADLINE_MS = 2000;
var workersCreated = 0;
var workersReused = 0;
var searchesSkippedBusy = 0;
async function acquireSearchWorker(db, key, entry, input, signal) {
  const pool = searchWorkers.get(db) ?? new Map;
  searchWorkers.set(db, pool);
  while (!signal.aborted) {
    let slot = pool.get(key);
    if (slot?.busy) {
      if (input.job === "search" && (slot.detached || slot.busySessionId === input.sessionId))
        return "busy";
      const current = slot;
      await new Promise((resolve) => {
        const done = () => {
          signal.removeEventListener("abort", done);
          resolve();
        };
        signal.addEventListener("abort", done, { once: true });
        current.busy?.then(done);
        if (!current.detached)
          current.detachedSignal?.then(done);
        if (signal.aborted)
          done();
      });
      continue;
    }
    const fresh = !slot;
    if (!slot) {
      const worker = inRootAsyncContext2(() => input.job === "backfill" && entry.href === defaultAutoSearchWorkerEntry().href ? reuseWorker(entry, { workerData: input }) : new Worker(entry, { workerData: { ...input, persistent: true } }));
      const shutdown = createWorkerShutdown(worker, "auto-search", AUTO_SEARCH_WORKER_CLOSE_DEADLINE_MS);
      slot = {
        worker,
        searchedSessions: new Set,
        dispose() {
          this.disposed = true;
          clearTimeout(this.idleTimer);
          if (pool.get(key) === this)
            pool.delete(key);
          liveSearchWorkers.delete(this);
          shutdown.close();
          worker.unref();
        }
      };
      workersCreated++;
      pool.set(key, slot);
      liveSearchWorkers.add(slot);
      const current = slot;
      worker.on("error", () => current.dispose());
      worker.on("exit", () => current.dispose());
    } else
      workersReused++;
    clearTimeout(slot.idleTimer);
    const current = slot;
    current.busySessionId = input.sessionId;
    current.detached = false;
    current.busy = new Promise((resolve) => {
      current.release = resolve;
    });
    current.detachedSignal = new Promise((resolve) => {
      current.markDetached = resolve;
    });
    current.worker.ref();
    return { slot: current, fresh };
  }
  return null;
}
function queueAutoSearchBackfill(db, sessionId, projectPath, query) {
  if (isEmbeddingHostBusy2())
    return Promise.resolve();
  const snapshot = getProjectEmbeddingSnapshot2(projectPath);
  if (!snapshot?.enabled || !snapshot.features.memoryEnabled)
    return Promise.resolve();
  const key = `${sessionId}\x00${projectPath}`;
  const pending = pendingBackfills.get(db) ?? new Map;
  pendingBackfills.set(db, pending);
  const prior = pending.get(key);
  if (prior)
    return prior;
  const lifecycle = registerAutoSearchWork(sessionId);
  const work = new Promise((resolve) => {
    const done = () => {
      lifecycle.done();
      pending.delete(key);
      resolve();
    };
    const queued = inRootAsyncContext2(() => setTimeout(() => {
      lifecycle.signal.removeEventListener("abort", cancel);
      if (lifecycle.signal.aborted)
        return done();
      const controller = new AbortController;
      const timeout = setTimeout(() => controller.abort(), 1e4);
      timeout.unref?.();
      executeAutoSearchWorker(db, sessionId, projectPath, query, { signal: AbortSignal.any([controller.signal, lifecycle.signal]) }, new URL(new URL(import.meta.url).pathname.endsWith(".ts") ? "./auto-search-worker.ts" : "./auto-search-worker.js", import.meta.url), "backfill").catch((error) => log2("[auto-search] background backfill failed:", error)).finally(() => {
        clearTimeout(timeout);
        done();
      });
    }, 0));
    const cancel = () => {
      clearTimeout(queued);
      done();
    };
    lifecycle.signal.addEventListener("abort", cancel, { once: true });
    queued.unref?.();
  });
  pending.set(key, work);
  return work;
}
var nextSearchJobId = 0;
async function executeAutoSearchWorker(db, sessionId, projectPath, query, options, entry, job) {
  if (options.signal?.aborted)
    return [];
  const path = getSqliteDatabasePath2(db);
  if (!path)
    throw new Error("auto-search requires a file-backed database for off-thread search");
  const {
    embedQuery,
    isEmbeddingRuntimeEnabled,
    signal: deadlineSignal,
    readMessages: _readMessages,
    searchMessageHistory: _searchMessageHistory,
    stepTimings: _stepTimings,
    onAutoSearchDiagnostics: _onAutoSearchDiagnostics,
    ...serializable
  } = options;
  const lifecycle = registerAutoSearchWork(sessionId);
  const signal = deadlineSignal ? AbortSignal.any([deadlineSignal, lifecycle.signal]) : lifecycle.signal;
  const snapshot = getProjectEmbeddingSnapshot2(projectPath);
  const input = {
    jobId: ++nextSearchJobId,
    job,
    path,
    harness: getHarness2(),
    sessionId,
    projectPath,
    query,
    options: {
      ...serializable,
      autoHint: true,
      backfillMemoryEmbeddings: false,
      countRetrievals: false,
      measurementDisabled: true
    },
    embeddingRuntimeEnabled: isEmbeddingRuntimeEnabled?.() ?? false,
    embeddingHostBusy: isEmbeddingHostBusy2(),
    snapshot,
    deadlineUnixMs: autoSearchDeadlineUnixMs(deadlineSignal)
  };
  let lease;
  try {
    lease = await acquireSearchWorker(db, `${input.harness}\x00${projectPath}\x00${job}\x00${entry.href}`, entry, input, signal);
  } catch (error) {
    lifecycle.done();
    throw error;
  }
  if (!lease) {
    lifecycle.done();
    return [];
  }
  if (lease === "busy") {
    lifecycle.done();
    searchesSkippedBusy++;
    throw new AutoSearchBusyError;
  }
  const { slot, fresh } = lease;
  if (options.autoSearchDiagnostics) {
    options.autoSearchDiagnostics.workerStarted = fresh;
    if (fresh)
      options.autoSearchDiagnostics.pool = "cold";
  }
  const worker = slot.worker;
  const detachable = job === "search" && entry.href === defaultAutoSearchWorkerEntry().href;
  const startedAt = performance.now();
  let detachedAt;
  let ownerVectorMs;
  let abandonTimer;
  return new Promise((resolve, reject) => {
    let settled = false;
    let released = false;
    const settle = (results, error) => {
      if (settled)
        return;
      settled = true;
      if (error)
        reject(error);
      else
        resolve(results);
    };
    const release = (dispose) => {
      if (released)
        return;
      released = true;
      clearTimeout(abandonTimer);
      signal?.removeEventListener("abort", abort);
      lifecycle.signal.removeEventListener("abort", abort);
      lifecycle.done();
      worker.off("message", onMessage);
      worker.off("error", onError);
      worker.off("exit", onExit);
      if (dispose || !detachable)
        slot.dispose();
      else if (!slot.disposed) {
        slot.searchedSessions.add(sessionId);
        scheduleSearchWorkerExpiry(db, slot);
      }
      const free = slot.release;
      slot.busy = undefined;
      slot.release = undefined;
      slot.busySessionId = undefined;
      slot.detached = false;
      slot.detachedSignal = undefined;
      slot.markDetached = undefined;
      free?.();
      const reusable = liveSearchWorkers.delete(slot);
      if (reusable)
        liveSearchWorkers.add(slot);
      const idle = [...liveSearchWorkers].filter((candidate) => !candidate.busy);
      for (const prior of idle.slice(0, Math.max(0, idle.length - MAX_IDLE_SEARCH_WORKERS)))
        prior.dispose();
      worker.unref();
    };
    const finish = (results, error) => {
      settle(results, error);
      release(Boolean(error) || signal.aborted);
    };
    const abort = () => {
      if (lifecycle.signal.aborted || !detachable) {
        finish([]);
        return;
      }
      if (settled)
        return;
      detachedAt = performance.now();
      slot.detached = true;
      slot.markDetached?.();
      settle([]);
      abandonTimer = inRootAsyncContext2(() => setTimeout(() => {
        log2(`[auto-search] session ${sessionId}: search still running ${DETACHED_SEARCH_LIMIT_MS} ms after its deadline; disposing its worker (owner vector wait ${formatMs(ownerVectorMs)})`);
        release(true);
      }, DETACHED_SEARCH_LIMIT_MS));
      abandonTimer.unref?.();
    };
    signal?.addEventListener("abort", abort, { once: true });
    lifecycle.signal.addEventListener("abort", abort, { once: true });
    const onError = (error) => finish([], error);
    const onExit = (code) => finish([], new Error(`auto-search worker exited (${code})`));
    const onMessage = async (reply) => {
      if (released)
        return;
      if (entry.href === defaultAutoSearchWorkerEntry().href && reply.jobId !== input.jobId)
        return;
      if (reply.kind === "diagnostics") {
        if (!settled && options.autoSearchDiagnostics) {
          const workerStarted = options.autoSearchDiagnostics.workerStarted;
          Object.assign(options.autoSearchDiagnostics, reply.diagnostics, {
            workerStarted
          });
        }
        return;
      }
      if (reply.kind === "result" || reply.kind === "error") {
        if (detachedAt !== undefined) {
          logLateSearch(sessionId, performance.now() - detachedAt, detachedAt - startedAt, ownerVectorMs, reply.kind === "result" ? reply.timings : undefined, reply.kind === "error");
          release(reply.kind === "error");
          return;
        }
        if (reply.kind === "error") {
          finish([], new Error(reply.error));
          return;
        }
        if (snapshot && getProjectEmbeddingSnapshot2(projectPath)?.generation !== snapshot.generation)
          finish([]);
        else
          finish(reply.results);
        return;
      }
      if (reply.kind === "messages" || reply.kind === "accepted")
        return;
      const response = { id: reply.id, jobId: input.jobId };
      if (!signal.aborted) {
        const requestedAt = performance.now();
        try {
          if (reply.kind === "query")
            response.result = await (job === "backfill" ? embedTextForProject2(projectPath, reply.text, signal, "query") : boundedHintEmbedding(embedQuery, reply.text, signal)) ?? null;
          else {
            const passage = await embedBatchForProject2(projectPath, reply.texts, signal, reply.purpose);
            const current = getProjectEmbeddingSnapshot2(projectPath);
            response.passage = passage && current ? {
              ...passage,
              providerIdentity: current.providerIdentity,
              runtimeFingerprint: current.runtimeFingerprint,
              dimensions: passage.vectors.find((vector) => vector !== null)?.length ?? null
            } : null;
          }
        } catch (error) {
          response.error = error instanceof Error ? error.message : String(error);
        }
        if (reply.kind === "query")
          ownerVectorMs = performance.now() - requestedAt;
        if (signal.aborted) {
          response.result = undefined;
          response.passage = undefined;
          response.error = undefined;
        }
      }
      response.embeddingHostBusy = isEmbeddingHostBusy2();
      if (!released) {
        try {
          worker.postMessage(response);
        } catch (error) {
          finish([], error instanceof Error ? error : new Error(String(error)));
        }
      }
    };
    worker.on("error", onError);
    worker.on("exit", onExit);
    worker.on("message", onMessage);
    if (signal?.aborted)
      abort();
    else if (!fresh) {
      try {
        worker.postMessage({ kind: "run", input });
      } catch (error) {
        finish([], error instanceof Error ? error : new Error(String(error)));
      }
    }
  });
}
function formatMs(value) {
  return value === undefined ? "n/a" : `${Math.round(value)} ms`;
}
function logLateSearch(sessionId, lateMs, waitedMs, ownerVectorMs, timings, failed) {
  const steps = timings?.steps;
  const warm = timings?.lastPoolWarm;
  const pool = warm ? `last pool refresh ${warm.outcome} in ${formatMs(warm.totalMs)} (probe ${formatMs(warm.probeMs)}, read ${formatMs(warm.readMs)}, decode ${formatMs(warm.decodeMs)}, ${warm.probedRows} rows probed, ${warm.decodedRows} decoded)` : "no pool refresh yet";
  log2(`[auto-search] session ${sessionId}: deadline passed after ${formatMs(waitedMs)}; the search ${failed ? "failed" : "finished"} ${formatMs(lateMs)} later. Steps: message FTS ${formatMs(steps?.messageMs)}, vector wait ${formatMs(steps?.vectorWaitMs)} (owner embedding ${formatMs(ownerVectorMs)}), chunk lane ${formatMs(steps?.chunkMs)} (pool ${steps?.chunkPool ?? "n/a"}), other lanes ${formatMs(steps?.otherLanesMs)}, job ${formatMs(timings?.jobMs)}; ${pool}`);
}
async function boundedHintEmbedding(embed, text, signal) {
  const controller = new AbortController;
  const combined = AbortSignal.any([signal, controller.signal]);
  let timer;
  try {
    return await Promise.race([
      Promise.resolve().then(() => embed?.(text, combined) ?? null),
      new Promise((resolve) => {
        timer = setTimeout(() => {
          resolve(null);
          controller.abort();
        }, AUTO_SEARCH_VECTOR_TIMEOUT_MS);
      })
    ]);
  } finally {
    clearTimeout(timer);
  }
}
function defaultAutoSearchWorkerEntry() {
  return new URL(new URL(import.meta.url).pathname.endsWith(".ts") ? "./auto-search-worker.ts" : "./auto-search-worker.js", import.meta.url);
}
var MESSAGE_WORKER_ACCEPT_TIMEOUT_MS = 400;
var MESSAGE_WORKER_RESULT_TIMEOUT_MS = 30000;
var MESSAGE_SEARCH_WORKER_CLOSE_DEADLINE_MS = 2000;
var messageSearchWorkerFallbacks = new Map;
function searchMessageHistoryOffThread(db, request, entry = defaultAutoSearchWorkerEntry(), deadlines = {}) {
  const fallback = (reason, detail) => {
    messageSearchWorkerFallbacks.set(reason, (messageSearchWorkerFallbacks.get(reason) ?? 0) + 1);
    log2(`[search] message search runs in process (${reason})${detail === undefined ? "" : `: ${detail instanceof Error ? detail.message : String(detail)}`}`);
  };
  const path = getSqliteDatabasePath2(db);
  if (!path) {
    fallback("no-file");
    return Promise.resolve(null);
  }
  const input = {
    job: "messages",
    path,
    harness: getHarness2(),
    sessionId: request.sessionId,
    projectPath: "",
    query: request.query,
    options: {},
    embeddingRuntimeEnabled: false,
    embeddingHostBusy: false,
    snapshot: null,
    messageRequest: request
  };
  return new Promise((resolve) => {
    let settled = false;
    let worker;
    let shutdown;
    let deadline;
    const finish = (outcome, reason, detail) => {
      if (settled)
        return;
      settled = true;
      clearTimeout(deadline);
      if (reason)
        fallback(reason, detail);
      shutdown?.close();
      worker?.unref();
      resolve(outcome);
    };
    const arm = (reason, ms) => {
      clearTimeout(deadline);
      deadline = setTimeout(() => finish(null, reason, `no reply within ${ms} ms`), ms);
      deadline.unref?.();
    };
    try {
      worker = inRootAsyncContext2(() => entry.href === defaultAutoSearchWorkerEntry().href ? reuseWorker(entry, { workerData: input }) : new Worker(entry, { workerData: input }));
      shutdown = createWorkerShutdown(worker, "message-search", MESSAGE_SEARCH_WORKER_CLOSE_DEADLINE_MS);
    } catch (error) {
      finish(null, "start-failed", error);
      return;
    }
    arm("not-accepted", deadlines.acceptMs ?? MESSAGE_WORKER_ACCEPT_TIMEOUT_MS);
    worker.on("message", (reply) => {
      if (reply.kind === "accepted")
        arm("no-result", deadlines.resultMs ?? MESSAGE_WORKER_RESULT_TIMEOUT_MS);
      else if (reply.kind === "messages")
        finish(reply.outcome);
      else if (reply.kind === "error")
        finish(null, "worker-error", reply.error);
    });
    worker.on("error", (error) => finish(null, "worker-error", error));
    worker.on("exit", (code) => finish(null, "exited", `exit code ${code}`));
  });
}

// src/pi-ordinal-alignment.ts
var ALIGNED = { kind: "aligned", offset: 0 };
var resolvedByEntries = new WeakMap;
function inheritPiOrdinalAlignment(sessionId, previous, appended) {
  const cached = resolvedByEntries.get(previous)?.get(sessionId);
  if (cached?.prefixComplete)
    resolvedByEntries.set(appended, new Map([[sessionId, cached]]));
}
var loggedSignatureBySession = new Map;
function readAnchorRows(db, sessionId) {
  const rows = db.prepare("SELECT sequence, start_message, end_message, start_message_id, end_message_id FROM compartments WHERE session_id = ? AND rebase_status != 'unresolved' AND end_message_id IS NOT NULL AND end_message_id != '' ORDER BY sequence DESC LIMIT 2").all(sessionId);
  return rows.filter((row) => {
    if (row === null || typeof row !== "object")
      return false;
    const r = row;
    return typeof r.sequence === "number" && typeof r.start_message === "number" && typeof r.end_message === "number" && typeof r.end_message_id === "string" && r.end_message_id.length > 0;
  });
}
function deriveAlignment(rows, entries, onLocatedInPrefix) {
  const [newest, previous] = rows;
  if (!newest)
    return ALIGNED;
  const checks = [];
  if (newest.start_message_id && newest.start_message_id.length > 0) {
    checks.push({
      label: `compartment ${newest.sequence} start`,
      id: newest.start_message_id,
      stored: newest.start_message
    });
  }
  if (previous) {
    checks.push({
      label: `compartment ${previous.sequence} end`,
      id: previous.end_message_id,
      stored: previous.end_message
    });
  }
  const located = locatePiRawOrdinals(entries, new Set([newest.end_message_id, ...checks.map((check) => check.id)]), onLocatedInPrefix);
  const branchOrdinal = located.get(newest.end_message_id);
  if (branchOrdinal === undefined) {
    return {
      kind: "unanchored",
      offset: 0,
      reason: "anchor-missing",
      detail: `newest compartment ${newest.sequence} ends at stored ordinal ${newest.end_message} on message ${newest.end_message_id}, which the current branch (${entries.length} entries) does not contain`
    };
  }
  const offset = newest.end_message - branchOrdinal;
  for (const check of checks) {
    const ordinal = located.get(check.id);
    if (ordinal === undefined)
      continue;
    if (check.stored - ordinal !== offset) {
      return {
        kind: "unanchored",
        offset: 0,
        reason: "anchors-disagree",
        detail: `newest compartment ${newest.sequence} end ${newest.end_message_id} implies offset ${offset} (stored ${newest.end_message}, branch ${branchOrdinal}) but ${check.label} ${check.id} implies offset ${check.stored - ordinal} (stored ${check.stored}, branch ${ordinal})`
      };
    }
  }
  if (offset === 0)
    return ALIGNED;
  const anchor = {
    anchorId: newest.end_message_id,
    storedOrdinal: newest.end_message,
    branchOrdinal
  };
  return offset > 0 ? { kind: "shifted", offset, ...anchor } : { kind: "behind", offset: 0, ...anchor };
}
function signature(alignment) {
  switch (alignment.kind) {
    case "aligned":
      return "aligned";
    case "shifted":
    case "behind":
      return `${alignment.kind}:${alignment.anchorId}:${alignment.storedOrdinal}:${alignment.branchOrdinal}`;
    case "unanchored":
      return `unanchored:${alignment.detail}`;
    case "unresolved":
      return "unresolved";
  }
}
function describe(alignment) {
  switch (alignment.kind) {
    case "aligned":
      return "pi ordinal alignment: stored ordinals match the branch numbering again";
    case "shifted":
      return `pi ordinal alignment: stored ordinals run ${alignment.offset} ahead of the branch walk (newest compartment end ${alignment.anchorId} stored at ${alignment.storedOrdinal}, branch ordinal ${alignment.branchOrdinal}); numbering the branch from ${alignment.offset + 1} so stored coordinates keep their meaning`;
    case "behind":
      return `pi ordinal alignment: stored ordinals run ${alignment.branchOrdinal - alignment.storedOrdinal} behind the branch walk (newest compartment end ${alignment.anchorId} stored at ${alignment.storedOrdinal}, branch ordinal ${alignment.branchOrdinal}); keeping plain branch numbering`;
    case "unanchored":
      return `pi ordinal alignment: ${alignment.reason}: ${alignment.detail}; historian and native compaction marker paused for this session`;
    case "unresolved":
      return `pi ordinal alignment: unresolved: ${alignment.detail}; historian and native compaction marker paused for this session until the anchors can be read`;
  }
}
function report(sessionId, alignment) {
  const current = signature(alignment);
  const previous = loggedSignatureBySession.get(sessionId);
  if (previous === current)
    return;
  if (previous === undefined && alignment.kind === "aligned")
    return;
  loggedSignatureBySession.set(sessionId, current);
  sessionLog2(sessionId, describe(alignment));
}
function resolvePiOrdinalAlignment(db, sessionId, entries) {
  let rows;
  try {
    rows = readAnchorRows(db, sessionId);
  } catch (error) {
    const unresolved = {
      kind: "unresolved",
      offset: 0,
      detail: `compartment anchor read failed (${error instanceof Error ? error.message : String(error)})`
    };
    report(sessionId, unresolved);
    return unresolved;
  }
  const key = JSON.stringify(rows.map((row) => [
    row.sequence,
    row.start_message,
    row.end_message,
    row.start_message_id,
    row.end_message_id
  ]));
  let bySession = resolvedByEntries.get(entries);
  const cached = bySession?.get(sessionId);
  if (cached && cached.key === key)
    return cached.alignment;
  let prefixComplete = false;
  const alignment = deriveAlignment(rows, entries, () => {
    prefixComplete = true;
  });
  if (!bySession) {
    bySession = new Map;
    resolvedByEntries.set(entries, bySession);
  }
  bySession.set(sessionId, { key, alignment, prefixComplete });
  report(sessionId, alignment);
  return alignment;
}
function resolvePiRawOrdinalOffset(db, sessionId, entries) {
  return resolvePiOrdinalAlignment(db, sessionId, entries).offset;
}
function piRawOrdinalOffsetSource(db, sessionId) {
  return (entries) => resolvePiRawOrdinalOffset(db, sessionId, entries);
}
function resolvePiOrdinalAlignmentForContext(db, sessionId, ctx) {
  const sm = ctx?.sessionManager;
  if (typeof sm?.getBranch !== "function")
    return ALIGNED;
  let entries;
  try {
    entries = sm.getBranch.call(sm);
  } catch {
    return ALIGNED;
  }
  return Array.isArray(entries) ? resolvePiOrdinalAlignment(db, sessionId, entries) : ALIGNED;
}
function isPiOrdinalAlignmentUnanchored(alignment) {
  return alignment.kind === "unanchored" || alignment.kind === "unresolved";
}
function clearPiOrdinalAlignmentSession(sessionId) {
  loggedSignatureBySession.delete(sessionId);
}

// src/pi-child-mode.ts
var CHILD_TOOL_ALLOWLIST = new Set([
  "ctx_search",
  "ctx_reduce",
  "ctx_expand",
  "todowrite"
]);
var CHILD_TAG_SENTENCE = "Messages and tool outputs are tagged with §N§ identifiers (e.g. §1§, §42§).";
var CHILD_TAG_MARKER = "tagged with §N§ identifiers";
function narrowCatalogueForChild(parentNames, isChild) {
  return isChild ? parentNames.filter((name) => CHILD_TOOL_ALLOWLIST.has(name)) : [...parentNames];
}
var tagSentenceLogged = new Set;
function shouldLogTagSentence(sessionId) {
  if (typeof sessionId !== "string" || sessionId.length === 0)
    return false;
  if (tagSentenceLogged.has(sessionId))
    return false;
  tagSentenceLogged.add(sessionId);
  return true;
}
function textOf(value) {
  if (typeof value === "string")
    return value;
  if (Array.isArray(value)) {
    let out = "";
    for (const part of value) {
      if (typeof part === "string")
        out += part;
      else if (part && typeof part === "object" && typeof part.text === "string") {
        out += part.text;
      }
    }
    return out;
  }
  return "";
}
function alreadyTold(messages) {
  for (const message of messages) {
    if (textOf(message?.content).includes(CHILD_TAG_MARKER))
      return true;
  }
  return false;
}
function withAppendedText(message, text) {
  const content = message.content;
  if (typeof content === "string")
    return { ...message, content: `${content}

${text}` };
  if (Array.isArray(content)) {
    return { ...message, content: [...content, { type: "text", text }] };
  }
  return message;
}
function ensureChildTagSentence(result, reduced) {
  if (!result || !Array.isArray(result.messages))
    return result;
  if (!reduced)
    return result;
  if (alreadyTold(result.messages))
    return result;
  for (let index = result.messages.length - 1;index >= 0; index -= 1) {
    const message = result.messages[index];
    if (message?.role !== "user")
      continue;
    const messages = result.messages.slice();
    messages[index] = withAppendedText(message, CHILD_TAG_SENTENCE);
    return { messages };
  }
  return result;
}

// src/pi-tool-publication.ts
var BRIDGE_OWNERS_SYMBOL = Symbol.for("pi-tool-bridge:owners");
var BRIDGE_API_VERSION = 1;
var BRIDGE_OWNER = "magic-context";
var BRIDGE_PUBLISHABLE_TOOL_NAMES = new Set([
  "ctx_search",
  "ctx_memory",
  "ctx_note",
  "ctx_expand",
  "ctx_reduce",
  "todowrite"
]);
function isBridgePublishable(name) {
  return BRIDGE_PUBLISHABLE_TOOL_NAMES.has(name);
}
function bridgeSlot() {
  const holder = globalThis;
  const existing = holder[BRIDGE_OWNERS_SYMBOL];
  if (existing instanceof Map)
    return existing;
  const created = new Map;
  holder[BRIDGE_OWNERS_SYMBOL] = created;
  return created;
}
function publishBridgeTools(key, publication) {
  const slot = bridgeSlot();
  slot.set(key, publication);
  return () => {
    if (slot.get(key) === publication)
      slot.delete(key);
  };
}
function bridgeToolEntries(definitions, names) {
  const entries = [];
  for (const name of names) {
    if (!isBridgePublishable(name))
      continue;
    const definition = definitions.get(name);
    if (!definition)
      continue;
    entries.push({
      name,
      description: definition.description,
      snippet: definition.promptSnippet ?? definition.description,
      parameters: definition.parameters
    });
  }
  return entries;
}

// src/pi-registry.ts
var REGISTRY_KEY = Symbol.for("@cortexkit/magic-context:pi-registry");
var registrations = new Set;
function sessionKeys(ctx) {
  const sessionManager = ctx?.sessionManager;
  const keys = [];
  try {
    const id = sessionManager?.getSessionId?.();
    if (typeof id === "string" && id.length > 0)
      keys.push(id);
  } catch {}
  try {
    const file = sessionManager?.getSessionFile?.();
    if (typeof file === "string" && file.length > 0)
      keys.push(file);
  } catch {}
  return keys;
}
function isBoundChild(ctx) {
  const keys = sessionKeys(ctx);
  if (keys.length === 0)
    return false;
  for (const entry of registrations) {
    for (const key of keys)
      if (entry.bound.has(key))
        return true;
  }
  return false;
}
function resolve4(ctx) {
  const keys = sessionKeys(ctx);
  for (const registration of registrations) {
    if (keys.some((key) => registration.bound.has(key)))
      return registration;
  }
  return registrations.size === 1 ? [...registrations][0] : undefined;
}
function bridgeRefusal(toolName, reason) {
  return {
    content: [
      {
        type: "text",
        text: `Error: '${toolName}' is not available — ${reason}.`
      }
    ],
    details: undefined
  };
}
function registerPiRegistry(options) {
  const registration = {
    dbPath: options.dbPath,
    projectDir: options.projectDir,
    registry: options.registry,
    bound: new Set,
    tools: options.tools ?? new Map
  };
  registrations.add(registration);
  const facade = {
    transformContext: async (event, ctx) => resolve4(ctx)?.registry.transformContext(event, ctx),
    compact: async (ctx) => resolve4(ctx)?.registry.compact(ctx),
    scrubMessage: (message) => {
      for (const entry of registrations)
        entry.registry.scrubMessage(message);
    },
    bindChild: (input) => {
      const keys = [input.childSessionFile].filter((value) => typeof value === "string" && value.length > 0);
      if (keys.length === 0)
        return;
      const matches = [...registrations].filter((entry) => input.cwd === undefined || entry.projectDir === input.cwd);
      const targets = matches.length > 0 ? matches : registrations.size === 1 ? [...registrations] : [];
      for (const entry of targets)
        for (const key of keys)
          entry.bound.add(key);
      log2(`[magic-context][pi] bound child session ${keys[0]} to parent ${input.parentSessionFile ?? "(unknown)"} on ${targets.length} instance(s) — a bound session is served in reduced mode`);
      log2(input.childSessionId ? `[magic-context][pi] child ${input.childSessionId} is served in reduced mode` : "[magic-context][pi] child bound WITHOUT a session id; reduced mode derives from the binding, so it is still served as a child");
    },
    runTool: async (toolName, params, ctx) => {
      if (!CHILD_TOOL_ALLOWLIST.has(toolName)) {
        return {
          content: [
            {
              type: "text",
              text: `Error: '${toolName}' is not available in this session.`
            }
          ],
          details: undefined
        };
      }
      const definition = resolve4(ctx)?.tools.get(toolName);
      if (!definition) {
        return {
          content: [
            {
              type: "text",
              text: `Error: '${toolName}' is not available — Magic Context has no instance serving this session.`
            }
          ],
          details: undefined
        };
      }
      return definition.execute(`child-${toolName}-${Date.now()}`, params, undefined, undefined, ctx);
    },
    clearSession: (sessionId, sessionFile) => {
      for (const entry of registrations) {
        entry.bound.delete(sessionId);
        if (sessionFile !== undefined)
          entry.bound.delete(sessionFile);
        entry.registry.clearSession(sessionId);
      }
    }
  };
  globalThis[REGISTRY_KEY] = facade;
  const bridge = options.bridge;
  const grantedNames = (ctx) => (bridge?.publishableNames(ctx) ?? []).filter(isBridgePublishable);
  const unpublishBridge = bridge ? publishBridgeTools(`${BRIDGE_OWNER}\x00${options.dbPath}\x00${options.projectDir}`, {
    owner: BRIDGE_OWNER,
    apiVersion: BRIDGE_API_VERSION,
    catalogue: (ctx) => resolve4(ctx) === registration ? bridgeToolEntries(registration.tools, grantedNames(ctx)) : [],
    execute: async (name, params, ctx) => {
      if (resolve4(ctx) !== registration) {
        return bridgeRefusal(name, "Magic Context has no instance serving this session");
      }
      if (!grantedNames(ctx).includes(name)) {
        return bridgeRefusal(name, "not available in this session");
      }
      return bridge.execute(name, params, ctx);
    }
  }) : () => {};
  return () => {
    unpublishBridge();
    registrations.delete(registration);
    if (registrations.size === 0)
      delete globalThis[REGISTRY_KEY];
  };
}

// src/pi-todo-settle.ts
import { createHash as createHash4 } from "node:crypto";
var LIVE_WORK_SYMBOL = Symbol.for("pi-host-bridge:live-work");
var wroteThisRun = new Set;
var workedSinceWrite = new Set;
var TODO_TOOL_NAME2 = "todowrite";
var nudgedForDigest = new Map;
function noteTodoWrite(sessionId) {
  if (!sessionId)
    return;
  wroteThisRun.add(sessionId);
  workedSinceWrite.delete(sessionId);
}
function noteToolCall(sessionId, name) {
  if (!sessionId)
    return;
  if (name === TODO_TOOL_NAME2)
    return;
  workedSinceWrite.add(sessionId);
}
function noteRunStart(sessionId) {
  if (!sessionId)
    return;
  wroteThisRun.delete(sessionId);
  workedSinceWrite.delete(sessionId);
}
function forgetTodoSettleState(sessionId) {
  wroteThisRun.delete(sessionId);
  workedSinceWrite.delete(sessionId);
  nudgedForDigest.delete(sessionId);
}
function readLiveWork(ctx) {
  const reader = globalThis[LIVE_WORK_SYMBOL];
  if (typeof reader !== "function")
    return null;
  try {
    const answer = reader(ctx);
    if (!answer || typeof answer !== "object")
      return null;
    const count = Number(answer.count);
    if (!Number.isFinite(count) || count < 0)
      return null;
    const names = answer.names;
    return {
      count: Math.trunc(count),
      names: Array.isArray(names) ? names.filter((name) => typeof name === "string") : []
    };
  } catch {
    return null;
  }
}
var TODO_SETTLE_EVENT = "agent_before_settle";
function isOpen(status) {
  return status === "pending" || status === "in_progress";
}
function digestOf(todos) {
  const shape = JSON.stringify(todos.map((todo) => [
    String(todo.content ?? ""),
    String(todo.status ?? "")
  ]));
  return createHash4("sha256").update(shape).digest("hex").slice(0, 16);
}
function decideTodoSettle(input) {
  if (input.outcome !== "completed")
    return { nudge: false };
  if (!input.sessionId)
    return { nudge: false };
  if (wroteThisRun.has(input.sessionId) && !workedSinceWrite.has(input.sessionId)) {
    return { nudge: false };
  }
  const open = input.todos.filter((todo) => isOpen(todo.status));
  if (open.length === 0)
    return { nudge: false };
  if (input.liveWork !== null && input.liveWork.count > 0)
    return { nudge: false };
  const digest = digestOf(input.todos);
  if (nudgedForDigest.get(input.sessionId) === digest)
    return { nudge: false };
  nudgedForDigest.set(input.sessionId, digest);
  return { nudge: true, text: nudgeText(input.todos, open.length) };
}
function nudgeText(todos, openCount) {
  const completed = todos.filter((todo) => todo.status === "completed").length;
  const cancelled = todos.filter((todo) => todo.status === "cancelled").length;
  const plural = openCount === 1 ? "item" : "items";
  return `[magic-context] This run ended with the task list still open: ${openCount} ${plural} not finished ` + `(${completed} completed, ${cancelled} cancelled of ${todos.length}), and nothing is running any more. ` + `The list is what the reader sees after the run, so reconcile it once more: if that work is done, ` + `write the list with those ${plural} completed (or cancelled); if it genuinely continues, write it ` + `as it stands.`;
}

// src/tools/todo-view-pi.ts
var TODO_TOOL_NAME = "todowrite";
var TODOS_COMMAND_NAME = "todos";
var TODO_REFRESH_CUSTOM_TYPE = "magic-context-todo-refresh";
var WIDGET_KEY = "magic-context-todos";
var MAX_TODO_CONTENT_ROWS = 12;
var STATUS_GLYPH = {
  pending: "○",
  in_progress: "◐",
  completed: "✓",
  cancelled: "✗"
};
var STATUS_COLOR = {
  pending: "dim",
  in_progress: "warning",
  completed: "success",
  cancelled: "error"
};
var snapshotsBySession = new Map;
var MAX_TODOWRITE_RENDER_CACHE_ENTRIES = 50;
var cachedTodowriteTodosByToolCallId = new Map;
function isTodoStatus(value) {
  return TODO_STATUSES.includes(value);
}
function isTodoPriority(value) {
  return TODO_PRIORITIES.includes(value);
}
function cloneTodos(todos) {
  return todos.map((todo) => ({ ...todo }));
}
function rememberTodowriteToolCallTodos(toolCallId, todos) {
  if (!toolCallId)
    return;
  cachedTodowriteTodosByToolCallId.delete(toolCallId);
  cachedTodowriteTodosByToolCallId.set(toolCallId, cloneTodos(todos));
  while (cachedTodowriteTodosByToolCallId.size > MAX_TODOWRITE_RENDER_CACHE_ENTRIES) {
    const oldestKey = cachedTodowriteTodosByToolCallId.keys().next().value;
    if (typeof oldestKey !== "string")
      break;
    cachedTodowriteTodosByToolCallId.delete(oldestKey);
  }
}
function getCachedTodowriteToolCallTodos(toolCallId) {
  if (!toolCallId)
    return null;
  const todos = cachedTodowriteTodosByToolCallId.get(toolCallId);
  return todos ? cloneTodos(todos) : null;
}
function clearTodowriteToolCallTodos() {
  cachedTodowriteTodosByToolCallId.clear();
}
function parseTodos(input) {
  if (!Array.isArray(input))
    return null;
  const todos = [];
  for (const item of input) {
    if (item === null || typeof item !== "object")
      return null;
    const raw = item;
    if (typeof raw.content !== "string" || !isTodoStatus(raw.status)) {
      return null;
    }
    const todo = {
      content: raw.content,
      status: raw.status
    };
    if (isTodoPriority(raw.priority))
      todo.priority = raw.priority;
    if (typeof raw.id === "string" && raw.id.length > 0)
      todo.id = raw.id;
    todos.push(todo);
  }
  return todos;
}
function parseTodoStateJson(stateJson) {
  if (!stateJson)
    return null;
  try {
    return parseTodos(JSON.parse(stateJson));
  } catch {
    return null;
  }
}
function setTodoSnapshot(sessionId, todos) {
  const parsed = parseTodos(todos);
  if (parsed === null)
    return false;
  snapshotsBySession.set(sessionId, { todos: parsed, restored: false });
  return true;
}
function seedTodoSnapshotFromStateJson(sessionId, stateJson) {
  const parsed = parseTodoStateJson(stateJson);
  if (parsed === null) {
    snapshotsBySession.delete(sessionId);
    return false;
  }
  snapshotsBySession.set(sessionId, { todos: parsed, restored: true });
  return true;
}
function restoreTodoSnapshotOnSessionStart(sessionId, readLastTodoState) {
  let state;
  try {
    state = readLastTodoState(sessionId);
  } catch (error) {
    if (!isTransientSqliteError2(error))
      throw error;
    sessionLog2(sessionId, "session_start: todo state read skipped (storage busy)");
    return;
  }
  seedTodoSnapshotFromStateJson(sessionId, state);
}
function getTodoSnapshot(sessionId) {
  if (!sessionId)
    return { todos: [] };
  const snapshot = snapshotsBySession.get(sessionId);
  return snapshot ? {
    todos: cloneTodos(snapshot.todos),
    restored: snapshot.restored === true
  } : { todos: [] };
}
function clearTodoSnapshot(sessionId) {
  snapshotsBySession.delete(sessionId);
}
function getSessionId(ctx) {
  try {
    const id = ctx.sessionManager?.getSessionId?.();
    return typeof id === "string" && id.length > 0 ? id : undefined;
  } catch {
    return;
  }
}
function countTodos(todos) {
  const counts = {
    total: todos.length,
    pending: 0,
    inProgress: 0,
    completed: 0,
    cancelled: 0
  };
  for (const todo of todos) {
    switch (todo.status) {
      case "pending":
        counts.pending++;
        break;
      case "in_progress":
        counts.inProgress++;
        break;
      case "completed":
        counts.completed++;
        break;
      case "cancelled":
        counts.cancelled++;
        break;
    }
  }
  return counts;
}
function activeTitleCount(todos) {
  return todos.filter((todo) => !TITLE_DONE_STATUSES.has(todo.status)).length;
}
function plainTodoLine(todo) {
  const glyph = todo.status === "completed" ? "✓" : todo.status === "in_progress" ? "▸" : todo.status === "cancelled" ? "✗" : "•";
  const id = todo.id ? ` ${todo.id}` : "";
  const priority = todo.priority ? ` (${todo.priority})` : "";
  return `${glyph}${id} ${todo.content}${priority}`;
}
function formatCounts(counts) {
  if (counts.total === 0)
    return "No todos";
  const parts = [`${counts.completed}/${counts.total} completed`];
  if (counts.inProgress > 0)
    parts.push(`${counts.inProgress} in progress`);
  if (counts.pending > 0)
    parts.push(`${counts.pending} pending`);
  if (counts.cancelled > 0)
    parts.push(`${counts.cancelled} cancelled`);
  return parts.join(" · ");
}
function formatTodoLine(todo, theme, options = {}) {
  const glyph = theme.fg(STATUS_COLOR[todo.status], STATUS_GLYPH[todo.status]);
  const id = options.showId && todo.id ? `${theme.fg("accent", `#${todo.id}`)} ` : "";
  const color = todo.status === "pending" || todo.status === "in_progress" ? "text" : "dim";
  let content = theme.fg(color, todo.content);
  if (todo.status === "completed" || todo.status === "cancelled") {
    content = theme.strikethrough(content);
  }
  return `${glyph} ${id}${content}`;
}
function formatCommandLine(todo) {
  const id = todo.id ? `#${todo.id} ` : "";
  return `  ${STATUS_GLYPH[todo.status]} ${id}${todo.content}`;
}
function lineComponent(renderLines) {
  let cachedWidth;
  let cachedLines = [];
  return {
    render(width) {
      if (width !== cachedWidth) {
        cachedLines = renderLines(width);
        cachedWidth = width;
      }
      return cachedLines;
    },
    invalidate() {
      cachedWidth = undefined;
    }
  };
}
function capTodoRows(rows) {
  if (rows.length <= MAX_TODO_CONTENT_ROWS) {
    return { visible: [...rows], hiddenCount: 0 };
  }
  const visibleCount = Math.max(0, MAX_TODO_CONTENT_ROWS - 1);
  return {
    visible: rows.slice(0, visibleCount),
    hiddenCount: rows.length - visibleCount
  };
}
function renderTodowriteCall(args, theme, context) {
  const todos = getCachedTodowriteToolCallTodos(context?.toolCallId) ?? parseTodos(args.todos) ?? [];
  const active = activeTitleCount(todos);
  const activeColor = active > 0 ? "warning" : "success";
  const line = `${theme.fg("toolTitle", theme.bold("Todos"))} ${theme.fg("muted", "—")} ${theme.fg(activeColor, `${active} active`)}`;
  return lineComponent((width) => [truncateToWidth(line, width, "…")]);
}
function firstResultText(content) {
  if (!Array.isArray(content))
    return;
  return content.find((part) => part !== null && typeof part === "object" && part.type === "text" && typeof part.text === "string")?.text;
}
function renderTodowriteResult(result, theme, context) {
  if (result.isError === true) {
    const text = firstResultText(result.content) ?? "the todo call failed";
    return lineComponent((width) => [
      truncateToWidth(theme.fg("error", text), width, "…")
    ]);
  }
  const detailsTodos = result.details?.todos;
  let todos = parseTodos(detailsTodos);
  if ((todos === null || todos.length === 0) && Array.isArray(result.content)) {
    const text = firstResultText(result.content);
    if (text) {
      try {
        const parsed = parseTodos(JSON.parse(text));
        if (parsed !== null)
          todos = parsed;
      } catch {}
    }
  }
  const renderedTodos = todos !== null && todos.length > 0 ? todos : getCachedTodowriteToolCallTodos(context?.toolCallId) ?? todos ?? [];
  return lineComponent((width) => {
    if (renderedTodos.length === 0)
      return [theme.fg("dim", "No todos")];
    const { visible, hiddenCount } = capTodoRows(renderedTodos);
    const lines = visible.map((todo) => truncateToWidth(formatTodoLine(todo, theme, { showId: true }), width, "…"));
    if (hiddenCount > 0) {
      lines.push(truncateToWidth(theme.fg("dim", `+${hiddenCount} more`), width, "…"));
    }
    return lines;
  });
}
function registerTodosCommand(pi) {
  pi.registerCommand(TODOS_COMMAND_NAME, {
    description: "Show the current Magic Context todo list",
    handler: async (_args, ctx) => {
      if (!ctx.hasUI) {
        ctx.ui.notify("The /todos command requires interactive UI.", "error");
        return;
      }
      const sessionId = getSessionId(ctx);
      const todos = getTodoSnapshot(sessionId).todos;
      if (todos.length === 0) {
        ctx.ui.notify("No todos yet.", "info");
        return;
      }
      const counts = countTodos(todos);
      const lines = [formatCounts(counts)];
      const groups = [
        ["pending", "── Pending ──"],
        ["in_progress", "── In Progress ──"],
        ["completed", "── Completed ──"],
        ["cancelled", "── Cancelled ──"]
      ];
      for (const [status, heading] of groups) {
        const group = todos.filter((todo) => todo.status === status);
        if (group.length === 0)
          continue;
        lines.push(heading);
        const { visible, hiddenCount } = capTodoRows(group);
        for (const todo of visible)
          lines.push(formatCommandLine(todo));
        if (hiddenCount > 0)
          lines.push(`  +${hiddenCount} more`);
      }
      ctx.ui.notify(lines.join(`
`), "info");
    }
  });
}
function todoKey(todo, index) {
  return todo.id ? `id:${todo.id}` : `pos:${index}:${todo.content}`;
}
function isOverlayLive(todo) {
  return todo.status === "pending" || todo.status === "in_progress";
}

class TodoOverlay {
  uiCtx;
  mode;
  sessionId;
  widgetRegistered = false;
  tui;
  completedTaskIdsPendingHide = new Set;
  hiddenCompletedTaskIds = new Set;
  lastTodoKeys = new Set;
  setUICtx(sessionId, ctx, mode) {
    if (ctx !== this.uiCtx || sessionId !== this.sessionId || mode !== this.mode) {
      this.uiCtx = ctx;
      this.sessionId = sessionId;
      this.mode = mode;
      this.widgetRegistered = false;
      this.tui = undefined;
      this.resetCompletedDisplayState();
    }
  }
  update(sessionId = this.sessionId) {
    if (!canRenderPiRows || !this.uiCtx || !this.sessionId || sessionId !== this.sessionId)
      return;
    const todos = getTodoSnapshot(this.sessionId).todos;
    this.pruneCompletedDisplayState(todos);
    const visible = this.selectOverlayTodos(todos);
    if (visible.length === 0) {
      if (this.widgetRegistered) {
        this.uiCtx.setWidget(WIDGET_KEY, undefined);
        this.widgetRegistered = false;
        this.tui = undefined;
      }
      return;
    }
    if (this.mode !== undefined && this.mode !== "tui") {
      this.uiCtx.setWidget(WIDGET_KEY, this.renderPlainWidget(), {
        placement: "aboveEditor"
      });
      this.widgetRegistered = true;
      this.tui = undefined;
      return;
    }
    if (!this.widgetRegistered) {
      this.uiCtx.setWidget(WIDGET_KEY, (tui, theme) => {
        this.tui = tui;
        const clearRegistration = () => {
          if (this.tui !== tui)
            return;
          this.widgetRegistered = false;
          this.tui = undefined;
        };
        return {
          render: (width) => this.renderWidget(theme, width),
          invalidate: clearRegistration,
          dispose: clearRegistration
        };
      }, { placement: "aboveEditor" });
      this.widgetRegistered = true;
    } else {
      this.tui?.requestRender();
    }
  }
  resetCompletedDisplayState() {
    this.completedTaskIdsPendingHide.clear();
    this.hiddenCompletedTaskIds.clear();
    this.lastTodoKeys.clear();
  }
  hideCompletedTasksFromPreviousTurn() {
    if (this.completedTaskIdsPendingHide.size === 0)
      return;
    for (const taskId of this.completedTaskIdsPendingHide) {
      this.hiddenCompletedTaskIds.add(taskId);
    }
    this.completedTaskIdsPendingHide.clear();
    this.update();
  }
  disposeSession(sessionId) {
    if (this.sessionId !== sessionId)
      return;
    this.dispose();
  }
  dispose() {
    if (this.uiCtx)
      this.uiCtx.setWidget(WIDGET_KEY, undefined);
    this.widgetRegistered = false;
    this.tui = undefined;
    this.uiCtx = undefined;
    this.sessionId = undefined;
    this.resetCompletedDisplayState();
  }
  pruneCompletedDisplayState(todos) {
    const currentKeys = new Set(todos.map((todo, index) => todoKey(todo, index)));
    const hasSharedKeys = [...currentKeys].some((key) => this.lastTodoKeys.has(key));
    if (this.lastTodoKeys.size > 0 && currentKeys.size > 0 && !hasSharedKeys) {
      this.resetCompletedDisplayState();
    }
    this.lastTodoKeys = currentKeys;
    const completedKeys = new Set(todos.map((todo, index) => ({ todo, key: todoKey(todo, index) })).filter(({ todo }) => todo.status === "completed").map(({ key }) => key));
    for (const taskId of this.completedTaskIdsPendingHide) {
      if (!completedKeys.has(taskId))
        this.completedTaskIdsPendingHide.delete(taskId);
    }
    for (const taskId of this.hiddenCompletedTaskIds) {
      if (!completedKeys.has(taskId))
        this.hiddenCompletedTaskIds.delete(taskId);
    }
  }
  selectOverlayTodos(todos) {
    return todos.map((todo, index) => ({ todo, key: todoKey(todo, index) })).filter(({ todo, key }) => {
      if (isOverlayLive(todo))
        return true;
      return todo.status === "completed" && !this.hiddenCompletedTaskIds.has(key);
    });
  }
  renderPlainWidget() {
    if (!this.sessionId)
      return [];
    const todos = getTodoSnapshot(this.sessionId).todos;
    this.pruneCompletedDisplayState(todos);
    const overlayTodos = this.selectOverlayTodos(todos);
    if (overlayTodos.length === 0)
      return [];
    const counts = countTodos(todos);
    const hasInProgress = counts.inProgress > 0;
    const restored = getTodoSnapshot(this.sessionId).restored ? " · restored" : "";
    const lines = [
      `${hasInProgress ? "●" : "○"} Todos — ${formatCounts(counts)}${restored}`
    ];
    const { visible, hiddenCount } = capTodoRows(overlayTodos);
    for (const [index, { todo }] of visible.entries()) {
      const isLast = index === visible.length - 1 && hiddenCount === 0;
      lines.push(`${isLast ? "└─" : "├─"} ${plainTodoLine(todo)}`);
    }
    if (hiddenCount > 0)
      lines.push(`└─ +${hiddenCount} more`);
    return lines;
  }
  renderWidget(theme, width) {
    if (!this.sessionId)
      return [];
    const todos = getTodoSnapshot(this.sessionId).todos;
    this.pruneCompletedDisplayState(todos);
    const overlayTodos = this.selectOverlayTodos(todos);
    if (overlayTodos.length === 0)
      return [];
    const counts = countTodos(todos);
    const hasInProgress = counts.inProgress > 0;
    const headingColor = hasInProgress ? "accent" : "dim";
    const headingIcon = hasInProgress ? "●" : "○";
    const restoredNote = getTodoSnapshot(this.sessionId).restored ? ` ${theme.fg("dim", "· restored")}` : "";
    const heading = `${theme.fg(headingColor, headingIcon)} ${theme.fg(headingColor, "Todos")} ${theme.fg("muted", "—")} ${theme.fg("dim", formatCounts(counts))}${restoredNote}`;
    const truncate = (line) => truncateToWidth(line, width, "…");
    const lines = [truncate(heading)];
    const { visible, hiddenCount } = capTodoRows(overlayTodos);
    for (const [index, { todo, key }] of visible.entries()) {
      const isLast = index === visible.length - 1 && hiddenCount === 0;
      const branch = theme.fg("dim", isLast ? "└─" : "├─");
      lines.push(truncate(`${branch} ${formatTodoLine(todo, theme, { showId: true })}`));
      if (todo.status === "completed")
        this.completedTaskIdsPendingHide.add(key);
    }
    if (hiddenCount > 0) {
      lines.push(truncate(`${theme.fg("dim", "└─")} ${theme.fg("dim", `+${hiddenCount} more`)}`));
    }
    return lines;
  }
}
function registerTodoOverlay(pi, deps) {
  const overlay = new TodoOverlay;
  pi.on("session_start", async (_event, ctx) => {
    const sessionId = getSessionId(ctx);
    if (!sessionId)
      return;
    restoreTodoSnapshotOnSessionStart(sessionId, deps.readLastTodoState);
    if (!ctx.hasUI)
      return;
    overlay.setUICtx(sessionId, ctx.ui, ctx.mode);
    overlay.update(sessionId);
  });
  pi.on("agent_start", async (_event, ctx) => {
    noteRunStart(getSessionId(ctx) ?? "");
    overlay.hideCompletedTasksFromPreviousTurn();
  });
  pi.on(TODO_SETTLE_EVENT, (event, ctx) => {
    const sessionId = getSessionId(ctx);
    if (!sessionId || isBoundChild(ctx))
      return;
    const decision = decideTodoSettle({
      sessionId,
      outcome: event?.outcome,
      todos: getTodoSnapshot(sessionId).todos,
      liveWork: readLiveWork(ctx)
    });
    if (!decision.nudge)
      return;
    return {
      entries: [
        ...Array.isArray(event?.entries) ? event.entries : [],
        {
          type: "custom_message",
          customType: TODO_REFRESH_CUSTOM_TYPE,
          content: decision.text,
          display: true
        }
      ],
      continue: true
    };
  });
  pi.on("session_shutdown", async (_event, ctx) => {
    clearTodowriteToolCallTodos();
    const sessionId = getSessionId(ctx);
    if (!sessionId)
      return;
    forgetTodoSettleState(sessionId);
    clearTodoSnapshot(sessionId);
    overlay.disposeSession(sessionId);
  });
  pi.on("session_before_switch", async (_event, ctx) => {
    clearTodowriteToolCallTodos();
    const sessionId = getSessionId(ctx);
    if (!sessionId)
      return;
    forgetTodoSettleState(sessionId);
    clearTodoSnapshot(sessionId);
    overlay.disposeSession(sessionId);
  });
  return overlay;
}
function registerTodoStateLifecycle(pi, deps) {
  pi.on("session_start", async (_event, ctx) => {
    const sessionId = getSessionId(ctx);
    if (!sessionId)
      return;
    restoreTodoSnapshotOnSessionStart(sessionId, deps.readLastTodoState);
  });
  pi.on("session_shutdown", async (_event, ctx) => {
    clearTodowriteToolCallTodos();
    const sessionId = getSessionId(ctx);
    if (sessionId)
      clearTodoSnapshot(sessionId);
  });
  pi.on("session_before_switch", async (_event, ctx) => {
    clearTodowriteToolCallTodos();
    const sessionId = getSessionId(ctx);
    if (sessionId)
      clearTodoSnapshot(sessionId);
  });
}

// src/todo-capture-pi.ts
function getCompatiblePiTodoCapture(todos) {
  if (!Array.isArray(todos))
    return null;
  if (!todos.every(hasPiTodowriteEnumValues))
    return null;
  const normalized = normalizeTodoStateJson(todos);
  if (normalized === null)
    return null;
  const parsed = parseTodos(todos);
  if (parsed === null)
    return null;
  return { normalized, todos: parsed };
}
function hasPiTodowriteEnumValues(todo) {
  if (todo === null || typeof todo !== "object")
    return false;
  const { status, priority } = todo;
  return TODO_STATUSES.includes(status) && (priority === undefined || TODO_PRIORITIES.includes(priority));
}
function applyCompatiblePiTodoCapture(args) {
  noteTodoWrite(args.sessionId);
  rememberTodowriteToolCallTodos(args.toolCallId, args.capture.todos);
  if (args.todowriteEnabled) {
    setTodoSnapshot(args.sessionId, args.capture.todos);
    args.todoOverlay?.update(args.sessionId);
  }
  if (args.persist) {
    updateSessionMeta(args.db, args.sessionId, {
      lastTodoState: args.capture.normalized
    });
  }
}
function capturePiTodowriteArgsIfCompatible(args) {
  const capture = getCompatiblePiTodoCapture(args.todos);
  if (capture === null)
    return false;
  applyCompatiblePiTodoCapture({ ...args, capture });
  return true;
}
function capturePiTodowriteMessageIfCompatible(args) {
  const msg = args.message;
  if (msg?.role !== "assistant" || !Array.isArray(msg.content)) {
    return false;
  }
  for (const block of msg.content) {
    if (!block || typeof block !== "object")
      continue;
    const b = block;
    if (b.type !== "toolCall")
      continue;
    if (typeof b.name !== "string")
      continue;
    if (b.name !== "todowrite")
      continue;
    const capture = getCompatiblePiTodoCapture(b.arguments?.todos);
    if (capture === null)
      continue;
    applyCompatiblePiTodoCapture({ ...args, capture });
    return true;
  }
  return false;
}

// ../plugin/src/tools/ctx-note/constants.ts
var CTX_NOTE_DESCRIPTION = `Session notes are pending intentions: work you intend to return to, with its findings attached.

Use notes for:
- A finding to revisit when you return to the intended work
- A decision with its reasoning, when follow-up work remains
- A backlog item with evidence already found
- Something the user explicitly asks you to note

Don't use notes for: the next few steps; a plan you are actively executing; restart/fold insurance; or a record of how things stand (world-state, a design at a point in time) with nothing you intend to do about it — that goes stale silently; a fact worth keeping is memory, the rest is nothing. Use todos for active work. If the detail already lives in a file, record the path and what to inspect — don't copy the file into a note. Durable project facts belong in ctx_memory, not notes.

First line is the title (under 80 chars), followed by detail. Operations:
- write: save a new note (content required)
- read: one row per note — \`#id · age · title\` — ready smart notes first, then newest; rows untouched 30+ days are marked stale. Pass note_ids to read full bodies; limit/offset page; filter selects other statuses.
- update: change one note (note_ids=[N])
- dismiss: retire 1–50 notes (note_ids). Dismiss a note when its work lands or is abandoned; a queue you never dismiss from stops being read.
- surface_condition: make it a smart note — an outside checker periodically tests the condition using only externally verifiable signals (GitHub state, files, git, releases, web), never this conversation or future actions; the note is parked until the condition holds.`;
var SMART_NOTES_DISABLED_REPLY = "Error: Smart notes are disabled; surface_condition is unavailable.";
var NOTES_FILTER_DESCRIPTION = "Read filter: all, active, pending, ready, dismissed. Omitted: active session notes plus every current project note; active shows only active-status notes.";
function withoutSmartNoteText(description) {
  return description.replace("ready smart notes first, then newest", "newest first").split(`
- surface_condition:`)[0].split(" surface_condition parks")[0];
}

// ../plugin/src/tools/parameter-descriptions.ts
var FULL_PARAMETER_DESCRIPTIONS = {
  ctx_reduce: {
    drop: 'Tag IDs to drop: "3-5", "1,2,9", "1-5,8,12-15".'
  },
  ctx_expand: {
    tag: "Tag number from a §N§ tag or a [dropped §N§] placeholder, not a message ordinal. Returns that one item in full. Use alone.",
    start: "First message ordinal of the range (a <session-history> heading's start, or a ctx_search hit), not a tag number.",
    end: "Last message ordinal of the range, inclusive, not a tag number.",
    verbose: "With start/end: one entry per message with ordinal and per-part preview instead of the transcript.",
    message: "Message ordinal from a <session-history> heading or a ctx_search hit, not a tag number. Returns that one message in full. Use alone."
  },
  ctx_note: {
    action: "write | read | update | dismiss.",
    content: "Note text for write/update: first line is the title (under 80 chars), then the detail.",
    surface_condition: "Makes this a smart note: a condition an outside checker can verify on its own, periodically — repository state, releases, web pages, anything it can look up — never something only this conversation knows. The note is parked until the condition holds.",
    filter: "Read filter: all, active, pending (unsurfaced smart notes), ready, dismissed. Omitted, it shows active session notes plus every current smart note (pending included); active shows only notes whose stored status is active.",
    limit: "Rows per read (default 25).",
    offset: "Skip this many newest rows (default 0).",
    note_ids: "Note ids: one for update, 1–50 for dismiss, or 1–50 to read those notes in full. Write and a plain read take an empty list."
  },
  ctx_memory: {
    action: "write | update | archive | merge | get",
    content: "Send on every call — the memory text for write, update and merge; pass an empty string for archive and get.",
    category: "Send on every call — the fact's kind for write; on update/merge, the memory's current category to keep it; archive and get ignore it, so pass any valid category.",
    ids: "Send on every call — one id for update, one or more for archive, two or more distinct ids of memories in the same category for merge, 1–20 for get; write takes an empty list.",
    reason: "Why it is being archived (optional)."
  },
  ctx_search: {
    query: "A natural-language question carrying the exact terms you expect in the answer.",
    limit: "Maximum results (default 10).",
    sources: "Restrict to these sources; omitting it or passing [] searches every source.",
    from: "Earliest date, YYYY-MM-DD (inclusive).",
    to: "Latest date, YYYY-MM-DD (inclusive; default open)."
  }
};
var LIGHT_PARAMETER_DESCRIPTIONS = {
  ctx_reduce: {
    drop: 'Tag IDs: "3-5", "1,2,9", "1-5,8,12-15".'
  },
  ctx_expand: {
    tag: "Tag number from a §N§ tag or a [dropped §N§] placeholder, not a message ordinal. Returns that one item in full. Use alone.",
    start: "First message ordinal of the range (a <session-history> heading's start, or a ctx_search hit), not a tag number.",
    end: "Last message ordinal of the range, inclusive, not a tag number.",
    verbose: "With start/end: one entry per message with previews instead of the transcript.",
    message: "Message ordinal from a <session-history> heading or a ctx_search hit, not a tag number. Returns that one message in full. Use alone."
  },
  ctx_note: {
    action: "write | read | update | dismiss.",
    content: "Note text: first line title (<80 chars), then detail.",
    surface_condition: "A condition an outside checker can verify on its own, periodically (repository, releases, web — anything it can look up); never something only this conversation knows.",
    filter: "Read filter: all, active, pending, ready, dismissed. Omitted: active notes plus every current smart note (pending included); active: only active-status notes.",
    limit: "Rows per read (default 25).",
    offset: "Skip newest rows (default 0).",
    note_ids: "One id for update, 1–50 for dismiss, or 1–50 to read those notes in full. Write and a plain read take an empty list."
  },
  ctx_memory: {
    action: "write | update | archive | merge | get",
    content: "Send on every call: the fact (write, update, merge); empty string for archive/get.",
    category: "Send on every call: kind for write; current category for update/merge; any category for archive/get (ignored).",
    ids: "Send on every call: one id for update, 1+ for archive, 2+ distinct same-category ids for merge, 1–20 for get; write: empty list.",
    reason: "Why it is archived (optional)."
  },
  ctx_search: {
    query: "A natural-language question carrying the exact terms you expect in the answer.",
    limit: "Maximum results (default 10).",
    sources: "Restrict to these sources; omit or [] for all.",
    from: "Earliest date, YYYY-MM-DD (inclusive).",
    to: "Latest date, YYYY-MM-DD (inclusive; default open)."
  }
};
function parameterDescriptionsFor(toolId, preset, smartNotesEnabled = true) {
  const descriptions = preset === "light" ? LIGHT_PARAMETER_DESCRIPTIONS : FULL_PARAMETER_DESCRIPTIONS;
  const selected = descriptions[toolId];
  if (toolId === "ctx_note" && !smartNotesEnabled) {
    const { surface_condition: _condition, ...plain } = descriptions.ctx_note;
    return { ...plain, filter: NOTES_FILTER_DESCRIPTION };
  }
  return selected;
}
function applyJsonSchemaParameterDescriptions(toolId, input, preset, smartNotesEnabled = true) {
  const descriptions = parameterDescriptionsFor(toolId, preset, smartNotesEnabled);
  if (!descriptions || !input || typeof input !== "object")
    return;
  const properties = input.properties;
  if (!properties || typeof properties !== "object")
    return;
  for (const [name, description] of Object.entries(descriptions)) {
    const property = properties[name];
    if (property && typeof property === "object") {
      property.description = description;
    }
  }
}

// ../plugin/src/tools/ctx-expand/constants.ts
var CTX_EXPAND_DESCRIPTION = `Recover original content that is no longer on your desk. It takes two kinds of number, and they are never interchangeable:
- \`tag=N\`: the number from a §N§ tag or a \`[dropped §N§]\` placeholder. Returns that one item whole: a text, or a tool call with its full input and output.
- \`message=N\`, \`start\`/\`end\`: message ordinals, the positions shown in \`<session-history>\` headings (\`## start-end\`) and in \`ctx_search\` hits. An ordinal counts whole messages; a tag counts each text and tool result separately, so the same number points at different things.

Earlier turns are summarized in <session-history> under \`## start-end · date · title\` headings; each heading stands for the raw messages in that ordinal range. When the summary isn't enough — exact wording, a value, an error message, the reasoning behind a decision — expand the range: ctx_expand(start=120, end=245). Also works around a ctx_search message hit: start=N-10, end=N+5. Ranges after the last compartment are your live tail — already visible, not expandable.

Returns the raw transcript as [N] U:/A: lines, capped at ~15K tokens; an oversized range returns the head and says where to continue.

Finer recovery:
- verbose=true lists each message separately with its ordinal and a per-part preview (tool calls with output sizes) so you can pick one.
- message=N returns that one message in full — every text part and every tool call's complete input and output — from stored history. This is the way back to a tool output you released with ctx_reduce; if the message was deleted from history it says so.`;
var CTX_EXPAND_TOKEN_BUDGET = 15000;

// ../plugin/src/features/magic-context/tag-input.ts
var TAG_INPUT_ERROR = 'Error: tag must be one positive integer: 12, "12", "§12§", "§12", "tag 12", or "[dropped §12§]" (surrounding whitespace is allowed).';
function parseTagInput(value) {
  if (typeof value === "number" && Number.isSafeInteger(value) && value > 0)
    return value;
  if (typeof value === "string") {
    const text = value.trim();
    const match = /^(?:([0-9]+)|§([0-9]+)§?|tag\s+([0-9]+)|\[dropped\s+§([0-9]+)§\])$/.exec(text);
    const number = match ? Number(match.slice(1).find((part) => part !== undefined)) : NaN;
    if (Number.isSafeInteger(number) && number > 0)
      return number;
  }
  throw new Error(TAG_INPUT_ERROR);
}

// ../plugin/src/tools/ctx-expand/mode.ts
function isInt(value) {
  return typeof value === "number" && Number.isInteger(value);
}
function minOrdinal(domain) {
  return domain === "non-negative" ? 0 : 1;
}
function messageError(domain) {
  return domain === "non-negative" ? "Error: message must be a non-negative integer." : "Error: message must be a positive integer.";
}
function rangeError(domain) {
  return domain === "non-negative" ? "Error: provide either message=<ordinal>, or start and end (non-negative integers, start <= end)." : "Error: provide either message=<ordinal>, or start and end (positive integers, start <= end).";
}
function resolveCtxExpandMode(args, domain) {
  if (args.tag !== undefined && args.tag !== null && !((args.tag === 0 || args.tag === "") && (args.message !== undefined || args.start !== undefined))) {
    try {
      const tag = parseTagInput(args.tag);
      if ([args.message, args.start, args.end].some((value) => value !== undefined && value !== null && value !== 0)) {
        return {
          kind: "error",
          message: "Error: use tag alone, without message or start/end."
        };
      }
      return { kind: "tag", tag };
    } catch (error) {
      return { kind: "error", message: error.message };
    }
  }
  const min = minOrdinal(domain);
  const messagePresent = args.message !== undefined && args.message !== null;
  const message = isInt(args.message) ? args.message : undefined;
  const start = isInt(args.start) ? args.start : undefined;
  const end = isInt(args.end) ? args.end : undefined;
  const messageValid = message !== undefined && message >= min;
  const rangeValid = start !== undefined && end !== undefined && start >= min && end >= start;
  const fillerPair = start === 0 && end === 0;
  const rangeNamed = rangeValid && !fillerPair;
  if (messageValid && !rangeNamed) {
    return { kind: "message", message };
  }
  if (messagePresent && !messageValid && !rangeNamed) {
    return { kind: "error", message: messageError(domain) };
  }
  if (rangeValid) {
    return {
      kind: "range",
      start,
      end,
      verbose: args.verbose === true
    };
  }
  return { kind: "error", message: rangeError(domain) };
}

// ../plugin/src/tools/unwrap-imitated-reduced-args.ts
var MAX_DECODED_STRING_LENGTH = 1024 * 1024;
var MAX_DECODED_ARRAY_ITEMS = 100;
function validField(value, rule) {
  if (rule === "string") {
    return typeof value === "string" && value.length <= MAX_DECODED_STRING_LENGTH;
  }
  if (rule === "number")
    return typeof value === "number" && Number.isFinite(value);
  if (rule === "boolean")
    return typeof value === "boolean";
  if (rule.type === "enum")
    return typeof value === "string" && rule.values.includes(value);
  if (!Array.isArray(value) || value.length > (rule.maxItems ?? MAX_DECODED_ARRAY_ITEMS)) {
    return false;
  }
  return value.every((item) => {
    if (rule.items === "number")
      return typeof item === "number" && Number.isFinite(item);
    return typeof item === "string" && item.length <= MAX_DECODED_STRING_LENGTH && (rule.values === undefined || rule.values.includes(item));
  });
}
function validDecodedArgs(value, schema) {
  for (const [field, fieldValue] of Object.entries(value)) {
    if (field === "reduced") {
      if (typeof fieldValue !== "boolean")
        return false;
      continue;
    }
    if (field === "summary") {
      if (typeof fieldValue !== "string" || fieldValue.length > MAX_DECODED_STRING_LENGTH) {
        return false;
      }
      continue;
    }
    const rule = schema[field];
    if (!rule || !validField(fieldValue, rule))
      return false;
  }
  return true;
}
function unwrapImitatedReducedArgs(args, primaryFields, schema) {
  const record = args;
  if (primaryFields.some((field) => record[field] !== undefined) || record.reduced !== true || typeof record.summary !== "string") {
    return args;
  }
  try {
    const parsed = JSON.parse(record.summary);
    if (parsed !== null && typeof parsed === "object" && !Array.isArray(parsed) && validDecodedArgs(parsed, schema)) {
      return parsed;
    }
  } catch {}
  return args;
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/system/memory/metrics.mjs
var Metrics = {
  assign: 0,
  create: 0,
  clone: 0,
  discard: 0,
  update: 0
};

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/guard/guard.mjs
function IsArray(value) {
  return Array.isArray(value);
}
function IsBigInt(value) {
  return IsEqual(typeof value, "bigint");
}
function IsBoolean(value) {
  return IsEqual(typeof value, "boolean");
}
function IsNull(value) {
  return IsEqual(value, null);
}
function IsNumber(value) {
  return Number.isFinite(value);
}
function IsObject(value) {
  return IsEqual(typeof value, "object") && !IsNull(value);
}
function IsString(value) {
  return IsEqual(typeof value, "string");
}
function IsEqual(left, right) {
  return left === right;
}
function IsClassInstance(value) {
  if (!IsObject(value))
    return false;
  const proto = globalThis.Object.getPrototypeOf(value);
  if (IsNull(proto))
    return false;
  return IsEqual(typeof proto.constructor, "function") && !(IsEqual(proto.constructor, globalThis.Object) || IsEqual(proto.constructor.name, "Object"));
}
function IsUnsafePropertyKey(key) {
  return IsEqual(key, "__proto__") || IsEqual(key, "constructor") || IsEqual(key, "prototype");
}
function HasPropertyKey(value, key) {
  return IsUnsafePropertyKey(key) ? Object.prototype.hasOwnProperty.call(value, key) : key in value;
}
function Keys(value) {
  return Object.getOwnPropertyNames(value);
}
function Symbols(value) {
  return Object.getOwnPropertySymbols(value);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/guard/globals.mjs
function IsTypeArray(value) {
  return globalThis.ArrayBuffer.isView(value);
}
function IsRegExp(value) {
  return value instanceof globalThis.RegExp;
}
function IsSet(value) {
  return value instanceof globalThis.Set;
}
function IsMap(value) {
  return value instanceof globalThis.Map;
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/system/settings/settings.mjs
var settings = {
  immutableTypes: false,
  maxErrors: 8,
  maxInstantiationCount: 128,
  useAcceleration: true,
  exactOptionalPropertyTypes: false,
  enumerableKind: false,
  correctiveParse: false,
  unionPrioritySort: true
};
function Get() {
  return settings;
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/system/memory/freeze.mjs
function Freeze(value) {
  return Get().immutableTypes ? Object.freeze(value) : value;
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/system/memory/clone.mjs
function FromClassInstance(value) {
  return value;
}
function IsSchemaObject(value) {
  return HasPropertyKey(value, "~kind") || HasPropertyKey(value, "~unsafe");
}
function FromSchemaObject(value) {
  const result = {};
  for (const key of Keys(value)) {
    if (IsUnsafePropertyKey(key))
      continue;
    const descriptor = Object.getOwnPropertyDescriptor(value, key);
    descriptor.value = FromValue(descriptor.value);
    if (IsEqual(descriptor.enumerable, true)) {
      result[key] = descriptor.value;
    } else {
      Object.defineProperty(result, key, descriptor);
    }
  }
  return result;
}
function FromPlainObject(value) {
  const result = {};
  for (const key of Keys(value)) {
    if (IsUnsafePropertyKey(key))
      continue;
    result[key] = FromValue(value[key]);
  }
  for (const key of Symbols(value)) {
    result[key] = FromValue(value[key]);
  }
  return result;
}
function FromObject(value) {
  return IsClassInstance(value) ? FromClassInstance(value) : IsSchemaObject(value) ? FromSchemaObject(value) : FromPlainObject(value);
}
function FromArray(value) {
  return value.map((element) => FromValue(element));
}
function FromTypedArray(value) {
  return value.slice();
}
function FromRegExp(value) {
  return new RegExp(value.source, value.flags);
}
function FromMap(value) {
  return new Map(FromValue([...value.entries()]));
}
function FromSet(value) {
  return new Set(FromValue([...value.values()]));
}
function FromValue(value) {
  return IsTypeArray(value) ? FromTypedArray(value) : IsRegExp(value) ? FromRegExp(value) : IsMap(value) ? FromMap(value) : IsSet(value) ? FromSet(value) : IsArray(value) ? FromArray(value) : IsObject(value) ? FromObject(value) : value;
}
function Clone(value) {
  Metrics.clone += 1;
  return FromValue(value);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/system/memory/create.mjs
function MergeHidden(left, right) {
  for (const key of Object.keys(right)) {
    Object.defineProperty(left, key, {
      configurable: true,
      writable: true,
      enumerable: false,
      value: right[key]
    });
  }
  return left;
}
function Merge(left, right) {
  return { ...left, ...right };
}
function Create(hidden, enumerable, options = {}) {
  Metrics.create += 1;
  const withOptions = Merge(enumerable, options);
  const withHidden = Get().enumerableKind ? Merge(withOptions, hidden) : MergeHidden(withOptions, hidden);
  return Freeze(withHidden);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/system/memory/update.mjs
function Update(current, hidden, enumerable) {
  Metrics.update += 1;
  const settings = Get();
  const result = Clone(current);
  for (const key of Object.keys(hidden)) {
    Object.defineProperty(result, key, {
      configurable: true,
      writable: true,
      enumerable: settings.enumerableKind,
      value: hidden[key]
    });
  }
  for (const key of Object.keys(enumerable)) {
    Object.defineProperty(result, key, {
      configurable: true,
      enumerable: true,
      writable: true,
      value: enumerable[key]
    });
  }
  return Freeze(result);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/schema.mjs
function IsSchema(value) {
  return IsObject(value);
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/engine/optional/instantiate_add.mjs
function AddOptionalOperation(type) {
  return Update(type, { "~optional": true }, {});
}
function AddOptionalAction(type, options) {
  const result = Update(AddOptionalOperation(type), {}, options);
  return result;
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/array.mjs
function _Array_(items, options) {
  return Create({ "~kind": "Array" }, { type: "array", items }, options);
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/action/_add_optional.mjs
function AddOptional(type, options = {}) {
  return AddOptionalAction(type, options);
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/_optional.mjs
function Optional(type) {
  return AddOptional(type);
}
function IsOptional(value) {
  return IsSchema(value) && HasPropertyKey(value, "~optional");
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/properties.mjs
function RequiredArray(properties) {
  return Keys(properties).filter((key) => !IsOptional(properties[key]));
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/object.mjs
function _Object_(properties, options = {}) {
  const requiredKeys = RequiredArray(properties);
  const required = requiredKeys.length > 0 ? { required: requiredKeys } : {};
  return Create({ "~kind": "Object" }, { type: "object", ...required, properties }, options);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/system/hashing/hash.mjs
var ByteMarker;
(function(ByteMarker) {
  ByteMarker[ByteMarker["Array"] = 0] = "Array";
  ByteMarker[ByteMarker["BigInt"] = 1] = "BigInt";
  ByteMarker[ByteMarker["Boolean"] = 2] = "Boolean";
  ByteMarker[ByteMarker["Date"] = 3] = "Date";
  ByteMarker[ByteMarker["Constructor"] = 4] = "Constructor";
  ByteMarker[ByteMarker["Function"] = 5] = "Function";
  ByteMarker[ByteMarker["Null"] = 6] = "Null";
  ByteMarker[ByteMarker["Number"] = 7] = "Number";
  ByteMarker[ByteMarker["Object"] = 8] = "Object";
  ByteMarker[ByteMarker["RegExp"] = 9] = "RegExp";
  ByteMarker[ByteMarker["String"] = 10] = "String";
  ByteMarker[ByteMarker["Symbol"] = 11] = "Symbol";
  ByteMarker[ByteMarker["TypeArray"] = 12] = "TypeArray";
  ByteMarker[ByteMarker["Undefined"] = 13] = "Undefined";
})(ByteMarker || (ByteMarker = {}));
var Accumulator = BigInt("14695981039346656037");
var [Prime, Size] = [BigInt("1099511628211"), BigInt("18446744073709551616")];
var Bytes = Array.from({ length: 256 }).map((_, i) => BigInt(i));
var F64 = new Float64Array(1);
var F64In = new DataView(F64.buffer);
var F64Out = new Uint8Array(F64.buffer);
var encoder = new TextEncoder;
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/boolean.mjs
function Boolean2(options) {
  return Create({ "~kind": "Boolean" }, { type: "boolean" }, options);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/integer.mjs
var IntegerPattern = "-?(?:0|[1-9][0-9]*)";
function Integer(options) {
  return Create({ "~kind": "Integer" }, { type: "integer" }, options);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/literal.mjs
class InvalidLiteralValue extends Error {
  constructor(value) {
    super(`Invalid Literal value`);
    Object.defineProperty(this, "cause", {
      value: { value },
      writable: false,
      configurable: false,
      enumerable: false
    });
  }
}
function LiteralTypeName(value) {
  return IsBigInt(value) ? "bigint" : IsBoolean(value) ? "boolean" : IsNumber(value) ? "number" : IsString(value) ? "string" : (() => {
    throw new InvalidLiteralValue(value);
  })();
}
function Literal(value, options) {
  return Create({ "~kind": "Literal" }, { type: LiteralTypeName(value), const: value }, options);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/number.mjs
var NumberPattern = "-?(?:0|[1-9][0-9]*)(?:\\.[0-9]+)?";
function Number2(options) {
  return Create({ "~kind": "Number" }, { type: "number" }, options);
}
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/string.mjs
var StringPattern = ".*";
function String2(options) {
  return Create({ "~kind": "String" }, { type: "string" }, options);
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/union.mjs
function Union(anyOf, options = {}) {
  return Create({ "~kind": "Union" }, { anyOf }, options);
}

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/types/record.mjs
var IntegerKey = `^${IntegerPattern}$`;
var NumberKey = `^${NumberPattern}$`;
var StringKey = `^${StringPattern}$`;
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/script/token/internal/char.mjs
function Range(start, end) {
  return Array.from({ length: end - start + 1 }, (_, i) => String.fromCharCode(start + i));
}
var Alpha = [
  ...Range(97, 122),
  ...Range(65, 90)
];
var Zero = "0";
var NonZero = Range(49, 57);
var Digit = [Zero, ...NonZero];
var UnderScore = "_";
var DollarSign = "$";

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/script/token/unsigned_integer.mjs
var AllowedDigits = [...Digit, UnderScore];
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/script/token/ident.mjs
var Initial = [...Alpha, UnderScore, DollarSign];
var Remaining = [...Initial, ...Digit];
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/script/token/unsigned_number.mjs
var AllowedDigits2 = [...Digit, UnderScore];
// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/engine/helpers/keys.mjs
var integerKeyPattern = new RegExp("^(?:0|[1-9][0-9]*)$");

// ../../node_modules/.bun/typebox@1.3.27/node_modules/typebox/build/type/engine/indexed/from_object.mjs
var NumericKeyPattern = new RegExp(IntegerKey);
// src/tools/expand-attachments.ts
function piRecoveryAttachments(entries) {
  return (_sessionId, messageId) => {
    const entry = entries.find((entry) => entry !== null && typeof entry === "object" && entry.id === messageId);
    if (entry?.message?.role !== "user" || !Array.isArray(entry.message.content))
      return [];
    return entry.message.content.flatMap((part, partIndex) => {
      if (!part || part.type !== "image" && part.type !== "file")
        return [];
      return [
        {
          type: part.type,
          filename: part.filename ?? part.name,
          mime: part.mimeType ?? part.mime,
          url: [
            part.url,
            part.source?.uri,
            part.source?.url,
            part.providerFile?.uri
          ].find((value) => typeof value === "string" && value.trim() && !/^(data|blob):/i.test(value.trim())),
          path: part.path ?? part.source?.path,
          partIndex
        }
      ];
    });
  };
}

// src/tools/ctx-expand.ts
var ParamsSchema = _Object_({
  tag: Optional(Union([Number2(), String2()], {
    description: "Tag number from a §N§ tag or a [dropped §N§] placeholder, not a message ordinal. Returns that one item in full. Use alone."
  })),
  start: Optional(Number2({
    description: "First message ordinal of the range (a <session-history> heading's start, or a ctx_search hit), not a tag number."
  })),
  end: Optional(Number2({
    description: "Last message ordinal of the range, inclusive, not a tag number."
  })),
  verbose: Optional(Boolean2({
    description: "With start/end: one entry per message with ordinal and per-part preview instead of the transcript."
  })),
  message: Optional(Number2({
    description: "Message ordinal from a <session-history> heading or a ctx_search hit, not a tag number. Returns that one message in full. Use alone."
  }))
}, { additionalProperties: true });
function ok(text) {
  return { content: [{ type: "text", text }], details: undefined };
}
function err(text) {
  return {
    content: [{ type: "text", text }],
    details: undefined,
    isError: true
  };
}
function createCtxExpandTool(deps) {
  return {
    name: "ctx_expand",
    label: "Magic Context: Expand",
    description: CTX_EXPAND_DESCRIPTION,
    parameters: ParamsSchema,
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      params = unwrapImitatedReducedArgs(params, ["tag", "message", "start"], {
        start: "number",
        end: "number",
        verbose: "boolean",
        message: "number"
      });
      const sessionId = ctx.sessionManager.getSessionId();
      if (!sessionId) {
        return err("Error: no active Pi session.");
      }
      const offsetSource = piRawOrdinalOffsetSource(deps.db, sessionId);
      const unregister = hasRawMessageProvider2(sessionId) ? () => {} : setRawMessageProvider2(sessionId, {
        readMessages: () => readPiSessionMessages(ctx, offsetSource),
        readMessageOutline: () => readPiSessionMessageOutline(ctx, offsetSource),
        readMessagePage: (afterOrdinal, limit, finalWatermark) => readPiSessionMessagePage(ctx, afterOrdinal, limit, finalWatermark, offsetSource)
      });
      try {
        const branch = ctx.sessionManager.getBranch();
        const attachments = piRecoveryAttachments(branch);
        const mode = resolveCtxExpandMode(params, "positive");
        if (mode.kind === "error") {
          return err(mode.message);
        }
        if (mode.kind === "tag") {
          return ok(renderItemByTag2(deps.db, sessionId, mode.tag, "text", attachments));
        }
        const alignment = resolvePiOrdinalAlignmentForContext(deps.db, sessionId, ctx);
        if (isPiOrdinalAlignmentUnanchored(alignment)) {
          const archived = renderSearchArchive2(deps.db, sessionId, mode.kind === "message" ? mode.message : mode.start, mode.kind === "message" ? mode.message : mode.end, CTX_EXPAND_TOKEN_BUDGET, true);
          if (archived)
            return ok(archived);
          return err("This session's history numbering can't be verified right now, so message ordinals can't be expanded. Tags (ctx_expand tag=N) still work.");
        }
        const lostThrough = alignment.offset;
        const firstAvailable = lostThrough + 1;
        if (mode.kind === "message") {
          const archived = renderSearchArchive2(deps.db, sessionId, mode.message, mode.message, CTX_EXPAND_TOKEN_BUDGET);
          if (archived)
            return ok(archived);
          if (mode.message <= lostThrough) {
            return ok(`No message at ordinal ${mode.message}: it is no longer in this session's history, which now starts at message ${firstAvailable}.`);
          }
          return ok(renderMessageByOrdinal2(sessionId, mode.message, attachments));
        }
        const { end, verbose } = mode;
        const requestedStart = mode.start;
        const lastCompartmentEnd = getLastCompartmentEndMessage(deps.db, sessionId);
        const refusal = unresolvedLiveTailRefusal2(deps.db, sessionId, requestedStart, end, lastCompartmentEnd);
        if (refusal)
          return ok(refusal);
        const liveTailAfter = lastCompartmentEnd >= 0 && requestedStart > lastCompartmentEnd ? lastCompartmentEnd : undefined;
        const effectiveEnd = lastCompartmentEnd >= requestedStart ? Math.min(end, lastCompartmentEnd) : end;
        const archived = renderSearchArchive2(deps.db, sessionId, requestedStart, effectiveEnd, CTX_EXPAND_TOKEN_BUDGET, false, liveTailAfter === undefined ? undefined : () => new Map(convertEntriesToRawMessagePage(branch, requestedStart - 1, effectiveEnd - requestedStart + 1, effectiveEnd, alignment.offset).filter((row) => !isUnreachablePiOrdinalSlot(row)).map(({ id, ordinal }) => [id, ordinal])), liveTailAfter);
        if (archived)
          return ok(archived);
        if (effectiveEnd <= lostThrough) {
          return ok(`No messages found in range ${requestedStart}-${effectiveEnd}: those messages are no longer in this session's history, which now starts at message ${firstAvailable}.`);
        }
        const start = Math.max(requestedStart, firstAvailable);
        const lostNote = start > requestedStart ? `Messages ${requestedStart}-${lostThrough} are no longer in this session's history; showing from ${start}.

` : "";
        if (verbose) {
          const v = renderVerboseRange2(sessionId, start, effectiveEnd, CTX_EXPAND_TOKEN_BUDGET, deps.expandTools, attachments);
          if (!v.text) {
            return ok(`No messages found in range ${start}-${effectiveEnd}. The range may be outside this session's history.`);
          }
          const out = [
            `${lostNote}Messages ${start}-${v.lastOrdinal} (verbose). Recover any one in full with ctx_expand(message=<ordinal>):`,
            "",
            v.text
          ];
          if (v.truncated) {
            out.push("", `Truncated at message ${v.lastOrdinal} (budget: ~${CTX_EXPAND_TOKEN_BUDGET} tokens). Call again with start=${v.lastOrdinal + 1} end=${effectiveEnd} verbose=true for more.`);
          }
          return ok(out.join(`
`));
        }
        const chunk = readSessionChunk2(sessionId, CTX_EXPAND_TOKEN_BUDGET, start, effectiveEnd + 1, { expand: false });
        if (!chunk.text || chunk.messageCount === 0) {
          return ok(`No messages found in range ${start}-${end}. The range may be outside this session's history.`);
        }
        const lines = [];
        lines.push(`${lostNote}Messages ${chunk.startIndex}-${chunk.endIndex} (${chunk.messageCount} messages, ~${chunk.tokenEstimate} tokens):`);
        lines.push("");
        lines.push(chunk.text);
        if (chunk.endIndex < effectiveEnd) {
          lines.push("");
          lines.push(`Truncated at message ${chunk.endIndex} (budget: ~${CTX_EXPAND_TOKEN_BUDGET} tokens). Call again with start=${chunk.endIndex + 1} end=${effectiveEnd} for more.`);
        }
        return ok(lines.join(`
`));
      } finally {
        unregister();
      }
    }
  };
}

// ../plugin/src/features/magic-context/memory/memory-visibility.ts
function createMemoryVisibilityPolicy(db, projectIdentity) {
  const identitySet = resolveWorkspaceIdentitySet(db, projectIdentity);
  const workspaced = identitySet.identities.length > 1;
  const expanded = expandWorkspaceIdentitySetWithAliases(db, identitySet.identities);
  const visibleIdentities = workspaced ? expanded.expandedIdentities : identitySet.identities;
  const shareCategories = workspaced ? resolveWorkspaceShareCategories(db, projectIdentity) : null;
  const identityFor = (storedProjectPath) => workspaced ? resolveStoredPathWorkspaceIdentity(storedProjectPath, identitySet.identities, expanded.canonicalIdentityByStoredPath) ?? normalizeStoredProjectPath(storedProjectPath) : normalizeStoredProjectPath(storedProjectPath);
  const owned = (memory) => workspaced ? identityFor(memory.projectPath) === projectIdentity : storedPathBelongsToIdentity(memory.projectPath, projectIdentity);
  const visible = (memory) => {
    if (!workspaced)
      return storedPathBelongsToIdentity(memory.projectPath, projectIdentity);
    if (!storedPathBelongsToWorkspace(memory.projectPath, identitySet.identities, visibleIdentities, expanded.canonicalIdentityByStoredPath)) {
      return false;
    }
    if (identityFor(memory.projectPath) === projectIdentity)
      return true;
    return (memory.status === "active" || memory.status === "permanent") && (memory.expiresAt === null || memory.expiresAt > Date.now()) && memory.shareable === 1 && ["project", "ecosystem", "universe"].includes(memory.scope) && (shareCategories?.includes(memory.category) ?? false);
  };
  return { workspaced, identityFor, visible, owned };
}

// ../plugin/src/tools/ctx-memory/verification-recording.ts
function runImmediateTransaction(db, fn) {
  db.exec("BEGIN IMMEDIATE");
  const transactionStartedAt = performance.now();
  try {
    const result = fn();
    db.exec("COMMIT");
    logSlowWriteTransaction("ctx_memory_mutation", transactionStartedAt);
    return result;
  } catch (error) {
    db.exec("ROLLBACK");
    throw error;
  }
}

// src/tools/ctx-memory.ts
var DEFAULT_LIST_LIMIT = 10;
var PRIMARY_ACTIONS = ["write", "update", "archive", "merge", "get"];
var ALL_ACTIONS = [...PRIMARY_ACTIONS, "list"];
var DREAMER_ONLY_ACTIONS = new Set(["list"]);
var GET_MAX_IDS = 20;
var ParamsShape = {
  action: Union(PRIMARY_ACTIONS.map((a) => Literal(a)), {
    description: "write | update | archive | merge | get"
  }),
  content: String2({
    description: "Send on every call — the memory text for write, update and merge; pass an empty string for archive and get."
  }),
  category: Union(V2_MEMORY_CATEGORIES.map((c) => Literal(c)), {
    description: "Send on every call — the fact's kind for write; on update/merge, the memory's current category to keep it; archive and get ignore it, so pass any valid category."
  }),
  ids: _Array_(Number2(), {
    description: "Send on every call — one id for update, one or more for archive, two or more distinct ids of memories in the same category for merge, 1–20 for get; write takes an empty list."
  }),
  reason: Optional(String2({
    description: "Why it is being archived (optional)."
  }))
};
var ListParamsSchema = _Object_({
  category: Optional(Union(V2_MEMORY_CATEGORIES.map((category) => Literal(category)), {
    description: "Filter listed memories to this category (optional)."
  })),
  limit: Optional(Number2({ description: "Max results for list (default 10)." }))
}, { additionalProperties: true });
var PrimaryParamsSchema = _Object_(ParamsShape, {
  additionalProperties: true
});
var DreamerParamsSchema = _Object_({
  ...ParamsShape,
  limit: Optional(Number2({
    description: "Max results for list (default 10)."
  })),
  superseded_by: Optional(Number2({
    description: "Active same-project/category memory that survives a curate consolidation"
  }))
}, { additionalProperties: true });
function rejectInvalidMemoryArguments(args) {
  if (args === null || typeof args !== "object")
    return;
  const record = args;
  if (record.content !== undefined && typeof record.content !== "string") {
    throw new Error("Error: 'content' must be a string.");
  }
  if (record.reason !== undefined && typeof record.reason !== "string") {
    throw new Error("Error: 'reason' must be a string.");
  }
  if (record.ids !== undefined && (!Array.isArray(record.ids) || record.ids.some((id) => typeof id !== "number" || !Number.isSafeInteger(id) || id < 1))) {
    throw new Error("Error: 'ids' must be an array of positive memory IDs.");
  }
}
function ok2(text) {
  return { content: [{ type: "text", text }], details: undefined };
}
function err2(text) {
  return {
    content: [{ type: "text", text }],
    details: undefined,
    isError: true
  };
}
function normalizeLimit(limit) {
  if (typeof limit !== "number" || !Number.isFinite(limit) || limit === 0)
    return DEFAULT_LIST_LIMIT;
  return Math.max(1, Math.floor(limit));
}
function formatMemoryList(memories, dateField = "updatedAt") {
  if (memories.length === 0)
    return "No active memories found.";
  const rows = memories.map((m) => ({
    id: String(m.id),
    category: m.category,
    status: m.status,
    verification: m.verificationStatus,
    timestamp: new Date(m[dateField]).toISOString(),
    content: m.content.replace(/\s+/g, " ").trim()
  }));
  const headers = {
    id: "ID",
    category: "CATEGORY",
    status: "STATUS",
    verification: "VERIFY",
    timestamp: dateField === "createdAt" ? "CREATED" : "UPDATED",
    content: "CONTENT"
  };
  const widths = {
    id: Math.max(headers.id.length, ...rows.map((r) => r.id.length)),
    category: Math.max(headers.category.length, ...rows.map((r) => r.category.length)),
    status: Math.max(headers.status.length, ...rows.map((r) => r.status.length)),
    verification: Math.max(headers.verification.length, ...rows.map((r) => r.verification.length)),
    timestamp: Math.max(headers.timestamp.length, ...rows.map((r) => r.timestamp.length))
  };
  const fmt = (r) => [
    r.id.padEnd(widths.id),
    r.category.padEnd(widths.category),
    r.status.padEnd(widths.status),
    r.verification.padEnd(widths.verification),
    r.timestamp.padEnd(widths.timestamp),
    r.content
  ].join(" | ");
  const allActive = memories.every((memory) => memory.status === "active");
  return [
    `Found ${rows.length} ${allActive ? "active " : ""}${rows.length === 1 ? "memory" : "memories"}:`,
    "",
    fmt(headers),
    [
      "-".repeat(widths.id),
      "-".repeat(widths.category),
      "-".repeat(widths.status),
      "-".repeat(widths.verification),
      "-".repeat(widths.timestamp),
      "-------"
    ].join("-+-"),
    ...rows.map(fmt)
  ].join(`
`);
}
function isPrimaryMutableMemory(memory) {
  return (memory.status === "active" || memory.status === "permanent") && memory.supersededByMemoryId === null;
}
function inactiveMemoryError(id, action) {
  return `Error: Memory with ID ${id} is archived or superseded; restore it before ${action}.`;
}
var getNotVisibleMessage = (id) => `id ${id}: not found or not visible from this project`;
function formatGetOutput(args) {
  const found = [];
  const missing = [];
  for (const id of args.requestedIds) {
    const memory = args.memoriesById.get(id);
    if (memory)
      found.push(memory);
    else
      missing.push(getNotVisibleMessage(id));
  }
  const parts = [];
  if (found.length > 0)
    parts.push(formatMemoryList(found, "createdAt"));
  if (missing.length > 0)
    parts.push(missing.join(`
`));
  return parts.join(`

`);
}
function updateMemoryContentInCurrentTransaction(db, memory, content, normalizedHash, category) {
  db.prepare("UPDATE memories SET content = ?, normalized_hash = ?, category = ?, updated_at = ? WHERE id = ?").run(content, normalizedHash, category, Date.now(), memory.id);
  if (hasMemoryShareableColumn2(db)) {
    db.prepare("UPDATE memories SET shareable = 0 WHERE id = ?").run(memory.id);
  }
  if (hasMemoryClassifiedAtColumn2(db)) {
    db.prepare("UPDATE memories SET classified_at = NULL WHERE id = ?").run(memory.id);
  }
  db.prepare("DELETE FROM memory_embeddings WHERE memory_id = ?").run(memory.id);
  invalidateMemory2(memory.projectPath, memory.id);
}
function queueEmbedding(args) {
  const snapshot = getProjectEmbeddingSnapshot2(args.projectIdentity);
  if (!snapshot?.enabled)
    return;
  (async () => {
    try {
      const result = await embedTextForProject2(args.projectIdentity, args.content);
      if (!result) {
        log2(`[magic-context-pi] embedding skipped for memory ${args.memoryId}: provider unavailable.`);
        return;
      }
      saveEmbedding(args.deps.db, args.memoryId, result.vector, result.modelId);
      log2(`[magic-context-pi] proactively embedded memory ${args.memoryId}.`);
    } catch (error) {
      log2(`[magic-context-pi] embedding failed for memory ${args.memoryId}:`, error);
    }
  })();
}
function createCtxMemoryTool(deps) {
  const dreamerAllowed = deps.allowDreamerActions === true;
  const resolveProject = deps.resolveProjectIdentity ?? resolveProjectIdentityForSession;
  return {
    name: "ctx_memory",
    label: "Magic Context: Memory",
    description: CTX_MEMORY_DESCRIPTION,
    parameters: dreamerAllowed ? DreamerParamsSchema : PrimaryParamsSchema,
    prepareArguments(args) {
      rejectInvalidMemoryArguments(args);
      return args;
    },
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      params = unwrapImitatedReducedArgs(params, ["action"], {
        action: { type: "enum", values: ALL_ACTIONS },
        content: "string",
        category: { type: "enum", values: V2_MEMORY_CATEGORIES },
        ids: { type: "array", items: "number", maxItems: 100 },
        limit: "number",
        reason: "string",
        superseded_by: "number"
      });
      if (params.action === undefined) {
        return err2("Error: Action 'undefined' is not allowed in this context.");
      }
      if (!dreamerAllowed && DREAMER_ONLY_ACTIONS.has(params.action)) {
        return err2(`Error: Action '${params.action}' is not allowed in this context.`);
      }
      const projectIdentity = resolveProject(ctx.cwd);
      if (!projectIdentity) {
        return err2("Error: Could not resolve project identity for memory action.");
      }
      await deps.ensureProjectRegistered?.(ctx.cwd, deps.db);
      const activeCurateCategory = dreamerAllowed ? getActiveCurateCategory(deps.db, projectIdentity) : null;
      if (activeCurateCategory) {
        const usesCategory = ["write", "update", "merge", "list"].includes(params.action);
        const usesIds = ["update", "archive", "merge", "get"].includes(params.action);
        const usesSuccessor = params.action === "update" || params.action === "archive";
        const scopeRefusal = getCurateCategoryScopeRefusal({
          scope: activeCurateCategory,
          action: params.action,
          requestedCategory: usesCategory ? params.category : undefined,
          ids: usesIds ? [
            ...params.ids ?? [],
            ...usesSuccessor && Number.isInteger(params.superseded_by) ? [params.superseded_by] : []
          ] : [],
          categoryForId: (id) => {
            const category = getMemoryById2(deps.db, id)?.category;
            return category ? curateCategoryForMemoryCategory(category) : null;
          }
        });
        if (scopeRefusal)
          return err2(scopeRefusal);
      }
      const visibility = createMemoryVisibilityPolicy(deps.db, projectIdentity);
      const targetIdentityForStoredPath = visibility.identityFor;
      const memoryVisibleToTool = visibility.visible;
      const memoryOwnedByTool = visibility.owned;
      const snapshot = getProjectEmbeddingSnapshot2(projectIdentity);
      if (snapshot ? !snapshot.features.memoryEnabled : deps.memoryEnabled === false) {
        return err2(snapshot?.memoryDisabledReason ?? "Cross-session memory is disabled for this project.");
      }
      const sessionId = ctx.sessionManager.getSessionId();
      let curateSuccessor = null;
      if (dreamerAllowed && (params.action === "archive" || params.action === "update")) {
        const verdict = params.action;
        const ids = params.ids;
        const content = params.content?.trim();
        const validShape = ids && ids.length > 0 && ids.every(Number.isInteger) && (verdict !== "update" || ids.length === 1 && Boolean(content));
        if (validShape) {
          const uniqueIds = [...new Set(ids)];
          const memories = uniqueIds.map((id) => getMemoryById2(deps.db, id));
          if (memories.every((memory) => memory && memoryVisibleToTool(memory))) {
            curateSuccessor = Number.isInteger(params.superseded_by) ? getMemoryById2(deps.db, params.superseded_by) : null;
            const refusals = memories.flatMap((memory) => {
              if (!memory)
                return [];
              const refusal = assessCurateMutationSafety({
                memory,
                verdict,
                reason: params.reason,
                replacementContent: content,
                successor: curateSuccessor,
                projectIdentity: (candidate) => targetIdentityForStoredPath(candidate.projectPath)
              });
              return refusal ? [refusal] : [];
            });
            if (refusals.length > 0) {
              let refused = 0;
              for (const refusal of refusals) {
                refused = recordCurateSafetyRefusal(sessionId, refusal);
              }
              return ok2(formatCurateSafetyRefusal(verdict, refusals, refused));
            }
          }
        }
      }
      if (params.action === "write") {
        const content = params.content?.trim();
        if (!content)
          return err2("Error: 'content' is required when action is 'write'.");
        const rawCategory = params.category;
        if (!rawCategory) {
          return err2("Error: 'category' is required when action is 'write'.");
        }
        const existing = getMemoryByHash2(deps.db, projectIdentity, rawCategory, computeNormalizedHash(content));
        if (existing) {
          updateMemorySeenCount2(deps.db, existing.id);
          return ok2(`Memory already exists [ID: ${existing.id}] in ${rawCategory} (seen count incremented).`);
        }
        const { memory, inserted } = insertMemoryIdempotent2(deps.db, {
          projectPath: projectIdentity,
          category: rawCategory,
          content,
          sourceSessionId: sessionId,
          sourceType: dreamerAllowed ? "dreamer" : "agent"
        });
        if (!inserted) {
          return ok2(`Memory already exists [ID: ${memory.id}] in ${rawCategory} (seen count incremented).`);
        }
        queueEmbedding({ deps, projectIdentity, memoryId: memory.id, content });
        return ok2(`Saved memory [ID: ${memory.id}] in ${rawCategory}.`);
      }
      if (params.action === "list") {
        const limit = normalizeLimit(params.limit);
        const filtered = getMemoriesByProject2(deps.db, projectIdentity);
        const category = params.category;
        const filtered2 = activeCurateCategory ? filtered.filter((memory) => curateCategoryForMemoryCategory(memory.category) === activeCurateCategory) : category ? filtered.filter((memory) => memory.category === category) : filtered;
        return ok2(formatMemoryList(filtered2.slice(0, limit)));
      }
      if (params.action === "get") {
        const getIds = params.ids;
        if (!getIds || getIds.length === 0 || !getIds.every(Number.isInteger)) {
          return err2("Error: 'ids' must contain at least one integer memory ID when action is 'get'.");
        }
        if (getIds.length > GET_MAX_IDS) {
          return err2(`Error: 'ids' must contain at most ${GET_MAX_IDS} memory IDs when action is 'get' (got ${getIds.length}).`);
        }
        const uniqueIds = [...new Set(getIds)];
        const fetched = getMemoriesByIds2(deps.db, uniqueIds);
        const memoriesById = new Map(fetched.filter((memory) => memoryVisibleToTool(memory)).map((memory) => [memory.id, memory]));
        return ok2(formatGetOutput({
          requestedIds: uniqueIds,
          memoriesById
        }));
      }
      if (params.action === "update") {
        const updateIds = params.ids;
        if (updateIds?.length !== 1 || !updateIds.every(Number.isInteger)) {
          return err2("Error: 'ids' must contain exactly one integer memory ID when action is 'update'.");
        }
        const updateId = updateIds[0];
        const content = params.content?.trim();
        if (!content) {
          return err2("Error: 'content' is required when action is 'update'.");
        }
        const memory = getMemoryById2(deps.db, updateId);
        const updateAllowed = memory ? dreamerAllowed ? memoryVisibleToTool(memory) : memoryOwnedByTool(memory) : false;
        if (!memory || !updateAllowed) {
          return err2(`Error: Memory with ID ${updateId} was not found.`);
        }
        if (!dreamerAllowed && !isPrimaryMutableMemory(memory)) {
          return err2(inactiveMemoryError(updateId, "updating"));
        }
        const normalizedHash = computeNormalizedHash(content);
        const targetCategory = params.category ?? memory.category;
        const targetIdentity = targetIdentityForStoredPath(memory.projectPath);
        let duplicateId;
        runImmediateTransaction(deps.db, () => {
          const duplicate = getMemoryByHash2(deps.db, targetIdentity, targetCategory, normalizedHash);
          if (duplicate && duplicate.id !== memory.id) {
            duplicateId = duplicate.id;
            return;
          }
          updateMemoryContentInCurrentTransaction(deps.db, memory, content, normalizedHash, targetCategory);
          queueMemoryMutation(deps.db, {
            projectPath: targetIdentity,
            mutationType: "update",
            targetMemoryId: memory.id,
            category: targetCategory,
            newContent: content
          });
        });
        if (duplicateId !== undefined) {
          return err2(`Error: Memory content already exists as ID ${duplicateId}; merge or archive duplicates instead.`);
        }
        queueEmbedding({
          deps,
          projectIdentity: targetIdentity,
          memoryId: memory.id,
          content
        });
        return ok2(`Updated memory [ID: ${memory.id}] in ${targetCategory}.`);
      }
      if (params.action === "merge") {
        const ids = params.ids;
        if (!ids || ids.length < 2 || !ids.every(Number.isInteger)) {
          return err2("Error: 'ids' must include at least two integer memory IDs when action is 'merge'.");
        }
        if (new Set(ids).size !== ids.length) {
          return err2("Error: 'ids' must include at least two distinct memory IDs when action is 'merge'.");
        }
        const content = params.content?.trim();
        if (!content) {
          return err2("Error: 'content' is required when action is 'merge'.");
        }
        const sourceMemories = ids.map((id) => getMemoryById2(deps.db, id)).filter((memory) => Boolean(memory));
        if (sourceMemories.length !== ids.length) {
          return err2("Error: One or more source memories were not found.");
        }
        if (!dreamerAllowed) {
          const foreign = sourceMemories.find((memory) => !memoryOwnedByTool(memory));
          if (foreign) {
            return err2(`Error: Memory with ID ${foreign.id} was not found.`);
          }
          const inactive = sourceMemories.find((memory) => !isPrimaryMutableMemory(memory));
          if (inactive) {
            return err2(inactiveMemoryError(inactive.id, "merging"));
          }
        } else if (visibility.workspaced) {
          const blocked = sourceMemories.find((memory) => !memoryVisibleToTool(memory));
          if (blocked) {
            return err2(`Error: Memory with ID ${blocked.id} is in a category not shared with this workspace member and cannot be merged.`);
          }
        }
        const sourceCategories = new Set(sourceMemories.map((memory) => memory.category));
        if (sourceCategories.size > 1) {
          return err2(`Error: Cannot merge memories from different categories (${[...sourceCategories].join(", ")}). If they are genuine duplicates, one is miscategorized — archive the redundant one instead of merging across categories.`);
        }
        const requestedCategoryTyped = params.category;
        const fallbackCategory = sourceMemories[0]?.category;
        const category = requestedCategoryTyped ?? fallbackCategory;
        if (!category) {
          return err2("Error: A valid category is required when action is 'merge'.");
        }
        if (dreamerAllowed) {
          const refusal = preflightCurateMerge(sourceMemories, sessionId);
          if (refusal)
            return ok2(refusal);
        }
        const normalizedHash = computeNormalizedHash(content);
        const mergedSeenCount = sourceMemories.reduce((sum, memory) => sum + memory.seenCount, 0);
        const mergedRetrievalCount = sourceMemories.reduce((sum, memory) => sum + memory.retrievalCount, 0);
        const mergedFromIds = Array.from(new Set(sourceMemories.flatMap((memory) => {
          let parsed = [];
          try {
            parsed = memory.mergedFrom ? JSON.parse(memory.mergedFrom) : [];
          } catch {
            parsed = [];
          }
          const priorIds = Array.isArray(parsed) ? parsed.filter((value) => typeof value === "number") : [];
          return [memory.id, ...priorIds];
        }))).sort((left, right) => left - right);
        const mergedFrom = JSON.stringify(mergedFromIds);
        const mergedStatus = sourceMemories.some((memory) => memory.status === "permanent") ? "permanent" : "active";
        const mergedExpiresAt = resolveMergedExpiresAt2(sourceMemories);
        let canonicalMemory;
        let conflictId;
        deps.db.transaction(() => {
          const duplicate = getMemoryByHash2(deps.db, projectIdentity, category, normalizedHash);
          const canonicalExisting = duplicate && ids.includes(duplicate.id) ? duplicate : null;
          if (duplicate && !canonicalExisting) {
            conflictId = duplicate.id;
            return;
          }
          let canonicalContentChanged = false;
          if (canonicalExisting) {
            canonicalMemory = canonicalExisting;
            canonicalContentChanged = canonicalMemory.content !== content || canonicalMemory.normalizedHash !== normalizedHash;
            if (canonicalContentChanged) {
              updateMemoryContent2(deps.db, canonicalMemory.id, content, normalizedHash);
            }
          } else {
            canonicalMemory = insertMemory2(deps.db, {
              projectPath: projectIdentity,
              category,
              content,
              sourceSessionId: sessionId,
              sourceType: dreamerAllowed ? "dreamer" : "agent",
              expiresAt: mergedExpiresAt
            });
          }
          mergeMemoryStats2(deps.db, canonicalMemory.id, mergedSeenCount, mergedRetrievalCount, mergedFrom, mergedStatus, mergedExpiresAt);
          for (const memory of sourceMemories) {
            if (memory.id === canonicalMemory.id) {
              continue;
            }
            supersededMemory2(deps.db, memory.id, canonicalMemory.id);
            queueMemoryMutation(deps.db, {
              projectPath: normalizeStoredProjectPath(memory.projectPath),
              mutationType: "superseded",
              targetMemoryId: memory.id,
              supersededById: canonicalMemory.id
            });
          }
          if (canonicalExisting && canonicalContentChanged) {
            queueMemoryMutation(deps.db, {
              projectPath: normalizeStoredProjectPath(canonicalMemory.projectPath),
              mutationType: "update",
              targetMemoryId: canonicalMemory.id,
              category,
              newContent: content
            });
          }
        }).immediate();
        if (conflictId !== undefined) {
          return err2(`Error: Memory content already exists as ID ${conflictId}; update or archive existing duplicates instead.`);
        }
        queueEmbedding({
          deps,
          projectIdentity,
          memoryId: canonicalMemory.id,
          content
        });
        const supersededIds = sourceMemories.map((memory) => memory.id).filter((id) => id !== canonicalMemory.id);
        return ok2(`Merged memories [${ids.join(", ")}] into canonical memory [ID: ${canonicalMemory.id}] in ${category}; superseded [${supersededIds.join(", ")}].`);
      }
      if (params.action === "archive") {
        const rawArchiveIds = params.ids;
        if (!rawArchiveIds || rawArchiveIds.length === 0 || !rawArchiveIds.every(Number.isInteger)) {
          return err2("Error: 'ids' must contain at least one integer memory ID when action is 'archive'.");
        }
        const archiveIds = [...new Set(rawArchiveIds)];
        for (const memoryId of archiveIds) {
          const memory = getMemoryById2(deps.db, memoryId);
          const archiveAllowed = memory ? dreamerAllowed ? memoryVisibleToTool(memory) : memoryOwnedByTool(memory) : false;
          if (!memory || !archiveAllowed) {
            return err2(`Error: Memory with ID ${memoryId} was not found.`);
          }
          if (!dreamerAllowed && !isPrimaryMutableMemory(memory)) {
            return err2(inactiveMemoryError(memoryId, "archiving"));
          }
        }
        const targets = archiveIds.map((memoryId) => {
          const memory = getMemoryById2(deps.db, memoryId);
          if (!memory)
            throw new Error(`validated memory ${memoryId} disappeared`);
          return {
            memoryId,
            projectIdentity: targetIdentityForStoredPath(memory.projectPath)
          };
        });
        runImmediateTransaction(deps.db, () => {
          for (const target of targets) {
            archiveMemory2(deps.db, target.memoryId, params.reason);
            if (dreamerAllowed && curateSuccessor) {
              supersededMemory2(deps.db, target.memoryId, curateSuccessor.id);
              queueMemoryMutation(deps.db, {
                projectPath: target.projectIdentity,
                mutationType: "superseded",
                targetMemoryId: target.memoryId,
                supersededById: curateSuccessor.id
              });
            } else {
              queueMemoryMutation(deps.db, {
                projectPath: target.projectIdentity,
                mutationType: "archive",
                targetMemoryId: target.memoryId
              });
            }
          }
        });
        const reasonSuffix = params.reason ? ` (${params.reason})` : "";
        const idList = archiveIds.join(", ");
        const plural = archiveIds.length > 1 ? "memories" : "memory";
        return ok2(`Archived ${plural} [ID: ${idList}]${reasonSuffix}.`);
      }
      return err2("Error: Unknown action.");
    }
  };
}
function createCtxMemoryListTool(deps) {
  const memoryTool = createCtxMemoryTool({
    ...deps,
    allowDreamerActions: true
  });
  return {
    name: "ctx_memory_list",
    label: "Magic Context: Memory List",
    description: CTX_MEMORY_LIST_DESCRIPTION,
    parameters: ListParamsSchema,
    async execute(toolCallId, params, signal, onUpdate, ctx) {
      return memoryTool.execute(toolCallId, { ...params, action: "list" }, signal, onUpdate, ctx);
    }
  };
}

// ../plugin/src/features/magic-context/smart-notes/condition-compiler.ts
import { existsSync as existsSync8 } from "node:fs";
import { isAbsolute as isAbsolute5 } from "node:path";

// ../retina-local-fs/src/path-fence.ts
import { lstat, realpath } from "node:fs/promises";
import { homedir as homedir3 } from "node:os";
import { basename as basename3, dirname as dirname6, isAbsolute as isAbsolute4, join as join5, relative, resolve as resolve5, sep } from "node:path";

// ../retina-local-fs/src/errors.ts
class ProviderError extends Error {
  code;
  constructor(code, message) {
    super(message);
    this.code = code;
    this.name = "ProviderError";
  }
}

// ../retina-local-fs/src/path-fence.ts
async function resolveAndFenceProviderPath(configuredPath, options) {
  const { home, dataDirectory, aliases } = await resolveFenceRoots(options);
  const expanded = configuredPath.startsWith("~/") ? join5(home, configuredPath.slice(2)) : configuredPath === "~" ? home : configuredPath;
  const absolute = isAbsolute4(expanded) ? resolve5(expanded) : resolve5(options.cwd ?? process.cwd(), expanded);
  const canonical = await canonicalPath(absolute, options.allowMissing);
  if (fenceCandidates(canonical, aliases).some((candidate) => isFencedPath(candidate, home, dataDirectory))) {
    throw new ProviderError("fenced_path", `Refusing fenced path: ${canonical}`);
  }
  return canonical;
}
var FENCED_CORTEXKIT_ROOTS = ["plexus", "claustrum", "staging", "run", "magic-context"];
async function resolveFenceRoots(options) {
  const configuredHomePath = resolve5(options.homeDirectory ?? process.env.HOME ?? homedir3());
  let home;
  try {
    home = await realpath(configuredHomePath);
  } catch (error) {
    throw fsError(configuredHomePath, error);
  }
  const configuredDataDirectory = resolve5(options.dataDirectory ?? (process.env.XDG_DATA_HOME || join5(home, ".local", "share")));
  const dataDirectory = await canonicalPath(configuredDataDirectory, true);
  const aliases = [];
  const logicalCortexkit = join5(dataDirectory, "cortexkit");
  for (const logical of [
    logicalCortexkit,
    ...FENCED_CORTEXKIT_ROOTS.map((root) => join5(logicalCortexkit, root))
  ]) {
    const canonical = await canonicalPath(logical, true);
    if (canonical !== logical)
      aliases.push({ logical, canonical });
  }
  return { home, dataDirectory, aliases };
}
function fenceCandidates(canonical, aliases) {
  const candidates = [canonical];
  for (const alias of aliases) {
    const relativeToAlias = relative(alias.canonical, canonical);
    const inside = relativeToAlias === "" || relativeToAlias !== ".." && !relativeToAlias.startsWith(`..${sep}`) && !isAbsolute4(relativeToAlias);
    if (inside)
      candidates.push(join5(alias.logical, relativeToAlias));
  }
  return candidates;
}
async function canonicalPath(path, allowMissing) {
  try {
    return await realpath(path);
  } catch (error) {
    if (!allowMissing || !isMissingError(error)) {
      throw fsError(path, error);
    }
    const suffix = [];
    let candidate = path;
    while (true) {
      let symbolicLink = false;
      try {
        symbolicLink = (await lstat(candidate)).isSymbolicLink();
      } catch (candidateError) {
        if (!isMissingError(candidateError)) {
          throw fsError(path, candidateError);
        }
      }
      if (symbolicLink)
        throw fsError(path, error);
      const parent = dirname6(candidate);
      if (parent === candidate) {
        throw fsError(path, error);
      }
      suffix.unshift(basename3(candidate));
      candidate = parent;
      try {
        return join5(await realpath(candidate), ...suffix);
      } catch (parentError) {
        if (!isMissingError(parentError)) {
          throw fsError(path, parentError);
        }
      }
    }
  }
}
function isFencedPath(canonicalPath, homeDirectory, dataDirectory = process.env.XDG_DATA_HOME || join5(resolve5(homeDirectory), ".local", "share")) {
  const cortexkitRoot = join5(resolve5(dataDirectory), "cortexkit");
  const relativeToCortexkit = relative(cortexkitRoot, canonicalPath);
  const insideCortexkit = relativeToCortexkit !== "" && relativeToCortexkit !== ".." && !relativeToCortexkit.startsWith(`..${sep}`) && !isAbsolute4(relativeToCortexkit);
  const parts = insideCortexkit ? relativeToCortexkit.split(sep) : [];
  const pathParts = canonicalPath.split(sep).filter(Boolean);
  const name = basename3(canonicalPath);
  const catalogDirectoryCarveIn = pathParts.includes("catalog");
  const moduleBinCarveIn = parts.length >= 2 && parts[1] === "bin";
  const catalogJsonCarveIn = name.endsWith(".json") && name.includes("catalog");
  const rootWithoutCarveIns = insideCortexkit && (parts[0] === "run" || parts[0] === "magic-context");
  if (!rootWithoutCarveIns && (catalogDirectoryCarveIn || moduleBinCarveIn || catalogJsonCarveIn)) {
    return false;
  }
  const inFencedRoot = insideCortexkit && FENCED_CORTEXKIT_ROOTS.includes(parts[0] ?? "");
  const fencedBasename = name.includes("binding-key") || name.endsWith(".handle");
  const plexusStore = insideCortexkit && parts[0] === "plexus" && name.startsWith("store.db");
  return inFencedRoot || fencedBasename || plexusStore;
}
function fsError(path, error) {
  const message = error instanceof Error ? error.message : String(error);
  return new ProviderError("unreadable_path", `Could not read ${path}: ${message}`);
}
function isMissingError(error) {
  return error !== null && typeof error === "object" && "code" in error && (error.code === "ENOENT" || error.code === "ENOTDIR");
}

// ../retina-local-fs/src/provider.ts
import { execFile } from "node:child_process";
import { promisify } from "node:util";
var execFileAsync = promisify(execFile);
function parseSemver(value) {
  const match = /^v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/.exec(value);
  if (!match) {
    throw new ProviderError("invalid_config", `Invalid semantic version: ${value}`);
  }
  return {
    major: Number(match[1]),
    minor: Number(match[2]),
    patch: Number(match[3]),
    prerelease: match[4] ? match[4].split(".").map((part) => /^\d+$/.test(part) ? Number(part) : part) : []
  };
}
function validateProviderConfig(input) {
  try {
    return { success: true, config: parseConfig(input) };
  } catch (error) {
    return {
      success: false,
      reason: error instanceof Error ? error.message : String(error)
    };
  }
}
function parseConfig(value) {
  const config = requireObject(value, "config");
  if ("any" in config) {
    requireOnlyKeys(config, ["any"], "compound config");
    if (!Array.isArray(config.any) || config.any.length < 1 || config.any.length > 4) {
      invalid("config.any must contain between 1 and 4 predicates");
    }
    return { any: config.any.map(parseAtomicPredicate) };
  }
  return parseAtomicPredicate(config);
}
function parseAtomicPredicate(value) {
  const predicate = requireObject(value, "predicate");
  if (typeof predicate.kind !== "string") {
    invalid("predicate.kind must be a string");
  }
  switch (predicate.kind) {
    case "file_contains":
      requireOnlyKeys(predicate, ["kind", "path", "needle", "absent", "resolved_path_exists"], predicate.kind);
      return {
        kind: predicate.kind,
        path: requireString(predicate.path, "path"),
        needle: requireString(predicate.needle, "needle", true),
        ...optionalBoolean(predicate.absent, "absent") === undefined ? {} : { absent: predicate.absent },
        ...predicateAudit(predicate)
      };
    case "path_exists":
      requireOnlyKeys(predicate, ["kind", "path", "gone", "resolved_path_exists"], predicate.kind);
      return {
        kind: predicate.kind,
        path: requireString(predicate.path, "path"),
        ...optionalBoolean(predicate.gone, "gone") === undefined ? {} : { gone: predicate.gone },
        ...predicateAudit(predicate)
      };
    case "mtime_after":
      requireOnlyKeys(predicate, ["kind", "path", "since_ms", "resolved_path_exists"], predicate.kind);
      return {
        kind: predicate.kind,
        path: requireString(predicate.path, "path"),
        since_ms: requireFiniteNumber(predicate.since_ms, "since_ms"),
        ...predicateAudit(predicate)
      };
    case "git_commit_after":
      requireOnlyKeys(predicate, ["kind", "repo_path", "ref", "sha", "resolved_path_exists"], predicate.kind);
      return {
        kind: predicate.kind,
        repo_path: requireString(predicate.repo_path, "repo_path"),
        sha: requireGitArgument(predicate.sha, "sha"),
        ...predicate.ref === undefined ? {} : { ref: requireGitArgument(predicate.ref, "ref") },
        ...predicateAudit(predicate)
      };
    case "git_tag_matching": {
      requireOnlyKeys(predicate, ["kind", "repo_path", "pattern", "above", "resolved_path_exists"], predicate.kind);
      const above = predicate.above === undefined ? undefined : requireString(predicate.above, "above");
      if (above !== undefined) {
        parseSemver(above);
      }
      return {
        kind: predicate.kind,
        repo_path: requireString(predicate.repo_path, "repo_path"),
        pattern: requireGitArgument(predicate.pattern, "pattern"),
        ...above === undefined ? {} : { above },
        ...predicateAudit(predicate)
      };
    }
    default:
      invalid(`Unsupported predicate kind: ${predicate.kind}`);
  }
}
function requireObject(value, field) {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    invalid(`${field} must be an object`);
  }
  return value;
}
function requireOnlyKeys(value, allowed, field) {
  const unknown = Object.keys(value).filter((key) => !allowed.includes(key));
  if (unknown.length > 0) {
    invalid(`${field} contains unknown field(s): ${unknown.join(", ")}`);
  }
}
function requireString(value, field, allowEmpty = false) {
  if (typeof value !== "string" || !allowEmpty && value.length === 0) {
    invalid(`${field} must be ${allowEmpty ? "a string" : "a non-empty string"}`);
  }
  return value;
}
function requireGitArgument(value, field) {
  const text = requireString(value, field);
  if (text.startsWith("-")) {
    invalid(`${field} must not start with "-"`);
  }
  if (/[\u0000-\u001f\u007f]/.test(text)) {
    invalid(`${field} must not contain control characters`);
  }
  return text;
}
function predicateAudit(predicate) {
  const exists = optionalBoolean(predicate.resolved_path_exists, "resolved_path_exists");
  return exists === undefined ? {} : { resolved_path_exists: exists };
}
function optionalBoolean(value, field) {
  if (value !== undefined && typeof value !== "boolean") {
    invalid(`${field} must be a boolean`);
  }
  return value;
}
function requireFiniteNumber(value, field) {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    invalid(`${field} must be a finite number`);
  }
  return value;
}
function invalid(message) {
  throw new ProviderError("invalid_config", message);
}

// ../plugin/src/features/magic-context/smart-notes/condition-compiler.ts
var RETINA_LOCAL_FS_PROVIDER = "local-fs";
var VALUE = String.raw`(?:"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|\S+)`;
async function compileSurfaceCondition(surfaceCondition, options) {
  const plainReason = unsafeGrammarReason(surfaceCondition);
  if (plainReason)
    return { status: "plain", reason: plainReason };
  const parsed = parseCondition(surfaceCondition, options.projectPath);
  if (parsed === null)
    return { status: "plain" };
  const now = (options.now ?? Date.now)();
  const resolvePath = options.resolvePath ?? (async (path) => {
    const resolved = await resolveAndFenceProviderPath(path, {
      allowMissing: true,
      homeDirectory: options.homeDirectory,
      dataDirectory: options.dataDirectory,
      cwd: options.projectPath
    });
    return { path: resolved, exists: existsSync8(resolved) };
  });
  let predicates;
  try {
    predicates = [];
    for (const predicate of parsed) {
      predicates.push(await resolvePredicate(predicate, resolvePath, now));
    }
  } catch (error) {
    const code = error !== null && typeof error === "object" && "code" in error ? error.code : undefined;
    return {
      status: "refused",
      reason: code === "fenced_path" ? "fenced path" : "path resolution failed"
    };
  }
  const candidate = predicates.length === 1 ? predicates[0] : { any: predicates };
  const validation = validateProviderConfig(candidate);
  if (!validation.success) {
    return {
      status: "refused",
      reason: `provider schema: ${singleLine(validation.reason)}`.slice(0, 180)
    };
  }
  return {
    status: "compiled",
    provider: RETINA_LOCAL_FS_PROVIDER,
    config: validation.config,
    compiledAt: now
  };
}
function conditionCompileStorageFields(result) {
  if (result.status === "compiled") {
    return {
      compiledProvider: result.provider,
      compiledConfig: JSON.stringify(result.config),
      compiledAt: result.compiledAt,
      compileStatus: result.status
    };
  }
  return {
    compiledProvider: null,
    compiledConfig: null,
    compiledAt: null,
    compileStatus: result.status
  };
}
function conditionCompileReplySuffix(result) {
  if (result.status === "compiled") {
    return `
- Retina provider: ${result.provider}`;
  }
  if (result.status === "refused") {
    return `
- Retina compile refused: ${result.reason}`;
  }
  return "";
}
function parseCondition(surfaceCondition, projectPath) {
  const trimmed = surfaceCondition.trim();
  const either = trimmed.match(/^either\s+(.+)$/i);
  if (!either) {
    const predicate = parseAtomicCondition(trimmed, projectPath);
    return predicate ? [predicate] : null;
  }
  const clauses = splitOrClauses(either[1]);
  if (clauses.length < 2)
    return null;
  const predicates = clauses.map((clause) => parseAtomicCondition(clause, projectPath));
  return predicates.every((predicate) => predicate !== null) ? predicates : null;
}
function parseAtomicCondition(text, projectPath) {
  const fileContains = text.match(new RegExp(`^(?:when\\s+)?file\\s+(${VALUE})\\s+(no longer contains|contains)\\s+(${VALUE})$`, "i"));
  if (fileContains) {
    const path = unquote(fileContains[1]);
    const needle = unquote(fileContains[3].trim());
    if (path === null || needle === null)
      return null;
    return {
      kind: "file_contains",
      path,
      needle,
      ...fileContains[2].toLowerCase() === "no longer contains" ? { absent: true } : {}
    };
  }
  const commit = text.match(new RegExp(`^(?:when\\s+)?(?:repo(?:sitory)?\\s+)?(${VALUE})\\s+has\\s+a\\s+commit\\s+(?:after|newer than)\\s+([0-9a-f]{7,64})$`, "i"));
  if (commit) {
    const repoPath = unquote(commit[1]);
    if (repoPath === null)
      return null;
    return {
      kind: "git_commit_after",
      repo_path: repoPath,
      sha: commit[2]
    };
  }
  const tag = text.match(new RegExp(`^(?:when\\s+)?a\\s+tag\\s+(?:(?:matching\\s+(${VALUE})(?:\\s+above\\s+semver\\s+(${VALUE}))?)|(?:above\\s+semver\\s+(${VALUE})))\\s+appears(?:\\s+in\\s+(?:repo(?:sitory)?\\s+)?(${VALUE}))?$`, "i"));
  if (tag) {
    const pattern = tag[1] ? unquote(tag[1]) : "*";
    const above = unquote(tag[2] ?? tag[3] ?? "");
    const repoPath = tag[4] ? unquote(tag[4]) : projectPath;
    if (pattern === null || above === null || repoPath === null)
      return null;
    return {
      kind: "git_tag_matching",
      repo_path: repoPath,
      pattern,
      ...above.length > 0 ? { above } : {}
    };
  }
  const mtime = text.match(new RegExp(`^(?:when\\s+)?(?:file\\s+)?(${VALUE})\\s+(changes|is rebuilt|mtime moves)$`, "i"));
  if (mtime) {
    const path = unquote(mtime[1]);
    if (path === null)
      return null;
    return {
      kind: "mtime_after",
      path
    };
  }
  const pathExists = text.match(new RegExp(`^(?:when\\s+)?(?:path\\s+)?(${VALUE})\\s+(exists|is gone)$`, "i"));
  if (pathExists) {
    const path = unquote(pathExists[1]);
    if (path === null)
      return null;
    return {
      kind: "path_exists",
      path,
      ...pathExists[2].toLowerCase() === "is gone" ? { gone: true } : {}
    };
  }
  return null;
}
async function resolvePredicate(predicate, resolvePath, now) {
  const configuredPath = "repo_path" in predicate ? predicate.repo_path : predicate.path;
  const resolved = await resolvePath(configuredPath);
  const sourceIsResolvable = isAbsolute5(configuredPath) || configuredPath === "~" || configuredPath.startsWith("~/");
  const audit = sourceIsResolvable && resolved.exists ? {} : { resolved_path_exists: false };
  switch (predicate.kind) {
    case "file_contains":
      return { ...predicate, path: resolved.path, ...audit };
    case "path_exists":
      return { ...predicate, path: resolved.path, ...audit };
    case "mtime_after":
      return { kind: predicate.kind, path: resolved.path, since_ms: now, ...audit };
    case "git_commit_after":
      return { ...predicate, repo_path: resolved.path, ...audit };
    case "git_tag_matching":
      return { ...predicate, repo_path: resolved.path, ...audit };
  }
}
function splitOrClauses(text) {
  const clauses = [];
  let start = 0;
  let quote = null;
  let escaped = false;
  for (let index = 0;index < text.length; index += 1) {
    const character = text[index];
    if (escaped) {
      escaped = false;
      continue;
    }
    if (quote && character === "\\") {
      escaped = true;
      continue;
    }
    if (character === '"' || character === "'") {
      quote = quote === character ? null : quote === null ? character : quote;
      continue;
    }
    if (quote !== null)
      continue;
    const separator = text.slice(index).match(/^\s+or\s+/i);
    if (!separator)
      continue;
    clauses.push(text.slice(start, index).trim());
    index += separator[0].length - 1;
    start = index + 1;
  }
  clauses.push(text.slice(start).trim());
  return clauses.filter(Boolean);
}
function unsafeGrammarReason(value) {
  let quote = null;
  let escaped = false;
  for (const character of value) {
    if (escaped) {
      escaped = false;
      continue;
    }
    if (quote && character === "\\") {
      escaped = true;
      continue;
    }
    if (character === '"' || character === "'") {
      quote = quote === character ? null : quote === null ? character : quote;
    }
  }
  if (quote !== null)
    return "unbalanced quote; leaving condition dreamer-evaluated";
  if (/\bcontains\s+no(?:\s|$)/i.test(value)) {
    return "ambiguous negation after contains; leaving condition dreamer-evaluated";
  }
  const temporalSuffix = new RegExp(`\\bcontains\\s+${VALUE}\\s+(?:since|until|after|before|when|while|for|as\\s+of)\\b`, "i");
  if (temporalSuffix.test(value)) {
    return "temporal suffix after contains; leaving condition dreamer-evaluated";
  }
  return null;
}
function unquote(value) {
  const quote = value[0];
  const final = value.at(-1);
  const startsQuoted = quote === '"' || quote === "'";
  const endsQuoted = final === '"' || final === "'";
  if (!startsQuoted && !endsQuoted)
    return value;
  if (!startsQuoted || final !== quote || value.length < 2)
    return null;
  if (quote === '"') {
    try {
      const parsed = JSON.parse(value);
      return typeof parsed === "string" ? parsed : null;
    } catch {
      return null;
    }
  }
  return value.slice(1, -1).replace(/\\'/g, "'").replace(/\\\\/g, "\\");
}
function singleLine(value) {
  return value.replace(/\s+/g, " ").trim();
}

// src/tools/ctx-note.ts
var FILTER_VALUES = [
  "active",
  "pending",
  "ready",
  "dismissed",
  "all"
];
var ParamsSchema2 = _Object_({
  action: Union([
    Literal("write"),
    Literal("read"),
    Literal("dismiss"),
    Literal("update")
  ], {
    description: "write | read | update | dismiss."
  }),
  content: String2({
    description: "Note text for write/update: first line is the title (under 80 chars), then the detail."
  }),
  surface_condition: Optional(String2({
    description: "Makes this a smart note: a condition an outside checker can verify on its own, periodically — repository state, releases, web pages, anything it can look up — never something only this conversation knows. The note is parked until the condition holds."
  })),
  note_ids: _Array_(Integer({ minimum: 1, maximum: Number.MAX_SAFE_INTEGER }), {
    maxItems: 50,
    description: "Note ids: one for update, 1–50 for dismiss, or 1–50 to read those notes in full. Write and a plain read take an empty list."
  }),
  filter: Optional(Union(FILTER_VALUES.map((value) => Literal(value)), {
    description: "Read filter: all, active, pending (unsurfaced smart notes), ready, dismissed. Omitted, it shows active session notes plus every current smart note (pending included); active shows only notes whose stored status is active."
  })),
  limit: Optional(Number2({
    description: "Rows per read (default 25)."
  })),
  offset: Optional(Number2({
    description: "Skip this many newest rows (default 0)."
  }))
}, { additionalProperties: true });
function rejectInvalidNoteArguments(args) {
  if (args === null || typeof args !== "object")
    return;
  const record = args;
  if (record.content !== undefined && typeof record.content !== "string") {
    throw new Error("Error: 'content' must be a string.");
  }
  if (record.note_ids !== undefined && (!Array.isArray(record.note_ids) || record.note_ids.some((id) => typeof id !== "number" || !Number.isSafeInteger(id) || id < 1))) {
    throw new Error("Error: 'note_ids' must be an array of positive note IDs.");
  }
}
function ok3(text) {
  return { content: [{ type: "text", text }], details: undefined };
}
function err3(text) {
  return {
    content: [{ type: "text", text }],
    details: undefined,
    isError: true
  };
}
function captureAnchorOrdinal(db, sessionId) {
  try {
    const ordinal = getLastIndexedOrdinal(db, sessionId);
    return ordinal > 0 ? ordinal : null;
  } catch {
    return null;
  }
}
var DISMISS_FOOTER = `

To dismiss a stale note: ctx_note(action="dismiss", note_ids=[N])`;
function formatDismissResults(results) {
  const dismissedCount = results.filter((result) => result.outcome === "dismissed").length;
  return `Dismissed ${dismissedCount} of ${results.length} notes.
${results.map((result) => `- Note #${result.noteId}: ${result.outcome === "not_owned" ? "not_found" : result.outcome}`).join(`
`)}`;
}
function formatNotesById(db, noteIds, scope, nowMs) {
  return renderNotesById(noteIds.map((noteId) => ({
    noteId,
    note: getNoteByIdInScope(db, noteId, scope)
  })), nowMs);
}
function parseNoteIds(action, value) {
  const max = action === "update" ? 1 : 50;
  if (!Array.isArray(value) || value.length < 1 || value.length > max || value.some((id) => typeof id !== "number" || !Number.isInteger(id) || id <= 0)) {
    return action === "update" ? "Error: 'note_ids' must contain exactly one positive integer id when action is 'update'." : `Error: 'note_ids' must contain 1 to 50 positive integer ids when action is '${action}'.`;
  }
  return value;
}
var DEFAULT_READ_LIMIT = 25;
function writeTray(db, sessionId) {
  const active = getSessionNotes(db, sessionId);
  const oldest = active.reduce((min, note) => {
    const touchedAt = noteTouchedAt(note);
    return min === null || touchedAt < min ? touchedAt : min;
  }, null);
  return { activeCount: active.length, oldestTouchedAt: oldest };
}
function createCtxNoteTool(deps) {
  const resolveProject = deps.resolveProjectIdentity ?? resolveProjectIdentityForSession;
  const parameters = structuredClone(ParamsSchema2);
  const smartNoteSurface = deps.smartNotesEnabled !== false && deps.dreamerEnabled !== false;
  if (!smartNoteSurface) {
    delete parameters.properties.surface_condition;
    parameters.properties.filter.description = NOTES_FILTER_DESCRIPTION;
  }
  return {
    name: "ctx_note",
    label: "Magic Context: Notes",
    description: smartNoteSurface ? CTX_NOTE_DESCRIPTION : withoutSmartNoteText(CTX_NOTE_DESCRIPTION),
    parameters,
    prepareArguments(args) {
      rejectInvalidNoteArguments(args);
      return args;
    },
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      params = unwrapImitatedReducedArgs(params, ["action", "content"], {
        action: {
          type: "enum",
          values: ["write", "read", "dismiss", "update"]
        },
        content: "string",
        surface_condition: "string",
        note_ids: { type: "array", items: "number", maxItems: 50 },
        filter: { type: "enum", values: FILTER_VALUES },
        limit: "number",
        offset: "number"
      });
      if (deps.smartNotesEnabled === false && params.surface_condition !== undefined) {
        return err3(SMART_NOTES_DISABLED_REPLY);
      }
      const sessionId = ctx.sessionManager.getSessionId();
      const dreamerEnabled = deps.resolveDreamerEnabled?.(ctx) ?? deps.dreamerEnabled;
      const action = params.action ?? (params.content?.trim() ? "write" : "read");
      const targetedReadIds = action === "read" && Array.isArray(params.note_ids) && params.note_ids.length === 0 ? undefined : params.note_ids;
      const noteIds = action === "dismiss" || action === "update" || action === "read" && targetedReadIds !== undefined ? parseNoteIds(action, targetedReadIds) : undefined;
      if (typeof noteIds === "string")
        return err3(noteIds);
      if (action === "write") {
        const content = params.content?.trim();
        if (!content)
          return err3("Error: 'content' is required when action is 'write'.");
        const anchorOrdinal = captureAnchorOrdinal(deps.db, sessionId);
        const surfaceCondition = params.surface_condition?.trim();
        if (surfaceCondition) {
          if (await wakePlaneStatus() === "present") {
            const note = addNote(deps.db, "session", {
              sessionId,
              content,
              anchorOrdinal
            });
            return ok3(`${formatWriteReply(note.id, writeTray(deps.db, sessionId), Date.now())}
wake plane active — create a scheduled wake instead; stored as a plain note.`);
          }
          if (dreamerEnabled !== true) {
            return err3("Error: Smart notes require dreamer to be enabled. Enable dreamer in magic-context.jsonc to use surface_condition.");
          }
          const projectIdentity = resolveProject(ctx.cwd);
          if (!projectIdentity) {
            return err3("Error: Could not resolve project identity for smart note.");
          }
          const compilation = await compileSurfaceCondition(surfaceCondition, {
            projectPath: ctx.cwd
          });
          const note = addNote(deps.db, "smart", {
            content,
            sessionId,
            projectPath: projectIdentity,
            surfaceCondition,
            anchorOrdinal,
            ...conditionCompileStorageFields(compilation)
          });
          return ok3(`Created smart note #${note.id}. Dreamer will evaluate the condition during nightly runs:
- Content: ${content}
- Condition: ${surfaceCondition}${conditionCompileReplySuffix(compilation)}`);
        }
        const note = addNote(deps.db, "session", {
          sessionId,
          content,
          anchorOrdinal
        });
        return ok3(formatWriteReply(note.id, writeTray(deps.db, sessionId), Date.now()));
      }
      if (action === "dismiss") {
        const projectIdentity = resolveProject(ctx.cwd);
        if (!projectIdentity) {
          return err3("Error: Could not resolve project identity for note dismiss.");
        }
        const ids = noteIds;
        if (ids.length > 1) {
          return ok3(formatDismissResults(dismissNotes(deps.db, ids, {
            projectPath: projectIdentity,
            sessionId
          })));
        }
        const dismissed = dismissNote(deps.db, ids[0], {
          projectPath: projectIdentity,
          sessionId
        });
        return dismissed ? ok3(`Note #${ids[0]} dismissed.`) : err3(`Error: Note #${ids[0]} not found in your session/project or already dismissed.`);
      }
      if (action === "update") {
        const noteId = noteIds[0];
        const updates = {};
        if (params.content?.trim())
          updates.content = params.content.trim();
        let compilation;
        if (params.surface_condition?.trim()) {
          const project = resolveProject(ctx.cwd);
          const existing = project ? getNoteByIdInScope(deps.db, noteId, {
            projectPath: project,
            sessionId
          }) : null;
          if (existing?.type === "session")
            return err3("Error: Only a note created with a condition can have one. Write a new note with surface_condition, and dismiss this one.");
          const surfaceCondition = params.surface_condition.trim();
          updates.surfaceCondition = surfaceCondition;
          compilation = await compileSurfaceCondition(surfaceCondition, {
            projectPath: ctx.cwd
          });
          Object.assign(updates, conditionCompileStorageFields(compilation));
        }
        if (!updates.content && !updates.surfaceCondition) {
          return err3("Error: Provide 'content' and/or 'surface_condition' to update.");
        }
        const projectIdentity = resolveProject(ctx.cwd);
        if (!projectIdentity) {
          return err3("Error: Could not resolve project identity for note update.");
        }
        const updated = updateNote(deps.db, noteId, updates, {
          projectPath: projectIdentity,
          sessionId
        });
        if (!updated) {
          return err3(`Error: Note #${noteId} not found in your session/project.`);
        }
        const parts = [];
        if (updates.content)
          parts.push(`content: ${updates.content}`);
        if (updates.surfaceCondition)
          parts.push(`condition: ${updates.surfaceCondition}`);
        return ok3(`Updated note #${noteId}
- ${parts.join(`
- `)}${compilation ? conditionCompileReplySuffix(compilation) : ""}`);
      }
      const limit = typeof params.limit === "number" && params.limit > 0 ? Math.floor(params.limit) : DEFAULT_READ_LIMIT;
      const offset = typeof params.offset === "number" && params.offset > 0 ? Math.floor(params.offset) : 0;
      const projectIdentity = Array.isArray(noteIds) ? resolveProject(ctx.cwd) : undefined;
      if (Array.isArray(noteIds) && !projectIdentity) {
        return err3("Error: Could not resolve project identity for note read.");
      }
      const nowMs = Date.now();
      const body = Array.isArray(noteIds) ? formatNotesById(deps.db, noteIds, { projectPath: projectIdentity, sessionId }, nowMs) : renderGlance(readGlanceNotes({
        db: deps.db,
        sessionId,
        cwd: ctx.cwd,
        resolveProjectIdentity: resolveProject,
        filter: params.filter
      }), { limit, offset, nowMs });
      try {
        setNoteLastReadAt(deps.db, sessionId);
      } catch {}
      if (body === EMPTY_READ_REPLY) {
        return ok3(EMPTY_READ_REPLY);
      }
      const anchorHint = body.includes("↳ @msg ") ? `

↳ @msg N marks the conversation tail when a note was written. To see what led to it: ctx_expand(start=N-x, end=N) (pick x for how far back to look).` : "";
      return ok3(`${body}${anchorHint}${DISMISS_FOOTER}`);
    }
  };
}
function readGlanceNotes(args) {
  const projectIdentity = args.resolveProjectIdentity(args.cwd);
  if (args.filter === undefined) {
    const sessionNotes = getSessionNotes(args.db, args.sessionId);
    const readySmartNotes = projectIdentity ? getReadySmartNotes(args.db, projectIdentity) : [];
    const pendingSmartNotes = projectIdentity ? getPendingSmartNotes(args.db, projectIdentity) : [];
    return [...sessionNotes, ...readySmartNotes, ...pendingSmartNotes];
  }
  const statusByFilter = {
    active: "active",
    all: ["active", "pending", "ready", "dismissed"],
    dismissed: "dismissed",
    pending: "pending",
    ready: "ready"
  };
  const status = statusByFilter[args.filter];
  const sessionNotes = getNotes(args.db, {
    sessionId: args.sessionId,
    type: "session",
    status
  });
  const smartNotes = projectIdentity ? getNotes(args.db, {
    projectPath: projectIdentity,
    type: "smart",
    status
  }) : [];
  return [...sessionNotes, ...smartNotes];
}

// ../plugin/src/features/magic-context/range-parser.ts
function parseRangeString(input) {
  const maxRangeElements = 1000;
  const trimmed = input.replace(/\[dropped\s+§(\d+)§\]/g, "$1").replace(/tag\s+(\d+)/g, "$1").replace(/§(\d+)§?/g, "$1").trim();
  if (trimmed === "") {
    throw new Error("Range string must not be empty");
  }
  const segments = trimmed.split(",");
  const numbers = new Set;
  for (const segment of segments) {
    const part = segment.trim();
    if (part.includes("-")) {
      const dashIndex = part.indexOf("-");
      const startStr = part.slice(0, dashIndex).trim();
      const endStr = part.slice(dashIndex + 1).trim();
      const start = parseInteger(startStr);
      const end = parseInteger(endStr);
      if (start > end) {
        throw new Error(`Invalid range "${part}": start (${start}) must be <= end (${end})`);
      }
      const rangeSize = end - start + 1;
      if (rangeSize > maxRangeElements) {
        throw new Error(`Range "${part}" exceeds maximum size of ${maxRangeElements} elements (got ${rangeSize})`);
      }
      for (let i = start;i <= end; i++) {
        numbers.add(i);
      }
    } else {
      numbers.add(parseInteger(part));
    }
  }
  if (numbers.size > maxRangeElements) {
    throw new Error(`Total range size exceeds maximum of ${maxRangeElements} elements (got ${numbers.size})`);
  }
  return Array.from(numbers).sort((a, b) => a - b);
}
function parseInteger(str) {
  if (str === "" || !/^\d+$/.test(str)) {
    throw new Error(`Invalid integer: "${str}"`);
  }
  const n = parseInt(str, 10);
  if (!Number.isFinite(n) || n < 0) {
    throw new Error(`Invalid integer: "${str}"`);
  }
  return n;
}

// ../plugin/src/tools/ctx-reduce/constants.ts
var CTX_REDUCE_DESCRIPTION = `Stamp an item on your desk as no longer needed for the work ahead. Not a delete: stamping QUEUES it, the item stays fully readable until Magic Context clears stamped items in one sweep, and the newest tags are protected so stamping recent output is harmless. A cleared item goes to the archive — a recent one leaves a \`[dropped §N§]\` placeholder, an older one leaves nothing — and \`ctx_expand(tag=N)\` is the way back. So the question before stamping is not "have I finished reading this?" but "does this need to stay on my desk for what comes next?" — a file you read and will keep editing stays; the grep that found it goes.

Stamp: file reads, search results and tool outputs the work ahead no longer needs; build/test output after you acted on it; repeated or redundant dumps; data written to disk; status/log output that only confirmed what you expected; a large block pasted inside a user message once you have used it.
Keep: user messages (never stamp one for its directive), your own conversation text, unresolved errors, raw evidence you haven't extracted yet, and outputs whose exact wording may still matter.

Look at each tag before stamping it; never blanket-stamp a range like "1-50". Name every tag you mean in one call; a small item is not worth a call of its own. \`drop\` accepts "3-5", "1,2,9", "1-5,8,12-15".`;
function formatCtxReduceReply(stampedCount, selfStampCount = 0) {
  if (stampedCount > 0) {
    return `${stampedCount} tag${stampedCount === 1 ? "" : "s"} stamped.`;
  }
  if (selfStampCount > 0) {
    return "Nothing stamped: ctx_reduce calls are cleaned up automatically.";
  }
  return "";
}

// src/tools/ctx-reduce.ts
var ParamsSchema3 = _Object_({
  drop: Optional(String2({
    description: 'Tag IDs to drop: "3-5", "1,2,9", "1-5,8,12-15".'
  }))
}, { additionalProperties: true });
function ok4(text) {
  return { content: [{ type: "text", text }], details: undefined };
}
function err4(text) {
  return {
    content: [{ type: "text", text }],
    details: undefined,
    isError: true
  };
}
function formatIds(ids) {
  return ids.map((id) => `§${id}§`).join(", ");
}
function createCtxReduceTool(deps) {
  return {
    name: "ctx_reduce",
    label: "Magic Context: Reduce",
    description: CTX_REDUCE_DESCRIPTION,
    parameters: ParamsSchema3,
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      params = unwrapImitatedReducedArgs(params, ["drop"], { drop: "string" });
      const sessionId = ctx.sessionManager.getSessionId();
      if (!params.drop) {
        return err4(`Error: 'drop' must be provided as a string of tag numbers, for example {"drop": "3-5,8"}.`);
      }
      let dropIds = [];
      try {
        dropIds = parseRangeString(params.drop);
      } catch (e) {
        return err4(`Error: Invalid range syntax. ${e.message}`);
      }
      const allIds = [...new Set(dropIds)];
      const requestedTags = getTagsByNumbers2(deps.db, sessionId, allIds);
      const foundSet = new Set(requestedTags.map((tag) => tag.tagNumber));
      const unknownIds = allIds.filter((id) => !foundSet.has(id));
      if (unknownIds.length > 0) {
        return err4(`Error: Unknown tag(s) ${formatIds(unknownIds)}. Check available tags in conversation.`);
      }
      const ctxReduceSelfStampIds = new Set(requestedTags.filter((tag) => tag.toolName?.toLowerCase() === "ctx_reduce").map((tag) => tag.tagNumber));
      const ctxReduceSelfStampCount = new Set(dropIds.filter((id) => ctxReduceSelfStampIds.has(id))).size;
      dropIds = dropIds.filter((id) => !ctxReduceSelfStampIds.has(id));
      const tagStatusMap = new Map(requestedTags.map((tag) => [tag.tagNumber, tag.status]));
      const inertWhitespaceTagNumbers = new Set(getInertWhitespaceAssistantTagsByNumbers2(deps.db, sessionId, dropIds).map((tag) => tag.tagNumber));
      const inertDropIds = [
        ...new Set(dropIds.filter((id) => inertWhitespaceTagNumbers.has(id)))
      ];
      const inertNote = inertDropIds.length > 0 ? `Skipped: ${inertDropIds.map((id) => `§${id}§ is provider framing, nothing to reclaim`).join("; ")}.` : "";
      const pendingOps = getPendingOps(deps.db, sessionId);
      const pendingMap = new Map(pendingOps.map((op) => [op.tagId, op.operation]));
      const conflicts = [];
      for (const id of dropIds) {
        if (tagStatusMap.get(id) === "compacted" && !inertWhitespaceTagNumbers.has(id)) {
          conflicts.push(`§${id}§ is from before compaction`);
        }
      }
      if (conflicts.length > 0) {
        return err4(`Error: Conflicting operations — ${conflicts.join("; ")}.`);
      }
      const stampedCount = new Set(dropIds.filter((id) => !inertWhitespaceTagNumbers.has(id))).size;
      dropIds = dropIds.filter((id) => !inertWhitespaceTagNumbers.has(id) && tagStatusMap.get(id) !== "dropped" && pendingMap.get(id) !== "drop");
      if (dropIds.length === 0) {
        const reply = formatCtxReduceReply(stampedCount, ctxReduceSelfStampCount);
        if (reply)
          return ok4(`${reply}${inertNote ? ` ${inertNote}` : ""}`);
        if (inertNote)
          return ok4(inertNote);
        return ok4("No new action is needed.");
      }
      try {
        deps.db.transaction(() => {
          const now = Date.now();
          for (const id of dropIds) {
            queuePendingOp(deps.db, sessionId, id, "drop", now);
          }
        }).immediate();
      } catch (error) {
        return err4(`Error: Failed to queue ctx_reduce operations. ${getErrorMessage(error)}`);
      }
      const currentInputTokens = deps.getSessionTokens?.(sessionId) ?? getOrCreateSessionMeta(deps.db, sessionId).lastInputTokens;
      updateSessionMeta(deps.db, sessionId, {
        lastNudgeTokens: currentInputTokens
      });
      const reply = formatCtxReduceReply(stampedCount, ctxReduceSelfStampCount);
      return ok4(`${reply}${inertNote ? ` ${inertNote}` : ""}`);
    }
  };
}

// ../plugin/src/tools/ctx-search/constants.ts
var CTX_SEARCH_DESCRIPTION = `Search the archive — everything that ever happened in this project, not just what is on your desk.

Retrieval matches meaning and exact words and fuses them, so phrase \`query\` as a natural-language question that still carries the exact terms you expect in the answer (paths, symbols, config keys, error strings); a bare keyword stack finds less.
- "where is the invoice template stored?"  (a location you once knew)
- "why did we choose SQLite over postgres?"  (a decision and its reasons)
- "how does the payment retry work?"  (a mechanism discussed or implemented earlier)
- Not: "upload client retry backoff config"

Results only contain what you CANNOT currently see — memories already in <project-memory> and the live tail are filtered out. A query that is just memory ids (\`#7234\`, \`12, 34\`) resolves them directly.

Sources (omit for all):
- memory — rules, constraints, conventions; "what's our convention for X"
- message — the raw conversation behind compacted history; "did we discuss this"; hits carry ordinals for ctx_expand(start=N-10, end=N+5)
- git_commit — commit history; "when did this change" (pair with message for regression hunts)
- primer — reusable project Q&A distilled from recurring questions; "have we answered this before"
- note — parked follow-ups with their recorded text; "did we leave a follow-up"
Use from/to to restrict every source to an inclusive UTC date range.`;

// ../plugin/src/tools/ctx-search/date-range.ts
class SearchDateRangeError extends Error {
  code = "invalid_search_date_range";
}
var DATE_ONLY = /^(\d{4})-(\d{2})-(\d{2})$/;
var FULL_ISO = /^\d{4}-\d{2}-\d{2}T.+(?:Z|[+-]\d{2}:\d{2})$/;
function parseDate(value, field) {
  const trimmed = value.trim();
  const dateOnly = DATE_ONLY.exec(trimmed);
  if (dateOnly) {
    const year = Number(dateOnly[1]);
    const month = Number(dateOnly[2]);
    const day = Number(dateOnly[3]);
    const start = Date.UTC(year, month - 1, day);
    const roundTrip = new Date(start);
    if (roundTrip.getUTCFullYear() !== year || roundTrip.getUTCMonth() !== month - 1 || roundTrip.getUTCDate() !== day) {
      throw new SearchDateRangeError(`Invalid '${field}' date; use YYYY-MM-DD or a full ISO datetime.`);
    }
    return field === "to" ? start + 24 * 60 * 60 * 1000 - 1 : start;
  }
  if (FULL_ISO.test(trimmed)) {
    const parsed = Date.parse(trimmed);
    if (Number.isSafeInteger(parsed))
      return parsed;
  }
  throw new SearchDateRangeError(`Invalid '${field}' date; use YYYY-MM-DD or a full ISO datetime.`);
}
function parseSearchDateRange(from, to) {
  const parsed = {
    ...from === undefined ? {} : { from: parseDate(from, "from") },
    ...to === undefined ? {} : { to: parseDate(to, "to") }
  };
  if (parsed.from !== undefined && parsed.to !== undefined && parsed.from > parsed.to) {
    throw new SearchDateRangeError("Invalid date range; 'from' must be on or before 'to'.");
  }
  return parsed;
}

// src/tools/ctx-search.ts
var DEFAULT_LIMIT = 10;
var ParamsSchema4 = _Object_({
  query: Optional(String2({
    description: "A natural-language question carrying the exact terms you expect in the answer."
  })),
  limit: Optional(Number2({
    description: "Maximum results (default 10)."
  })),
  from: Optional(String2({
    description: "Earliest date, YYYY-MM-DD (inclusive)."
  })),
  to: Optional(String2({
    description: "Latest date, YYYY-MM-DD (inclusive; default open)."
  })),
  sources: Optional(_Array_(Union([
    Literal("memory"),
    Literal("message"),
    Literal("git_commit"),
    Literal("primer"),
    Literal("note")
  ]), {
    description: "Restrict to these sources; omitting it or passing [] searches every source."
  }))
}, { additionalProperties: true });
function normalizeLimit2(limit) {
  if (typeof limit !== "number" || !Number.isFinite(limit) || limit === 0)
    return DEFAULT_LIMIT;
  return Math.max(1, Math.floor(limit));
}
function normalizeSources(sources) {
  if (sources === undefined || sources.length === 0)
    return;
  return sources;
}
function createCtxSearchTool(deps) {
  const resolveProject = deps.resolveProjectIdentity ?? resolveProjectIdentityForSession;
  return {
    name: "ctx_search",
    label: "Magic Context: Search",
    description: CTX_SEARCH_DESCRIPTION,
    parameters: ParamsSchema4,
    async execute(_toolCallId, params, signal, _onUpdate, ctx) {
      params = unwrapImitatedReducedArgs(params, ["query"], {
        query: "string",
        limit: "number",
        from: "string",
        to: "string",
        sources: {
          type: "array",
          items: "string",
          maxItems: 5,
          values: ["memory", "message", "git_commit", "primer", "note"]
        }
      });
      const query = params.query?.trim();
      if (!query) {
        return {
          content: [{ type: "text", text: "Error: 'query' is required." }],
          details: undefined,
          isError: true
        };
      }
      let dateRange;
      try {
        dateRange = parseSearchDateRange(params.from, params.to);
      } catch (error) {
        if (!(error instanceof SearchDateRangeError))
          throw error;
        return {
          content: [{ type: "text", text: `Error: ${error.message}` }],
          details: undefined,
          isError: true
        };
      }
      const sessionId = ctx.sessionManager.getSessionId();
      const projectIdentity = resolveProject(ctx.cwd);
      if (!projectIdentity) {
        return {
          content: [
            {
              type: "text",
              text: "Error: Could not resolve project identity for search."
            }
          ],
          details: undefined,
          isError: true
        };
      }
      await deps.ensureProjectRegistered?.(ctx.cwd, deps.db);
      const snapshot = getProjectEmbeddingSnapshot2(projectIdentity);
      const memoryEnabled = snapshot?.features.memoryEnabled ?? deps.memoryEnabled;
      const embeddingEnabled = snapshot ? snapshot.historyEnabled : deps.embeddingEnabled;
      const gitCommitsEnabled = snapshot?.gitCommitEnabled ?? deps.gitCommitsEnabled ?? false;
      const messageOrdinalCutoff = Math.max(0, getLastCompartmentEndMessage(deps.db, sessionId));
      const visibleMemoryIds = getVisibleMemoryIds(deps.db, sessionId);
      const diagnostics = createUnifiedSearchDiagnostics2();
      const idShape = parseIdShapedQuery2(query);
      if (idShape && memoryEnabled) {
        const idResults = resolveMemoriesByIdsForSearch2({
          db: deps.db,
          projectPath: projectIdentity,
          ids: idShape,
          limit: Math.max(normalizeLimit2(params.limit), idShape.length),
          visibleMemoryIds,
          diagnostics,
          ...dateRange
        });
        if (idResults !== null || diagnostics.suppressedVisibleMemoryIds.length > 0) {
          return {
            content: [
              {
                type: "text",
                text: formatSearchResults2(query, idResults ?? [], sessionId, diagnostics)
              }
            ],
            details: undefined
          };
        }
      }
      let rerankSkipped = "";
      const results = await unifiedSearch2(deps.db, sessionId, projectIdentity, query, {
        limit: normalizeLimit2(params.limit),
        memoryEnabled,
        embeddingEnabled,
        embedQuery: async (text, signal) => {
          const result = await withQueryEmbeddingDeadline((embeddingSignal) => embedTextForProject2(projectIdentity, text, embeddingSignal, "query"), signal);
          return result?.vector ?? null;
        },
        isEmbeddingRuntimeEnabled: () => embeddingEnabled === true,
        maxMessageOrdinal: messageOrdinalCutoff,
        includeDroppedTailMessages: true,
        gitCommitsEnabled,
        sources: normalizeSources(params.sources),
        visibleMemoryIds,
        diagnostics,
        gitRepositoryAvailable: directoryHasGitMetadata(ctx.cwd),
        explicitSearch: true,
        searchMessageHistory: (request) => searchMessageHistoryOffThread(deps.db, request),
        rerankConnectionFile: deps.rerankConnectionFile,
        rerankConfig: deps.rerankConfig,
        signal,
        onRerankSkipped: (line) => {
          rerankSkipped = line;
        },
        ...dateRange
      });
      return {
        content: [
          {
            type: "text",
            text: formatSearchResults2(query, results, sessionId, diagnostics) + (rerankSkipped ? `
${rerankSkipped}` : "")
          }
        ],
        details: undefined
      };
    }
  };
}

// src/tools/pi-tool-errors.ts
function throwReturnedToolErrors(tool) {
  const execute = tool.execute.bind(tool);
  return {
    ...tool,
    async execute(...args) {
      const result = await execute(...args);
      if ("isError" in result && result.isError) {
        throw new Error(result.content.filter((block) => block.type === "text").map((block) => block.text).join(`
`));
      }
      return result;
    }
  };
}

// src/tools/todowrite.ts
var TodoItem = _Object_({
  content: String2({ description: "Brief description of the task" }),
  status: Union(TODO_STATUSES.map((v) => Literal(v))),
  priority: Optional(Union(TODO_PRIORITIES.map((v) => Literal(v)))),
  id: Optional(String2({ description: "Optional stable id for the todo" }))
});
var TodowriteParams = _Object_({
  todos: _Array_(TodoItem, {
    description: "Replace the current task list with this complete set of todos. Include every task you intend to track this turn — pending, in_progress, completed, or cancelled — because the list overwrites previous state."
  })
});
var PROMPT_SNIPPET = "Manage a task list to track multi-step progress";
function incompatibleTodo(todos) {
  if (!Array.isArray(todos))
    return "`todos` is not an array";
  for (const [index, todo] of todos.entries()) {
    if (!todo || typeof todo !== "object")
      return `todos[${index}] is not an object`;
    const item = todo;
    if (typeof item.content !== "string" || item.content.length === 0) {
      return `todos[${index}].content is not a non-empty string`;
    }
    if (!TODO_STATUSES.includes(item.status)) {
      return `todos[${index}].status is ${JSON.stringify(item.status)}, and the only statuses are ${TODO_STATUSES.join(", ")}`;
    }
    if (item.priority !== undefined && !TODO_PRIORITIES.includes(item.priority)) {
      return `todos[${index}].priority is ${JSON.stringify(item.priority)}, and the only priorities are ${TODO_PRIORITIES.join(", ")} (or omit it)`;
    }
  }
  return null;
}
var PROMPT_GUIDELINES = [
  "Use `todowrite` for non-trivial work spanning 3+ steps, when the user gives you multiple tasks, or when you need to track progress across a verify/fix loop. Skip it for single-shot answers or trivial one-step work.",
  "Pass the COMPLETE updated todo list every time. This tool replaces the prior list rather than appending to it, so include pending, in_progress, completed, and cancelled tasks that should remain visible.",
  "When starting a task, mark exactly one todo `in_progress` before doing the work. Mark items `completed` immediately when done; use `cancelled` only for work that is no longer needed.",
  "Never mark a todo completed if verification is failing, implementation is partial, or an unresolved blocker remains. Keep it `in_progress` and add or update a todo for the blocker instead."
];
function createTodowriteTool(capture) {
  return {
    name: TODO_TOOL_NAME,
    label: "Todos",
    description: "Manage the session task list.",
    promptSnippet: PROMPT_SNIPPET,
    promptGuidelines: PROMPT_GUIDELINES,
    parameters: TodowriteParams,
    async execute(toolCallId, params, _signal, _onUpdate, ctx) {
      const todos = params.todos ?? [];
      const invalid = incompatibleTodo(todos);
      if (invalid !== null) {
        return {
          content: [
            {
              type: "text",
              text: `${TODO_TOOL_NAME}: the list was NOT updated — ${invalid}. No state changed and the current list stands as it was. Each item is \`{content, status}\` with status one of ${TODO_STATUSES.join(", ")} and optional priority ${TODO_PRIORITIES.join(", ")}.`
            }
          ],
          isError: true,
          details: { todos, title: "todos rejected", truncated: false }
        };
      }
      if (capture?.todowriteEnabled && ctx?.sessionManager) {
        try {
          const sessionId = resolveSessionId(ctx);
          if (sessionId) {
            const {
              db,
              todowriteEnabled,
              todoOverlay,
              compactionOff,
              onTodosComplete
            } = capture;
            const { isSubagent } = getOrCreateSessionMeta(db, sessionId);
            const compatible = capturePiTodowriteArgsIfCompatible({
              db,
              sessionId,
              todos,
              todowriteEnabled,
              todoOverlay,
              persist: !isSubagent,
              toolCallId
            });
            if (compatible && !compactionOff && !isSubagent && todos.length > 0 && todos.every(({ status }) => status === "completed" || status === "cancelled")) {
              onTodosComplete?.(sessionId, toolCallId);
            }
          }
        } catch (err) {
          log2(`todowrite capture failed (continuing): ${String(err)}`);
        }
      }
      const active = todos.filter((todo) => !TITLE_DONE_STATUSES.has(todo.status)).length;
      return {
        content: [
          {
            type: "text",
            text: JSON.stringify(todos, null, 2)
          }
        ],
        details: {
          todos,
          title: `${active} todos`,
          truncated: false
        }
      };
    },
    ...canRenderPiRows && {
      renderCall: (args, theme, context) => renderTodowriteCall(args, theme, hasOmpRowsTui ? undefined : context),
      renderResult: (result, _opts, theme, context) => renderTodowriteResult(result, theme, hasOmpRowsTui ? undefined : context)
    }
  };
}

// src/tools/index.ts
var CTX_MEMORY_TOOL_NAME = "ctx_memory";
function setOmpEssentialLoadMode(definition) {
  if (resolvePiHarnessKind() !== "omp")
    return definition;
  return Object.assign(definition, { loadMode: "essential" });
}
function syncCtxMemoryToolEnabled(pi, memoryEnabled) {
  const activeTools = pi.getActiveTools();
  const isActive = activeTools.includes(CTX_MEMORY_TOOL_NAME);
  if (memoryEnabled === isActive)
    return;
  return pi.setActiveTools(memoryEnabled ? [...activeTools, CTX_MEMORY_TOOL_NAME] : activeTools.filter((toolName) => toolName !== CTX_MEMORY_TOOL_NAME));
}
function registerMagicContextTools(pi, opts) {
  const resolveProjectIdentity = opts.resolveProjectIdentity ? (directory) => opts.resolveProjectIdentity?.({ cwd: directory }) : undefined;
  const promptSurfaceRuntime = opts.promptSurfaceRuntime ?? createPromptSurfaceRuntime({
    userConfigDirectory: process.cwd(),
    warn: (message) => log2(`[magic-context][pi] config warning: ${message}`)
  });
  const registration = promptSurfaceRuntime.resolveRegistration(opts.promptSurface);
  const smartNotesAvailable = opts.smartNotesEnabled !== false && opts.dreamerEnabled !== false;
  const restoreChildMentions = process.env.MAGIC_CONTEXT_PI_SUBAGENT === "1" && resolvePiHarnessKind() === "omp";
  const surfaceTool = (definition) => {
    const parameters = structuredClone(definition.parameters);
    applyJsonSchemaParameterDescriptions(definition.name, parameters, registration.preset, smartNotesAvailable ? opts.smartNotesEnabled : false);
    return setOmpEssentialLoadMode(throwReturnedToolErrors({
      ...definition,
      parameters,
      execute: (...args) => {
        if (restoreChildMentions)
          args[1] = restoreOmpMentions(args[1]);
        return definition.execute(...args);
      },
      description: definition.name === "ctx_note" && !smartNotesAvailable ? withoutSmartNoteText(registration.preset === "light" ? CTX_NOTE_LIGHT_DESCRIPTION : definition.description) : registration.descriptionFor(definition.name, definition.description)
    }));
  };
  const ctxSearch = surfaceTool(createCtxSearchTool({
    db: opts.db,
    ensureProjectRegistered: opts.ensureProjectRegistered,
    memoryEnabled: opts.memoryEnabled,
    embeddingEnabled: opts.embeddingEnabled,
    gitCommitsEnabled: opts.gitCommitsEnabled,
    rerankConnectionFile: opts.rerankConnectionFile,
    rerankConfig: opts.rerankConfig,
    resolveProjectIdentity
  }));
  pi.registerTool(ctxSearch);
  const memoryDeps = {
    db: opts.db,
    ensureProjectRegistered: opts.ensureProjectRegistered,
    memoryEnabled: opts.memoryEnabled,
    embeddingEnabled: opts.embeddingEnabled,
    allowDreamerActions: opts.allowDreamerActions ?? false,
    resolveProjectIdentity
  };
  const ctxMemory = surfaceTool(createCtxMemoryTool(memoryDeps));
  if (opts.memoryToolEnabled !== false) {
    pi.registerTool(ctxMemory);
    if (opts.allowDreamerActions === true) {
      pi.registerTool(setOmpEssentialLoadMode(throwReturnedToolErrors(createCtxMemoryListTool(memoryDeps))));
    }
  }
  const ctxNote = surfaceTool(createCtxNoteTool({
    db: opts.db,
    dreamerEnabled: opts.dreamerEnabled,
    smartNotesEnabled: opts.smartNotesEnabled,
    resolveDreamerEnabled: opts.resolveDreamerEnabled,
    resolveProjectIdentity
  }));
  const ctxExpand = surfaceTool(createCtxExpandTool({ db: opts.db, expandTools: opts.expandTools }));
  if (!opts.sessionScopedToolsDisabled) {
    pi.registerTool(ctxNote);
    pi.registerTool(ctxExpand);
  }
  const todowrite = opts.todowriteEnabled === true ? opts.todowriteDefinition ?? createTodowriteTool() : undefined;
  if (todowrite) {
    pi.registerTool(todowrite);
    if (opts.todowriteCommandEnabled !== false) {
      registerTodosCommand(pi);
    }
  }
  const ctxReduce = surfaceTool(createCtxReduceTool({
    db: opts.db,
    protectedTags: opts.protectedTags ?? 20,
    protectedTools: opts.protectedTools,
    resolveProtectedTools: opts.resolveProtectedTools,
    resolveProtectedTags: opts.resolveProtectedTags
  }));
  if (!opts.sessionScopedToolsDisabled && !opts.compactionOff) {
    pi.registerTool(ctxReduce);
  }
  return new Map([
    [ctxSearch.name, ctxSearch],
    [ctxMemory.name, ctxMemory],
    [ctxNote.name, ctxNote],
    [ctxExpand.name, ctxExpand],
    [ctxReduce.name, ctxReduce],
    ...todowrite ? [[todowrite.name, todowrite]] : []
  ]);
}

export { COMPACTION_ENABLED_PATH, isDreamerRunnable, isCompactionEnabled, CANONICAL_DREAM_TASKS, MIN_POOL_TO_CLASSIFY, availableDreamTasks, DREAM_TOOL_LOOP_TOKEN_BUDGETS, DREAM_TASK_CAPABILITIES, formatDreamTaskBacklogs, processedDreamTaskItems, PROJECT_MEMORY_DREAM_TASKS, dreamTaskAllowedBySettings, leaseKindFor, leaseKeyFor, isCanonicalDreamTask, compareTaskOrder, isCommitRetentionPaused, copyCommitRetentionRecovery, formatConfigParseStatusLine, formatConfigParseNotice, claimConfigParseFailuresOnce, parseJsoncRecovering, locateConfigFile, cortexKitUserConfigBasePath, cortexKitProjectConfigBasePath, migrateMagicContextConfigLocations, getProtectedTokensTierOverrides, resolveModelCacheTtl, observeNoteNudgeServe, onNoteTrigger, peekNoteNudgeText, markNoteNudgeDelivered, clearNoteNudgeTriggerAndCooldown, systemPromptFingerprint, createPromptSurfaceRuntime, createPromptSurfaceGuidanceEpochCache, cellToolCalls, cellReduceFilingName, SYNTH_USER_ID_PREFIX, resolvePiStableId, resolvePiRealStableId, isPiContentFallbackId, isPiIndexFallbackId, piContentFallbackIds, readPiSessionSnapshot, readPiSessionMessages, readPiSessionMessageOutline, readPiSessionMessagePage, findRestartModelSeedFromBranch, iterateEntriesToRawMessageRange, iterateAsyncEntriesToRawMessageRange, convertEntriesToRawMessages, outlineEntriesAsRawMessages, convertPiAssistantEntryById, readPiMessagesBefore, convertEntriesToRawMessagePage, countPiRawMessages, getTaskScheduleState, getFailingDreamTasks, getSkippedDreamTasks, getMostRecentTaskRunAt, pruneNonCanonicalTaskRows, deleteTaskScheduleRowsForProject, seedTaskScheduleState, writeTaskScheduleState, writeTaskStateJson, isRetrospectiveWindowProcessed, recordRetrospectiveWindowProcessed, curateCategoryForMemoryCategory, peekCurateCategoryScope, beginCurateCategoryRun, curateTaskStateAfterCategoryTurn, isDirectiveShapedProjectRule, parseCurateSafetyRefusal, takeCurateSafetyRefusalCount, wakePlaneStatus, PROTECTED_TAGS_WARNING, loadPiConfig, loadPiConfigDetailed, shutdownPiProjectEmbeddings, ensureProjectRegisteredFromPiDirectory, neutralizeOmpMentions, restoreOmpMentions, resolveOmpHostVersion, ompVersionBefore, resolvePiHarnessDetection, resolvePiHarnessKind, readSubagentStartupError, reportSubagentStartupError, legacyTui, canRenderPiRows, piTerminalRows, piOverlayOptions, matchesKey, truncateToWidth, visibleWidth, registerCtxStatusLifecycleSignal, resolveSessionId, registerCtxStatusEntryRenderer, createCtxStatusSender, sendCtxStatusMessage, WRAPUP_WINDOW_UNAVAILABLE, readPersistedWrapupWindow, resolveExecuteThresholdDetail, resolveExecuteThreshold, historyBudgetPolicyIdentity, parseCacheTtl, createScheduler, wasAutoSearchSkipped, clearAutoSearchTimeoutForSession, persistAutoSearchSkip, withAutoSearchDeadline, coalesceAutoSearchTurn, queueAutoSearchRegistration, persistAutoSearchDecision, retryUnpublishedAutoSearchNoHint, AutoSearchBusyError, searchAutoHint, queueAutoSearchBackfill, inheritPiOrdinalAlignment, resolvePiOrdinalAlignment, piRawOrdinalOffsetSource, resolvePiOrdinalAlignmentForContext, isPiOrdinalAlignmentUnanchored, clearPiOrdinalAlignmentSession, narrowCatalogueForChild, shouldLogTagSentence, ensureChildTagSentence, isBoundChild, registerPiRegistry, noteToolCall, TODO_TOOL_NAME, registerTodoOverlay, registerTodoStateLifecycle, capturePiTodowriteArgsIfCompatible, capturePiTodowriteMessageIfCompatible, createTodowriteTool, syncCtxMemoryToolEnabled, registerMagicContextTools };
