import {
  withSqliteBackgroundWriter2,
  withIndexChunk2,
  yieldIndexChunk2
} from "./index-wgycedrj.js";
import"./index-smvqvra4.js";
import"./index-0h2mkab2.js";
import"./index-70z4rh9k.js";
import"./index-76n1gvtq.js";
import"./index-427jm5wb.js";
import"./index-76thw0eq.js";
import"./index-yztr7672.js";
import"./index-8sqebjzk.js";
import"./index-h940bz1d.js";
import"./index-xts8b178.js";
import"./index-t97z2f0z.js";
import"./index-n0zjvs3h.js";
import"./index-bvh4s59h.js";
import"./index-6x556c2q.js";
import {
  MESSAGE_INDEX_MAX_FTS_BYTES,
  messageIndexSkipKey,
  getLastIndexedOrdinal,
  markMessageIndexDirty,
  getIndexableContent,
  indexSingleMessage
} from "./index-5x8vdn79.js";
import"./index-700aw035.js";
import"./index-jgjtxten.js";

// ../plugin/src/features/magic-context/message-index-bounded.ts
import { createHash } from "node:crypto";
var IDENTITY_CHUNK_BYTES = 256 * 1024;
async function indexMessageInShortChunks(db, sessionId, message, coordination, isCurrent) {
  const measurements = {
    holdMs: [],
    commitMs: [],
    sourceBytes: 0,
    skipped: false
  };
  const execute = db.exec.bind(db);
  let beginAt;
  db.exec = (sql) => {
    if (/^BEGIN IMMEDIATE$/.test(sql)) {
      const result = execute(sql);
      beginAt = performance.now();
      return result;
    }
    if (sql === "COMMIT" || sql === "ROLLBACK") {
      const start = performance.now();
      try {
        return execute(sql);
      } finally {
        if (beginAt !== undefined)
          measurements.holdMs.push(performance.now() - beginAt);
        if (sql === "COMMIT")
          measurements.commitMs.push(performance.now() - start);
        beginAt = undefined;
      }
    }
    return execute(sql);
  };
  const transaction = async (write) => withIndexChunk2(coordination, () => withSqliteBackgroundWriter2(() => {
    db.exec("BEGIN IMMEDIATE");
    let committed = false;
    try {
      if (isCurrent())
        write();
      db.exec("COMMIT");
      committed = true;
    } finally {
      if (!committed)
        db.exec("ROLLBACK");
    }
  }));
  try {
    if (!isCurrent())
      return { inserted: false, measurements };
    const content = getIndexableContent(message.role, message.parts);
    measurements.sourceBytes = Buffer.byteLength(content);
    const hash = createHash("sha256");
    const oversized = measurements.sourceBytes > MESSAGE_INDEX_MAX_FTS_BYTES;
    measurements.skipped = oversized;
    if (oversized) {
      await transaction(() => markMessageIndexDirty(db, sessionId, Math.min(message.ordinal, getLastIndexedOrdinal(db, sessionId) + 1)));
      const encoded = Buffer.from(content);
      const progress = db.prepare("INSERT INTO schema_migrations_meta(key,value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value");
      for (let offset = 0;offset < encoded.length; offset += IDENTITY_CHUNK_BYTES) {
        if (!isCurrent())
          return { inserted: false, measurements };
        const end = Math.min(encoded.length, offset + IDENTITY_CHUNK_BYTES);
        hash.update(encoded.subarray(offset, end));
        await transaction(() => progress.run(messageIndexSkipKey(sessionId, message.id), JSON.stringify({
          reason: "oversized",
          bytes: measurements.sourceBytes,
          processedBytes: end,
          ordinal: message.ordinal,
          sourceVersion: message.version ?? "",
          complete: false
        })));
        await yieldIndexChunk2();
      }
    } else
      hash.update(content);
    const source = {
      id: message.id,
      ordinal: message.ordinal,
      role: message.role,
      createdAt: message.createdAt,
      sourceVersion: message.version === null || message.version === undefined ? "" : String(message.version),
      contentHash: hash.digest("hex"),
      content: oversized ? "" : content,
      ...oversized ? { ftsSkippedBytes: measurements.sourceBytes } : {}
    };
    const inserted = await withIndexChunk2(coordination, () => withSqliteBackgroundWriter2(() => indexSingleMessage(db, sessionId, message, isCurrent, source)));
    return { inserted, measurements };
  } finally {
    db.exec = execute;
  }
}
export {
  indexMessageInShortChunks
};
