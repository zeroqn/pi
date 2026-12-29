import {
  getHarness2
} from "./index-0h2mkab2.js";
import {
  log2,
  sessionLog2
} from "./index-cmjan4v7.js";
import {
  inRootAsyncContext2,
  getSqliteDatabasePath2,
  withSqliteBackgroundWriter2,
  withSqliteNonWaitingBackgroundWriter2,
  indexCoordinationInput2
} from "./index-4wr4v5zx.js";
import {
  runSessionWarmupWorker
} from "./index-2f35xa72.js";
import {
  scheduleAfterBootQuiet
} from "./index-4eaj0ndz.js";
import {
  TEXT_TAG_IDENTITY_MARKER
} from "./index-1vkx1s1w.js";
import {
  getUndoneIndexBoundary,
  indexedIdAt,
  getMessageIndexSourceIdentity,
  isMessageIndexSourceCurrent,
  getLastIndexedOrdinal,
  getDirtyIndexFloor,
  readIndexFloor,
  markMessageIndexDirty,
  getMessageIndexReconciliationStartOrdinal,
  isMessageIndexReconciledThrough,
  indexSingleMessage,
  indexMessagesAfterOrdinal,
  MessageIndexPageOutdated,
  MessageIndexDiverged
} from "./index-m589hkwa.js";
import {
  liveWritesOf2
} from "./index-rs04az6j.js";
import {
  getHighestIndexedOrdinal,
  indexedMessage,
  findKeptOrdinal,
  findDivergence,
  findKeptOnBranch,
  markMessagesUndone,
  removeUndoneRows,
  isSearchTextSwept,
  sweepSearchTexts
} from "./index-t4xf86b3.js";

// ../plugin/src/features/magic-context/message-index-async.ts
var indexCancellations = new Map;
var sessionEpochs = new Map;
var unrecordedUndos = new Map;
var unwrittenMessages = new Map;
function rememberUnwrittenMessage(sessionId, messageId, source) {
  const messages = unwrittenMessages.get(sessionId) ?? new Map;
  unwrittenMessages.set(sessionId, messages.set(messageId, source));
}
function getMessageIndexEpoch(sessionId) {
  return sessionEpochs.get(sessionId) ?? 0;
}
function isMessageIndexSearchable(sessionId) {
  return !unrecordedUndos.has(sessionId);
}
var workerMeasurements = new WeakMap;
function isDatabaseLockedError(error) {
  if (!error || typeof error !== "object")
    return false;
  const e = error;
  if (typeof e.code === "string") {
    if (e.code === "SQLITE_BUSY" || e.code === "SQLITE_LOCKED")
      return true;
  }
  if (typeof e.message === "string") {
    if (/database is locked/i.test(e.message))
      return true;
    if (/sqlite_(busy|locked)/i.test(e.message))
      return true;
  }
  return false;
}
var INCREMENTAL_DEBOUNCE_MS = 100;
var RECONCILIATION_BATCH_SIZE = 100;
var MAX_STALE_PAGE_ATTEMPTS = 3;
var MAX_STALL_REASONS_PER_SESSION = 8;
var MAX_LEAD_IN = 20;

