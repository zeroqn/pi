import"./index-70z4rh9k.js";
import"./index-qkhcb8y0.js";
import {
  createV2RawMessageReader2,
  createV2RawMessageProvider2
} from "./index-rzx4k568.js";
import"./index-n0zjvs3h.js";
import"./index-wgycedrj.js";
import"./index-0h2mkab2.js";
import"./index-76n1gvtq.js";
import {
  V2StoreReader2
} from "./index-wh5pbna6.js";
import"./index-p27jecha.js";
import"./index-yztr7672.js";
import"./index-7qej9cc4.js";
import"./index-8sqebjzk.js";
import"./index-h940bz1d.js";
import"./index-xts8b178.js";
import"./index-t97z2f0z.js";
import"./index-jgjtxten.js";
import"./index-0ng3ezp0.js";
import"./index-ek1qkbq5.js";
import"./index-700aw035.js";
import"./index-smvqvra4.js";
import"./index-427jm5wb.js";
import"./index-76thw0eq.js";
import"./index-gmkfe4qf.js";
import {
  validateBoundarySnapshotFromSource
} from "./index-cc50r46q.js";
import {
  computeRawRangeFingerprint,
  setBoundedRawMessageProvider2,
  visitRawSessionMessages2,
  readRawSessionMessageIdOrdinalsForRange2,
  readSessionChunk2
} from "./index-bvh4s59h.js";
import"./index-6x556c2q.js";
import {
  isHostUnservedRow
} from "./index-by1bzjcd.js";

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
