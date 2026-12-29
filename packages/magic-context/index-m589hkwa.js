import {
  getHarness2
} from "./index-0h2mkab2.js";
import {
  removeSystemReminders,
  removeNestedBlocks,
  hasMeaningfulUserText2,
  extractTexts2
} from "./index-dwz6wm5p.js";
import {
  logSlowWriteTransaction
} from "./index-3bqde3gk.js";
import {
  cleanUserText2
} from "./index-tmcjp9fp.js";
import {
  recordMessageFtsRowid2,
  recordIndexedMessageTime2,
  messageFtsOrdinalRangeIsMapped2
} from "./index-dp3qvrab.js";

// ../plugin/src/features/magic-context/message-index.ts
import { createHash } from "node:crypto";

// ../plugin/src/shared/search-text.ts
function removeTaskNotifications(text) {
  return removeNestedBlocks(text, ["task", "task_cohort"]);
}
function cleanSearchText(text) {
  return removeNestedBlocks(text, ["system-reminder", "task", "task_cohort"]).replace(/\s+/g, " ").trim();
}
var QUERY_STOP_WORDS = new Set("a an and are as at be been by can could did do does for from how i in is it me my of on or our please should that the their them there these they this to us was we were what when where which who why will with would you your".split(" "));
function terms(text) {
  return [
    ...new Set((text.toLowerCase().match(/[\p{L}\p{N}_]+/gu) ?? []).filter((term) => !QUERY_STOP_WORDS.has(term)))
  ];
}
function keywordRelevance(query, content) {
  const needles = terms(query);
  if (needles.length === 0)
    return 0;
  const words = new Set(terms(cleanSearchText(content)));
  return 0.8 * needles.filter((term) => words.has(term)).length / needles.length;
}
var CJK_RUN = /^[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]+$/u;
var CJK_RUN_SPLIT = /([\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]+)/u;
function hintTerms(text) {
  return [
    ...new Set(terms(text).flatMap((term) => term.split(CJK_RUN_SPLIT)).filter((term) => term.length > 0 && !QUERY_STOP_WORDS.has(term)))
  ];
}
function characterBigrams(run) {
  const characters = [...run];
  return characters.length === 1 ? characters : characters.slice(1).map((character, index) => characters[index] + character);
}
function hintKeywordRelevance(query, content) {
  const needles = hintTerms(query);
  if (needles.length === 0)
    return 0;
  const words = new Set(hintTerms(cleanSearchText(content)));
  const runs = [...words].filter((word) => CJK_RUN.test(word));
  const bigrams = new Set(runs.flatMap(characterBigrams));
  let matched = 0;
  for (const needle of needles) {
    if (!CJK_RUN.test(needle)) {
      matched += Number(words.has(needle));
      continue;
    }
    const grams = characterBigrams(needle);
    if ([...needle].length === 1) {
      matched += Number(runs.some((run) => run.includes(needle)));
      continue;
    }
    matched += Math.min(1, grams.filter((gram) => bigrams.has(gram)).length / Math.ceil(grams.length / 2));
  }
  return 0.8 * matched / needles.length;
}
function matchedSearchSnippet(content, query, cap = 220) {
  const text = cleanSearchText(content);
  const needles = new Set(terms(query));
  const matches = [...text.matchAll(/[\p{L}\p{N}_]+/gu)].filter((match) => needles.has(match[0].toLowerCase()));
  if (matches.length === 0)
    return "";
  let bestStart = matches[0].index;
  let bestCoverage = -1;
  for (const match of matches) {
    const start = Math.max(0, match.index - Math.floor(cap / 5));
    const coverage = keywordRelevance(query, text.slice(start, start + cap));
    if (coverage > bestCoverage) {
      bestStart = start;
      bestCoverage = coverage;
    }
  }
  if (bestStart > 0) {
    const boundary = text.indexOf(" ", bestStart);
    if (boundary >= 0 && boundary < matches[matches.length - 1].index)
      bestStart = boundary + 1;
  }
  const passage = text.slice(bestStart, bestStart + cap).trim();
  return `${bestStart > 0 ? "…" : ""}${passage}${bestStart + cap < text.length ? "…" : ""}`;
}

