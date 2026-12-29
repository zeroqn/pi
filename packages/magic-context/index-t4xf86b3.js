import {
  logSlowWriteTransaction
} from "./index-3bqde3gk.js";
import {
  getMessageFtsRowidMapBackfillProgress2
} from "./index-dp3qvrab.js";
import {
  clearCompressionDepthRange,
  messageIndexSkipKey,
  messageIndexSkipKeyRange,
  messageIndexUndoneKey,
  messageIndexSweptKey,
  getUndoneIndexBoundary,
  indexedIdAt,
  toMessageIndexSource,
  indexMessageAtPosition,
  deleteSearchRow,
  deleteIndexedOrdinalRange
} from "./index-m589hkwa.js";

// ../plugin/src/features/magic-context/message-index-sweep.ts
import { createHash } from "node:crypto";

// ../plugin/src/features/magic-context/message-index-undo.ts
var MAX_STEP_ROWS = 100;
var MAX_STEP_BYTES = 256 * 1024;
function getHighestIndexedOrdinal(db, sessionId) {
  return nearestIndexedOrdinal(db, sessionId, Number.MAX_SAFE_INTEGER);
}
function nearestIndexedOrdinal(db, sessionId, through) {
  const row = db.prepare(`SELECT max(
                 coalesce((SELECT max(message_ordinal) FROM message_history_source
                           WHERE session_id = ? AND message_ordinal <= ?), 0),
                 coalesce((SELECT max(message_ordinal) FROM message_fts_rowid_map
                           WHERE session_id = ? AND message_ordinal <= ?), 0)
             ) AS ordinal`).get(sessionId, through, sessionId, through);
  return row.ordinal;
}
function indexedMessage(db, sessionId, messageId) {
  return db.prepare(`SELECT message_ordinal AS ordinal, normalized_content_hash AS contentHash
             FROM message_history_source WHERE session_id = ? AND message_id = ?`).get(sessionId, messageId);
}
function findKeptOrdinal(db, sessionId, hostCount, isHostMessageAt) {
  let kept = 0;
  let low = 0;
  let high = Math.min(hostCount, getHighestIndexedOrdinal(db, sessionId)) + 1;
  const ask = (position) => {
    const ordinal = nearestIndexedOrdinal(db, sessionId, position);
    const id = ordinal > low ? indexedIdAt(db, sessionId, ordinal) : undefined;
    if (id !== undefined) {
      if (isHostMessageAt(id, ordinal) === false) {
        high = ordinal;
        return;
      }
      kept = ordinal;
    }
    low = position;
  };
  for (let step = 1;low === 0 && high > 1; step *= 2)
    ask(Math.max(1, high - step));
  while (high - low > 1)
    ask(low + Math.floor((high - low) / 2));
  return kept;
}
function findDivergence(db, sessionId, through, isHostMessageAt) {
  const ordinal = nearestIndexedOrdinal(db, sessionId, through);
  const id = ordinal > 0 ? indexedIdAt(db, sessionId, ordinal) : undefined;
  if (id === undefined || isHostMessageAt(id, ordinal) !== false)
    return;
  return findKeptOrdinal(db, sessionId, ordinal - 1, isHostMessageAt);
}
function findKeptOnBranch(db, sessionId, branchIds) {
  const onBranch = new Set(branchIds);
  const rows = db.prepare(`SELECT message_ordinal AS ordinal, message_id AS id FROM message_history_source
             WHERE session_id = ? AND message_id != '' ORDER BY message_ordinal DESC`).iterate(sessionId);
  for (const row of rows)
    if (onBranch.has(row.id))
      return row.ordinal;
  return 0;
}
function markMessagesUndone(db, sessionId, kept) {
  const boundary = Math.max(0, Math.floor(kept));
  db.transaction(() => {
    const standing = getUndoneIndexBoundary(db, sessionId);
    if (standing !== null && standing <= boundary)
      return;
    db.prepare("INSERT INTO schema_migrations_meta(key,value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value").run(messageIndexUndoneKey(sessionId), String(boundary));
    db.prepare(`UPDATE message_history_index
             SET last_indexed_ordinal = MIN(last_indexed_ordinal, ?),
                 dirty_floor_ordinal = CASE WHEN dirty_floor_ordinal BETWEEN 1 AND ?
                     THEN dirty_floor_ordinal ELSE ? END,
                 updated_at = MAX(updated_at + 1, ?)
             WHERE session_id = ?`).run(boundary, boundary, boundary + 1, Date.now(), sessionId);
  }).immediate();
}
function removeUndoneRows(db, sessionId, previous) {
  let step = { done: true, progress: previous };
  let transactionStartedAt = 0;
  db.transaction(() => {
    transactionStartedAt = performance.now();
    const boundary = getUndoneIndexBoundary(db, sessionId);
    if (boundary === null)
      return;
    const progress = previous?.boundary === boundary ? { ...previous } : {
      boundary,
      stage: "unmapped",
      unmappedRowid: 0,
      skipKey: messageIndexSkipKeyRange(sessionId)[0],
      removed: previous?.removed ?? 0
    };
    step = { done: false, progress };
    if (progress.stage === "unmapped") {
      if (!removeUnmappedRows(db, sessionId, progress))
        return;
      progress.stage = "rows";
    }
    if (progress.stage === "rows") {
      if (!removeMappedRows(db, sessionId, progress))
        return;
      progress.stage = "keys";
    }
    if (!removeSkipKeys(db, sessionId, progress))
      return;
    if (!removeCompressionDepth(db, sessionId, boundary))
      return;
    finishRemoval(db, sessionId, boundary);
    step.done = true;
  }).immediate();
  logSlowWriteTransaction("message_index_undo", transactionStartedAt);
  return step;
}
function ftsRowBytes(db, rowid) {
  const row = db.prepare("SELECT length(CAST(content AS BLOB)) AS bytes FROM message_history_fts WHERE rowid = ?").get(rowid);
  return row?.bytes ?? 0;
}
function removeUnmappedRows(db, sessionId, progress) {
  const backfill = getMessageFtsRowidMapBackfillProgress2(db);
  if (backfill.completed)
    return true;
  const rows = db.prepare(`SELECT rowid AS ftsRowid, session_id AS sessionId, message_ordinal AS ordinal
             FROM message_history_fts WHERE rowid > ? ORDER BY rowid LIMIT ?`).all(Math.max(progress.unmappedRowid, backfill.watermarkRowid), MAX_STEP_ROWS);
  let bytes = 0;
  for (const row of rows) {
    progress.unmappedRowid = row.ftsRowid;
    if (row.sessionId !== sessionId || Number(row.ordinal) <= progress.boundary)
      continue;
    bytes += ftsRowBytes(db, row.ftsRowid);
    db.prepare("DELETE FROM message_history_fts WHERE rowid = ?").run(row.ftsRowid);
    db.prepare(`DELETE FROM message_fts_rowid_map
             WHERE session_id = ? AND message_ordinal = ? AND fts_rowid = ?`).run(sessionId, Number(row.ordinal), row.ftsRowid);
    if (bytes >= MAX_STEP_BYTES)
      return false;
  }
  return rows.length < MAX_STEP_ROWS;
}
function removeMappedRows(db, sessionId, progress) {
  const mapped = db.prepare(`SELECT message_ordinal AS ordinal, fts_rowid AS ftsRowid FROM message_fts_rowid_map
             WHERE session_id = ? AND message_ordinal > ? ORDER BY message_ordinal LIMIT ?`).all(sessionId, progress.boundary, MAX_STEP_ROWS);
  const sources = db.prepare(`SELECT message_ordinal AS ordinal FROM message_history_source
             WHERE session_id = ? AND message_ordinal > ? ORDER BY message_ordinal LIMIT ?`).all(sessionId, progress.boundary, MAX_STEP_ROWS);
  let through = Number.MAX_SAFE_INTEGER;
  for (const page of [mapped, sources])
    if (page.length === MAX_STEP_ROWS)
      through = Math.min(through, page.at(-1)?.ordinal ?? 0);
  let bytes = 0;
  for (const row of mapped) {
    if (row.ordinal >= through)
      break;
    bytes += ftsRowBytes(db, row.ftsRowid);
    if (bytes >= MAX_STEP_BYTES)
      through = row.ordinal;
  }
  progress.removed += sources.filter((source) => source.ordinal <= through).length;
  deleteIndexedOrdinalRange(db, sessionId, progress.boundary + 1, through);
  return through === Number.MAX_SAFE_INTEGER;
}
function removeSkipKeys(db, sessionId, progress) {
  const keys = db.prepare("SELECT key, value FROM schema_migrations_meta WHERE key > ? AND key < ? ORDER BY key LIMIT ?").all(progress.skipKey, messageIndexSkipKeyRange(sessionId)[1], MAX_STEP_ROWS);
  for (const row of keys) {
    progress.skipKey = row.key;
    if (JSON.parse(row.value).ordinal > progress.boundary)
      db.prepare("DELETE FROM schema_migrations_meta WHERE key = ?").run(row.key);
  }
  return keys.length < MAX_STEP_ROWS;
}
function removeCompressionDepth(db, sessionId, boundary) {
  const rows = db.prepare(`SELECT message_ordinal AS ordinal FROM compression_depth
             WHERE session_id = ? AND message_ordinal > ? ORDER BY message_ordinal LIMIT ?`).all(sessionId, boundary, MAX_STEP_ROWS);
  const last = rows.at(-1);
  if (last)
    clearCompressionDepthRange(db, sessionId, boundary + 1, last.ordinal);
  return rows.length < MAX_STEP_ROWS;
}
function finishRemoval(db, sessionId, boundary) {
  db.prepare("DELETE FROM schema_migrations_meta WHERE key = ?").run(messageIndexUndoneKey(sessionId));
  if (boundary === 0) {
    db.prepare("DELETE FROM message_history_index WHERE session_id = ?").run(sessionId);
    return;
  }
  db.prepare(`UPDATE message_history_index
         SET last_indexed_ordinal = MIN(last_indexed_ordinal, ?),
             dirty_floor_ordinal = CASE WHEN dirty_floor_ordinal BETWEEN 1 AND ?
                 THEN dirty_floor_ordinal ELSE 0 END
         WHERE session_id = ?`).run(boundary, boundary, sessionId);
}

