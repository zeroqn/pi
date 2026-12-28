import {
  invalidateAutoEmbedSession
} from "./index-p27jecha.js";
import {
  getHarness2
} from "./index-0h2mkab2.js";
import {
  sessionLog2
} from "./index-qhr6z99h.js";
import {
  isPidAlive
} from "./index-xpdm7w9w.js";
import {
  ensureSessionMetaRow
} from "./index-e4tm69ma.js";
import {
  getTableColumnNames
} from "./index-9b6fwrpz.js";

// ../plugin/src/features/magic-context/compartment-lease.ts
var COMPARTMENT_LEASE_TTL_MS = 5 * 60 * 1000;
var COMPARTMENT_LEASE_RENEWAL_MS = 60 * 1000;
function getCompartmentLeaseBlocker(db, sessionId) {
  const row = db.prepare(`SELECT holder_id AS holderId, owner_pid AS ownerPid,
                    acquired_at AS acquiredAt, expires_at AS expiresAt
               FROM compartment_state_lease
              WHERE session_id = ? AND expires_at > ?`).get(sessionId, Date.now());
  return row ?? null;
}
function acquireCompartmentLease(db, sessionId, holderId) {
  const acquiredAt = Date.now();
  const expiresAt = acquiredAt + COMPARTMENT_LEASE_TTL_MS;
  const ownerPid = process.pid;
  const blocker = getCompartmentLeaseBlocker(db, sessionId);
  if (blocker?.ownerPid && isPidAlive(blocker.ownerPid) === "dead") {
    const reclaimed = db.prepare(`DELETE FROM compartment_state_lease
                  WHERE session_id = ? AND holder_id = ? AND owner_pid = ?
                    AND acquired_at = ? AND expires_at = ?`).run(sessionId, blocker.holderId, blocker.ownerPid, blocker.acquiredAt, blocker.expiresAt);
    if (reclaimed.changes === 1) {
      sessionLog2(sessionId, `reclaimed compartment lease from dead owner holder=${blocker.holderId} pid=${blocker.ownerPid}`);
    }
  }
  const result = db.prepare(`INSERT INTO compartment_state_lease
                (session_id, holder_id, owner_pid, acquired_at, expires_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(session_id) DO UPDATE SET
                holder_id = excluded.holder_id,
                owner_pid = excluded.owner_pid,
                acquired_at = excluded.acquired_at,
                expires_at = excluded.expires_at
             WHERE compartment_state_lease.holder_id = excluded.holder_id
                OR compartment_state_lease.expires_at <= ?`).run(sessionId, holderId, ownerPid, acquiredAt, expiresAt, acquiredAt);
  if (result.changes !== 1) {
    return null;
  }
  return { sessionId, holderId, acquiredAt, expiresAt, ownerPid };
}
function renewCompartmentLease(db, sessionId, holderId) {
  const now = Date.now();
  const expiresAt = now + COMPARTMENT_LEASE_TTL_MS;
  const result = db.prepare(`UPDATE compartment_state_lease
             SET expires_at = ?, acquired_at = ?
             WHERE session_id = ? AND holder_id = ? AND expires_at > ?`).run(expiresAt, now, sessionId, holderId, now);
  return result.changes === 1;
}
function releaseCompartmentLease(db, sessionId, holderId) {
  db.prepare("DELETE FROM compartment_state_lease WHERE session_id = ? AND holder_id = ?").run(sessionId, holderId);
}
function releaseCompartmentLeaseBestEffort(db, sessionId, holderId, log = sessionLog2) {
  try {
    releaseCompartmentLease(db, sessionId, holderId);
  } catch (err) {
    log(sessionId, `lease release failed (${err instanceof Error ? err.message : String(err)}); row expires on its TTL`);
  }
}
function isCompartmentLeaseHeld(db, sessionId, holderId) {
  const row = db.prepare("SELECT 1 FROM compartment_state_lease WHERE session_id = ? AND holder_id = ? AND expires_at > ?").get(sessionId, holderId, Date.now());
  return row != null;
}

// ../plugin/src/features/magic-context/history-gap-recovery.ts
var STATE = `CASE WHEN json_valid(deferred_execute_state)
    AND json_type(deferred_execute_state) = 'object' THEN deferred_execute_state ELSE '{}' END`;
