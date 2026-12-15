import {
  withSqliteBackgroundWriter2,
  isTransientSqliteError2,
  withIndexChunk2
} from "./index-wgycedrj.js";
import"./index-70z4rh9k.js";
import"./index-qkhcb8y0.js";
import {
  rawMessagePage2
} from "./index-rzx4k568.js";
import"./index-n0zjvs3h.js";
import"./index-0h2mkab2.js";
import"./index-76n1gvtq.js";
import {
  V2StoreReaderPool2,
  V2StoreReader2
} from "./index-wh5pbna6.js";
import"./index-smvqvra4.js";
import"./index-427jm5wb.js";
import"./index-76thw0eq.js";
import"./index-yztr7672.js";
import"./index-8sqebjzk.js";
import"./index-h940bz1d.js";
import"./index-xts8b178.js";
import"./index-t97z2f0z.js";
import"./index-bvh4s59h.js";
import"./index-6x556c2q.js";
import {
  MESSAGE_INDEX_MAX_FTS_BYTES,
  toMessageIndexSource,
  getDirtyIndexFloor,
  getMessageIndexReconciliationStartOrdinal,
  MessageIndexPageTooLarge,
  indexBoundedMessagePage
} from "./index-5x8vdn79.js";
import"./index-700aw035.js";
import"./index-jgjtxten.js";

// ../plugin/src/features/magic-context/message-index-reconcile-worker.ts
var MAX_RAW_BYTES = 8 * 1024 * 1024;
var MAX_BATCH_BYTES = 256 * 1024;
var MAX_BATCH_ROWS = 100;
function createReconciliationReaderPool() {
  return new V2StoreReaderPool2(1);
}
async function reconcileFtsPage(db, input, observer, readers) {
  const cancellation = new Int32Array(input.cancelled);
  const current = () => Atomics.load(cancellation, 0) === 0;
  if (!current())
    return { kind: "cancelled" };
  const host = new V2StoreReader2(input.hostPath, readers);
  try {
    const sources = [];
    const dirtyFloor = getDirtyIndexFloor(db, input.sessionId);
    const dirty = dirtyFloor !== null;
    let bytes = 0;
    let rawRemaining = MAX_RAW_BYTES;
    let end = input.cursor;
    let after = input.after;
    let short = false;
    const expectedEnd = Math.min(input.watermark, input.cursor + MAX_BATCH_ROWS);
    const fingerprints = [];
    while (end < expectedEnd) {
      if (!current())
        return { kind: "cancelled" };
      const row = host.reconciliationRow(input.sessionId, end, after?.id, rawRemaining);
      if (row === "missing-anchor")
        return { kind: "stale" };
      if (row === "oversized") {
        if (!sources.length)
          return { kind: "fallback", reason: "raw-row-limit" };
        if (dirty)
          return { kind: "fallback", reason: "dirty-raw-page-limit" };
        break;
      }
      if (!row) {
        short = true;
        break;
      }
      const message = rawMessagePage2([row.row], end)[0];
      const source = toMessageIndexSource(message);
      const size = Buffer.byteLength(source.content);
      if (size > MESSAGE_INDEX_MAX_FTS_BYTES) {
        source.content = "";
        source.ftsSkippedBytes = size;
      } else {
        if (dirty && bytes + size > MAX_BATCH_BYTES)
          return { kind: "fallback", reason: "dirty-byte-limit" };
        if (bytes + size > MAX_BATCH_BYTES)
          break;
        bytes += size;
      }
      sources.push(source);
      fingerprints.push(row.digest);
      rawRemaining -= row.bytes;
      end++;
      after = typeof source.createdAt === "number" ? { id: source.id, timeCreated: source.createdAt } : undefined;
    }
    const pageEnd = short ? expectedEnd : end;
    if (observer?.projected)
      await observer.projected(current);
    const write = () => {
      if (!current())
        return { kind: "cancelled" };
      if (getMessageIndexReconciliationStartOrdinal(db, input.sessionId) !== input.cursor)
        return { kind: "stale" };
      if (!host.matchesReconciliationPage(input.sessionId, input.cursor, input.after?.id, MAX_RAW_BYTES, fingerprints, short, current))
        return { kind: current() ? "stale" : "cancelled" };
      let holdMs;
      let writtenBytes = bytes;
      try {
        withSqliteBackgroundWriter2(() => indexBoundedMessagePage(db, input.sessionId, sources, pageEnd, {
          current,
          start: input.cursor,
          dirtyFloor,
          maxBytes: MAX_BATCH_BYTES,
          onBytes: (size) => {
            writtenBytes = size;
          },
          onCommit: (ms) => {
            holdMs = ms;
          },
          onBegin: observer?.began
        }));
      } catch (error) {
        if (error instanceof MessageIndexPageTooLarge)
          return { kind: "fallback", reason: error.reason };
        if (isTransientSqliteError2(error))
          return { kind: "busy" };
        throw error;
      }
      if (!current())
        return { kind: "cancelled" };
      const cursor = getMessageIndexReconciliationStartOrdinal(db, input.sessionId);
      if (holdMs === undefined || cursor !== end)
        return { kind: "stale" };
      return end === input.cursor ? { kind: "gap" } : { kind: "committed", cursor, after, bytes: writtenBytes, holdMs, dirty };
    };
    observer?.admitting?.();
    return await withIndexChunk2(input, write);
  } finally {
    host.close();
  }
}
export {
  createReconciliationReaderPool,
  reconcileFtsPage
};
