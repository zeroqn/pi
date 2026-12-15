// ../plugin/src/hooks/magic-context/embed-session-state.ts
var embedPauseBySession = new Set;
var embedRunStateBySession = new Map;
var activeEmbeddingSessions = new Map;
var autoEmbedAttemptedBySession = new Set;
var autoEmbedIdentityBySession = new Map;
var autoEmbedRetryAfterBySession = new Map;
function invalidateAutoEmbedSession(sessionId) {
  autoEmbedAttemptedBySession.delete(sessionId);
  autoEmbedIdentityBySession.delete(sessionId);
  autoEmbedRetryAfterBySession.delete(sessionId);
}
function getEmbedDrainUiStatus(sessionId, progress) {
  if (embedPauseBySession.has(sessionId)) {
    return { status: "paused" };
  }
  const activeRun = embedRunStateBySession.get(sessionId);
  if (activeRun && !activeRun.signal.aborted || progress?.kind === "embed" && progress.phase === "recomp") {
    return { status: "running" };
  }
  if (progress?.kind === "embed" && (progress.phase === "failed" || progress.phase === "skipped") && progress.message) {
    if (/provider/i.test(progress.message)) {
      return { status: "stopped", detail: progress.message };
    }
  }
  return { status: "idle" };
}

export { embedPauseBySession, embedRunStateBySession, activeEmbeddingSessions, autoEmbedAttemptedBySession, autoEmbedIdentityBySession, autoEmbedRetryAfterBySession, invalidateAutoEmbedSession, getEmbedDrainUiStatus };