var PATH = "$.historyGapRecovery";
var MARK = `json_extract(${STATE}, '${PATH}')`;
var MARK_ID = `json_extract(${STATE}, '${PATH}.id')`;
var CHECKED_AT = `json_extract(${STATE}, '${PATH}.checkedAt')`;
function readSummaryCoverage(db, sessionId) {
  return db.prepare(`SELECT id, sequence, end_message AS endOrdinal, end_message_id AS messageId
        FROM compartments WHERE session_id = ? AND rebase_status != 'unresolved'
        ORDER BY end_message DESC, sequence DESC LIMIT 1`).get(sessionId) ?? null;
}
function markHistoryGapAfterCoverageChange(db, sessionId, before, projectionChanged = false) {
  if (!before)
    return false;
  const after = readSummaryCoverage(db, sessionId);
  if (projectionChanged && after && before.messageId && before.messageId === after.messageId) {
    if (before.endOrdinal !== after.endOrdinal) {
      const pending = readHistoryGapMark(db, sessionId);
      if (pending && pending.endOrdinal < before.endOrdinal) {
        clearHistoryGapMark(db, sessionId, pending.id);
      } else if (pending && pending.endOrdinal === before.endOrdinal) {
        db.prepare(`UPDATE session_meta SET deferred_execute_state = json_set(${STATE}, '${PATH}.endOrdinal', ?)
                    WHERE session_id = ? AND ${MARK_ID} = ?`).run(after.endOrdinal, sessionId, pending.id);
      }
    }
    return false;
  }
  if (db.prepare("SELECT 1 FROM compartments WHERE id = ?").get(before.id))
    return false;
  if (after) {
    if (before.messageId && before.messageId === after.messageId)
      return false;
    if (projectionChanged) {
      if (after.sequence > before.sequence)
        return false;
    } else if (after.endOrdinal >= before.endOrdinal)
      return false;
  }
  ensureSessionMetaRow(db, sessionId);
  const mark = { id: crypto.randomUUID(), endOrdinal: after?.endOrdinal ?? -1 };
  db.prepare(`UPDATE session_meta SET deferred_execute_state = json_set(${STATE}, '${PATH}', json(?))
        WHERE session_id = ?`).run(JSON.stringify(mark), sessionId);
  return true;
}
function settleHistoryGapAfterReplacement(db, sessionId, before, published) {
  if (!markHistoryGapAfterCoverageChange(db, sessionId, before) && published) {
    clearPublishedHistoryGapMark(db, sessionId);
  }
}
function readHistoryGapMark(db, sessionId) {
  const row = db.prepare(`SELECT ${MARK} AS mark FROM session_meta WHERE session_id = ?`).get(sessionId);
  if (typeof row?.mark !== "string" || !row.mark.startsWith("{"))
    return null;
  const mark = JSON.parse(row.mark);
  return typeof mark.id === "string" && Number.isInteger(mark.endOrdinal) ? mark : null;
}
function clearHistoryGapMark(db, sessionId, expected) {
  db.prepare(`UPDATE session_meta SET deferred_execute_state = json_remove(${STATE}, '${PATH}')
        WHERE session_id = ? AND ${MARK_ID} = ?`).run(sessionId, expected);
}
function clearPublishedHistoryGapMark(db, sessionId) {
  const mark = readHistoryGapMark(db, sessionId);
  if (!mark)
    return;
  const coverage = readSummaryCoverage(db, sessionId);
  if (coverage && coverage.endOrdinal > mark.endOrdinal)
    clearHistoryGapMark(db, sessionId, mark.id);
}
function claimHistoryGapCheck(db, sessionId, mark, now, inspectedCount) {
  return db.prepare(`UPDATE session_meta SET deferred_execute_state = json_set(${STATE},
          '${PATH}.checkedAt', ?, '${PATH}.inspectedCount', ?)
        WHERE session_id = ? AND ${MARK_ID} = ? AND ${CHECKED_AT} IS ?`).run(now, inspectedCount, sessionId, mark.id, mark.checkedAt ?? null).changes > 0;
}
function recordHistoryGapAdmission(db, sessionId, admission) {
  return db.prepare(`UPDATE session_meta SET deferred_execute_state = json_set(${STATE},
          '${PATH}.admittedRuns', ?, '${PATH}.failureCountAtAdmission', ?)
        WHERE session_id = ? AND ${MARK_ID} = ? AND ${CHECKED_AT} = ?`).run(admission.admittedRuns, admission.failureCount, sessionId, admission.id, admission.checkedAt).changes > 0;
}

