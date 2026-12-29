import {
  PROMOTABLE_CATEGORIES,
  CATEGORY_DEFAULT_TTL
} from "./index-135e8hvg.js";
import {
  DEFAULT_LOCAL_EMBEDDING_MODEL
} from "./index-0g4txf1t.js";
import {
  sessionLog2
} from "./index-cmjan4v7.js";
import {
  isSynapseEmbeddingTruncated,
  SynapseEmbeddingProvider
} from "./index-kvgcjgs8.js";
import {
  LocalEmbeddingProvider
} from "./index-hneeyvbs.js";
import {
  OpenAICompatibleEmbeddingProvider,
  embedTextForProject2
} from "./index-q1fyt6af.js";
import {
  saveEmbeddingIfHashMatches
} from "./index-fh60yzxp.js";
import {
  getMemorySelectColumns2,
  isMemoryRow2,
  toMemory2,
  insertMemoryIdempotent2,
  getMemoryByHash2,
  buildWorkspaceMemorySqlFilter2,
  getMemoryById2,
  updateMemorySeenCount2
} from "./index-ekadj5rp.js";
import {
  computeNormalizedHash
} from "./index-9x1f96r8.js";
// ../plugin/src/features/magic-context/memory/cosine-similarity.ts
function cosineSimilarity(a, b) {
  if (a.length !== b.length) {
    return 0;
  }
  let dotProduct = 0;
  let normA = 0;
  let normB = 0;
  for (let index = 0;index < a.length; index++) {
    dotProduct += a[index] * b[index];
    normA += a[index] * a[index];
    normB += b[index] * b[index];
  }
  const denominator = Math.sqrt(normA) * Math.sqrt(normB);
  return denominator === 0 ? 0 : dotProduct / denominator;
}

