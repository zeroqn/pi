import {
  withSqliteBackgroundWriter2,
  isTransientSqliteError2,
  withIndexChunk2
} from "./index-4wr4v5zx.js";
import"./index-8sqebjzk.js";
import"./index-0h2mkab2.js";
import"./index-cmjan4v7.js";
import"./index-vt02ea9v.js";
import"./index-q04axt2a.js";
import"./index-2f35xa72.js";
import"./index-9zffqaza.js";
import {
  rawMessagePage2
} from "./index-a6pbxyfr.js";
import"./index-jpcm72zd.js";
import"./index-dwz6wm5p.js";
import {
  V2StoreReaderPool2,
  V2StoreReader2
} from "./index-66yefhbk.js";
import"./index-1vkx1s1w.js";
import"./index-c5tx64nk.js";
import"./index-0g4txf1t.js";
import"./index-3bqde3gk.js";
import"./index-tmcjp9fp.js";
import"./index-31ycrh92.js";
import {
  MESSAGE_INDEX_MAX_FTS_BYTES,
  toMessageIndexSource,
  readIndexFloor,
  getReplacedTextBytes,
  getMessageIndexReconciliationStartOrdinal,
  MessageIndexPageUnmapped,
  MessageIndexDiverged,
  indexBoundedMessagePage
} from "./index-m589hkwa.js";
import"./index-dp3qvrab.js";
import {
  removeUndoneRows,
  compareStoredTexts,
  applyComparison
} from "./index-t4xf86b3.js";

// ../plugin/src/features/magic-context/message-index-reconcile-worker.ts
var MAX_RAW_BYTES = 8 * 1024 * 1024;
var MAX_BATCH_BYTES = 256 * 1024;
var MAX_BATCH_ROWS = 100;
function createReconciliationReaderPool() {
  return new V2StoreReaderPool2(1);
}
function removeUndoneFtsRows(db, input) {
  const cancellation = new Int32Array(input.cancelled);
  return withIndexChunk2(input, () => {
    if (Atomics.load(cancellation, 0) !== 0)
      return { kind: "cancelled" };
    try {
      const step = withSqliteBackgroundWriter2(() => removeUndoneRows(db, input.sessionId, input.progress));
      return { kind: "removed", ...step };
    } catch (error) {
      if (isTransientSqliteError2(error))
        return { kind: "busy" };
      throw error;
    }
  });
}
async function sweepFtsPage(db, input, readers) {
  const cancellation = new Int32Array(input.cancelled);
  const host = new V2StoreReader2(input.hostPath, readers);
  try {
    if (Atomics.load(cancellation, 0) !== 0)
      return { kind: "cancelled" };
    const plan = compareStoredTexts(db, input.sessionId, {
      readMessage: (messageId) => {
        const row = host.messageById(input.sessionId, messageId);
        return row ? rawMessagePage2([row], 0)[0] : null;
      },
      readIds: (after, limit) => [
        ...host.messageIdOrdinals(input.sessionId, after + 1, after + limit).keys()
      ]
    });
    return await withIndexChunk2(input, () => {
      if (Atomics.load(cancellation, 0) !== 0)
        return { kind: "cancelled" };
      try {
        const step = withSqliteBackgroundWriter2(() => applyComparison(db, input.sessionId, plan));
        return { kind: "swept", ...step };
      } catch (error) {
        if (isTransientSqliteError2(error))
          return { kind: "busy" };
        throw error;
      }
    });
  } finally {
    host.close();
  }
}
async function reconcileFtsPage(db, input, observer, readers) {
  const cancellation = new Int32Array(input.cancelled);
  const current = () => Atomics.load(cancellation, 0) === 0;
  if (!current())
    return { kind: "cancelled" };
  const host = new V2StoreReader2(input.hostPath, readers);
  try {
    const sources = [];
    const floor = readIndexFloor(db, input.sessionId);
    const dirty = floor.floor !== null;
    let bytes = 0;
    let rawRemaining = MAX_RAW_BYTES;
    let end = input.cursor;
    const anchorId = input.after?.id ?? input.previousId;
    let lastId = anchorId;
    let short = false;
    const expectedEnd = Math.min(input.watermark, input.cursor + MAX_BATCH_ROWS);
    const fingerprints = [];
    while (end < expectedEnd) {
      if (!current())
        return { kind: "cancelled" };
      const row = host.reconciliationRow(input.sessionId, end, lastId, rawRemaining);
      if (row === "missing-anchor")
        return { kind: "stale" };
      if (row === "oversized") {
        if (!sources.length)
          return { kind: "fallback", reason: "raw-row-limit" };
        break;
      }
      if (!row) {
        short = true;
        break;
      }
      const message = rawMessagePage2([row.row], end)[0];
      const source = toMessageIndexSource(message);
      let size = Buffer.byteLength(source.content);
      if (size > MESSAGE_INDEX_MAX_FTS_BYTES) {
        source.content = "";
        source.ftsSkippedBytes = size;
        size = 0;
      }
      size += getReplacedTextBytes(db, input.sessionId, source);
      if (bytes + size > MAX_BATCH_BYTES && sources.length > 0)
        break;
      bytes += size;
      sources.push(source);
      fingerprints.push(row.digest);
      rawRemaining -= row.bytes;
      end++;
      lastId = source.id;
    }
    const pageEnd = short ? expectedEnd : end;
    if (observer?.projected)
      await observer.projected(current);
    const write = () => {
      if (!current())
        return { kind: "cancelled" };
      if (getMessageIndexReconciliationStartOrdinal(db, input.sessionId) !== input.cursor)
        return { kind: "stale" };
      if (!host.matchesReconciliationPage(input.sessionId, input.cursor, anchorId, MAX_RAW_BYTES, fingerprints, short, current))
        return { kind: current() ? "stale" : "cancelled" };
      let holdMs;
      try {
        withSqliteBackgroundWriter2(() => indexBoundedMessagePage(db, input.sessionId, sources, pageEnd, {
          current,
          start: input.cursor,
          floor,
          ...anchorId ? { predecessor: { ordinal: input.cursor, id: anchorId } } : {},
          onCommit: (ms) => {
            holdMs = ms;
          },
          onBegin: observer?.began
        }));
      } catch (error) {
        if (error instanceof MessageIndexPageUnmapped)
          return { kind: "fallback", reason: "legacy-unmapped" };
        if (error instanceof MessageIndexDiverged)
          return { kind: "diverged", ordinal: error.ordinal };
        if (isTransientSqliteError2(error))
          return { kind: "busy" };
        throw error;
      }
      if (!current())
        return { kind: "cancelled" };
      const cursor = getMessageIndexReconciliationStartOrdinal(db, input.sessionId);
      if (holdMs === undefined || cursor !== end)
        return { kind: "stale" };
      if (end === input.cursor)
        return { kind: "gap" };
      const last = sources.at(-1);
      return {
        kind: "committed",
        cursor,
        after: last && typeof last.createdAt === "number" ? { id: last.id, timeCreated: last.createdAt } : undefined,
        bytes,
        holdMs,
        dirty
      };
    };
    observer?.admitting?.();
    return await withIndexChunk2(input, write);
  } finally {
    host.close();
  }
}
export {
  createReconciliationReaderPool,
  reconcileFtsPage,
  removeUndoneFtsRows,
  sweepFtsPage
};
