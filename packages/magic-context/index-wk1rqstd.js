import {
  isMessageIndexSearchable,
  withMessageFtsSessionFilter,
  liveTailRangeTouchesUnresolvedCoverage,
  rangeHasHiddenMessages
} from "./index-w02rvx85.js";
import {
  estimateTokens2
} from "./index-xpdm7w9w.js";
import {
  readRawSessionMessageIdOrdinalsForRange2
} from "./index-rakn825v.js";
import {
  getUndoneIndexBoundary
} from "./index-hq4ap4nm.js";

// ../plugin/src/tools/ctx-expand/search-archive.ts
var archiveReadsOnThisThread = 0;
function liveTailRefusal(start, end, lastCompartmentEnd) {
  return `Range ${start}-${end} is entirely within the live tail (after the last compacted message ${lastCompartmentEnd}); those messages are already visible in context.`;
}
function unresolvedLiveTailRefusal2(db, sessionId, start, end, lastCompartmentEnd) {
  return liveTailRangeTouchesUnresolvedCoverage(db, sessionId, start, end, lastCompartmentEnd) ? liveTailRefusal(start, end, lastCompartmentEnd) : null;
}
function renderSearchArchive2(db, sessionId, start, end, tokenBudget, archiveOnly = false, readRawIds = () => readRawSessionMessageIdOrdinalsForRange2(sessionId, start, end), liveTailAfter, closed = !isMessageIndexSearchable(sessionId)) {
  archiveReadsOnThisThread += 1;
  let rawIds;
  if (liveTailAfter !== undefined) {
    rawIds = readRawIds();
    if (!rangeHasHiddenMessages(db, sessionId, rawIds, liveTailAfter, start, end)) {
      return liveTailRefusal(start, end, liveTailAfter);
    }
  }
  if (closed)
    return null;
  return withMessageFtsSessionFilter(db, sessionId, (sessionFirst) => {
    const through = Math.min(end, getUndoneIndexBoundary(db, sessionId) ?? end);
    const rows = db.prepare(sessionFirst ? `SELECT f.message_ordinal AS ordinal, f.message_id AS id, f.role, f.content
                   FROM message_fts_rowid_map AS m
                   JOIN message_history_fts AS f ON f.rowid = m.fts_rowid
                   WHERE m.session_id = ? AND m.message_ordinal BETWEEN ? AND ?
                     AND f.session_id = ? AND f.message_ordinal BETWEEN ? AND ?
                   ORDER BY m.message_ordinal` : `SELECT message_ordinal AS ordinal, message_id AS id, role, content
                   FROM message_history_fts
                   WHERE session_id = ? AND message_ordinal BETWEEN ? AND ?
                   ORDER BY CAST(message_ordinal AS INTEGER)`);
    const blocks = [];
    let tokens = 0;
    let lastOrdinal = start - 1;
    let truncated = false;
    const bindings = sessionFirst ? [sessionId, start, through, sessionId, start, through] : [sessionId, start, through];
    for (const row of rows.iterate(...bindings)) {
      if (!row.content)
        continue;
      if (!archiveOnly) {
        rawIds ??= readRawIds();
        if (rawIds.get(row.id) === row.ordinal)
          continue;
      }
      const block = `[${row.ordinal}] ${row.role === "user" ? "U" : "A"}: ${row.content}`;
      const cost = estimateTokens2(block);
      if (blocks.length > 0 && tokens + cost > tokenBudget) {
        truncated = true;
        break;
      }
      blocks.push(block);
      tokens += cost;
      lastOrdinal = row.ordinal;
    }
    if (blocks.length === 0)
      return null;
    const text = [
      "From the search archive: indexed text only; no surrounding messages or tool output.",
      "",
      ...blocks
    ];
    if (truncated) {
      text.push("", `Truncated at message ${lastOrdinal} (budget: ~${tokenBudget} tokens). Call ctx_expand(start=${lastOrdinal + 1}, end=${end}) for more archived text.`);
    }
    return text.join(`
`);
  });
}
export { unresolvedLiveTailRefusal2, renderSearchArchive2 };
