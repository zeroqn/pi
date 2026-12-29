import"./index-4wr4v5zx.js";
import {
  exitOnWorkerClose
} from "./index-q04axt2a.js";
import {
  serveWorkerJobs
} from "./index-nypgv96r.js";

// ../plugin/src/hooks/magic-context/raw-ordinal-warmup-worker.ts
serveWorkerJobs(async (input, port) => {
  port.postMessage({ kind: "accepted" });
  const openConnections = new Set;
  const { closePort } = exitOnWorkerClose(port, () => {
    for (const connection of openConnections) {
      try {
        connection.close();
      } catch {}
    }
  });
  await main();
  async function main() {
    if (input.v2ArchiveReader) {
      const { serveV2ArchiveReads } = await import("./v2-archive-reader-rg1agy9n.js");
      await serveV2ArchiveReads(port, openConnections);
      return;
    }
    const [
      { Database, registerSqliteDiagnosticSink },
      { readRawSessionMessageIdsAtOrdinalsFromDb, scanRawSessionSummaryRows },
      { getHarness, setHarness },
      { log }
    ] = await Promise.all([
      import("./sqlite-x5m88wp0.js"),
      import("./read-session-raw-3f0yn7t5.js"),
      import("./harness-9872e0ym.js"),
      import("./logger-2k1qena8.js")
    ]);
    setHarness(input.harness ?? "opencode");
    registerSqliteDiagnosticSink(log, getHarness);
    let db;
    let reply;
    try {
      if (input.openCancellation && Atomics.load(new Int32Array(input.openCancellation), 0) !== 0) {
        throw new Error("warm-up owner closed before database open");
      }
      if (input.v2HistorianRead) {
        const { readV2Historian } = await import("./raw-historian-worker-read-ktbjjzds.js");
        const result = readV2Historian(input.path, input.sessionId, input.v2HistorianRead, input.openCancellation ? new Int32Array(input.openCancellation) : undefined);
        port.postMessage({
          kind: "v2-historian",
          ...result
        });
        closePort();
        return;
      }
      db = input.indexMessage || input.ftsRowidBackfill ? new Database(input.path) : new Database(input.path, { readonly: true });
      openConnections.add(db);
      db.exec("PRAGMA busy_timeout = 250");
      if (input.historianStart) {
        const { readHistorianStartInputs } = await import("./historian-start-inputs-zqdad3ra.js");
        if (input.historianStart.tokenEstimator !== undefined) {
          const { getTokenEstimatorFingerprint, preloadTokenizer } = await import("./read-session-formatting-0gcwkc0v.js");
          await preloadTokenizer();
          if (getTokenEstimatorFingerprint() !== input.historianStart.tokenEstimator)
            throw new Error("Historian worker token estimator differs from the host");
        }
        reply = {
          kind: "historian",
          inputs: readHistorianStartInputs(db, input.sessionId, input.historianStart)
        };
      } else if (input.ftsRowidBackfill) {
        const { runMessageFtsRowidMapBackfill } = await import("./message-fts-rowid-map-76nc5pnj.js");
        const { applyCheckpointFullfsyncPragma } = await import("./sqlite-context-pragmas-dw3mestt.js");
        db.exec("PRAGMA busy_timeout = 0");
        applyCheckpointFullfsyncPragma(db, false, input.platform ?? process.platform);
        const checkpointFullfsync = db.prepare("PRAGMA checkpoint_fullfsync").get().checkpoint_fullfsync;
        await runMessageFtsRowidMapBackfill(db);
        reply = { kind: "fts-rowid-backfill", checkpointFullfsync };
      } else if (input.searchArchive) {
        const { renderSearchArchive } = await import("./search-archive-dgqr0ypf.js");
        const { readRawSessionMessageIdOrdinalsForRangeFromDb } = await import("./read-session-raw-3f0yn7t5.js");
        const archive = input.searchArchive;
        let raw;
        try {
          reply = {
            kind: "search-archive",
            text: renderSearchArchive(db, input.sessionId, archive.start, archive.end, archive.tokenBudget, archive.archiveOnly, () => {
              if (!archive.rawPath)
                return new Map(archive.rawIds);
              raw = new Database(archive.rawPath, { readonly: true });
              openConnections.add(raw);
              raw.exec("PRAGMA busy_timeout = 250");
              return readRawSessionMessageIdOrdinalsForRangeFromDb(raw, input.sessionId, archive.start, archive.end);
            }, archive.liveTailAfter, archive.closed)
          };
        } finally {
          if (raw)
            openConnections.delete(raw);
          raw?.close();
        }
      } else if (input.exactOrdinalIds) {
        reply = {
          kind: "exact-ordinal-ids",
          ids: readRawSessionMessageIdsAtOrdinalsFromDb(db, input.sessionId, input.exactOrdinalIds)
        };
      } else if (input.indexMessage) {
        const { setHarness } = await import("./harness-9872e0ym.js");
        setHarness(input.harness ?? "opencode");
        const [{ indexMessageInShortChunks, liveWritesOf }, { applyContextJournalMode }] = await Promise.all([
          import("./message-index-bounded-pbda44a3.js"),
          import("./storage-db-hjtzaksv.js")
        ]);
        applyContextJournalMode(db, input.path);
        const writer = db;
        const cancellation = input.indexCancellation ? new Int32Array(input.indexCancellation) : undefined;
        let result;
        for (const write of liveWritesOf(input.indexMessage, input.indexLeadIn))
          result = await indexMessageInShortChunks(writer, input.sessionId, write.message, input, () => !cancellation || Atomics.load(cancellation, 0) === 0, write.previousId);
        if (!result)
          throw new Error("no message to index");
        reply = {
          kind: "indexed",
          inserted: result.inserted,
          measurements: result.measurements
        };
      } else if (input.tagRatio !== undefined) {
        const { scanTagOwnerSummary, scanTagOwnerDelta } = await import("./storage-tags-3hbzv9kg.js");
        const delta = input.tagState ? scanTagOwnerDelta(db, input.sessionId, input.tagState) : null;
        if (delta)
          reply = { kind: "tag-delta", delta };
        else
          reply = {
            kind: "tag-summary",
            summary: scanTagOwnerSummary(db, input.sessionId, input.tagRatio, input.tagRatios)
          };
      } else {
        const scan = scanRawSessionSummaryRows(db, input.sessionId, input.previous);
        reply = { kind: "scan", scan };
      }
    } catch (error) {
      const sqliteError = error;
      reply = {
        kind: "error",
        error: error instanceof Error ? error.stack ?? error.message : String(error),
        code: typeof sqliteError?.code === "string" ? sqliteError.code : undefined,
        errcode: typeof sqliteError?.errcode === "number" ? sqliteError.errcode : undefined
      };
    } finally {
      if (db)
        openConnections.delete(db);
      db?.close();
    }
    port.postMessage(reply);
    closePort();
  }
});