// ../plugin/src/features/magic-context/no-content-compartment.ts
function isNoContentCompartment(row) {
  return [row.title, row.content, row.p1, row.p2, row.p3, row.p4].every((value) => !value);
}
var HAS_COMPARTMENT_CONTENT_SQL = "(title <> '' OR content <> '' OR COALESCE(p1, '') <> '' OR COALESCE(p2, '') <> '' OR COALESCE(p3, '') <> '' OR COALESCE(p4, '') <> '')";

// ../plugin/src/features/magic-context/storage-m0-mutation-log.ts
var M0_MUTATION_TYPES = new Set([
  "compartment_delete",
  "compartment_merge",
  "recomp_boundary_change",
  "compartment_upgrade"
]);
function assertMutationType(mutationType) {
  if (!M0_MUTATION_TYPES.has(mutationType)) {
    throw new Error(`Invalid m0 mutation type: ${mutationType}`);
  }
}
function toM0Mutation(row) {
  return {
    id: row.id,
    sessionId: row.session_id,
    mutationType: row.mutation_type,
    targetId: row.target_id,
    queuedAt: row.queued_at
  };
}
function queueM0Mutation(db, input) {
  assertMutationType(input.mutationType);
  const result = db.prepare(`INSERT INTO m0_mutation_log (session_id, mutation_type, target_id, queued_at)
             VALUES (?, ?, ?, ?)`).run(input.sessionId, input.mutationType, input.targetId ?? null, input.queuedAt ?? Date.now());
  const row = getM0Mutation(db, Number(result.lastInsertRowid));
  if (!row) {
    throw new Error("Failed to load queued m0 mutation");
  }
  return row;
}
function getM0Mutation(db, id) {
  const row = db.prepare(`SELECT id, session_id, mutation_type, target_id, queued_at
             FROM m0_mutation_log
             WHERE id = ?`).get(id);
  return row ? toM0Mutation(row) : null;
}
function getMaxM0MutationId(db, sessionId) {
  const row = db.prepare("SELECT MAX(id) AS max_id FROM m0_mutation_log WHERE session_id = ?").get(sessionId);
  return row?.max_id ?? null;
}