// ../plugin/src/features/magic-context/compression-depth-storage.ts
var incrementDepthStatements = new WeakMap;
var totalDepthStatements = new WeakMap;
var maxDepthStatements = new WeakMap;
var clearDepthStatements = new WeakMap;
function getClearDepthStatement(db) {
  let stmt = clearDepthStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("DELETE FROM compression_depth WHERE session_id = ?");
    clearDepthStatements.set(db, stmt);
  }
  return stmt;
}
function clearCompressionDepth(db, sessionId) {
  getClearDepthStatement(db).run(sessionId);
}
function clearCompressionDepthRange(db, sessionId, startOrdinal, endOrdinal) {
  if (endOrdinal < startOrdinal) {
    return;
  }
  db.prepare("DELETE FROM compression_depth WHERE session_id = ? AND message_ordinal BETWEEN ? AND ?").run(sessionId, startOrdinal, endOrdinal);
}

// ../plugin/src/features/magic-context/message-index.ts
var lastIndexedStatements = new WeakMap;
var insertMessageStatements = new WeakMap;
var upsertProgressStatements = new WeakMap;
var upsertDirtyFloorStatements = new WeakMap;
var deleteFtsStatements = new WeakMap;
var deleteFtsRangeStatements = new WeakMap;
var deleteIndexStatements = new WeakMap;
var storedTextStatements = new WeakMap;
var storedBytesStatements = new WeakMap;
var searchRowIdStatements = new WeakMap;
var sourceIdStatements = new WeakMap;
var getMessageSourceStatements = new WeakMap;
var upsertMessageSourceStatements = new WeakMap;
var deleteMessageSourceStatements = new WeakMap;
var deleteMessageSourceRangeStatements = new WeakMap;
var deleteFtsMapStatements = new WeakMap;
var deleteFtsMapRangeStatements = new WeakMap;
var MESSAGE_INDEX_MAX_FTS_BYTES = 64 * 1024;
var skipStatements = new WeakMap;
function skipStatement(db, sql) {
  const statements = skipStatements.get(db) ?? new Map;
  skipStatements.set(db, statements);
  let statement = statements.get(sql);
  if (!statement) {
    statement = db.prepare(sql);
    statements.set(sql, statement);
  }
  return statement;
}
var messageIndexSkipKey = (sessionId, messageId) => `message_index_skip:${JSON.stringify([sessionId, messageId])}`;
function messageIndexSkipKeyRange(sessionId) {
  const session = `message_index_skip:${JSON.stringify([sessionId]).slice(0, -1)}`;
  return [`${session},`, `${session}-`];
}
var messageIndexUndoneKey = (sessionId) => `message_index_undone:${sessionId}`;
var messageIndexSweptKey = (sessionId) => `message_index_swept:${sessionId}`;
function getUndoneIndexBoundary(db, sessionId) {
  const row = skipStatement(db, "SELECT value FROM schema_migrations_meta WHERE key=?").get(messageIndexUndoneKey(sessionId));
  return row ? Number(row.value) : null;
}
function normalizeIndexText(text) {
  return text.replace(/\s+/g, " ").trim();
}
function getLastIndexedStatement(db) {
  let stmt = lastIndexedStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("SELECT last_indexed_ordinal, dirty_floor_ordinal, updated_at FROM message_history_index WHERE session_id = ?");
    lastIndexedStatements.set(db, stmt);
  }
  return stmt;
}
function getInsertMessageStatement(db) {
  let stmt = insertMessageStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("INSERT INTO message_history_fts (session_id, message_ordinal, message_id, role, content) VALUES (?, ?, ?, ?, ?)");
    insertMessageStatements.set(db, stmt);
  }
  return stmt;
}
function getUpsertProgressStatement(db) {
  let stmt = upsertProgressStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("INSERT INTO message_history_index (session_id, last_indexed_ordinal, dirty_floor_ordinal, updated_at, harness) VALUES (?, ?, ?, ?, ?) ON CONFLICT(session_id) DO UPDATE SET last_indexed_ordinal = excluded.last_indexed_ordinal, dirty_floor_ordinal = excluded.dirty_floor_ordinal, updated_at = MAX(message_history_index.updated_at + 1, excluded.updated_at)");
    upsertProgressStatements.set(db, stmt);
  }
  return stmt;
}
function getUpsertDirtyFloorStatement(db) {
  let stmt = upsertDirtyFloorStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("INSERT INTO message_history_index (session_id, last_indexed_ordinal, dirty_floor_ordinal, updated_at, harness) VALUES (?, ?, ?, ?, ?) ON CONFLICT(session_id) DO UPDATE SET last_indexed_ordinal = MAX(message_history_index.last_indexed_ordinal, excluded.last_indexed_ordinal), dirty_floor_ordinal = CASE WHEN message_history_index.dirty_floor_ordinal <= 0 THEN excluded.dirty_floor_ordinal WHEN excluded.dirty_floor_ordinal <= 0 THEN message_history_index.dirty_floor_ordinal ELSE MIN(message_history_index.dirty_floor_ordinal, excluded.dirty_floor_ordinal) END, updated_at = CASE WHEN message_history_index.updated_at = ? THEN excluded.updated_at ELSE MAX(message_history_index.updated_at, excluded.updated_at) + 1 END RETURNING updated_at AS changedAt");
    upsertDirtyFloorStatements.set(db, stmt);
  }
  return stmt;
}
function getDeleteFtsRangeStatement(db) {
  let stmt = deleteFtsRangeStatements.get(db);
  if (!stmt) {
    stmt = db.prepare(`DELETE FROM message_history_fts
             WHERE rowid IN (
                 SELECT fts_rowid
                 FROM message_fts_rowid_map
                 WHERE session_id = ? AND message_ordinal BETWEEN ? AND ?
             )`);
    deleteFtsRangeStatements.set(db, stmt);
  }
  return stmt;
}
function getStoredTextStatement(db) {
  let stmt = storedTextStatements.get(db);
  if (!stmt) {
    stmt = db.prepare(`SELECT 1 AS found FROM message_history_fts
             WHERE rowid = (
                 SELECT fts_rowid FROM message_fts_rowid_map
                 WHERE session_id = ? AND message_ordinal = ?
             ) AND message_id = ? AND role = ? AND content = ?`);
    storedTextStatements.set(db, stmt);
  }
  return stmt;
}
function getStoredBytesStatement(db) {
  let stmt = storedBytesStatements.get(db);
  if (!stmt) {
    stmt = db.prepare(`SELECT length(CAST(content AS BLOB)) AS bytes
             FROM message_history_fts WHERE rowid = (
                 SELECT fts_rowid FROM message_fts_rowid_map
                 WHERE session_id = ? AND message_ordinal = ?
             )`);
    storedBytesStatements.set(db, stmt);
  }
  return stmt;
}
function indexedIdAt(db, sessionId, ordinal) {
  let source = sourceIdStatements.get(db);
  if (!source) {
    source = db.prepare(`SELECT message_id AS id FROM message_history_source
             WHERE session_id = ? AND message_ordinal = ? AND message_id != ''
             ORDER BY rowid DESC LIMIT 1`);
    sourceIdStatements.set(db, source);
  }
  let row = searchRowIdStatements.get(db);
  if (!row) {
    row = db.prepare(`SELECT message_id AS id FROM message_history_fts
             WHERE rowid = (
                 SELECT fts_rowid FROM message_fts_rowid_map
                 WHERE session_id = ? AND message_ordinal = ?
             ) AND session_id = ?`);
    searchRowIdStatements.set(db, row);
  }
  const known = source.get(sessionId, ordinal) ?? row.get(sessionId, ordinal, sessionId);
  return known?.id;
}
function getMessageSourceStatement(db) {
  let stmt = getMessageSourceStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("SELECT message_ordinal, source_version, normalized_content_hash, role FROM message_history_source WHERE session_id = ? AND message_id = ?");
    getMessageSourceStatements.set(db, stmt);
  }
  return stmt;
}
function getUpsertMessageSourceStatement(db) {
  let stmt = upsertMessageSourceStatements.get(db);
  if (!stmt) {
    stmt = db.prepare(`INSERT INTO message_history_source (
                 session_id, message_id, message_ordinal, source_version,
                 normalized_content_hash, role, harness, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(session_id, message_id) DO UPDATE SET
                 message_ordinal = excluded.message_ordinal,
                 source_version = excluded.source_version,
                 normalized_content_hash = excluded.normalized_content_hash,
                 role = excluded.role,
                 harness = excluded.harness,
                 updated_at = excluded.updated_at`);
    upsertMessageSourceStatements.set(db, stmt);
  }
  return stmt;
}
function getDeleteMessageSourceRangeStatement(db) {
  let stmt = deleteMessageSourceRangeStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("DELETE FROM message_history_source WHERE session_id = ? AND message_ordinal BETWEEN ? AND ?");
    deleteMessageSourceRangeStatements.set(db, stmt);
  }
  return stmt;
}
function getDeleteFtsMapRangeStatement(db) {
  let stmt = deleteFtsMapRangeStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("DELETE FROM message_fts_rowid_map WHERE session_id = ? AND message_ordinal BETWEEN ? AND ?");
    deleteFtsMapRangeStatements.set(db, stmt);
  }
  return stmt;
}
function insertMessageFtsRow(db, sessionId, messageOrdinal, messageId, role, content, messageTimeMs) {
  const result = getInsertMessageStatement(db).run(sessionId, messageOrdinal, messageId, role, content);
  recordMessageFtsRowid2(db, sessionId, messageOrdinal, result.lastInsertRowid, messageTimeMs ?? null);
}
function normalizeSourceVersion(version) {
  if (typeof version === "number")
    return `number:${version}`;
  if (typeof version === "string")
    return `string:${version}`;
  return "null";
}
var legacySourceVersion = (version) => version === "null" ? "" : version.slice(version.indexOf(":") + 1);
function toMessageIndexSource(message) {
  const content = getIndexableContent(message.role, message.parts);
  return {
    id: message.id,
    ordinal: message.ordinal,
    role: message.role,
    createdAt: message.createdAt,
    sourceVersion: normalizeSourceVersion(message.version),
    contentHash: createHash("sha256").update(content).digest("hex"),
    content
  };
}
function getMessageSourceSnapshot(message) {
  return toMessageIndexSource(message);
}
function getMessageIndexSourceIdentity(message) {
  const source = getMessageSourceSnapshot(message);
  return JSON.stringify([
    source.ordinal,
    source.sourceVersion,
    source.contentHash,
    source.role,
    message.createdAt ?? null
  ]);
}
function isMessageIndexSourceCurrent(db, sessionId, message) {
  const source = getMessageSourceSnapshot(message);
  return isIndexSourceCurrent(db, sessionId, source);
}
function isIndexSourceCurrent(db, sessionId, source) {
  const row = getMessageSourceStatement(db).get(sessionId, source.id);
  return row?.message_ordinal === source.ordinal && (row.source_version === source.sourceVersion || row.source_version === legacySourceVersion(source.sourceVersion)) && row.normalized_content_hash === source.contentHash && row.role === source.role;
}
function writeMessageSource(db, sessionId, source, now) {
  getUpsertMessageSourceStatement(db).run(sessionId, source.id, source.ordinal, source.sourceVersion, source.contentHash, source.role, getHarness2(), now);
  const bytes = Buffer.byteLength(source.content);
  if (source.ftsSkippedBytes !== undefined || bytes > MESSAGE_INDEX_MAX_FTS_BYTES) {
    skipStatement(db, "INSERT INTO schema_migrations_meta(key,value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value").run(messageIndexSkipKey(sessionId, source.id), JSON.stringify({
      reason: "oversized",
      bytes: source.ftsSkippedBytes ?? bytes,
      contentHash: source.contentHash,
      ordinal: source.ordinal,
      complete: true
    }));
    return "";
  }
  skipStatement(db, "DELETE FROM schema_migrations_meta WHERE key=?").run(messageIndexSkipKey(sessionId, source.id));
  return source.content;
}
function getLastIndexedOrdinal(db, sessionId) {
  const row = getLastIndexedStatement(db).get(sessionId);
  return typeof row?.last_indexed_ordinal === "number" ? row.last_indexed_ordinal : 0;
}
function getIndexedMessageCorpusSize(db, sessionId, maxOrdinal) {
  const watermark = getLastIndexedOrdinal(db, sessionId);
  return maxOrdinal === null ? watermark : Math.min(watermark, Math.max(0, maxOrdinal));
}
function getDirtyIndexFloor(db, sessionId) {
  return readIndexFloor(db, sessionId).floor;
}
function readIndexFloor(db, sessionId) {
  const row = getLastIndexedStatement(db).get(sessionId);
  const floor = row?.dirty_floor_ordinal;
  return {
    floor: typeof floor === "number" && floor > 0 ? floor : null,
    changedAt: row?.updated_at ?? 0
  };
}
var isSameFloor = (left, right) => left.floor === right.floor && left.changedAt === right.changedAt;
function markMessageIndexDirty(db, sessionId, floorOrdinal) {
  const position = Math.max(1, Math.floor(floorOrdinal));
  const { floor: before, changedAt } = readIndexFloor(db, sessionId);
  const now = Math.max(changedAt + 1, Date.now());
  const stored = getUpsertDirtyFloorStatement(db).get(sessionId, getLastIndexedOrdinal(db, sessionId), position, now, getHarness2(), changedAt);
  return {
    floor: Math.min(before ?? position, position),
    changedAt: stored.changedAt === now ? now : Number.NaN,
    position,
    before
  };
}
function markMessageWrite(db, sessionId, ordinal) {
  return markMessageIndexDirty(db, sessionId, Math.min(ordinal, getLastIndexedOrdinal(db, sessionId) + 1));
}
function floorAfterWrite(db, sessionId, mark, behind) {
  const now = readIndexFloor(db, sessionId);
  if (!isSameFloor(now, mark))
    return now.floor;
  return mark.before === mark.position ? behind : mark.before;
}
function holdsSourceText(db, sessionId, source) {
  return Boolean(getStoredTextStatement(db).get(sessionId, source.ordinal, source.id, source.role, source.content));
}
function getStoredBytes(db, sessionId, ordinal) {
  const row = getStoredBytesStatement(db).get(sessionId, ordinal);
  return row?.bytes ?? 0;
}
var isUnreachableSlot = (source) => source.id === "";
function getReplacedTextBytes(db, sessionId, source) {
  if (isUnreachableSlot(source) || holdsSourceText(db, sessionId, source))
    return 0;
  return getStoredBytes(db, sessionId, source.ordinal);
}
function indexMessageAtPosition(db, sessionId, source, now) {
  const content = writeMessageSource(db, sessionId, source, now);
  if (isUnreachableSlot(source) || holdsSourceText(db, sessionId, { ...source, content }))
    return false;
  if (getStoredBytes(db, sessionId, source.ordinal) > 0)
    deleteSearchRow(db, sessionId, source.ordinal);
  if (content.length === 0)
    return false;
  insertMessageFtsRow(db, sessionId, source.ordinal, source.id, source.role, content, source.createdAt);
  return true;
}
function deleteSearchRow(db, sessionId, ordinal) {
  getDeleteFtsRangeStatement(db).run(sessionId, ordinal, ordinal);
  getDeleteFtsMapRangeStatement(db).run(sessionId, ordinal, ordinal);
}
function setIndexProgress(db, sessionId, watermark, dirtyFloor, now) {
  getUpsertProgressStatement(db).run(sessionId, Math.max(0, Math.floor(watermark)), dirtyFloor ?? 0, now, getHarness2());
}
function getMessageIndexReconciliationStartOrdinal(db, sessionId) {
  const watermark = getLastIndexedOrdinal(db, sessionId);
  const dirtyFloor = getDirtyIndexFloor(db, sessionId);
  return dirtyFloor === null ? watermark : Math.min(watermark, dirtyFloor - 1);
}
function isMessageIndexReconciledThrough(db, sessionId, finalWatermark) {
  const dirtyFloor = getDirtyIndexFloor(db, sessionId);
  return getLastIndexedOrdinal(db, sessionId) >= finalWatermark && dirtyFloor === null;
}
function deleteIndexedOrdinalRange(db, sessionId, from, through) {
  getDeleteFtsRangeStatement(db).run(sessionId, from, through);
  getDeleteFtsMapRangeStatement(db).run(sessionId, from, through);
  getDeleteMessageSourceRangeStatement(db).run(sessionId, from, through);
}
function getIndexableContent(role, parts) {
  if (role === "user") {
    if (!hasMeaningfulUserText2(parts)) {
      return "";
    }
    return extractTexts2(parts).map(removeTaskNotifications).map(cleanUserText2).map(normalizeIndexText).filter((text) => text.length > 0).join(" / ");
  }
  if (role === "assistant") {
    return extractTexts2(parts).map(removeTaskNotifications).map(removeSystemReminders).map(normalizeIndexText).filter((text) => text.length > 0).join(" / ");
  }
  return "";
}
function indexSingleMessageInTransaction(db, sessionId, message, now, mark, source, previousId) {
  const undoneAfter = getUndoneIndexBoundary(db, sessionId);
  if (undoneAfter !== null && message.ordinal > undoneAfter)
    return false;
  const currentWatermark = getLastIndexedOrdinal(db, sessionId);
  const isSameMessage = indexedIdAt(db, sessionId, message.ordinal) === message.id;
  if (message.ordinal <= currentWatermark) {
    if (!isSameMessage)
      return false;
    if (isIndexSourceCurrent(db, sessionId, source)) {
      recordIndexedMessageTime2(db, sessionId, message.ordinal, message.createdAt);
      return false;
    }
    if (!messageFtsOrdinalRangeIsMapped2(db, sessionId, message.ordinal, message.ordinal)) {
      return false;
    }
    indexMessageAtPosition(db, sessionId, source, now);
    const behind = message.ordinal < currentWatermark ? message.ordinal + 1 : null;
    setIndexProgress(db, sessionId, currentWatermark, floorAfterWrite(db, sessionId, mark, behind), now);
    return true;
  }
  const dirtyFloor = getDirtyIndexFloor(db, sessionId);
  const isBehindEnd = message.ordinal === currentWatermark + 1 && (dirtyFloor === null || dirtyFloor <= message.ordinal);
  const isAppend = currentWatermark === 0 || previousId !== undefined && indexedIdAt(db, sessionId, currentWatermark) === previousId;
  if (!isBehindEnd || !(isSameMessage || isAppend))
    return false;
  if (!isSameMessage && indexedIdAt(db, sessionId, message.ordinal) !== undefined)
    return false;
  const inserted = indexMessageAtPosition(db, sessionId, source, now);
  setIndexProgress(db, sessionId, message.ordinal, floorAfterWrite(db, sessionId, mark, null), now);
  return inserted;
}
function indexSingleMessage(db, sessionId, message, shouldCommit = () => true, preparedSource, placedMark, previousId) {
  if (!shouldCommit())
    return false;
  const source = preparedSource ?? getMessageSourceSnapshot(message);
  const currentWatermark = getLastIndexedOrdinal(db, sessionId);
  if (message.ordinal <= currentWatermark && isIndexSourceCurrent(db, sessionId, source)) {
    recordIndexedMessageTime2(db, sessionId, message.ordinal, message.createdAt);
    return false;
  }
  const mark = placedMark ?? markMessageWrite(db, sessionId, message.ordinal);
  db.exec("BEGIN IMMEDIATE");
  const transactionStartedAt = performance.now();
  let committed = false;
  try {
    const result = indexSingleMessageInTransaction(db, sessionId, message, Date.now(), mark, source, previousId);
    if (!shouldCommit())
      return false;
    db.exec("COMMIT");
    committed = true;
    logSlowWriteTransaction("message_index_incremental", transactionStartedAt);
    return result;
  } finally {
    if (!committed) {
      try {
        db.exec("ROLLBACK");
      } catch {}
    }
  }
}
function indexMessagesAfterOrdinal(db, sessionId, messages, _lastIndexedOrdinal, finalWatermark = messages.length, floorBeforeRead, predecessor) {
  return indexItemsAfterOrdinal(db, sessionId, messages, finalWatermark, toMessageIndexSource, undefined, floorBeforeRead, predecessor);
}
class MessageIndexPageUnmapped extends Error {
}