// ../plugin/src/features/magic-context/message-index-sweep.ts
var MAX_STEP_HOST_READS = 100;
var MAX_STEP_BYTES2 = 256 * 1024;
var MAX_STEP_MS = 25;
var MAX_STEP_SPAN = 1000;
var DONE = "done";
var NO_TEXT = createHash("sha256").update("").digest("hex");
function storedProgress(db, sessionId) {
  const row = db.prepare("SELECT value FROM schema_migrations_meta WHERE key = ?").get(messageIndexSweptKey(sessionId));
  return row?.value;
}
function isSearchTextSwept(db, sessionId) {
  return storedProgress(db, sessionId) === DONE;
}
function hasExpectedText(db, sessionId, message) {
  if (message.content === null)
    return message.hash === NO_TEXT || Boolean(db.prepare("SELECT 1 FROM schema_migrations_meta WHERE key = ?").get(messageIndexSkipKey(sessionId, message.id)));
  return message.rowId === message.id && message.rowRole === message.role && createHash("sha256").update(message.content).digest("hex") === message.hash;
}
function compareStoredTexts(db, sessionId, host) {
  const progress = storedProgress(db, sessionId);
  if (progress === DONE)
    return { state: "done" };
  if (!getMessageFtsRowidMapBackfillProgress2(db).completed)
    return { state: "waiting" };
  const startedAt = performance.now();
  const start = Number(progress ?? 0);
  const rows = db.prepare(`SELECT source.message_ordinal AS ordinal, source.message_id AS id, source.role,
                    source.normalized_content_hash AS hash, fts.message_id AS rowId,
                    fts.role AS rowRole, fts.content
             FROM message_history_source AS source
             LEFT JOIN message_fts_rowid_map AS map ON map.session_id = source.session_id
                 AND map.message_ordinal = source.message_ordinal
             LEFT JOIN message_history_fts AS fts ON fts.rowid = map.fts_rowid
             WHERE source.session_id = ? AND source.message_ordinal > ?
             ORDER BY source.message_ordinal LIMIT ?`).iterate(sessionId, start, MAX_STEP_HOST_READS - 1);
  const page = [];
  let bytes = 0;
  let done = true;
  for (const stored of rows) {
    const first = page[0]?.stored.ordinal ?? stored.ordinal;
    if (stored.ordinal - first >= MAX_STEP_SPAN) {
      done = false;
      break;
    }
    page.push({ stored, differs: !hasExpectedText(db, sessionId, stored) });
    bytes += Buffer.byteLength(stored.content ?? "");
    done = false;
    if (bytes >= MAX_STEP_BYTES2 || performance.now() - startedAt >= MAX_STEP_MS)
      break;
    done = page.length < MAX_STEP_HOST_READS - 1;
  }
  const first = page[0]?.stored.ordinal ?? 0;
  const end = page.at(-1)?.stored.ordinal ?? 0;
  const ids = page.length > 0 ? host.readIds?.(first - 1, end - first + 1) ?? [] : [];
  const lastDifferent = page.filter((entry) => entry.differs).at(-1)?.stored.ordinal ?? 0;
  const plan = { last: start, done, different: [] };
  for (const { stored, differs } of page) {
    const known = stored.id || stored.rowId;
    const isOther = (id) => Boolean(id && known && id !== known);
    const diverged = { last: stored.ordinal - 1, done: false, divergedAt: stored.ordinal };
    if (isOther(ids[stored.ordinal - first]))
      return { ...plan, ...diverged };
    if (differs) {
      if (plan.different.length > 0 && performance.now() - startedAt >= MAX_STEP_MS)
        return { ...plan, done: false };
      const current = host.readMessage(stored.id, stored.ordinal, lastDifferent);
      if (isOther(current?.id))
        return { ...plan, ...diverged };
      plan.different.push({ stored, current });
    }
    plan.last = stored.ordinal;
  }
  return plan;
}
function applyComparison(db, sessionId, plan) {
  if ("state" in plan)
    return { state: plan.state, repaired: 0 };
  const { last, divergedAt } = plan;
  const different = plan.different.map(({ stored, current }) => ({
    stored,
    source: current?.id ? toMessageIndexSource({ ...current, ordinal: stored.ordinal }) : undefined
  }));
  let repaired = 0;
  let transactionStartedAt = 0;
  db.transaction(() => {
    transactionStartedAt = performance.now();
    const unchanged = db.prepare(`SELECT 1 FROM message_history_source
             WHERE session_id = ? AND message_id = ? AND message_ordinal = ?
               AND normalized_content_hash = ?`);
    for (const { stored, source } of different) {
      if (!unchanged.get(sessionId, stored.id, stored.ordinal, stored.hash))
        continue;
      if (source)
        indexMessageAtPosition(db, sessionId, source, Date.now());
      else if (stored.rowId === stored.id)
        deleteSearchRow(db, sessionId, stored.ordinal);
      else
        continue;
      repaired++;
    }
    db.prepare("INSERT INTO schema_migrations_meta(key,value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value").run(messageIndexSweptKey(sessionId), plan.done ? DONE : String(last));
  }).immediate();
  logSlowWriteTransaction("message_index_sweep", transactionStartedAt);
  if (divergedAt !== undefined) {
    markMessagesUndone(db, sessionId, divergedAt - 1);
    return { state: "diverged", repaired };
  }
  return { state: plan.done ? "done" : "more", repaired };
}
function sweepSearchTexts(db, sessionId, host) {
  return applyComparison(db, sessionId, compareStoredTexts(db, sessionId, host));
}

export { getHighestIndexedOrdinal, indexedMessage, findKeptOrdinal, findDivergence, findKeptOnBranch, markMessagesUndone, removeUndoneRows, isSearchTextSwept, compareStoredTexts, applyComparison, sweepSearchTexts };