// ../plugin/src/features/magic-context/compartment-storage.ts
var insertCompartmentStatements = new WeakMap;
var insertFactStatements = new WeakMap;
function getInsertCompartmentStatement(db) {
  let stmt = insertCompartmentStatements.get(db);
  if (!stmt) {
    stmt = db.prepare("INSERT INTO compartments (session_id, sequence, start_message, end_message, start_message_id, end_message_id, title, content, p1, p2, p3, p4, importance, episode_type, legacy, created_at, harness, start_block_index, end_block_index) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)");
    insertCompartmentStatements.set(db, stmt);
  }
  return stmt;
}
function isStringOrNullish(v) {
  return v === null || v === undefined || typeof v === "string";
}
function isNumberOrNullish(v) {
  return v === null || v === undefined || typeof v === "number";
}
function isCompartmentRow(row) {
  if (row === null || typeof row !== "object")
    return false;
  const candidate = row;
  return typeof candidate.id === "number" && typeof candidate.session_id === "string" && typeof candidate.sequence === "number" && typeof candidate.start_message === "number" && typeof candidate.end_message === "number" && typeof candidate.start_message_id === "string" && typeof candidate.end_message_id === "string" && typeof candidate.title === "string" && typeof candidate.content === "string" && isStringOrNullish(candidate.p1) && isStringOrNullish(candidate.p2) && isStringOrNullish(candidate.p3) && isStringOrNullish(candidate.p4) && isNumberOrNullish(candidate.importance) && isStringOrNullish(candidate.episode_type) && isNumberOrNullish(candidate.legacy) && typeof candidate.created_at === "number";
}
function insertCompartmentRows(db, sessionId, compartments, now) {
  const stmt = getInsertCompartmentStatement(db);
  for (const compartment of compartments) {
    const hasTiers = typeof compartment.p1 === "string" && compartment.p1.length > 0;
    stmt.run(sessionId, compartment.sequence, compartment.startMessage, compartment.endMessage, compartment.startMessageId, compartment.endMessageId, compartment.title, compartment.content, compartment.p1 ?? null, compartment.p2 ?? null, compartment.p3 ?? null, compartment.p4 ?? null, typeof compartment.importance === "number" ? compartment.importance : 50, compartment.episodeType ?? null, hasTiers || isNoContentCompartment(compartment) ? 0 : 1, now, getHarness2(), compartment.startBlockIndex ?? null, compartment.endBlockIndex ?? null);
  }
  if (compartments.length > 0)
    invalidateAutoEmbedSession(sessionId);
}
function toCompartment(row) {
  return {
    id: row.id,
    sessionId: row.session_id,
    sequence: row.sequence,
    startMessage: row.start_message,
    endMessage: row.end_message,
    startMessageId: row.start_message_id,
    endMessageId: row.end_message_id,
    ...row.start_block_index != null ? { startBlockIndex: row.start_block_index } : {},
    ...row.end_block_index != null ? { endBlockIndex: row.end_block_index } : {},
    title: row.title,
    content: row.content,
    p1: row.p1 ?? null,
    p2: row.p2 ?? null,
    p3: row.p3 ?? null,
    p4: row.p4 ?? null,
    importance: typeof row.importance === "number" ? row.importance : 50,
    episodeType: row.episode_type ?? null,
    legacy: typeof row.legacy === "number" ? row.legacy : 0,
    createdAt: row.created_at,
    rebaseStatus: row.rebase_status === "unresolved" ? "unresolved" : "ok"
  };
}
function getCompartments(db, sessionId) {
  const presentColumns = getTableColumnNames(db, "compartments");
  const columns = [
    "id",
    "session_id",
    "sequence",
    "start_message",
    "end_message",
    "start_message_id",
    "end_message_id",
    "start_block_index",
    "end_block_index",
    "title",
    "content",
    "p1",
    "p2",
    "p3",
    "p4",
    "importance",
    "episode_type",
    "legacy",
    "created_at",
    "rebase_status"
  ].filter((column) => presentColumns.has(column));
  const rows = db.prepare(`SELECT ${columns.length ? columns.join(", ") : "NULL AS id"}
            FROM compartments WHERE session_id = ? ORDER BY sequence ASC`).all(sessionId).filter(isCompartmentRow);
  return rows.map(toCompartment);
}
var READABLE_COMPARTMENT_SQL = [
  ...["id", "sequence", "start_message", "end_message", "created_at"].map((column) => `typeof(${column}) IN ('integer', 'real')`),
  ...["session_id", "start_message_id", "end_message_id", "title", "content"].map((column) => `typeof(${column}) = 'text'`),
  ...["p1", "p2", "p3", "p4", "episode_type"].map((column) => `typeof(${column}) IN ('text', 'null')`),
  ...["importance", "legacy"].map((column) => `typeof(${column}) IN ('integer', 'real', 'null')`)
].join(" AND ");
function getLastCompartmentEndMessage(db, sessionId) {
  const row = db.prepare("SELECT MAX(end_message) as max_end FROM compartments WHERE session_id = ? AND rebase_status != 'unresolved'").get(sessionId);
  return row?.max_end ?? -1;
}
function getLastCompartmentEndMessageId(db, sessionId) {
  const row = db.prepare("SELECT end_message_id FROM compartments WHERE session_id = ? AND rebase_status != 'unresolved' AND end_message_id IS NOT NULL AND end_message_id != '' ORDER BY sequence DESC LIMIT 1").get(sessionId);
  const id = row?.end_message_id;
  return id && id.length > 0 ? id : null;
}
function cachedHistoryCoversLatestCompartment(compartments, m0MaxSequence, historyEndMessageId) {
  const latest = compartments.at(-1);
  if (!latest || latest.sequence <= m0MaxSequence)
    return true;
  return !!historyEndMessageId && latest.endMessageId === historyEndMessageId && !compartments.some((other) => other !== latest && other.endMessageId === historyEndMessageId);
}
function getCompartmentsByEndMessageId(db, sessionId, endMessageId) {
  const rows = db.prepare("SELECT * FROM compartments WHERE session_id = ? AND end_message_id = ? ORDER BY sequence ASC").all(sessionId, endMessageId).filter(isCompartmentRow);
  return rows.map(toCompartment);
}
function appendCompartments(db, sessionId, compartments) {
  if (compartments.length === 0)
    return;
  const now = Date.now();
  db.transaction(() => {
    insertCompartmentRows(db, sessionId, compartments, now);
    if (compartments.some((row) => !isNoContentCompartment(row)))
      clearPublishedHistoryGapMark(db, sessionId);
  }).immediate();
}
var RECOMP_METADATA_PREFIX = "__mc_recomp_";
var KEPT_RECOMP_PREFIX_CATEGORY = `${RECOMP_METADATA_PREFIX}verified_prefix`;
function markRecompStagingKept(db, sessionId, passCount) {
  db.prepare("INSERT INTO recomp_facts (session_id, category, content, pass_number, created_at, harness) VALUES (?, ?, ?, ?, ?, ?)").run(sessionId, KEPT_RECOMP_PREFIX_CATEGORY, String(passCount), passCount, Date.now(), getHarness2());
}
function readRecompStagingFacts(rows, storedCount) {
  const marker = rows.find((row) => row.category === KEPT_RECOMP_PREFIX_CATEGORY);
  const markedCount = Number(marker?.content);
  return {
    facts: rows.filter((row) => !row.category.startsWith(RECOMP_METADATA_PREFIX)),
    keptByCut: marker !== undefined,
    passCount: Number.isSafeInteger(markedCount) && markedCount > 0 ? markedCount : storedCount
  };
}
function saveRecompStagingPass(db, sessionId, passNumber, compartments, facts, keptPrefixPassCount) {
  const now = Date.now();
  db.transaction(() => {
    db.prepare("DELETE FROM recomp_facts WHERE session_id = ?").run(sessionId);
    const compartmentStmt = db.prepare("INSERT OR REPLACE INTO recomp_compartments (session_id, sequence, start_message, end_message, start_message_id, end_message_id, title, content, p1, p2, p3, p4, importance, episode_type, pass_number, created_at, harness, start_block_index, end_block_index) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)");
    for (const c of compartments) {
      compartmentStmt.run(sessionId, c.sequence, c.startMessage, c.endMessage, c.startMessageId, c.endMessageId, c.title, c.content, c.p1 ?? null, c.p2 ?? null, c.p3 ?? null, c.p4 ?? null, typeof c.importance === "number" ? c.importance : 50, c.episodeType ?? null, passNumber, now, getHarness2(), c.startBlockIndex ?? null, c.endBlockIndex ?? null);
    }
    const factStmt = db.prepare("INSERT INTO recomp_facts (session_id, category, content, pass_number, created_at, harness) VALUES (?, ?, ?, ?, ?, ?)");
    for (const f of facts) {
      factStmt.run(sessionId, f.category, f.content, passNumber, now, getHarness2());
    }
    if (keptPrefixPassCount !== undefined) {
      markRecompStagingKept(db, sessionId, keptPrefixPassCount);
    }
  }).immediate();
}
function getRecompStaging(db, sessionId) {
  const compartmentRows = db.prepare("SELECT * FROM recomp_compartments WHERE session_id = ? ORDER BY sequence ASC").all(sessionId).filter(isRecompCompartmentRow);
  if (compartmentRows.length === 0)
    return null;
  const compartments = compartmentRows.map((row) => ({
    sequence: row.sequence,
    startMessage: row.start_message,
    endMessage: row.end_message,
    startMessageId: row.start_message_id,
    endMessageId: row.end_message_id,
    ...row.start_block_index != null ? { startBlockIndex: row.start_block_index } : {},
    ...row.end_block_index != null ? { endBlockIndex: row.end_block_index } : {},
    title: row.title,
    content: row.content,
    p1: row.p1 ?? null,
    p2: row.p2 ?? null,
    p3: row.p3 ?? null,
    p4: row.p4 ?? null,
    importance: typeof row.importance === "number" ? row.importance : 50,
    episodeType: row.episode_type ?? null
  }));
  const factRows = db.prepare("SELECT category, content FROM recomp_facts WHERE session_id = ?").all(sessionId).filter(isRecompFactRow);
  const maxPass = compartmentRows.reduce((m, r) => Math.max(m, r.pass_number), 0);
  const lastEnd = compartmentRows[compartmentRows.length - 1]?.end_message ?? 0;
  return {
    compartments,
    ...readRecompStagingFacts(factRows, maxPass),
    lastEndMessage: lastEnd
  };
}
function clearRecompStaging(db, sessionId) {
  db.transaction(() => {
    db.prepare("DELETE FROM recomp_compartments WHERE session_id = ?").run(sessionId);
    db.prepare("DELETE FROM recomp_facts WHERE session_id = ?").run(sessionId);
    try {
      db.prepare("UPDATE session_meta SET recomp_partial_range_start = 0, recomp_partial_range_end = 0 WHERE session_id = ?").run(sessionId);
    } catch {}
  }).immediate();
}
function getRecompPartialRange(db, sessionId) {
  try {
    const row = db.prepare("SELECT recomp_partial_range_start AS start, recomp_partial_range_end AS end FROM session_meta WHERE session_id = ?").get(sessionId);
    const start = typeof row?.start === "number" ? row.start : 0;
    const end = typeof row?.end === "number" ? row.end : 0;
    if (start <= 0 || end <= 0)
      return null;
    return { start, end };
  } catch {
    return null;
  }
}
function setRecompPartialRange(db, sessionId, range) {
  const start = range ? range.start : 0;
  const end = range ? range.end : 0;
  db.prepare("INSERT OR IGNORE INTO session_meta (session_id) VALUES (?)").run(sessionId);
  db.prepare("UPDATE session_meta SET recomp_partial_range_start = ?, recomp_partial_range_end = ? WHERE session_id = ?").run(start, end, sessionId);
}
function isRecompCompartmentRow(row) {
  if (row === null || typeof row !== "object")
    return false;
  const candidate = row;
  return typeof candidate.id === "number" && typeof candidate.session_id === "string" && typeof candidate.sequence === "number" && typeof candidate.start_message === "number" && typeof candidate.end_message === "number" && typeof candidate.start_message_id === "string" && typeof candidate.end_message_id === "string" && typeof candidate.title === "string" && typeof candidate.content === "string" && isStringOrNullish(candidate.p1) && isStringOrNullish(candidate.p2) && isStringOrNullish(candidate.p3) && isStringOrNullish(candidate.p4) && isNumberOrNullish(candidate.importance) && isStringOrNullish(candidate.episode_type) && typeof candidate.pass_number === "number" && typeof candidate.created_at === "number";
}
function isRecompFactRow(row) {
  if (row === null || typeof row !== "object")
    return false;
  const candidate = row;
  return typeof candidate.category === "string" && typeof candidate.content === "string";
}
function escapeXmlAttr(s) {
  return s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/'/g, "&apos;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}
function escapeXmlContent(s) {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}
function getUncoveredCompartmentEndThrough(db, sessionId, endOrdinal = Number.MAX_SAFE_INTEGER) {
  const end = getUncoveredCompartmentEndsThrough(db, sessionId, endOrdinal)[0];
  return end ? { endMessageId: end.endMessageId, endMessage: end.endMessage } : null;
}
function getUncoveredCompartmentEndsThrough(db, sessionId, endOrdinal = Number.MAX_SAFE_INTEGER, afterOrdinal = -1) {
  const rows = db.prepare(`SELECT k.end_message_id, k.end_message,
                n.start_message_id AS successor_id, n.start_message AS successor_start FROM compartments k
         LEFT JOIN compartments n ON n.session_id = k.session_id AND n.sequence = k.sequence + 1
         WHERE k.session_id = ? AND k.end_message <= ? AND k.end_message > ? AND k.end_block_index IS NOT NULL
           AND NOT COALESCE(n.sequence IS NOT NULL AND (
               (n.start_message_id = k.end_message_id AND n.start_block_index > k.end_block_index)
               OR n.start_message = k.end_message + 1), 0)
         ORDER BY k.sequence`).all(sessionId, endOrdinal, afterOrdinal);
  return rows.map((row) => ({
    endMessageId: row.end_message_id,
    endMessage: row.end_message,
    successorStartMessageId: row.successor_id,
    successorStartMessage: row.successor_start
  }));
}

export { COMPARTMENT_LEASE_RENEWAL_MS, acquireCompartmentLease, renewCompartmentLease, releaseCompartmentLease, releaseCompartmentLeaseBestEffort, isCompartmentLeaseHeld, readSummaryCoverage, markHistoryGapAfterCoverageChange, settleHistoryGapAfterReplacement, readHistoryGapMark, clearHistoryGapMark, claimHistoryGapCheck, recordHistoryGapAdmission, isNoContentCompartment, HAS_COMPARTMENT_CONTENT_SQL, queueM0Mutation, getMaxM0MutationId, getCompartments, getLastCompartmentEndMessage, getLastCompartmentEndMessageId, cachedHistoryCoversLatestCompartment, getCompartmentsByEndMessageId, appendCompartments, markRecompStagingKept, saveRecompStagingPass, getRecompStaging, clearRecompStaging, getRecompPartialRange, setRecompPartialRange, escapeXmlAttr, escapeXmlContent, getUncoveredCompartmentEndThrough, getUncoveredCompartmentEndsThrough };
