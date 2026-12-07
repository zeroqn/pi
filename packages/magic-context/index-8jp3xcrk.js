import {
  TEXT_TAG_IDENTITY_MARKER
} from "./index-wgqt0hne.js";

// ../plugin/src/features/magic-context/message-fts-session-filter.ts
var MESSAGE_FTS_SESSION_FILTER_SQL = `+message_history_fts.rowid IN (
    SELECT fts_rowid FROM message_fts_rowid_map WHERE session_id = ?
) AND `;
var coverageCaches = new WeakMap;
var coverageScansOnThisThread = 0;
function getCoverageCache(db) {
  let cache = coverageCaches.get(db);
  if (!cache) {
    cache = {
      pin: db.prepare("SELECT fts_rowid FROM message_fts_rowid_map LIMIT 1"),
      stamp: db.prepare("SELECT total_changes() AS changes, data_version AS version FROM pragma_data_version"),
      missing: db.prepare(`SELECT DISTINCT session_id AS sessionId
                FROM message_history_fts WHERE rowid IN (
                    SELECT id FROM message_history_fts_docsize
                    EXCEPT SELECT fts_rowid FROM message_fts_rowid_map
                )`)
    };
    coverageCaches.set(db, cache);
  }
  return cache;
}
function withMessageFtsSessionFilter(db, sessionId, read) {
  let cacheable = false;
  try {
    const transaction = db;
    cacheable = transaction.inTransaction === false || transaction.isTransaction === false;
    if (!cacheable)
      coverageCaches.delete(db);
  } catch {
    coverageCaches.delete(db);
  }
  return db.transaction(() => {
    let sessionFirst = false;
    try {
      const cache = getCoverageCache(db);
      cache.pin.get();
      const stamp = cache.stamp.get();
      let incomplete = cache.incompleteSessions;
      if (!cacheable || !incomplete || cache.version !== stamp.version || cache.changes !== stamp.changes) {
        coverageScansOnThisThread += 1;
        const rows = cache.missing.all();
        incomplete = new Set(rows.map((row) => row.sessionId));
        if (cacheable) {
          cache.version = stamp.version;
          cache.changes = stamp.changes;
          cache.incompleteSessions = incomplete;
        }
      }
      sessionFirst = !incomplete.has(sessionId);
    } catch {
      coverageCaches.delete(db);
    }
    return read(sessionFirst);
  }).deferred();
}

// ../plugin/src/features/magic-context/message-visibility.ts
function partDropSql(session, id, prefix, type, validSuffix) {
  const next = prefix.slice(0, -1) + String.fromCharCode(prefix.charCodeAt(prefix.length - 1) + 1);
  const suffix = `substr(t.message_id, length(${id}) + ${prefix.length + 1})`;
  return `EXISTS (SELECT 1 FROM tags AS t INDEXED BY idx_tags_session_message_id
        WHERE t.session_id = ${session} AND t.message_id >= ${id} || '${prefix}'
          AND t.message_id < ${id} || '${next}' AND t.type = '${type}' AND t.status = 'dropped'
          AND (${validSuffix(suffix)}))`;
}
var numericSuffix = (suffix) => `${suffix} <> '' AND ${suffix} NOT GLOB '*[^0-9]*'`;
function textDropSql(session, id) {
  return `EXISTS (SELECT 1 FROM tags AS t INDEXED BY idx_tags_session_message_id
            WHERE t.session_id = ${session} AND t.message_id = ${id} AND t.status = 'dropped'
              AND t.type = 'message')
        OR ${partDropSql(session, id, ":p", "message", numericSuffix)}
        OR ${partDropSql(session, id, TEXT_TAG_IDENTITY_MARKER, "message", (suffix) => `${suffix} GLOB '[0-9a-f]*:[0-9a-f]*:o[0-9]*' AND ${suffix} NOT GLOB '*[^0-9a-f:o]*'
              AND length(${suffix}) - length(replace(${suffix}, ':', '')) = 2`)}`;
}
function unresolvedCoverageSql(session, start, end) {
  return `EXISTS (SELECT 1 FROM compartments AS unresolved
        WHERE unresolved.session_id = ${session} AND unresolved.rebase_status = 'unresolved'
          AND unresolved.start_message <= ${end} AND unresolved.end_message >= ${start})`;
}
function visibleSql(session, ordinal, lastSummaryEnd, dropped) {
  return `CASE WHEN ${ordinal} <= ${lastSummaryEnd} THEN 0
        WHEN ${unresolvedCoverageSql(session, ordinal, ordinal)} THEN 1 ELSE NOT (${dropped}) END`;
}
function liveTailRangeTouchesUnresolvedCoverage(db, sessionId, start, end, lastSummaryEnd) {
  if (lastSummaryEnd < 0 || start <= lastSummaryEnd)
    return false;
  return !!db.prepare(`SELECT 1 WHERE ${unresolvedCoverageSql("?", "?", "?")}`).get(sessionId, end, start);
}
function messageTextVisibleInRequestSql(session, id, ordinal, lastSummaryEnd) {
  return visibleSql(session, ordinal, lastSummaryEnd, textDropSql(session, id));
}
function messageVisibleInRequestSql(session, id, ordinal, lastSummaryEnd) {
  return visibleSql(session, ordinal, lastSummaryEnd, `${textDropSql(session, id)}
        OR ${partDropSql(session, id, ":file", "file", numericSuffix)}
        OR EXISTS (SELECT 1 FROM tags AS t INDEXED BY idx_tags_pi_fallback_tool_owner
            WHERE t.session_id = ${session} AND t.tool_owner_message_id = ${id}
              AND t.type = 'tool' AND t.status = 'dropped')`);
}
function rangeHasHiddenMessages(db, sessionId, candidates, lastSummaryEnd, start, end) {
  return !!db.prepare(`
        WITH range(sessionId, start, end) AS (VALUES (?, ?, ?)), candidates(id, ordinal) AS (
            SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?)
            UNION
            SELECT message_id, message_ordinal FROM range CROSS JOIN message_history_source
              INDEXED BY idx_message_history_source_session_ordinal
            WHERE session_id = range.sessionId AND message_ordinal BETWEEN range.start AND range.end
        )
        SELECT 1 FROM range CROSS JOIN candidates
        WHERE NOT (${messageVisibleInRequestSql("range.sessionId", "candidates.id", "candidates.ordinal", "?")})
        LIMIT 1
    `).get(sessionId, start, end, JSON.stringify([...candidates]), lastSummaryEnd);
}

export { MESSAGE_FTS_SESSION_FILTER_SQL, withMessageFtsSessionFilter, liveTailRangeTouchesUnresolvedCoverage, messageTextVisibleInRequestSql, rangeHasHiddenMessages };