class MessageIndexPageOutdated extends Error {
}

class MessageIndexDiverged extends Error {
  ordinal;
  constructor(ordinal) {
    super(`the index has another message at ordinal ${ordinal}`);
    this.ordinal = ordinal;
  }
}
function indexBoundedMessagePage(db, sessionId, sources, watermark, fence) {
  indexItemsAfterOrdinal(db, sessionId, sources, watermark, (source) => source, fence, fence.floor, fence.predecessor);
}
function indexItemsAfterOrdinal(db, sessionId, items, finalWatermark, toSource, fence, floorBeforeRead, predecessor) {
  const now = Date.now();
  let inserted = 0;
  const sources = new Map(items.map((item) => [item.ordinal, toSource(item)]));
  db.exec("BEGIN IMMEDIATE");
  const transactionStartedAt = performance.now();
  let committed = false;
  try {
    if (fence && !fence.current())
      return 0;
    if (getUndoneIndexBoundary(db, sessionId) !== null)
      return 0;
    fence?.onBegin?.();
    const currentWatermark = getLastIndexedOrdinal(db, sessionId);
    const currentFloor = readIndexFloor(db, sessionId);
    const dirtyFloor = currentFloor.floor;
    const effectiveWatermark = dirtyFloor === null ? currentWatermark : Math.min(currentWatermark, Math.max(0, dirtyFloor - 1));
    if (fence && effectiveWatermark !== fence.start)
      return 0;
    if (floorBeforeRead && (dirtyFloor === null ? floorBeforeRead.floor !== null : !isSameFloor(currentFloor, floorBeforeRead))) {
      if (fence)
        return 0;
      throw new MessageIndexPageOutdated("the dirty floor changed");
    }
    if (dirtyFloor !== null && dirtyFloor <= Math.min(currentWatermark, finalWatermark) && !messageFtsOrdinalRangeIsMapped2(db, sessionId, dirtyFloor, currentWatermark)) {
      if (fence)
        throw new MessageIndexPageUnmapped("legacy-unmapped");
      db.exec("COMMIT");
      committed = true;
      logSlowWriteTransaction("message_index_reconcile", transactionStartedAt);
      return 0;
    }
    for (const { ordinal, id } of predecessor ? [predecessor, ...sources.values()] : sources.values()) {
      const known = id === "" ? undefined : indexedIdAt(db, sessionId, ordinal);
      if (known !== undefined && known !== id)
        throw new MessageIndexDiverged(ordinal);
    }
    const itemsByOrdinal = new Map;
    for (const item of items) {
      if (item.ordinal > effectiveWatermark && item.ordinal <= finalWatermark) {
        itemsByOrdinal.set(item.ordinal, item);
      }
    }
    let coveredWatermark = effectiveWatermark;
    while (coveredWatermark < finalWatermark && itemsByOrdinal.has(coveredWatermark + 1)) {
      coveredWatermark += 1;
    }
    for (let ordinal = effectiveWatermark + 1;ordinal <= coveredWatermark; ordinal++) {
      const item = itemsByOrdinal.get(ordinal);
      if (!item)
        continue;
      const message = sources.get(ordinal);
      if (!message)
        continue;
      if (indexMessageAtPosition(db, sessionId, message, now))
        inserted += 1;
    }
    const missingFloor = coveredWatermark < finalWatermark ? coveredWatermark + 1 : null;
    const preservedFloor = dirtyFloor !== null && dirtyFloor > finalWatermark ? dirtyFloor : null;
    const nextDirtyFloor = missingFloor === null ? preservedFloor : preservedFloor === null ? missingFloor : Math.min(missingFloor, preservedFloor);
    setIndexProgress(db, sessionId, coveredWatermark, nextDirtyFloor, now);
    if (fence && !fence.current())
      return 0;
    db.exec("COMMIT");
    committed = true;
    fence?.onCommit?.(performance.now() - transactionStartedAt);
    logSlowWriteTransaction("message_index_reconcile", transactionStartedAt);
  } finally {
    if (!committed) {
      try {
        db.exec("ROLLBACK");
      } catch {}
    }
  }
  return inserted;
}

export { cleanSearchText, hintKeywordRelevance, matchedSearchSnippet, clearCompressionDepth, clearCompressionDepthRange, MESSAGE_INDEX_MAX_FTS_BYTES, messageIndexSkipKey, messageIndexSkipKeyRange, messageIndexUndoneKey, messageIndexSweptKey, getUndoneIndexBoundary, indexedIdAt, normalizeSourceVersion, toMessageIndexSource, getMessageIndexSourceIdentity, isMessageIndexSourceCurrent, getLastIndexedOrdinal, getIndexedMessageCorpusSize, getDirtyIndexFloor, readIndexFloor, markMessageIndexDirty, markMessageWrite, getReplacedTextBytes, indexMessageAtPosition, deleteSearchRow, getMessageIndexReconciliationStartOrdinal, isMessageIndexReconciledThrough, deleteIndexedOrdinalRange, getIndexableContent, indexSingleMessage, indexMessagesAfterOrdinal, MessageIndexPageUnmapped, MessageIndexPageOutdated, MessageIndexDiverged, indexBoundedMessagePage };
