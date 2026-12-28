import"./index-etbwptek.js";
import"./index-8sqebjzk.js";
import"./index-0h2mkab2.js";
import"./index-qhr6z99h.js";
import"./index-202h96ff.js";
import"./index-bpk1yksg.js";
import"./index-dfw8wrrj.js";
import"./index-1cztgrv9.js";
import {
  createV2RawMessageReader2,
  createV2RawMessageProvider2
} from "./index-4j5jf2r0.js";
import"./index-jpcm72zd.js";
import"./index-xpdm7w9w.js";
import {
  V2StoreReader2
} from "./index-56khnn5s.js";
import"./index-p27jecha.js";
import"./index-0zpzb7fm.js";
import"./index-e2m2z4j4.js";
import"./index-hg94gf8f.js";
import"./index-e4tm69ma.js";
import"./index-9b6fwrpz.js";
import"./index-0g4txf1t.js";
import {
  computeRawRangeFingerprint,
  setBoundedRawMessageProvider2,
  visitRawSessionMessages2,
  readRawSessionMessageIdOrdinalsForRange2,
  readSessionChunk2
} from "./index-rakn825v.js";
import"./index-31ycrh92.js";
import"./index-hq4ap4nm.js";
import"./index-mrkt9m32.js";
import"./index-3et83bnf.js";
import"./index-sfb3t3gv.js";
import"./index-52zkj3dm.js";
import {
  validateBoundarySnapshotFromSource
} from "./index-rgkwdg5q.js";
import {
  isHostUnservedRow
} from "./index-keaepbvz.js";

// ../plugin/src/hooks/magic-context/raw-historian-worker-read.ts
var MAX_READ_ROWS = 4096;
var MAX_READ_BYTES = 128 * 1024 * 1024;
var MAX_HISTORIAN_REPLY_BYTES = 4 * 1024 * 1024;
var READ_PAGE_ROWS = 16;
function readV2Historian(path, sessionId, read, cancellation) {
  const check = () => {
    if (cancellation && Atomics.load(cancellation, 0) !== 0)
      throw new Error("Historian read stopped");
  };
  check();
  const raw = new V2StoreReader2(path);
  try {
    const reader = createV2RawMessageReader2(() => raw, undefined, () => {});
    const provider = createV2RawMessageProvider2(reader, sessionId);
    let rows = 0;
    let bytes = 0;
    let materializingChunk = false;
    const readPage = provider.readMessagePage;
    provider.readMessagePage = (after, limit, through, anchor) => {
      check();
      const page = readPage(after, Math.min(limit, READ_PAGE_ROWS), through, anchor);
      if (!materializingChunk)
        return page;
      rows += page.length;
      if (rows > MAX_READ_ROWS)
        throw Object.assign(new Error("Historian read exceeds its row limit"), {
          code: "row-limit"
        });
      for (const message of page) {
        bytes += Buffer.byteLength(JSON.stringify(message));
        if (bytes > MAX_READ_BYTES)
          throw Object.assign(new Error("Historian read exceeds its byte limit"), {
            code: "byte-limit"
          });
      }
      return page;
    };
    const idAt = (ordinal) => readRawSessionMessageIdOrdinalsForRange2(sessionId, ordinal, ordinal).keys().next().value ?? null;
    const unregister = setBoundedRawMessageProvider2(sessionId, provider);
    try {
      const result = raw.withReadSnapshot(() => {
        const { snapshot, currentContextLimit, offset } = read;
        const result = !snapshot.rawRangeFingerprint ? { ok: true } : validateBoundarySnapshotFromSource(snapshot, {
          currentContextLimit,
          count: provider.getMessageCount,
          idAt,
          offset: () => offset,
          fingerprint: () => {
            const pieces = [];
            visitRawSessionMessages2(sessionId, snapshot.offset, snapshot.eligibleEndOrdinal - 1, (message) => {
              pieces.push(computeRawRangeFingerprint([message], snapshot.offset, snapshot.eligibleEndOrdinal));
              return true;
            }, { pageSize: READ_PAGE_ROWS });
            return pieces.join("|");
          }
        });
        if (!result.ok)
          return { kind: "validated-chunk", result };
        materializingChunk = true;
        const chunk = readSessionChunk2(sessionId, ...read.args);
        const line = (value) => ({
          ...value,
          commitHashes: value.commitHashes,
          unserved: isHostUnservedRow(value)
        });
        const wireChunk = {
          ...chunk,
          lines: chunk.lines.map(line),
          filteredNoiseLines: chunk.filteredNoiseLines?.map(line),
          inputDigests: chunk.inputDigests && [...chunk.inputDigests]
        };
        return { kind: "validated-chunk", chunk: wireChunk };
      });
      check();
      const payload = JSON.stringify(result);
      if (Buffer.byteLength(payload) > MAX_HISTORIAN_REPLY_BYTES)
        throw Object.assign(new Error("Historian reply exceeds its byte limit"), {
          code: "reply-size"
        });
      return { payload };
    } finally {
      unregister();
    }
  } finally {
    raw.close();
  }
}
export {
  readV2Historian
};