// ../plugin/src/features/magic-context/memory/embedding.ts
var DEFAULT_EMBEDDING_CONFIG = {
  provider: "local",
  model: DEFAULT_LOCAL_EMBEDDING_MODEL,
  local_runtime: "auto"
};
var embeddingConfig = DEFAULT_EMBEDDING_CONFIG;
var provider = null;
function createProvider(config) {
  if (config.provider === "off") {
    return null;
  }
  if (config.provider === "openai-compatible") {
    return new OpenAICompatibleEmbeddingProvider({
      endpoint: config.endpoint,
      model: config.model,
      apiKey: config.api_key,
      inputType: config.input_type,
      queryInputType: config.query_input_type,
      queryInstruction: config.query_instruction,
      documentPrefix: config.document_prefix,
      truncate: config.truncate,
      dimensions: config.dimensions,
      maxInputTokens: config.max_input_tokens
    });
  }
  if (config.provider === "local") {
    return new LocalEmbeddingProvider(config.model, config.max_input_tokens, config.local_dtype, config.local_runtime);
  }
  if (config.provider === "synapse") {
    const synapse = config;
    return new SynapseEmbeddingProvider({
      connectionFile: synapse.synapse_connection_file ?? "",
      projectRoot: "",
      session: "embedding",
      model: synapse.model,
      fingerprint: synapse.synapse_fingerprint,
      tableEpoch: synapse.synapse_table_epoch,
      dims: synapse.synapse_dims,
      recommendedBatch: synapse.synapse_recommended_batch,
      recommendedTokenBudget: synapse.synapse_recommended_token_budget,
      descriptor: synapse.synapse_descriptor,
      provenance: synapse.synapse_provenance
    });
  }
  throw new Error("Unknown embedding provider");
}
function getOrCreateProvider() {
  if (provider) {
    return provider;
  }
  provider = createProvider(embeddingConfig);
  return provider;
}
function isEmbeddingEnabled() {
  return embeddingConfig.provider !== "off";
}
async function embedText(text, signal) {
  const currentProvider = getOrCreateProvider();
  if (!currentProvider) {
    return null;
  }
  if (!await currentProvider.initialize()) {
    return null;
  }
  const vector = await currentProvider.embed(text, signal);
  return vector && !isSynapseEmbeddingTruncated(vector) ? vector : null;
}
// ../plugin/src/features/magic-context/memory/promotion.ts
function isPromotableCategory(category) {
  return PROMOTABLE_CATEGORIES.some((promotableCategory) => promotableCategory === category);
}
function resolveExpiresAt(category) {
  const ttl = CATEGORY_DEFAULT_TTL[category];
  return ttl === undefined ? null : Date.now() + ttl;
}
function promoteSessionFactsDurable(db, sessionId, projectPath, facts) {
  const newMemoryRefs = [];
  let factsPromoted = 0;
  for (const fact of facts) {
    if (!fact || typeof fact.category !== "string" || typeof fact.content !== "string" || fact.content.trim().length === 0) {
      continue;
    }
    if (!isPromotableCategory(fact.category)) {
      continue;
    }
    const normalizedHash = computeNormalizedHash(fact.content);
    const existingMemory = getMemoryByHash2(db, projectPath, fact.category, normalizedHash);
    if (existingMemory) {
      updateMemorySeenCount2(db, existingMemory.id);
      factsPromoted += 1;
      continue;
    }
    const memoryInput = {
      projectPath,
      category: fact.category,
      content: fact.content,
      sourceSessionId: sessionId,
      sourceType: "historian",
      expiresAt: resolveExpiresAt(fact.category)
    };
    const { memory, inserted } = insertMemoryIdempotent2(db, memoryInput);
    if (inserted)
      newMemoryRefs.push({ memoryId: memory.id, content: memory.content });
    factsPromoted += 1;
  }
  return { newMemoryRefs, factsPromoted };
}
async function embedPromotedFacts(db, sessionId, projectPath, refs) {
  for (const ref of refs) {
    await embedAndStoreMemory(db, sessionId, projectPath, ref.memoryId);
  }
}
async function embedAndStoreMemory(db, sessionId, projectPath, memoryId) {
  try {
    const memory = getMemoryById2(db, memoryId);
    if (!memory?.normalizedHash) {
      return;
    }
    const result = await embedTextForProject2(projectPath, memory.content);
    if (result) {
      db.transaction(() => {
        saveEmbeddingIfHashMatches(db, memoryId, result.vector, result.modelId, memory.normalizedHash);
      }).immediate();
    }
  } catch (error) {
    sessionLog2(sessionId, `memory embedding failed for memory ${memoryId}:`, error);
  }
}
// ../plugin/src/features/magic-context/memory/storage-memory-fts.ts
var DEFAULT_SEARCH_LIMIT = 10;
var searchStatements = new WeakMap;
var datedSearchStatements = new WeakMap;
var unionSearchStatements = new Map;
var datedUnionSearchStatements = new Map;
function getSearchStatement(db, dated = false) {
  const statements = dated ? datedSearchStatements : searchStatements;
  let stmt = statements.get(db);
  if (!stmt) {
    stmt = db.prepare(`SELECT ${getMemorySelectColumns2(db)} FROM memories_fts INNER JOIN memories ON memories.id = memories_fts.rowid WHERE memories.project_path = ? AND memories.status IN ('active', 'permanent') AND (memories.expires_at IS NULL OR memories.expires_at > ?)${dated ? " AND memories.created_at BETWEEN ? AND ?" : ""} AND memories_fts MATCH ? ORDER BY bm25(memories_fts), memories.updated_at DESC, memories.id ASC LIMIT ?`);
    statements.set(db, stmt);
  }
  return stmt;
}
function getUnionSearchStatement(db, arity, dated = false) {
  const statementRegistry = dated ? datedUnionSearchStatements : unionSearchStatements;
  let statements = statementRegistry.get(arity);
  if (!statements) {
    statements = new WeakMap;
    statementRegistry.set(arity, statements);
  }
  let stmt = statements.get(db);
  if (!stmt) {
    const placeholders = Array.from({ length: arity }, () => "?").join(", ");
    stmt = db.prepare(`SELECT ${getMemorySelectColumns2(db)} FROM memories_fts INNER JOIN memories ON memories.id = memories_fts.rowid WHERE memories.project_path IN (${placeholders}) AND memories.status IN ('active', 'permanent') AND (memories.expires_at IS NULL OR memories.expires_at > ?)${dated ? " AND memories.created_at BETWEEN ? AND ?" : ""} AND memories_fts MATCH ? ORDER BY bm25(memories_fts), memories.updated_at DESC, memories.id ASC LIMIT ?`);
    statements.set(db, stmt);
  }
  return stmt;
}
function uniqueProjectPaths(projectPaths) {
  return [...new Set(projectPaths.filter((path) => path.length > 0))];
}
function relaxedFtsQuery(query) {
  const tokens = [...new Set(query.match(/[\p{L}\p{N}_]+/gu) ?? [])].filter((token) => token.length > 2 || /\d/.test(token)).slice(0, 16);
  return tokens.map((token) => `"${token.replace(/"/g, '""')}"`).join(" OR ");
}
function sanitizeFtsQuery(query) {
  const tokens = query.replaceAll("\x00", " ").split(/\s+/).filter((token) => token.length > 0);
  if (tokens.length === 0)
    return "";
  return tokens.map((token) => `"${token.replace(/"/g, '""')}"`).join(" ");
}
function searchMemoriesFTS(db, projectPath, query, limit = DEFAULT_SEARCH_LIMIT, dateRange = null) {
  const trimmedQuery = query.trim();
  if (trimmedQuery.length === 0 || limit <= 0) {
    return [];
  }
  const sanitized = sanitizeFtsQuery(trimmedQuery);
  if (sanitized.length === 0) {
    return [];
  }
  let rows = getSearchStatement(db, dateRange !== null).all(projectPath, Date.now(), ...dateRange === null ? [] : [dateRange.from, dateRange.to], sanitized, limit).filter(isMemoryRow2);
  if (rows.length === 0) {
    const relaxed = relaxedFtsQuery(trimmedQuery);
    if (relaxed)
      rows = getSearchStatement(db, dateRange !== null).all(projectPath, Date.now(), ...dateRange === null ? [] : [dateRange.from, dateRange.to], relaxed, limit).filter(isMemoryRow2);
  }
  return rows.map(toMemory2);
}
function searchMemoriesFTSUnion(db, projectPaths, query, limit = DEFAULT_SEARCH_LIMIT, ownIdentities, shareCategories, dateRange = null) {
  const identities = uniqueProjectPaths(projectPaths);
  if (identities.length === 0)
    return [];
  const sharingFilter = buildWorkspaceMemorySqlFilter2({
    identities,
    ownIdentities,
    shareCategories,
    tableName: "memories",
    includeClassificationFields: (() => {
      const columns = db.prepare("PRAGMA table_info(memories)").all();
      return columns.some((row) => row.name === "shareable") && columns.some((row) => row.name === "scope");
    })()
  });
  if (identities.length === 1 && !sharingFilter.active) {
    return searchMemoriesFTS(db, identities[0], query, limit, dateRange);
  }
  const trimmedQuery = query.trim();
  if (trimmedQuery.length === 0 || limit <= 0)
    return [];
  const sanitized = sanitizeFtsQuery(trimmedQuery);
  if (sanitized.length === 0)
    return [];
  let rows = sharingFilter.active ? db.prepare(`SELECT ${getMemorySelectColumns2(db)} FROM memories_fts INNER JOIN memories ON memories.id = memories_fts.rowid WHERE memories.project_path IN (${identities.map(() => "?").join(", ")}) AND memories.status IN ('active', 'permanent') AND (memories.expires_at IS NULL OR memories.expires_at > ?)${dateRange === null ? "" : " AND memories.created_at BETWEEN ? AND ?"} AND memories_fts MATCH ?${sharingFilter.clause} ORDER BY bm25(memories_fts), memories.updated_at DESC, memories.id ASC LIMIT ?`).all(...identities, Date.now(), ...dateRange === null ? [] : [dateRange.from, dateRange.to], sanitized, ...sharingFilter.params, limit).filter(isMemoryRow2) : getUnionSearchStatement(db, identities.length, dateRange !== null).all(...identities, Date.now(), ...dateRange === null ? [] : [dateRange.from, dateRange.to], sanitized, limit).filter(isMemoryRow2);
  if (rows.length === 0) {
    const relaxed = relaxedFtsQuery(trimmedQuery);
    if (relaxed) {
      rows = (sharingFilter.active ? db.prepare(`SELECT ${getMemorySelectColumns2(db)} FROM memories_fts INNER JOIN memories ON memories.id = memories_fts.rowid WHERE memories.project_path IN (${identities.map(() => "?").join(", ")}) AND memories.status IN ('active', 'permanent') AND (memories.expires_at IS NULL OR memories.expires_at > ?)${dateRange === null ? "" : " AND memories.created_at BETWEEN ? AND ?"} AND memories_fts MATCH ?${sharingFilter.clause} ORDER BY bm25(memories_fts), memories.updated_at DESC, memories.id ASC LIMIT ?`) : getUnionSearchStatement(db, identities.length, dateRange !== null)).all(...identities, Date.now(), ...dateRange === null ? [] : [dateRange.from, dateRange.to], relaxed, ...sharingFilter.params, limit).filter(isMemoryRow2);
    }
  }
  return rows.map(toMemory2);
}
// ../plugin/src/features/magic-context/memory/storage-memory-verifications.ts
var MEMORY_VERIFICATION_SENTINEL = "";
function uniqueSortedFiles(files) {
  return Array.from(new Set(files.filter((file) => file !== MEMORY_VERIFICATION_SENTINEL))).sort();
}
function recordMemoryMapping(db, memoryId, normalizedFiles, now, mappingOrigin = "mapper") {
  const realFiles = uniqueSortedFiles(normalizedFiles);
  const filesToWrite = realFiles.length > 0 ? realFiles : [MEMORY_VERIFICATION_SENTINEL];
  db.prepare("DELETE FROM memory_verifications WHERE memory_id = ?").run(memoryId);
  const insert = db.prepare("INSERT INTO memory_verifications (memory_id, file_path, verified_at, mapped_at, mapping_origin) VALUES (?, ?, 0, ?, ?)");
  for (const file of filesToWrite) {
    insert.run(memoryId, file, now, mappingOrigin);
  }
  return filesToWrite.length;
}
function recordMemoryVerifications(db, memoryId, normalizedFiles, now) {
  const realFiles = uniqueSortedFiles(normalizedFiles);
  const filesToWrite = realFiles.length > 0 ? realFiles : [MEMORY_VERIFICATION_SENTINEL];
  db.prepare("DELETE FROM memory_verifications WHERE memory_id = ?").run(memoryId);
  const insert = db.prepare("INSERT INTO memory_verifications (memory_id, file_path, verified_at, mapped_at, mapping_origin) VALUES (?, ?, ?, ?, 'mapper')");
  for (const file of filesToWrite) {
    insert.run(memoryId, file, now, now);
  }
  return filesToWrite.length;
}
function getUnmappedMemoryIds(db, memoryIds) {
  const ids = Array.from(new Set(memoryIds.filter(Number.isInteger)));
  if (ids.length === 0)
    return [];
  const rows = db.prepare("SELECT DISTINCT memory_id FROM memory_verifications WHERE memory_id IN (SELECT value FROM json_each(?))").all(JSON.stringify(ids));
  const mapped = new Set(rows.map((r) => r.memory_id));
  return ids.filter((id) => !mapped.has(id));
}
function clearMemoryVerifications(db, memoryId) {
  db.prepare("DELETE FROM memory_verifications WHERE memory_id = ?").run(memoryId);
}
function getMemoryVerifications(db, memoryIds) {
  const ids = Array.from(new Set(memoryIds.filter(Number.isInteger)));
  const result = new Map;
  if (ids.length === 0)
    return result;
  const rows = db.prepare(`SELECT memory_id, file_path, verified_at, mapped_at, mapping_origin
               FROM memory_verifications
              WHERE memory_id IN (SELECT value FROM json_each(?))
              ORDER BY memory_id, file_path`).all(JSON.stringify(ids));
  for (const row of rows) {
    const existing = result.get(row.memory_id) ?? {
      files: [],
      hasSentinel: false,
      mappingOrigin: "mapper",
      verifiedAt: 0,
      mappedAt: 0
    };
    if (row.file_path === MEMORY_VERIFICATION_SENTINEL) {
      existing.hasSentinel = true;
    } else if (!existing.files.includes(row.file_path)) {
      existing.files.push(row.file_path);
    }
    if (row.mapping_origin === "host_rejected_fallback") {
      existing.mappingOrigin = "host_rejected_fallback";
    }
    existing.verifiedAt = Math.max(existing.verifiedAt, row.verified_at);
    existing.mappedAt = Math.max(existing.mappedAt, row.mapped_at ?? 0);
    result.set(row.memory_id, existing);
  }
  for (const state of result.values()) {
    state.files.sort();
  }
  return result;
}
// ../plugin/src/features/magic-context/memory/verification-paths.ts
import { execFile } from "node:child_process";
import { existsSync, realpathSync, statSync } from "node:fs";
import path from "node:path";
import { promisify } from "node:util";
var execFileAsync = promisify(execFile);
var GIT_TIMEOUT_MS = 1e4;
var defaultExecFileForVerificationPaths = async (file, args, options) => await execFileAsync(file, [...args], {
  ...options,
  windowsHide: true
});
var execFileForVerificationPaths = defaultExecFileForVerificationPaths;
async function runGit(cwd, args) {
  try {
    const result = await execFileForVerificationPaths("git", args, {
      cwd,
      timeout: GIT_TIMEOUT_MS,
      maxBuffer: 16 * 1024 * 1024,
      encoding: "utf8",
      windowsHide: true
    });
    return String(result.stdout);
  } catch (error) {
    if (error.killed || error.code === "ETIMEDOUT") {
      throw new Error(`Git verification command git ${args.join(" ")} timed out after ${GIT_TIMEOUT_MS}ms`, {
        cause: error
      });
    }
    return null;
  }
}
function toPosixPath(value) {
  return value.split(path.sep).join("/");
}
function isWithin(root, candidate) {
  const rel = path.relative(root, candidate);
  return rel === "" || !rel.startsWith("..") && !path.isAbsolute(rel);
}
function safeRealpath(value) {
  try {
    return realpathSync.native(value);
  } catch {
    return null;
  }
}
async function resolveGitTopLevel(cwd) {
  const stdout = await runGit(cwd, ["rev-parse", "--show-toplevel"]);
  const root = stdout?.trim();
  return root ? safeRealpath(root) ?? path.resolve(root) : null;
}
async function readGitHead(cwd) {
  const stdout = await runGit(cwd, ["rev-parse", "HEAD"]);
  const head = stdout?.trim();
  return head && /^[0-9a-f]{40}$/i.test(head) ? head : null;
}
async function readGitChangedFilesSince(cwd, revision, knownGitRoot) {
  if (!/^[0-9a-f]{7,40}$/i.test(revision))
    return null;
  const gitRoot = knownGitRoot ?? await resolveGitTopLevel(cwd);
  if (!gitRoot)
    return null;
  const stdout = await runGit(gitRoot, ["diff", "--name-only", "-z", revision]);
  if (stdout === null)
    return null;
  return new Set(stdout.split("\x00").filter(Boolean));
}
async function readGitFileChangeTimesSince(cwd, sinceMs, knownGitRoot) {
  const gitRoot = knownGitRoot ?? await resolveGitTopLevel(cwd);
  if (!gitRoot)
    return null;
  const sinceSec = Math.max(0, Math.floor(sinceMs / 1000));
  const stdout = await runGit(gitRoot, [
    "log",
    `--since=@${sinceSec}`,
    "--name-only",
    "--format=%ct"
  ]);
  if (stdout === null)
    return null;
  const times = new Map;
  let currentMs = 0;
  for (const rawLine of stdout.split(`
`)) {
    const line = rawLine.trimEnd();
    if (line === "")
      continue;
    if (/^\d+$/.test(line)) {
      currentMs = Number.parseInt(line, 10) * 1000;
      continue;
    }
    if (currentMs > 0 && !times.has(line)) {
      times.set(line, currentMs);
    }
  }
  return times;
}
var TRACKED_FILES_ARGS = ["ls-files", "--recurse-submodules", "-z", "--full-name"];
async function gitTrackedPath(gitRoot, repoRelativePath) {
  const stdout = await runGit(gitRoot, [
    "ls-files",
    "-z",
    "--full-name",
    "--error-unmatch",
    "--",
    repoRelativePath
  ]);
  const fallbackStdout = stdout === null ? await runGit(gitRoot, TRACKED_FILES_ARGS) : null;
  if (stdout === null && fallbackStdout === null)
    return null;
  const matches = (stdout ?? fallbackStdout ?? "").split("\x00").filter(Boolean);
  if (matches.length === 0)
    return null;
  return matches.find((match) => match === repoRelativePath) ?? matches.find((match) => match.toLowerCase() === repoRelativePath.toLowerCase()) ?? (matches.length === 1 ? matches[0] : null);
}
function verificationFileExists(baseRoot, filePath) {
  if (!filePath || filePath === ".")
    return false;
  const root = path.resolve(baseRoot);
  const candidate = path.resolve(root, filePath);
  return isWithin(root, candidate) && existsSync(candidate);
}
async function normalizeVerificationFiles(args) {
  const cwd = path.resolve(args.cwd);
  const gitRoot = await resolveGitTopLevel(cwd);
  const root = gitRoot ?? cwd;
  const rootReal = safeRealpath(root) ?? root;
  const warnings = [];
  const normalized = [];
  let trackedPaths;
  for (const raw of args.files) {
    const value = typeof raw === "string" ? raw.trim() : "";
    if (!value) {
      warnings.push("Skipped blank verification path.");
      continue;
    }
    if (value === ".") {
      warnings.push('Skipped verification path "." (repo/project root is not a file).');
      continue;
    }
    const candidate = path.resolve(cwd, value);
    const candidateReal = safeRealpath(candidate);
    if (candidateReal && !isWithin(rootReal, candidateReal)) {
      warnings.push(`Skipped verification path "${value}" because it resolves outside the project.`);
      continue;
    }
    if (!candidateReal && !isWithin(path.resolve(root), candidate)) {
      warnings.push(`Skipped verification path "${value}" because it escapes the project.`);
      continue;
    }
    if (path.resolve(root) === candidate) {
      warnings.push(`Skipped verification path "${value}" because it is the repo/project root.`);
      continue;
    }
    if (existsSync(candidate)) {
      try {
        if (statSync(candidate).isDirectory()) {
          warnings.push(`Skipped verification path "${value}" because it is a directory.`);
          continue;
        }
      } catch {
        warnings.push(`Skipped verification path "${value}" because it could not be inspected.`);
        continue;
      }
    }
    if (gitRoot) {
      const repoRelative = toPosixPath(path.relative(gitRoot, candidateReal ?? candidate));
      if (!repoRelative || repoRelative === "." || repoRelative.startsWith("../")) {
        warnings.push(`Skipped verification path "${value}" because it is not inside the git repo.`);
        continue;
      }
      if (!trackedPaths) {
        let trackedOutput = null;
        try {
          trackedOutput = await runGit(gitRoot, TRACKED_FILES_ARGS);
        } catch {}
        trackedPaths = new Set(trackedOutput?.split("\x00").filter(Boolean) ?? []);
      }
      const tracked = trackedPaths.has(repoRelative) ? repoRelative : await gitTrackedPath(gitRoot, repoRelative);
      if (!tracked) {
        warnings.push(`Skipped verification path "${value}" because it is not a tracked git file.`);
        continue;
      }
      if (candidateReal && tracked !== repoRelative) {
        const realRelative = toPosixPath(path.relative(gitRoot, candidateReal));
        if (realRelative !== tracked) {
          warnings.push(`Skipped verification path "${value}" because it is not a tracked git file.`);
          continue;
        }
      }
      normalized.push(tracked);
    } else {
      if (!existsSync(candidate)) {
        warnings.push(`Skipped verification path "${value}" because it does not exist.`);
        continue;
      }
      const projectRelative = toPosixPath(path.relative(cwd, candidate));
      if (!projectRelative || projectRelative === "." || projectRelative.startsWith("../")) {
        warnings.push(`Skipped verification path "${value}" because it is not inside the project.`);
        continue;
      }
      normalized.push(projectRelative);
    }
  }
  return {
    files: Array.from(new Set(normalized)).sort(),
    warnings,
    gitRoot
  };
}
export { cosineSimilarity, isEmbeddingEnabled, embedText, promoteSessionFactsDurable, embedPromotedFacts, relaxedFtsQuery, sanitizeFtsQuery, searchMemoriesFTS, searchMemoriesFTSUnion, recordMemoryMapping, recordMemoryVerifications, getUnmappedMemoryIds, clearMemoryVerifications, getMemoryVerifications, resolveGitTopLevel, readGitHead, readGitChangedFilesSince, readGitFileChangeTimesSince, verificationFileExists, normalizeVerificationFiles };