class MagicContextMessageIndexHeapHolder {
  reconciledSessions = new Set;
  reconciledSnapshots = new Map;
  sources = new Map;
  stalledSessions = new Map;
  reconciliationScheduledSessions = new Set;
  reconciliationRerunRequests = new Map;
  repeatedRuns = new Set;
  runTimers = new Map;
  clearAndReindexScheduledSessions = new Map;
  endReadSessions = new Set;
  sessionLocks = new Map;
  incrementalTimers = new Map;
  pendingIncrementalKeys = new Map;
  completedIncrementalKeys = new Map;
  sweeps = new Map;
  activeReconcilerBuffers = new Map;
}
var heapHolder = new MagicContextMessageIndexHeapHolder;
var PREPARE_RETRY_MS = 60000;
var BUSY_RETRY_MS = 1000;
async function sourceReady(source, sessionId) {
  const prepare = source?.prepare;
  return typeof prepare === "function" ? prepare(sessionId) : true;
}
function defer(fn) {
  const immediate = globalThis.setImmediate;
  if (typeof immediate === "function") {
    inRootAsyncContext2(() => immediate(fn));
    return;
  }
  inRootAsyncContext2(() => setTimeout(fn, 0));
}
function yieldToEventLoop() {
  return new Promise((resolve) => defer(resolve));
}
function runWithSessionLock(sessionId, operation) {
  const previous = heapHolder.sessionLocks.get(sessionId) ?? Promise.resolve();
  const run = previous.catch(() => {
    return;
  }).then(async () => {
    await operation();
  });
  heapHolder.sessionLocks.set(sessionId, run);
  run.finally(() => {
    if (heapHolder.sessionLocks.get(sessionId) === run) {
      heapHolder.sessionLocks.delete(sessionId);
    }
  }).catch(() => {
    return;
  });
  return run;
}
function logIndexingError(sessionId, action, error) {
  if (isDatabaseLockedError(error)) {
    sessionLog2(sessionId, `message FTS async ${action} skipped (database busy; will retry on next reconciliation)`);
    return;
  }
  sessionLog2(sessionId, `message FTS async ${action} failed: ${error instanceof Error ? error.message : String(error)}`);
  log2(`[message-index-async] ${action} failed for ${sessionId}:`, error);
}
function logReconciliationStall(sessionId, reason) {
  const reasons = heapHolder.stalledSessions.get(sessionId) ?? new Set;
  if (reasons.has(reason) || reasons.size >= MAX_STALL_REASONS_PER_SESSION)
    return;
  reasons.add(reason);
  heapHolder.stalledSessions.set(sessionId, reasons);
  sessionLog2(sessionId, `message FTS reconciliation stalled: ${reason}; will retry`);
}
function hostHistory(sessionId, source, known) {
  const all = known?.all ?? (source.readPage || typeof source !== "function" ? null : source(sessionId));
  const revision = known ? known.revision : source.getRevision?.(sessionId);
  let counted = known?.count ?? all?.length;
  const count = () => counted ??= (revision !== undefined && source.getCountAfterRevision ? source.getCountAfterRevision(sessionId, -1, revision) : source.getCount?.(sessionId)) ?? 0;
  let lastRead;
  const messageAt = (ordinal) => {
    if (all)
      return all.find((message) => message.ordinal === ordinal);
    if (lastRead?.ordinal !== ordinal)
      lastRead = source.readPage?.(sessionId, ordinal - 1, 1, ordinal)[0];
    return lastRead;
  };
  const isHostMessageAt = (messageId, ordinal) => {
    if (source.orderOf && source.getCountAfterRevision && revision !== undefined) {
      const order = source.orderOf(sessionId, messageId);
      return order !== null && count() - source.getCountAfterRevision(sessionId, order, revision) === ordinal;
    }
    const id = source.readIds?.(sessionId, ordinal - 1, 1)?.[0] ?? messageAt(ordinal)?.id;
    return id ? id === messageId : undefined;
  };
  return {
    count,
    isHostMessageAt,
    read: (messageId, ordinal) => source.findPartsById ? source.findPartsById(sessionId, messageId) : messageAt(ordinal),
    readForStep() {
      let page = new Map;
      let size = 4;
      return (messageId, ordinal, through) => {
        if (source.findPartsById)
          return source.findPartsById(sessionId, messageId);
        if (!source.readPage)
          return messageAt(ordinal);
        if (!page.has(ordinal)) {
          const last = Math.min(through, ordinal + size - 1);
          const read = source.readPage(sessionId, ordinal - 1, last - ordinal + 1, last);
          page = new Map(read.map((message) => [message.ordinal, message]));
          size *= 2;
        }
        return page.get(ordinal);
      };
    }
  };
}
function findKeptByHost(db, sessionId, source, ready) {
  if (source.branchIds) {
    const ids = source.branchIds(sessionId);
    return ids && findKeptOnBranch(db, sessionId, ids);
  }
  if (!ready)
    return;
  const host = hostHistory(sessionId, source);
  return findKeptOrdinal(db, sessionId, host.count(), host.isHostMessageAt);
}
function readLeadIn(db, sessionId, source, message) {
  const distance = message.ordinal - getLastIndexedOrdinal(db, sessionId);
  if (distance < 1 || distance > MAX_LEAD_IN + 1 || typeof source !== "function")
    return;
  return source.readBefore?.(sessionId, message, distance) ?? undefined;
}
function storeUnwrittenPosition(db, sessionId, hostIsReadable = true) {
  const messages = unwrittenMessages.get(sessionId);
  if (!messages)
    return;
  const lastIndexed = getLastIndexedOrdinal(db, sessionId);
  const positions = [];
  const unknown = new Map;
  for (const [messageId, source] of messages) {
    const recorded = indexedMessage(db, sessionId, messageId)?.ordinal;
    if (recorded !== undefined)
      positions.push(recorded);
    else if (typeof source !== "function") {
      if (source.ordinal <= lastIndexed)
        positions.push(source.ordinal);
    } else if (!hostIsReadable)
      unknown.set(messageId, source);
    else
      try {
        const message = source(sessionId, messageId);
        if (message && message.ordinal <= lastIndexed && !isMessageIndexSourceCurrent(db, sessionId, message))
          positions.push(message.ordinal);
      } catch {
        unknown.set(messageId, source);
      }
  }
  if (positions.length > 0)
    withSqliteBackgroundWriter2(() => markMessageIndexDirty(db, sessionId, Math.min(...positions)));
  if (unknown.size > 0)
    unwrittenMessages.set(sessionId, unknown);
  else
    unwrittenMessages.delete(sessionId);
}
async function removeUndoneIndexRows(db, sessionId, worker, current) {
  let progress;
  let useWorker = Boolean(worker);
  let retryDelay = 25;
  while (current()) {
    let done;
    if (useWorker && worker) {
      const result = await worker.removeUndone({ sessionId, progress });
      if (result.kind === "cancelled")
        return;
      if (result.kind === "busy") {
        await new Promise((resolve) => setTimeout(resolve, retryDelay));
        retryDelay = Math.min(retryDelay * 2, 1000);
        continue;
      }
      if (result.kind !== "removed") {
        if (result.kind !== "unavailable")
          worker.logFallback(sessionId, result.kind === "deadline" ? "request-deadline" : `worker ${result.kind}`);
        useWorker = false;
        continue;
      }
      ({ done, progress } = result);
    } else {
      ({ done, progress } = withSqliteBackgroundWriter2(() => removeUndoneRows(db, sessionId, progress)));
      if (!done)
        await yieldToEventLoop();
    }
    retryDelay = 25;
    if (done) {
      if (progress?.removed)
        sessionLog2(sessionId, `message FTS undo kept the messages through ordinal ${progress.boundary} and removed ${progress.removed}`);
      return;
    }
  }
}
async function sweepSession(db, sessionId, source, epoch) {
  const worker = typeof source === "function" ? undefined : source.reconciliationWorker;
  const hostPath = typeof source === "function" ? undefined : source.storePath;
  const current = () => getMessageIndexEpoch(sessionId) === epoch && !worker?.disposed;
  let history;
  const nextPage = async (useWorker) => {
    if (useWorker && worker && hostPath) {
      const result = await worker.sweep({ hostPath, sessionId });
      return result.kind === "swept" ? result : { ...result, repaired: 0 };
    }
    try {
      let read;
      const assertCurrentView = () => {
        if (source.hasCurrentView?.() === false)
          throw new Error("the session's present history cannot be read");
      };
      const host = {
        readMessage: (...message) => {
          assertCurrentView();
          history ??= hostHistory(sessionId, source);
          read ??= history.readForStep();
          return read(...message);
        },
        readIds: (after, limit) => {
          assertCurrentView();
          return source.readIds?.(sessionId, after, limit) ?? [];
        }
      };
      return withSqliteBackgroundWriter2(() => sweepSearchTexts(db, sessionId, host));
    } catch (error) {
      if (isDatabaseLockedError(error))
        return { kind: "busy", repaired: 0 };
      throw error;
    }
  };
  let useWorker = Boolean(worker && hostPath);
  let retryDelay = 25;
  let repaired = 0;
  let done = false;
  const release = useWorker ? worker?.hold() : undefined;
  try {
    if (!useWorker && !await sourceReady(source, sessionId))
      return;
    while (current() && !done) {
      await yieldToEventLoop();
      let result;
      await runWithSessionLock(sessionId, async () => {
        if (current())
          result = await nextPage(useWorker);
      });
      if (!result)
        return;
      repaired += result.repaired;
      if ("state" in result) {
        if (result.state === "waiting")
          return;
        if (result.state === "diverged") {
          requestReconciliation(db, sessionId);
          return;
        }
        done = result.state === "done";
        retryDelay = 25;
      } else if (result.kind === "busy") {
        await new Promise((resolve) => setTimeout(resolve, retryDelay));
        retryDelay = Math.min(retryDelay * 2, 1000);
      } else if (result.kind === "cancelled")
        return;
      else
        useWorker = false;
    }
    if (repaired > 0)
      sessionLog2(sessionId, `message FTS replaced ${repaired} outdated search texts`);
  } finally {
    if (heapHolder.sweeps.get(sessionId) === epoch) {
      if (done)
        heapHolder.sweeps.set(sessionId, "done");
      else
        heapHolder.sweeps.delete(sessionId);
    }
    await release?.();
  }
}
function startSweep(db, sessionId, source, epoch) {
  const known = heapHolder.sweeps.get(sessionId);
  if (known === "done" || known === epoch)
    return;
  const swept = isSearchTextSwept(db, sessionId);
  heapHolder.sweeps.set(sessionId, swept ? "done" : epoch);
  if (!swept)
    sweepSession(db, sessionId, source, epoch).catch((error) => logIndexingError(sessionId, "comparison of stored texts", error));
}
async function readEndAgain(db, sessionId, source, host) {
  const ordinal = getLastIndexedOrdinal(db, sessionId);
  const id = indexedIdAt(db, sessionId, ordinal);
  if (!id || ordinal > host.count() || source.hasCurrentView?.() === false)
    return;
  const message = host.read(id, ordinal);
  if (message?.id !== id)
    return;
  const current = { ...message, ordinal };
  if (!isMessageIndexSourceCurrent(db, sessionId, current))
    await indexSingleMessageOffThread(db, sessionId, current);
}
async function reconcileSessionIndex(db, sessionId, readMessages, epoch) {
  const worker = typeof readMessages === "function" ? undefined : readMessages.reconciliationWorker;
  const hostPath = typeof readMessages === "function" ? undefined : readMessages.storePath;
  if (worker?.disposed)
    return "done";
  if (!await sourceReady(readMessages, sessionId)) {
    logReconciliationStall(sessionId, "raw message reader is not ready");
    return "unready";
  }
  let complete = false;
  let outcome = "done";
  await runWithSessionLock(sessionId, async () => {
    const current = () => getMessageIndexEpoch(sessionId) === epoch && !worker?.disposed;
    if (!current())
      return;
    if (!readMessages.getRevision && heapHolder.reconciledSessions.has(sessionId))
      return;
    outcome = "early";
    worker?.begin();
    let fallbackSnapshot = null;
    try {
      const fullReader = typeof readMessages === "function" ? readMessages : null;
      const revision = readMessages.getRevision?.(sessionId);
      const snapshot = heapHolder.reconciledSnapshots.get(sessionId);
      const previous = snapshot && (!readMessages.orderOf || snapshot.lastId !== undefined && readMessages.orderOf(sessionId, snapshot.lastId) !== null) ? snapshot : undefined;
      const finalWatermark = previous && revision === previous.revision ? previous.count : revision !== undefined && readMessages.getCountAfterRevision ? previous && revision > previous.revision ? previous.count + readMessages.getCountAfterRevision(sessionId, previous.revision, revision) : readMessages.getCountAfterRevision(sessionId, -1, revision) : readMessages.getCount ? readMessages.getCount(sessionId) : (fallbackSnapshot = fullReader?.(sessionId) ?? []).length;
      const host = hostHistory(sessionId, readMessages, {
        count: finalWatermark,
        revision,
        all: fallbackSnapshot
      });
      const recordDivergence = (search, view = host) => {
        if (readMessages.hasCurrentView?.() === false)
          return false;
        const kept = search(view);
        if (kept === undefined || search(hostHistory(sessionId, readMessages)) !== kept)
          return false;
        withSqliteBackgroundWriter2(() => markMessagesUndone(db, sessionId, kept));
        return true;
      };
      const atEnd = (view) => findDivergence(db, sessionId, view.count(), view.isHostMessageAt);
      const compareAgain = (search) => recordDivergence(search, hostHistory(sessionId, readMessages));
      const compareBefore = (ordinal) => compareAgain((view) => findKeptOrdinal(db, sessionId, Math.min(view.count(), ordinal - 1), view.isHostMessageAt));
      if (!previous || revision !== previous.revision)
        recordDivergence(atEnd);
      storeUnwrittenPosition(db, sessionId);
      let cursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
      let after = cursor === previous?.count ? previous.after : undefined;
      let useWorker = Boolean(worker && hostPath);
      let retryDelay = 25;
      let staleAttempts = 0;
      let outdatedPages = 0;
      for (;; ) {
        if (!current())
          return;
        if (getUndoneIndexBoundary(db, sessionId) !== null) {
          await removeUndoneIndexRows(db, sessionId, worker, current);
          if (!current())
            return;
          cursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
          after = undefined;
          staleAttempts = 0;
        }
        if (!heapHolder.endReadSessions.has(sessionId)) {
          await readEndAgain(db, sessionId, readMessages, host);
          if (!current())
            return;
          heapHolder.endReadSessions.add(sessionId);
          cursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
        }
        if (cursor >= finalWatermark)
          break;
        if (useWorker && worker && hostPath && staleAttempts < MAX_STALE_PAGE_ATTEMPTS) {
          const result = await worker.page({
            hostPath,
            sessionId,
            cursor,
            watermark: finalWatermark,
            after,
            previousId: indexedIdAt(db, sessionId, cursor)
          });
          if (!current() || result.kind === "cancelled")
            return;
          if (result.kind === "committed") {
            cursor = result.cursor;
            after = result.after;
            retryDelay = 25;
            staleAttempts = 0;
            continue;
          }
          if (result.kind === "diverged") {
            if (!compareBefore(result.ordinal))
              break;
            continue;
          }
          if (result.kind === "busy" || result.kind === "stale") {
            if (result.kind === "stale" && compareAgain(atEnd))
              continue;
            logReconciliationStall(sessionId, result.kind === "busy" ? "database busy" : "source changed");
            const lastCursor = cursor;
            cursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
            after = undefined;
            if (cursor !== lastCursor)
              staleAttempts = 0;
            if (cursor >= finalWatermark)
              break;
            if (result.kind === "busy" || ++staleAttempts < MAX_STALE_PAGE_ATTEMPTS) {
              await new Promise((resolve) => setTimeout(resolve, retryDelay));
              if (!current())
                return;
              retryDelay = Math.min(retryDelay * 2, 1000);
              const retryCursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
              if (retryCursor !== cursor)
                staleAttempts = 0;
              cursor = retryCursor;
              continue;
            }
            worker.logFallback(sessionId, "source changed");
          }
          if (result.kind === "gap")
            break;
          if (result.kind === "unavailable" || result.kind === "deadline" || result.kind === "error" || result.kind === "cooldown")
            useWorker = false;
          if (result.kind === "cooldown")
            worker.logFallback(sessionId, "worker cooldown");
          if (result.kind === "deadline" || result.kind === "error") {
            worker.logFallback(sessionId, result.kind === "deadline" ? "request-deadline" : "worker error");
            cursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
            after = undefined;
            if (cursor >= finalWatermark)
              break;
          }
          if (result.kind === "fallback")
            worker.logFallback(sessionId, result.reason);
        }
        const pageEnd = Math.min(finalWatermark, cursor + RECONCILIATION_BATCH_SIZE);
        const floor = readIndexFloor(db, sessionId);
        const messages = readMessages.readPage ? readMessages.readPage(sessionId, cursor, RECONCILIATION_BATCH_SIZE, finalWatermark, after) : (fallbackSnapshot ?? []).filter((message) => message.ordinal > cursor && message.ordinal <= pageEnd);
        const first = messages[0];
        const previousId = first && cursor > 0 && first.ordinal === cursor + 1 ? readMessages.readBefore?.(sessionId, first, 1)?.previousId : undefined;
        const retainedMessages = fallbackSnapshot ?? messages;
        heapHolder.activeReconcilerBuffers.set(sessionId, retainedMessages);
        if (!current())
          return;
        try {
          withSqliteBackgroundWriter2(() => indexMessagesAfterOrdinal(db, sessionId, messages, cursor, pageEnd, floor, previousId ? { ordinal: cursor, id: previousId } : undefined));
        } catch (error) {
          if (error instanceof MessageIndexDiverged) {
            if (!compareBefore(error.ordinal))
              break;
            continue;
          }
          if (error instanceof MessageIndexPageOutdated && ++outdatedPages < MAX_STALE_PAGE_ATTEMPTS) {
            cursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
            after = undefined;
            await yieldToEventLoop();
            continue;
          }
          if (!worker || !isDatabaseLockedError(error))
            throw error;
          logReconciliationStall(sessionId, "database busy");
          heapHolder.activeReconcilerBuffers.delete(sessionId);
          await new Promise((resolve) => setTimeout(resolve, retryDelay));
          if (!current())
            return;
          const retryCursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
          if (retryCursor !== cursor)
            staleAttempts = 0;
          cursor = retryCursor;
          after = undefined;
          retryDelay = Math.min(retryDelay * 2, 1000);
          continue;
        } finally {
          if (worker)
            heapHolder.activeReconcilerBuffers.delete(sessionId);
        }
        const nextCursor = getMessageIndexReconciliationStartOrdinal(db, sessionId);
        if (nextCursor <= cursor) {
          if (getUndoneIndexBoundary(db, sessionId) === null)
            break;
          await yieldToEventLoop();
          continue;
        }
        retryDelay = 25;
        staleAttempts = 0;
        cursor = nextCursor;
        const last = messages.at(-1);
        after = last?.ordinal === cursor && typeof last.createdAt === "number" ? { timeCreated: last.createdAt, id: last.id } : undefined;
        if (cursor < finalWatermark) {
          await yieldToEventLoop();
        }
      }
      if (!current())
        return;
      if (isMessageIndexReconciledThrough(db, sessionId, finalWatermark)) {
        outcome = "done";
        heapHolder.reconciledSessions.add(sessionId);
        complete = finalWatermark > 0 && finalWatermark >= getHighestIndexedOrdinal(db, sessionId);
        if (revision !== undefined) {
          if (!useWorker && !after && finalWatermark > 0 && readMessages.readPage) {
            const last = readMessages.readPage(sessionId, finalWatermark - 1, 1, finalWatermark).at(-1);
            if (last?.ordinal === finalWatermark && typeof last.createdAt === "number")
              after = { timeCreated: last.createdAt, id: last.id };
          }
          heapHolder.reconciledSnapshots.set(sessionId, {
            revision,
            count: finalWatermark,
            after,
            lastId: indexedIdAt(db, sessionId, finalWatermark)
          });
        }
      } else {
        logReconciliationStall(sessionId, `gap after ordinal ${cursor} (store count ${finalWatermark})`);
      }
    } finally {
      heapHolder.activeReconcilerBuffers.delete(sessionId);
      await worker?.retire();
    }
  });
  if (complete && getMessageIndexEpoch(sessionId) === epoch)
    startSweep(db, sessionId, readMessages, epoch);
  return outcome;
}
function clearRunTimer(sessionId) {
  clearTimeout(heapHolder.runTimers.get(sessionId));
  heapHolder.runTimers.delete(sessionId);
}
async function runReconciliation(db, sessionId, source, epoch, settleFirst) {
  const isObsolete = () => getMessageIndexEpoch(sessionId) !== epoch;
  if (isObsolete())
    return;
  clearRunTimer(sessionId);
  const before = heapHolder.reconciledSnapshots.get(sessionId);
  let outcome;
  try {
    const settled = !settleFirst || await settleFirst();
    if (isObsolete())
      return;
    outcome = settled ? await reconcileSessionIndex(db, sessionId, source, epoch) : "unready";
    const snapshot = heapHolder.reconciledSnapshots.get(sessionId);
    if (outcome === "done" && snapshot !== undefined && snapshot !== before && !isObsolete() && source.getRevision !== undefined && source.getRevision(sessionId) !== snapshot.revision)
      heapHolder.reconciliationRerunRequests.set(sessionId, source);
  } catch (error) {
    if (isObsolete())
      return;
    if (settleFirst)
      logIndexingError(sessionId, "clear and reindex", error);
    else
      logReconciliationStall(sessionId, error instanceof Error ? error.message : String(error));
    outcome = isDatabaseLockedError(error) ? "busy" : "early";
  }
  if (isObsolete())
    return;
  heapHolder.reconciliationScheduledSessions.delete(sessionId);
  const isRepeated = heapHolder.repeatedRuns.delete(sessionId);
  if (outcome === "done" || outcome === "early") {
    const follows = heapHolder.reconciliationRerunRequests.has(sessionId);
    if (outcome === "early" && !isRepeated)
      heapHolder.repeatedRuns.add(sessionId);
    replayDroppedReconciliation(db, sessionId);
    if (follows || outcome === "done" || isRepeated)
      return;
  } else
    heapHolder.reconciliationRerunRequests.delete(sessionId);
  const timer = inRootAsyncContext2(() => setTimeout(() => {
    heapHolder.runTimers.delete(sessionId);
    const newest = heapHolder.sources.get(sessionId) ?? source;
    scheduleReconciliation(db, sessionId, newest);
  }, outcome === "unready" ? PREPARE_RETRY_MS : BUSY_RETRY_MS));
  timer.unref?.();
  clearRunTimer(sessionId);
  heapHolder.runTimers.set(sessionId, timer);
}
function scheduleReconciliation(db, sessionId, readMessages) {
  if (typeof readMessages !== "function" && readMessages.reconciliationWorker?.disposed)
    return;
  heapHolder.sources.set(sessionId, readMessages);
  if (unrecordedUndos.has(sessionId)) {
    if (!heapHolder.clearAndReindexScheduledSessions.has(sessionId))
      startUndo(db, sessionId, readMessages);
    return;
  }
  const epoch = getMessageIndexEpoch(sessionId);
  if (!readMessages.getRevision && heapHolder.reconciledSessions.has(sessionId))
    return;
  if (heapHolder.reconciliationScheduledSessions.has(sessionId)) {
    heapHolder.reconciliationRerunRequests.set(sessionId, readMessages);
    return;
  }
  heapHolder.reconciliationScheduledSessions.add(sessionId);
  scheduleAfterBootQuiet(() => defer(() => void runReconciliation(db, sessionId, readMessages, epoch)));
}
function replayDroppedReconciliation(db, sessionId) {
  const source = heapHolder.reconciliationRerunRequests.get(sessionId);
  if (!source)
    return;
  heapHolder.reconciliationRerunRequests.delete(sessionId);
  scheduleReconciliation(db, sessionId, source);
}
function requestReconciliation(db, sessionId) {
  heapHolder.reconciledSessions.delete(sessionId);
  const source = heapHolder.sources.get(sessionId);
  if (source)
    scheduleReconciliation(db, sessionId, source);
}
function scheduleIncrementalIndex(db, sessionId, messageId, messageSource) {
  const schedulingKey = `${sessionId}\x00${messageId}`;
  const epoch = sessionEpochs.get(sessionId) ?? 0;
  const running = heapHolder.pendingIncrementalKeys.get(schedulingKey);
  if (running) {
    running.source = messageSource;
    running.again = true;
    return;
  }
  clearTimeout(heapHolder.incrementalTimers.get(schedulingKey)?.timer);
  const timer = inRootAsyncContext2(() => setTimeout(() => {
    heapHolder.incrementalTimers.delete(schedulingKey);
    const write = {
      source: messageSource
    };
    heapHolder.pendingIncrementalKeys.set(schedulingKey, write);
    const indexMessage = async () => {
      if ((sessionEpochs.get(sessionId) ?? 0) !== epoch || !heapHolder.pendingIncrementalKeys.has(schedulingKey))
        return;
      unwrittenMessages.get(sessionId)?.delete(messageId);
      const message = typeof messageSource === "function" ? messageSource(sessionId, messageId) : messageSource;
      if (!message) {
        requestReconciliation(db, sessionId);
        return;
      }
      const revision = getMessageIndexSourceIdentity(message);
      if (heapHolder.completedIncrementalKeys.get(schedulingKey) === revision)
        return;
      const currentWatermark = getLastIndexedOrdinal(db, sessionId);
      if (message.ordinal <= currentWatermark && isMessageIndexSourceCurrent(db, sessionId, message)) {
        heapHolder.completedIncrementalKeys.set(schedulingKey, revision);
        return;
      }
      const leadIn = readLeadIn(db, sessionId, messageSource, message);
      const wasReconciled = heapHolder.reconciledSessions.delete(sessionId);
      storeUnwrittenPosition(db, sessionId);
      await indexSingleMessageOffThread(db, sessionId, message, leadIn);
      if ((sessionEpochs.get(sessionId) ?? 0) !== epoch || !heapHolder.pendingIncrementalKeys.has(schedulingKey))
        return;
      if (!isMessageIndexSourceCurrent(db, sessionId, message)) {
        requestReconciliation(db, sessionId);
        return;
      }
      const finalWatermark = getLastIndexedOrdinal(db, sessionId);
      if (wasReconciled && isMessageIndexReconciledThrough(db, sessionId, finalWatermark)) {
        heapHolder.reconciledSessions.add(sessionId);
      }
      heapHolder.completedIncrementalKeys.set(schedulingKey, revision);
    };
    sourceReady(messageSource, sessionId).then(async (ready) => {
      if ((sessionEpochs.get(sessionId) ?? 0) !== epoch)
        return;
      if (ready)
        return settleUndo(db, sessionId, heapHolder.sources.get(sessionId), epoch, indexMessage);
      rememberUnwrittenMessage(sessionId, messageId, write.source);
      setTimeout(() => {
        if (getMessageIndexEpoch(sessionId) === epoch)
          scheduleIncrementalIndex(db, sessionId, messageId, write.source);
      }, PREPARE_RETRY_MS).unref?.();
      return runWithSessionLock(sessionId, () => {
        try {
          storeUnwrittenPosition(db, sessionId, false);
          if (getDirtyIndexFloor(db, sessionId) !== null)
            heapHolder.reconciledSessions.delete(sessionId);
        } catch (error) {
          logIndexingError(sessionId, "record of an unwritten message", error);
        }
      });
    }).catch((error) => {
      if ((sessionEpochs.get(sessionId) ?? 0) !== epoch)
        return;
      heapHolder.reconciledSessions.delete(sessionId);
      rememberUnwrittenMessage(sessionId, messageId, write.source);
      logIndexingError(sessionId, `incremental index for ${messageId}`, error);
      if (isDatabaseLockedError(error))
        setTimeout(() => {
          if (getMessageIndexEpoch(sessionId) === epoch)
            scheduleIncrementalIndex(db, sessionId, messageId, write.source);
        }, BUSY_RETRY_MS).unref();
      else
        requestReconciliation(db, sessionId);
    }).finally(() => {
      if ((sessionEpochs.get(sessionId) ?? 0) !== epoch)
        return;
      heapHolder.pendingIncrementalKeys.delete(schedulingKey);
      if (write.again)
        scheduleIncrementalIndex(db, sessionId, messageId, write.source);
    });
  }, INCREMENTAL_DEBOUNCE_MS));
  heapHolder.incrementalTimers.set(schedulingKey, { timer, source: messageSource });
}
async function indexSingleMessageOffThread(db, sessionId, message, leadIn) {
  const path = getSqliteDatabasePath2(db);
  if (!path) {
    let inserted = false;
    for (const write of liveWritesOf2(message, leadIn))
      inserted = withSqliteBackgroundWriter2(() => indexSingleMessage(db, sessionId, write.message, undefined, undefined, undefined, write.previousId));
    return inserted;
  }
  const cancellation = new Int32Array(new SharedArrayBuffer(4));
  const active = indexCancellations.get(sessionId) ?? new Set;
  active.add(cancellation);
  indexCancellations.set(sessionId, active);
  const result = await runSessionWarmupWorker({
    path,
    sessionId,
    indexMessage: message,
    indexLeadIn: leadIn,
    harness: getHarness2(),
    indexCancellation: cancellation.buffer,
    ...indexCoordinationInput2()
  }, {}).finally(() => {
    active.delete(cancellation);
    if (active.size === 0)
      indexCancellations.delete(sessionId);
  });
  if (!("inserted" in result))
    throw new Error("failure" in result ? result.detail : "unexpected indexing worker reply");
  if (result.measurements) {
    const sessions = workerMeasurements.get(db) ?? new Map;
    sessions.set(sessionId, result.measurements);
    workerMeasurements.set(db, sessions);
    if (result.measurements.skipped)
      log2(`[magic-context] incremental FTS skipped oversized source ${message.id} (${result.measurements.sourceBytes} bytes); identity and progress persisted`);
  }
  return result.inserted;
}
async function settleUndo(db, sessionId, source, epoch, write) {
  const ready = !unrecordedUndos.get(sessionId)?.ask || await sourceReady(source, sessionId);
  const worker = typeof source === "function" ? undefined : source?.reconciliationWorker;
  const current = () => getMessageIndexEpoch(sessionId) === epoch && !worker?.disposed;
  await runWithSessionLock(sessionId, async () => {
    if (getMessageIndexEpoch(sessionId) !== epoch)
      return;
    const undo = unrecordedUndos.get(sessionId);
    if (undo?.ask) {
      const kept = source && findKeptByHost(db, sessionId, source, ready);
      if (kept !== undefined) {
        undo.kept = kept;
        undo.ask = false;
        heapHolder.endReadSessions.delete(sessionId);
      }
    }
    if (undo && !undo.ask) {
      const { kept = 0 } = undo;
      withSqliteBackgroundWriter2(() => markMessagesUndone(db, sessionId, kept));
      unrecordedUndos.delete(sessionId);
    }
    if (getUndoneIndexBoundary(db, sessionId) !== null) {
      worker?.begin();
      try {
        await removeUndoneIndexRows(db, sessionId, worker, current);
      } finally {
        await worker?.retire();
      }
    }
    if (getMessageIndexEpoch(sessionId) === epoch)
      await write?.();
  });
  return !unrecordedUndos.has(sessionId);
}
function scheduleClearAndReindex(db, sessionId, readMessages, removedMessageId) {
  const worker = typeof readMessages === "function" ? undefined : readMessages.reconciliationWorker;
  if (worker?.disposed)
    return;
  const undo = unrecordedUndos.get(sessionId) ?? { ask: false };
  let removed;
  try {
    if (removedMessageId !== undefined)
      removed = indexedMessage(db, sessionId, removedMessageId)?.ordinal;
  } catch (error) {
    logIndexingError(sessionId, "position of a removed message", error);
  }
  if (removed === undefined)
    undo.ask = true;
  else
    undo.kept = Math.min(undo.kept ?? removed - 1, removed - 1);
  unrecordedUndos.set(sessionId, undo);
  startUndo(db, sessionId, readMessages);
}
function startUndo(db, sessionId, readMessages) {
  if (typeof readMessages !== "function")
    readMessages.reconciliationWorker?.cancel(sessionId);
  heapHolder.sources.set(sessionId, readMessages);
  invalidateIncrementalWork(sessionId);
  const epoch = getMessageIndexEpoch(sessionId);
  heapHolder.reconciledSessions.delete(sessionId);
  heapHolder.reconciledSnapshots.delete(sessionId);
  heapHolder.reconciliationScheduledSessions.add(sessionId);
  const undo = unrecordedUndos.get(sessionId);
  if (undo && !undo.ask && undo.kept !== undefined) {
    const { kept } = undo;
    try {
      withSqliteNonWaitingBackgroundWriter2(() => markMessagesUndone(db, sessionId, kept));
      unrecordedUndos.delete(sessionId);
    } catch (error) {
      logIndexingError(sessionId, "undo record", error);
    }
  }
  const existing = heapHolder.clearAndReindexScheduledSessions.get(sessionId);
  const pending = existing ?? { source: readMessages };
  pending.source = readMessages;
  heapHolder.repeatedRuns.delete(sessionId);
  clearRunTimer(sessionId);
  if (!existing)
    heapHolder.clearAndReindexScheduledSessions.set(sessionId, pending);
  const settle = () => {
    const isWaiting = heapHolder.clearAndReindexScheduledSessions.get(sessionId) === pending;
    if (getMessageIndexEpoch(sessionId) !== epoch || !isWaiting)
      return;
    settleUndo(db, sessionId, pending.source, epoch).catch((error) => {
      if (getMessageIndexEpoch(sessionId) !== epoch)
        return;
      logIndexingError(sessionId, "undo record", error);
      if (isDatabaseLockedError(error))
        inRootAsyncContext2(() => setTimeout(settle, BUSY_RETRY_MS)).unref?.();
    });
  };
  defer(settle);
  if (existing)
    return;
  scheduleAfterBootQuiet(() => {
    defer(() => {
      if (heapHolder.clearAndReindexScheduledSessions.get(sessionId) !== pending)
        return;
      heapHolder.clearAndReindexScheduledSessions.delete(sessionId);
      const { source } = pending;
      const startEpoch = getMessageIndexEpoch(sessionId);
      runReconciliation(db, sessionId, source, startEpoch, () => settleUndo(db, sessionId, source, startEpoch));
    });
  });
}
function clearSessionTracking(sessionId) {
  invalidateIncrementalWork(sessionId);
  heapHolder.clearAndReindexScheduledSessions.delete(sessionId);
  heapHolder.reconciledSessions.delete(sessionId);
  heapHolder.reconciledSnapshots.delete(sessionId);
  heapHolder.endReadSessions.delete(sessionId);
  heapHolder.sources.delete(sessionId);
  heapHolder.sweeps.delete(sessionId);
  heapHolder.stalledSessions.delete(sessionId);
  heapHolder.reconciliationScheduledSessions.delete(sessionId);
  heapHolder.reconciliationRerunRequests.delete(sessionId);
  heapHolder.repeatedRuns.delete(sessionId);
  clearRunTimer(sessionId);
  heapHolder.sessionLocks.delete(sessionId);
  heapHolder.activeReconcilerBuffers.delete(sessionId);
}
function invalidateIncrementalWork(sessionId) {
  sessionEpochs.set(sessionId, (sessionEpochs.get(sessionId) ?? 0) + 1);
  for (const cancellation of indexCancellations.get(sessionId) ?? [])
    Atomics.store(cancellation, 0, 1);
  const prefix = `${sessionId}\x00`;
  for (const [key, { timer, source }] of heapHolder.incrementalTimers) {
    if (key.startsWith(prefix)) {
      clearTimeout(timer);
      heapHolder.incrementalTimers.delete(key);
      rememberUnwrittenMessage(sessionId, key.slice(prefix.length), source);
    }
  }
  for (const [key, { source }] of heapHolder.pendingIncrementalKeys) {
    if (key.startsWith(prefix)) {
      heapHolder.pendingIncrementalKeys.delete(key);
      rememberUnwrittenMessage(sessionId, key.slice(prefix.length), source);
    }
  }
  for (const key of heapHolder.completedIncrementalKeys.keys()) {
    if (key.startsWith(prefix))
      heapHolder.completedIncrementalKeys.delete(key);
  }
}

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

export { getMessageIndexEpoch, isMessageIndexSearchable, scheduleReconciliation, scheduleIncrementalIndex, scheduleClearAndReindex, clearSessionTracking, MESSAGE_FTS_SESSION_FILTER_SQL, withMessageFtsSessionFilter, liveTailRangeTouchesUnresolvedCoverage, messageTextVisibleInRequestSql, rangeHasHiddenMessages };
