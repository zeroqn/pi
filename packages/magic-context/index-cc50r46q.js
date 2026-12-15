import {
  log2,
  sessionLog2
} from "./index-70z4rh9k.js";
import {
  hasMeaningfulUserText2
} from "./index-76n1gvtq.js";
import {
  getSdkWindowGeometry,
  getSdkContextLimit,
  getSdkInputLimit
} from "./index-gmkfe4qf.js";
import {
  escalationBands,
  localBudget,
  calibrationForModelKey,
  sessionDecisionCalibration,
  getAllStatusTagTokenTotalsFlat2,
  loadProtectedTailMeta,
  markProtectedTailPolicyV3Seeded,
  recordProtectedTailNoEligibleHead
} from "./index-smvqvra4.js";
import {
  getLastCompartmentEndMessage
} from "./index-ek1qkbq5.js";
import {
  completedToolArcCrossesBoundary,
  buildToolArcs,
  fenceBoundaryForCompletedToolArcs,
  fenceBoundaryForToolArcs,
  buildTrueRawTokenIndex,
  computeRawRangeFingerprint,
  isFilePart,
  getRawSessionMessageOrdinalCount2,
  readRawSessionMessageRange2,
  getCachedAbsoluteMessageCount2,
  readRawSessionMessageIdOrdinalsForRange2,
  getLegacyProtectedTailStartOrdinal2
} from "./index-bvh4s59h.js";
import {
  retreatPastHostUnservedRows
} from "./index-by1bzjcd.js";

// ../plugin/src/hooks/magic-context/derive-budgets.ts
var TRIGGER_BUDGET_PERCENTAGE = 0.05;
var TRIGGER_BUDGET_MIN = 5000;
var TRIGGER_BUDGET_MAX = 50000;
var HISTORIAN_CHUNK_PERCENTAGE = 0.25;
var HISTORIAN_CHUNK_MIN = 8000;
var HISTORIAN_CHUNK_MAX = 50000;
var DEFAULT_HISTORIAN_CONTEXT_FALLBACK = 128000;
function deriveTriggerBudget(mainContextLimit, executeThresholdPercentage) {
  if (!Number.isFinite(mainContextLimit) || mainContextLimit <= 0) {
    return TRIGGER_BUDGET_MIN;
  }
  const thresholdFraction = Math.max(0, executeThresholdPercentage) / 100;
  const usable = mainContextLimit * thresholdFraction;
  const derived = Math.round(usable * TRIGGER_BUDGET_PERCENTAGE);
  return Math.max(TRIGGER_BUDGET_MIN, Math.min(TRIGGER_BUDGET_MAX, derived));
}
function deriveHistorianChunkTokens(historianContextLimit) {
  if (!Number.isFinite(historianContextLimit) || historianContextLimit <= 0) {
    return HISTORIAN_CHUNK_MIN;
  }
  const derived = Math.round(historianContextLimit * HISTORIAN_CHUNK_PERCENTAGE);
  return Math.max(HISTORIAN_CHUNK_MIN, Math.min(HISTORIAN_CHUNK_MAX, derived));
}
function resolveKnownHistorianContextLimit(historianModelOverride) {
  if (typeof historianModelOverride !== "string" || !historianModelOverride.includes("/")) {
    return;
  }
  const [providerID, ...rest] = historianModelOverride.split("/");
  const modelID = rest.join("/");
  if (!providerID || !modelID)
    return;
  const limit = getSdkContextLimit(providerID, modelID, undefined, { reservation: "none" });
  return typeof limit === "number" && limit > 0 ? limit : undefined;
}
function resolveHistorianProducerLimits(modelKey) {
  if (!modelKey?.includes("/"))
    return {};
  const [provider, ...parts] = modelKey.split("/");
  const model = parts.join("/");
  if (!provider || !model)
    return {};
  const input = getSdkInputLimit(provider, model);
  const window = getSdkWindowGeometry(provider, model)?.derivation.window;
  const context = window ?? (input === undefined ? resolveKnownHistorianContextLimit(modelKey) : undefined);
  return {
    ...context !== undefined ? { context } : {},
    ...input !== undefined ? { input } : {}
  };
}
function resolveHistorianContextLimit(historianModelOverride) {
  if (typeof historianModelOverride === "string" && historianModelOverride.includes("/")) {
    return resolveKnownHistorianContextLimit(historianModelOverride) ?? DEFAULT_HISTORIAN_CONTEXT_FALLBACK;
  }
  if (typeof historianModelOverride === "string" && historianModelOverride.trim() !== "") {
    log2(`[magic-context] historian.model "${historianModelOverride}" lacks provider prefix ("provider/model-id"); using the default context limit for chunk-budget derivation.`);
  }
  return DEFAULT_HISTORIAN_CONTEXT_FALLBACK;
}
function producerSourceLocalBudget(providerTokens, modelKey) {
  const seed = calibrationForModelKey(modelKey);
  const ratio = Math.max(seed.proseRatio, seed.toolsRatio);
  return ratio === 1 ? providerTokens : localBudget(providerTokens, ratio);
}

// ../plugin/src/hooks/magic-context/file-token-coverage.ts
function omitIncompleteFileTokenTotals(db, sessionId, messages, totals) {
  const filesByMessage = new Map;
  for (const message of messages) {
    const count = message.parts.filter(isFilePart).length;
    if (count > 0 && totals.has(message.id))
      filesByMessage.set(message.id, count);
  }
  if (filesByMessage.size === 0)
    return totals;
  const rows = db.prepare(`
        SELECT o.value AS owner, COUNT(t.id) AS count
        FROM json_each(?) o LEFT JOIN tags t
          ON t.session_id = ? AND t.type = 'file'
          AND t.message_id >= o.value || ':file'
          AND t.message_id < o.value || ':file;'
        GROUP BY o.value
    `).all(JSON.stringify([...filesByMessage.keys()]), sessionId);
  for (const row of rows) {
    if (row.count < (filesByMessage.get(row.owner) ?? 0))
      totals.delete(row.owner);
  }
  return totals;
}

// ../plugin/src/hooks/magic-context/protected-tail-boundary.ts
function describeBoundaryDiagnostics(snapshot) {
  return `boundaryDiagnostics=${JSON.stringify(snapshot.diagnostics ?? { unavailable: true, boundaryReason: snapshot.boundaryReason })}`;
}
function boundaryDiagnostics(args) {
  return {
    ...args,
    capTier: args.usagePercentage >= 95 ? "95" : args.usagePercentage >= 80 ? "80" : "normal",
    drainBudget: "not-reserved; does-not-size-cap"
  };
}
var ALPHA = 0.3;
var FLOOR_RATIO = 0.08;
var FLOOR_MIN = 2000;
var FLOOR_MAX = 12000;
var ABS_CAP = 96000;
var MAX_USABLE_RATIO = 0.4;
var RESERVED_HEADROOM_MIN = 1000;
var RESERVED_HEADROOM_RATIO = 0.02;
var NON_EMERGENCY_MAX_CAP = 250000;
var FORCE80_MAX_CAP = 500000;
var FORCE95_MAX_CAP = 750000;
var NORMAL_HYSTERESIS_TOKENS = 256;
function clampPercentage(value) {
  if (!Number.isFinite(value))
    return 0;
  return Math.max(0, Math.min(100, value));
}
function clampOrdinal(value, rawMessageCount) {
  return Math.max(1, Math.min(rawMessageCount + 1, Math.floor(value)));
}
function deriveProtectedTailTokenTarget(args) {
  const safeContextLimit = Number.isFinite(args.contextLimit) && args.contextLimit > 0 ? args.contextLimit : 128000;
  const safeThreshold = Number.isFinite(args.executeThresholdPercentage) ? Math.max(0, args.executeThresholdPercentage) : 65;
  const usable = Math.max(1, Math.round(safeContextLimit * safeThreshold / 100));
  const usage = clampPercentage(args.usagePercentage);
  const triggerBudget = args.triggerBudget ?? deriveTriggerBudget(safeContextLimit, safeThreshold);
  const reserve = Math.max(RESERVED_HEADROOM_MIN, Math.round(usable * RESERVED_HEADROOM_RATIO));
  const rawN = Math.round(usable * ALPHA * (1 - usage / 100));
  const floorN = Math.min(FLOOR_MAX, Math.max(FLOOR_MIN, Math.round(usable * FLOOR_RATIO)));
  const headroom = Math.min(triggerBudget + reserve, Math.floor(usable * 0.5));
  const ceilingN = Math.max(1, Math.min(ABS_CAP, Math.floor(usable * MAX_USABLE_RATIO), usable - headroom));
  const effectiveFloor = Math.min(floorN, ceilingN);
  const N = Math.min(ceilingN, Math.max(effectiveFloor, rawN));
  return { usable, rawN, floorN, ceilingN, effectiveFloor, N, headroom, triggerBudget, reserve };
}
function nonEmergencyPerRunCap(usable, N) {
  return Math.min(NON_EMERGENCY_MAX_CAP, Math.max(2 * N, Math.min(Math.round(0.25 * usable), 1e5)));
}
function force80PerRunCap(usable, N) {
  return Math.min(FORCE80_MAX_CAP, Math.max(3 * N, Math.min(Math.round(0.35 * usable), 150000)));
}
function force95PerRunCap(usable, N) {
  return Math.min(FORCE95_MAX_CAP, Math.max(4 * N, Math.min(Math.round(0.5 * usable), 250000)));
}
function selectPerRunCap(snapshot) {
  const usable = Math.max(1, Math.round(snapshot.contextLimit * snapshot.executeThresholdPercentage / 100));
  if (snapshot.usagePercentage >= 95)
    return force95PerRunCap(usable, snapshot.N);
  if (snapshot.usagePercentage >= 80)
    return force80PerRunCap(usable, snapshot.N);
  return nonEmergencyPerRunCap(usable, snapshot.N);
}
function boundaryMessageId(index, ordinal) {
  if (ordinal < 1 || ordinal > index.rawMessageCount)
    return null;
  return index.messageIdAtOrdinal(ordinal);
}
function isSemanticBoundaryCandidate(messageParts, role) {
  if (role === "user" && hasMeaningfulUserText2(messageParts))
    return true;
  if (messageParts.some((part) => String(typeof part === "object" && part !== null && "type" in part ? part.type : "") === "tool")) {
    return true;
  }
  return false;
}
function semanticSnapBoundary(args) {
  const { messages, index, candidate, scaledN, lastCompartmentEndOrdinal } = args;
  let snapped = candidate;
  for (const message of messages) {
    if (message.ordinal > candidate)
      break;
    if (message.ordinal < lastCompartmentEndOrdinal + 1)
      continue;
    if (!isSemanticBoundaryCandidate(message.parts, message.role))
      continue;
    snapped = message.ordinal;
  }
  if (snapped === candidate)
    return candidate;
  const extraTokens = index.suffixTokensFromOrdinal(snapped) - index.suffixTokensFromOrdinal(candidate);
  if (extraTokens > Math.min(Math.round(1.5 * scaledN), 48000))
    return candidate;
  const snappedMessage = messages.find((message) => message.ordinal === snapped);
  if (snappedMessage?.role === "user" && index.tokenForOrdinal(snapped) > Math.max(2 * scaledN, 64000)) {
    return candidate;
  }
  return snapped;
}
function snapWrapupBoundaryToUser(args) {
  const { messages, index, candidate, offset, triggerBudget } = args;
  if (candidate <= offset)
    return candidate;
  const snapTokenLimit = Math.min(Math.max(triggerBudget, 2000), 48000);
  for (let ordinal = candidate;ordinal >= offset; ordinal -= 1) {
    const message = messages.find((m) => m.ordinal === ordinal);
    if (!message)
      continue;
    if (message.role !== "user" || !hasMeaningfulUserText2(message.parts))
      continue;
    const extraTokens = index.rangeTokens(ordinal, candidate);
    if (extraTokens <= snapTokenLimit)
      return ordinal;
    return candidate;
  }
  return candidate;
}
function fenceWrapupBoundaryForToolArcs(args) {
  let boundary = args.candidate;
  const maxPasses = args.arcs.length + 1;
  for (let pass = 0;pass < maxPasses; pass += 1) {
    let next = boundary;
    for (const arc of args.arcs) {
      if (arc.resOrdinal === null) {
        continue;
      }
      if (arc.invOrdinal >= args.lastCompartmentEndOrdinal + 1 && completedToolArcCrossesBoundary(arc.invOrdinal, arc.resOrdinal, next)) {
        next = arc.invOrdinal;
      }
    }
    if (next === boundary)
      return boundary;
    boundary = next;
  }
  return boundary;
}
function applyHeadCap(args) {
  const {
    index,
    protectedTailStart,
    offset,
    arcs,
    lastCompartmentEndOrdinal,
    capTokens,
    recentOpenArcCutoff
  } = args;
  const diagnostics = {
    offset,
    capEnd: offset,
    capTokenSum: 0,
    completedFence: { from: offset, to: offset, arcs: [], tokenMass: 0 },
    oversizeAdmission: { from: offset, to: offset },
    openArcClamp: { from: offset, to: offset },
    completedRefence: { from: offset, to: offset, arcs: [], tokenMass: 0 },
    eligibleEnd: offset
  };
  if (offset >= protectedTailStart) {
    args.observeDiagnostics?.(diagnostics);
    return { eligibleEndOrdinal: offset, oversizeAtomicUnit: false };
  }
  let end = index.findHeadEndForCap(offset, protectedTailStart, capTokens);
  diagnostics.capEnd = end;
  diagnostics.capTokenSum = index.rangeTokens(offset, end);
  let oversizeAtomicUnit = end === offset + 1 && index.tokenForOrdinal(offset) > capTokens;
  let completedFence = fenceBoundaryForCompletedToolArcs(end, arcs, lastCompartmentEndOrdinal + 1, (component) => {
    diagnostics.completedFence.arcs = component.map((arc) => ({
      assistant: arc.invocation,
      result: arc.result
    }));
    diagnostics.completedFence.tokenMass = index.rangeTokens(Math.min(...component.map((arc) => arc.invocation)), Math.max(...component.map((arc) => arc.result)) + 1);
  });
  diagnostics.completedFence.from = end;
  diagnostics.completedFence.to = completedFence;
  diagnostics.oversizeAdmission.from = completedFence;
  if (completedFence <= offset && end > offset) {
    const afterFirstArc = fenceBoundaryForCompletedToolArcs(end, arcs, offset + 1);
    if (afterFirstArc <= protectedTailStart)
      completedFence = afterFirstArc;
  }
  diagnostics.oversizeAdmission.to = completedFence;
  if (completedFence > end) {
    end = Math.min(protectedTailStart, completedFence);
    if (index.rangeTokens(offset, end) > capTokens)
      oversizeAtomicUnit = true;
  } else {
    end = completedFence;
  }
  diagnostics.openArcClamp.from = end;
  for (const arc of arcs) {
    const resOrdinal = arc.resOrdinal;
    if (resOrdinal === null) {
      if (arc.invOrdinal >= recentOpenArcCutoff && arc.invOrdinal >= offset && arc.invOrdinal < end) {
        end = Math.min(end, arc.invOrdinal);
      }
    }
  }
  diagnostics.openArcClamp.to = end;
  diagnostics.completedRefence.from = end;
  end = fenceBoundaryForCompletedToolArcs(end, arcs, lastCompartmentEndOrdinal + 1, (component) => {
    diagnostics.completedRefence.arcs = component.map((arc) => ({
      assistant: arc.invocation,
      result: arc.result
    }));
    diagnostics.completedRefence.tokenMass = index.rangeTokens(Math.min(...component.map((arc) => arc.invocation)), Math.max(...component.map((arc) => arc.result)) + 1);
  });
  diagnostics.completedRefence.to = end;
  if (end > protectedTailStart)
    end = offset;
  diagnostics.eligibleEnd = end <= offset ? offset : end;
  args.observeDiagnostics?.(diagnostics);
  if (end <= offset && offset < protectedTailStart) {
    return { eligibleEndOrdinal: offset, oversizeAtomicUnit };
  }
  return { eligibleEndOrdinal: end, oversizeAtomicUnit };
}
function resolveProtectedTailBoundary(ctx) {
  const createdAt = ctx.createdAt ?? Date.now();
  const offset = Math.max(1, ctx.lastCompartmentEndOrdinal + 1);
  const absoluteMessageCount = getCachedAbsoluteMessageCount2(ctx.sessionId) ?? getRawSessionMessageOrdinalCount2(ctx.sessionId);
  const messages = readRawSessionMessageRange2(ctx.sessionId, Math.max(1, offset - 1), absoluteMessageCount);
  const storedWeights = ctx.storedTokenTotalsForMessages?.(messages.map((m) => m.id), messages);
  const storedTotals = storedWeights?.totals ?? ctx.storedTokenTotals;
  const storedRemovedTotals = storedWeights?.summaryRemovedTotals ?? ctx.storedSummaryRemovedTokenTotals;
  const index = buildTrueRawTokenIndex(ctx.sessionId, messages, {
    providerShapeVersion: ctx.providerShapeVersion,
    cacheNamespace: ctx.cacheNamespace,
    calibration: ctx.calibration,
    absoluteMessageCount,
    storedTotalForMessage: storedTotals ? (m) => {
      const v = storedTotals.get(m.id);
      return v === undefined ? null : v;
    } : undefined
  });
  const summaryRemovedIndex = buildTrueRawTokenIndex(ctx.sessionId, messages, {
    providerShapeVersion: ctx.providerShapeVersion,
    cacheNamespace: ctx.cacheNamespace,
    calibration: ctx.calibration,
    absoluteMessageCount,
    measure: "summary-removed",
    storedTotalForMessage: storedRemovedTotals ? (m) => storedRemovedTotals.get(m.id) ?? null : undefined
  });
  const rawMessageCount = index.rawMessageCount;
  const usagePercentage = clampPercentage(ctx.usage?.percentage ?? 0);
  const usageInputTokens = Math.max(0, Math.round(ctx.usage?.inputTokens ?? 0));
  if (rawMessageCount === 0) {
    return {
      sessionId: ctx.sessionId,
      mode: ctx.mode,
      offset,
      lastCompartmentEndMessageId: ctx.lastCompartmentEndMessageId,
      offsetMessageId: null,
      protectedTailStart: 1,
      protectedTailStartMessageId: null,
      eligibleEndOrdinal: 1,
      eligibleEndMessageId: null,
      rawMessageCountAtTrigger: 0,
      rawLastMessageIdAtTrigger: null,
      N: 0,
      usagePercentage,
      usageInputTokens,
      usageSource: ctx.usageSource,
      contextLimit: ctx.contextLimit,
      executeThresholdPercentage: ctx.executeThresholdPercentage,
      triggerBudget: ctx.triggerBudget,
      priorBoundaryOrdinal: ctx.priorBoundaryOrdinal,
      migrationFloorActive: ctx.migrationFloorActive,
      emergencyTailScale: ctx.emergencyTailScale,
      recovery: ctx.recovery,
      providerShapeVersion: ctx.providerShapeVersion,
      cacheNamespace: ctx.cacheNamespace,
      createdAt,
      rawRangeFingerprint: "",
      trueRawEligibleTokens: 0,
      summaryRemovedEligibleTokens: 0,
      oversizeAtomicUnit: false,
      boundaryReason: "empty-session"
    };
  }
  if (ctx.mode === "manual-full-recomp") {
    const arcs = buildToolArcs(messages);
    const recompTarget = deriveProtectedTailTokenTarget({
      contextLimit: ctx.contextLimit,
      executeThresholdPercentage: ctx.executeThresholdPercentage,
      usagePercentage: 0,
      triggerBudget: ctx.triggerBudget
    });
    const recentOpenArcCutoff = index.findSuffixStartForTokens(recompTarget.N);
    const firstOpenArc = arcs.find((arc) => arc.resOrdinal === null && arc.invOrdinal >= offset && arc.invOrdinal >= recentOpenArcCutoff);
    const protectedTailStart = firstOpenArc?.invOrdinal ?? rawMessageCount + 1;
    const rawRangeFingerprint = computeRawRangeFingerprint(messages, offset, protectedTailStart);
    return {
      sessionId: ctx.sessionId,
      mode: ctx.mode,
      offset,
      lastCompartmentEndMessageId: ctx.lastCompartmentEndMessageId,
      offsetMessageId: boundaryMessageId(index, offset),
      protectedTailStart,
      protectedTailStartMessageId: null,
      eligibleEndOrdinal: protectedTailStart,
      eligibleEndMessageId: boundaryMessageId(index, protectedTailStart - 1),
      rawMessageCountAtTrigger: rawMessageCount,
      rawLastMessageIdAtTrigger: boundaryMessageId(index, rawMessageCount),
      N: 0,
      usagePercentage: 0,
      usageInputTokens: 0,
      usageSource: "manual-none",
      contextLimit: ctx.contextLimit,
      executeThresholdPercentage: ctx.executeThresholdPercentage,
      triggerBudget: ctx.triggerBudget,
      priorBoundaryOrdinal: ctx.priorBoundaryOrdinal,
      migrationFloorActive: false,
      emergencyTailScale: ctx.emergencyTailScale,
      recovery: ctx.recovery,
      providerShapeVersion: ctx.providerShapeVersion,
      cacheNamespace: ctx.cacheNamespace,
      createdAt,
      rawRangeFingerprint,
      trueRawEligibleTokens: index.rangeTokens(offset, protectedTailStart),
      summaryRemovedEligibleTokens: summaryRemovedIndex.rangeTokens(offset, protectedTailStart),
      oversizeAtomicUnit: false,
      boundaryReason: firstOpenArc ? "open-tool-arc" : "manual-full-recomp"
    };
  }
  const target = deriveProtectedTailTokenTarget({
    contextLimit: ctx.contextLimit,
    executeThresholdPercentage: ctx.executeThresholdPercentage,
    usagePercentage,
    triggerBudget: ctx.triggerBudget
  });
  const scaledN = ctx.emergencyTailScale ? Math.max(1, Math.floor(target.N * ctx.emergencyTailScale)) : target.N;
  const arcs = buildToolArcs(messages);
  let boundary = index.findSuffixStartForTokens(scaledN);
  const recentOpenArcCutoff = boundary;
  let boundaryReason = boundary === 1 ? "whole-session-smaller-than-tail" : "size-walk";
  const tokenAtBoundary = index.tokenForOrdinal(boundary);
  if (boundary <= rawMessageCount && tokenAtBoundary > Math.max(2 * scaledN, 64000) && boundary < rawMessageCount) {
    boundary += 1;
    boundaryReason = "huge-message-exception";
  }
  boundary = fenceBoundaryForToolArcs(boundary, arcs, ctx.lastCompartmentEndOrdinal, recentOpenArcCutoff);
  const snapped = semanticSnapBoundary({
    messages,
    index,
    candidate: boundary,
    scaledN,
    lastCompartmentEndOrdinal: ctx.lastCompartmentEndOrdinal
  });
  if (snapped !== boundary)
    boundaryReason = "semantic-snap";
  boundary = fenceBoundaryForToolArcs(snapped, arcs, ctx.lastCompartmentEndOrdinal, recentOpenArcCutoff);
  let runtimeFloor = offset;
  if (ctx.migrationFloorActive)
    runtimeFloor = Math.max(runtimeFloor, ctx.priorBoundaryOrdinal);
  let protectedTailStart = Math.max(boundary, runtimeFloor);
  const forceMaterializationPercentage = escalationBands(ctx.executeThresholdPercentage).forceMaterializationPercentage;
  const livePromptFloor = {
    ordinal: null,
    from: protectedTailStart,
    to: protectedTailStart
  };
  if (!ctx.emergencyTailScale && usagePercentage < forceMaterializationPercentage) {
    let lastMeaningfulUserOrdinal = 0;
    for (let i = messages.length - 1;i >= 0; i--) {
      const message = messages[i];
      if (message.role !== "user")
        continue;
      if (!hasMeaningfulUserText2(message.parts))
        continue;
      lastMeaningfulUserOrdinal = message.ordinal;
      break;
    }
    livePromptFloor.ordinal = lastMeaningfulUserOrdinal || null;
    livePromptFloor.messageId = boundaryMessageId(index, lastMeaningfulUserOrdinal);
    if (!ctx.liftLivePromptFloor && lastMeaningfulUserOrdinal >= offset) {
      protectedTailStart = Math.min(protectedTailStart, lastMeaningfulUserOrdinal);
    }
  }
  livePromptFloor.to = protectedTailStart;
  if (protectedTailStart > offset && index.rangeTokens(offset, protectedTailStart) <= NORMAL_HYSTERESIS_TOKENS) {
    protectedTailStart = offset;
  }
  protectedTailStart = clampOrdinal(protectedTailStart, rawMessageCount);
  protectedTailStart = retreatPastHostUnservedRows(messages, protectedTailStart, offset);
  protectedTailStart = Math.max(offset, fenceBoundaryForCompletedToolArcs(protectedTailStart, arcs, 1));
  const perRunCap = selectPerRunCap({
    usagePercentage,
    N: scaledN,
    contextLimit: ctx.contextLimit,
    executeThresholdPercentage: ctx.executeThresholdPercentage
  });
  let headDiagnostics;
  const head = applyHeadCap({
    observeDiagnostics: (value) => {
      headDiagnostics = value;
    },
    index: summaryRemovedIndex,
    protectedTailStart,
    offset,
    arcs,
    lastCompartmentEndOrdinal: ctx.lastCompartmentEndOrdinal,
    capTokens: perRunCap,
    recentOpenArcCutoff
  });
  const servedEndOrdinal = retreatPastHostUnservedRows(messages, head.eligibleEndOrdinal, offset);
  const eligibleEndOrdinal = Math.max(offset, fenceBoundaryForCompletedToolArcs(servedEndOrdinal, arcs, 1));
  const rawRangeFingerprint = computeRawRangeFingerprint(messages, offset, eligibleEndOrdinal);
  return {
    sessionId: ctx.sessionId,
    mode: ctx.mode,
    offset,
    lastCompartmentEndMessageId: ctx.lastCompartmentEndMessageId,
    offsetMessageId: boundaryMessageId(index, offset),
    protectedTailStart,
    protectedTailStartMessageId: boundaryMessageId(index, protectedTailStart),
    eligibleEndOrdinal,
    eligibleEndMessageId: boundaryMessageId(index, eligibleEndOrdinal - 1),
    rawMessageCountAtTrigger: rawMessageCount,
    rawLastMessageIdAtTrigger: boundaryMessageId(index, rawMessageCount),
    N: scaledN,
    usagePercentage,
    usageInputTokens,
    usageSource: ctx.usageSource,
    contextLimit: ctx.contextLimit,
    executeThresholdPercentage: ctx.executeThresholdPercentage,
    triggerBudget: ctx.triggerBudget,
    priorBoundaryOrdinal: ctx.priorBoundaryOrdinal,
    migrationFloorActive: ctx.migrationFloorActive,
    emergencyTailScale: ctx.emergencyTailScale,
    recovery: ctx.recovery,
    liftLivePromptFloor: ctx.liftLivePromptFloor === true ? true : undefined,
    providerShapeVersion: ctx.providerShapeVersion,
    cacheNamespace: ctx.cacheNamespace,
    createdAt,
    rawRangeFingerprint,
    trueRawEligibleTokens: index.rangeTokens(offset, eligibleEndOrdinal),
    summaryRemovedEligibleTokens: summaryRemovedIndex.rangeTokens(offset, eligibleEndOrdinal),
    oversizeAtomicUnit: head.oversizeAtomicUnit,
    boundaryReason,
    diagnostics: boundaryDiagnostics({
      tailTarget: target,
      usable: target.usable,
      usagePercentage,
      N: scaledN,
      triggerBudget: ctx.triggerBudget,
      capTokens: perRunCap,
      sizeWalkStart: recentOpenArcCutoff,
      protectedTailStart,
      livePromptFloor,
      head: headDiagnostics
    })
  };
}
function readLastCompartmentBoundary(db, sessionId) {
  const row = db.prepare(`SELECT COALESCE(MAX(end_message), -1) AS max_end,
                    (SELECT end_message_id FROM compartments
                      WHERE session_id = ? ORDER BY sequence DESC LIMIT 1) AS end_message_id
               FROM compartments WHERE session_id = ?`).get(sessionId, sessionId);
  const endMessageId = row?.end_message_id;
  return {
    endOrdinal: typeof row?.max_end === "number" ? row.max_end : -1,
    endMessageId: typeof endMessageId === "string" && endMessageId.length > 0 ? endMessageId : null
  };
}
function resolveBoundaryContext(args) {
  const lastCompartmentBoundary = readLastCompartmentBoundary(args.db, args.sessionId);
  const lastCompartmentEndOrdinal = lastCompartmentBoundary.endOrdinal;
  const triggerBudget = deriveTriggerBudget(args.contextLimit, args.executeThresholdPercentage);
  let meta = args.protectedTailMeta ?? loadProtectedTailMeta(args.db, args.sessionId);
  let migrationFloorActive = false;
  if (meta.protectedTailPolicyVersion < 3) {
    let legacyBoundary = 1;
    try {
      legacyBoundary = getLegacyProtectedTailStartOrdinal2(args.sessionId);
    } catch (error) {
      sessionLog2(args.sessionId, "protected-tail migration seed fell back to ordinal 1:", error);
    }
    const seedResult = markProtectedTailPolicyV3Seeded(args.db, args.sessionId, Math.max(1, legacyBoundary));
    meta = seedResult;
    migrationFloorActive = seedResult.seeded;
  }
  const calibration = sessionDecisionCalibration(args.db, args.sessionId);
  const storedTokenTotalsForMessages = (messageIds, messages = []) => {
    try {
      const weights = getAllStatusTagTokenTotalsFlat2(args.db, args.sessionId, args.taggerFloor ?? 0, calibration, messageIds);
      return {
        totals: omitIncompleteFileTokenTotals(args.db, args.sessionId, messages, weights.totals),
        summaryRemovedTotals: weights.summaryRemovedTotals
      };
    } catch (error) {
      sessionLog2(args.sessionId, "protected-tail stored-token map unavailable (live fallback):", error);
      return;
    }
  };
  return {
    sessionId: args.sessionId,
    mode: args.mode,
    contextLimit: args.contextLimit,
    executeThresholdPercentage: args.executeThresholdPercentage,
    triggerBudget,
    usage: args.usage ?? null,
    usageSource: args.usageSource ?? (args.usage ? "live" : "provisional-zero"),
    lastCompartmentEndOrdinal,
    lastCompartmentEndMessageId: lastCompartmentBoundary.endMessageId,
    priorBoundaryOrdinal: meta.priorBoundaryOrdinal,
    protectedTailPolicyVersion: meta.protectedTailPolicyVersion,
    migrationFloorActive,
    emergencyTailScale: args.emergencyTailScale,
    recovery: args.recovery,
    liftLivePromptFloor: args.liftLivePromptFloor,
    providerShapeVersion: args.providerShapeVersion ?? "opencode-v1",
    cacheNamespace: args.cacheNamespace ?? `opencode:${args.sessionId}`,
    storedTokenTotalsForMessages,
    calibration
  };
}
function resolveOpenCodeProtectedTailBoundary(args) {
  return resolveProtectedTailBoundary(resolveBoundaryContext(args));
}
function resolveWrapupProtectedTailBoundary(args) {
  const ctx = resolveBoundaryContext({ ...args, mode: "manual-wrapup" });
  const createdAt = ctx.createdAt ?? Date.now();
  const offset = Math.max(1, ctx.lastCompartmentEndOrdinal + 1);
  const absoluteMessageCount = getCachedAbsoluteMessageCount2(ctx.sessionId) ?? getRawSessionMessageOrdinalCount2(ctx.sessionId);
  const messages = readRawSessionMessageRange2(ctx.sessionId, Math.max(1, offset - 1), absoluteMessageCount);
  const storedWeights = ctx.storedTokenTotalsForMessages?.(messages.map((m) => m.id), messages);
  const storedTotals = storedWeights?.totals ?? ctx.storedTokenTotals;
  const storedRemovedTotals = storedWeights?.summaryRemovedTotals ?? ctx.storedSummaryRemovedTokenTotals;
  const index = buildTrueRawTokenIndex(ctx.sessionId, messages, {
    providerShapeVersion: ctx.providerShapeVersion,
    cacheNamespace: ctx.cacheNamespace,
    calibration: ctx.calibration,
    absoluteMessageCount,
    storedTotalForMessage: storedTotals ? (m) => {
      const value = storedTotals?.get(m.id);
      return value === undefined ? null : value;
    } : undefined
  });
  const summaryRemovedIndex = buildTrueRawTokenIndex(ctx.sessionId, messages, {
    providerShapeVersion: ctx.providerShapeVersion,
    cacheNamespace: ctx.cacheNamespace,
    calibration: ctx.calibration,
    absoluteMessageCount,
    measure: "summary-removed",
    storedTotalForMessage: storedRemovedTotals ? (m) => storedRemovedTotals.get(m.id) ?? null : undefined
  });
  const rawMessageCount = index.rawMessageCount;
  const anchorRawMessageCount = Math.max(0, Math.min(rawMessageCount, Math.floor(args.anchorRawMessageCount ?? rawMessageCount)));
  const usagePercentage = clampPercentage(ctx.usage?.percentage ?? 0);
  const usageInputTokens = Math.max(0, Math.round(ctx.usage?.inputTokens ?? 0));
  const rawMessagesAboveLastCompartment = Math.max(0, anchorRawMessageCount - offset + 1);
  const keep = Math.max(1, Math.floor(args.messagesToKeep));
  let targetProtectedTailStart = offset;
  let boundaryReason = "manual-wrapup-empty";
  if (rawMessageCount === 0 || rawMessagesAboveLastCompartment <= keep) {
    targetProtectedTailStart = offset;
    boundaryReason = rawMessageCount === 0 ? "manual-wrapup-empty" : "manual-wrapup-within-keep";
  } else {
    targetProtectedTailStart = anchorRawMessageCount - keep + 1;
    boundaryReason = "manual-wrapup-keep-watermark";
    const arcs = buildToolArcs(messages);
    const fenced = fenceWrapupBoundaryForToolArcs({
      candidate: targetProtectedTailStart,
      arcs,
      lastCompartmentEndOrdinal: ctx.lastCompartmentEndOrdinal
    });
    if (fenced !== targetProtectedTailStart)
      boundaryReason = "manual-wrapup-tool-arc";
    targetProtectedTailStart = fenced;
    const snapped = snapWrapupBoundaryToUser({
      messages,
      index,
      candidate: targetProtectedTailStart,
      offset,
      triggerBudget: ctx.triggerBudget
    });
    if (snapped !== targetProtectedTailStart)
      boundaryReason = "manual-wrapup-user-snap";
    targetProtectedTailStart = snapped;
    const refenced = fenceWrapupBoundaryForToolArcs({
      candidate: targetProtectedTailStart,
      arcs,
      lastCompartmentEndOrdinal: ctx.lastCompartmentEndOrdinal
    });
    if (refenced !== targetProtectedTailStart)
      boundaryReason = "manual-wrapup-tool-arc";
    targetProtectedTailStart = refenced;
  }
  targetProtectedTailStart = clampOrdinal(targetProtectedTailStart, rawMessageCount);
  targetProtectedTailStart = retreatPastHostUnservedRows(messages, targetProtectedTailStart, offset);
  const target = deriveProtectedTailTokenTarget({
    contextLimit: ctx.contextLimit,
    executeThresholdPercentage: ctx.executeThresholdPercentage,
    usagePercentage,
    triggerBudget: ctx.triggerBudget
  });
  const perRunCap = selectPerRunCap({
    usagePercentage,
    N: target.N,
    contextLimit: ctx.contextLimit,
    executeThresholdPercentage: ctx.executeThresholdPercentage
  });
  let headDiagnostics;
  const head = applyHeadCap({
    observeDiagnostics: (value) => {
      headDiagnostics = value;
    },
    index: summaryRemovedIndex,
    protectedTailStart: targetProtectedTailStart,
    offset,
    arcs: buildToolArcs(messages),
    lastCompartmentEndOrdinal: ctx.lastCompartmentEndOrdinal,
    capTokens: perRunCap,
    recentOpenArcCutoff: targetProtectedTailStart
  });
  const eligibleEndOrdinal = retreatPastHostUnservedRows(messages, Math.min(head.eligibleEndOrdinal, targetProtectedTailStart), offset);
  const rawRangeFingerprint = computeRawRangeFingerprint(messages, offset, eligibleEndOrdinal);
  const snapshot = {
    sessionId: ctx.sessionId,
    mode: "manual-wrapup",
    offset,
    lastCompartmentEndMessageId: ctx.lastCompartmentEndMessageId,
    offsetMessageId: boundaryMessageId(index, offset),
    protectedTailStart: targetProtectedTailStart,
    protectedTailStartMessageId: boundaryMessageId(index, targetProtectedTailStart),
    eligibleEndOrdinal,
    eligibleEndMessageId: boundaryMessageId(index, eligibleEndOrdinal - 1),
    rawMessageCountAtTrigger: rawMessageCount,
    rawLastMessageIdAtTrigger: boundaryMessageId(index, rawMessageCount),
    N: keep,
    usagePercentage,
    usageInputTokens,
    usageSource: ctx.usageSource,
    contextLimit: ctx.contextLimit,
    executeThresholdPercentage: ctx.executeThresholdPercentage,
    triggerBudget: ctx.triggerBudget,
    priorBoundaryOrdinal: ctx.priorBoundaryOrdinal,
    migrationFloorActive: ctx.migrationFloorActive,
    emergencyTailScale: ctx.emergencyTailScale,
    providerShapeVersion: ctx.providerShapeVersion,
    cacheNamespace: ctx.cacheNamespace,
    createdAt,
    rawRangeFingerprint,
    trueRawEligibleTokens: index.rangeTokens(offset, targetProtectedTailStart),
    summaryRemovedEligibleTokens: summaryRemovedIndex.rangeTokens(offset, eligibleEndOrdinal),
    oversizeAtomicUnit: head.oversizeAtomicUnit,
    boundaryReason,
    diagnostics: boundaryDiagnostics({
      tailTarget: target,
      usable: target.usable,
      usagePercentage,
      N: target.N,
      triggerBudget: ctx.triggerBudget,
      capTokens: perRunCap,
      sizeWalkStart: Math.max(offset, anchorRawMessageCount - keep + 1),
      protectedTailStart: targetProtectedTailStart,
      livePromptFloor: {
        ordinal: null,
        from: targetProtectedTailStart,
        to: targetProtectedTailStart
      },
      head: headDiagnostics
    })
  };
  return {
    snapshot,
    rawMessagesAboveLastCompartment,
    anchorRawMessageCount,
    targetProtectedTailStart,
    targetEligibleEndOrdinal: targetProtectedTailStart
  };
}
function getRawHistoryEligibility(db, sessionId) {
  const lastCompartmentEnd = getLastCompartmentEndMessage(db, sessionId);
  const offset = Math.max(1, lastCompartmentEnd + 1);
  const absoluteCount = getCachedAbsoluteMessageCount2(sessionId);
  const rawMessageCount = absoluteCount ?? getRawSessionMessageOrdinalCount2(sessionId);
  return {
    lastCompartmentEnd,
    offset,
    rawMessageCount,
    hasRawBeyondLastCompartment: rawMessageCount >= offset
  };
}
function hasRunnableCompartmentWindow(snapshot) {
  if (snapshot.offset >= snapshot.protectedTailStart)
    return false;
  if (snapshot.eligibleEndOrdinal <= snapshot.offset)
    return false;
  if (snapshot.recovery || snapshot.usagePercentage >= 95 || snapshot.mode === "manual-wrapup" || snapshot.mode === "manual-full-recomp")
    return true;
  const forceMaterializationPercentage = escalationBands(snapshot.executeThresholdPercentage).forceMaterializationPercentage;
  if (snapshot.usagePercentage >= forceMaterializationPercentage || snapshot.emergencyTailScale) {
    return snapshot.summaryRemovedEligibleTokens >= snapshot.contextLimit * 0.02;
  }
  return snapshot.eligibleEndOrdinal > snapshot.offset;
}
function boundarySnapshotIdChecks(snapshot) {
  const checks = [
    [snapshot.offset, snapshot.offsetMessageId, "offset"],
    [snapshot.rawMessageCountAtTrigger, snapshot.rawLastMessageIdAtTrigger, "last"]
  ];
  if (snapshot.protectedTailStart <= snapshot.rawMessageCountAtTrigger) {
    checks.push([
      snapshot.protectedTailStart,
      snapshot.protectedTailStartMessageId,
      "protectedTailStart"
    ]);
  }
  if (snapshot.eligibleEndOrdinal > snapshot.offset) {
    checks.push([
      snapshot.eligibleEndOrdinal - 1,
      snapshot.eligibleEndMessageId,
      "eligibleEnd"
    ]);
  }
  return checks;
}
function validateBoundarySnapshot(args) {
  const { snapshot, exactIds } = args;
  return validateBoundarySnapshotFromSource(snapshot, {
    currentContextLimit: args.currentContextLimit,
    count: () => getRawSessionMessageOrdinalCount2(snapshot.sessionId),
    idAt: (ordinal) => {
      if (!exactIds)
        return readRawSessionMessageIdOrdinalsForRange2(snapshot.sessionId, ordinal, ordinal).keys().next().value ?? null;
      const id = exactIds.get(ordinal);
      if (id === undefined)
        throw new Error(`boundary validation was given no exact id for ordinal ${ordinal}`);
      return id;
    },
    offset: () => Math.max(1, getLastCompartmentEndMessage(args.db, snapshot.sessionId) + 1),
    fingerprint: () => computeRawRangeFingerprint(readRawSessionMessageRange2(snapshot.sessionId, snapshot.offset, snapshot.eligibleEndOrdinal - 1), snapshot.offset, snapshot.eligibleEndOrdinal)
  });
}
function validateBoundarySnapshotFromSource(snapshot, source) {
  if (source.currentContextLimit && source.currentContextLimit !== snapshot.contextLimit) {
    return {
      ok: false,
      reason: "model_or_limit_changed",
      detail: `context limit changed from ${snapshot.contextLimit} to ${source.currentContextLimit}`
    };
  }
  const currentRawMessageCount = source.count();
  if (snapshot.rawMessageCountAtTrigger > currentRawMessageCount) {
    return { ok: false, reason: "stale_snapshot", detail: "raw message count shrank" };
  }
  for (const [ordinal, expected, label] of boundarySnapshotIdChecks(snapshot)) {
    if (expected !== source.idAt(ordinal)) {
      return {
        ok: false,
        reason: "stale_snapshot",
        detail: `${label} ordinal ${ordinal} id changed`
      };
    }
  }
  const expectedOffset = source.offset();
  if (expectedOffset !== snapshot.offset) {
    return {
      ok: false,
      reason: "stale_snapshot",
      detail: `last compartment moved: offset ${snapshot.offset} -> ${expectedOffset}`
    };
  }
  if (source.fingerprint() !== snapshot.rawRangeFingerprint) {
    return { ok: false, reason: "stale_snapshot", detail: "raw range fingerprint changed" };
  }
  return { ok: true };
}
function recordHighPressureNoEligibleHead(db, snapshot) {
  const forceMaterializationPercentage = escalationBands(snapshot.executeThresholdPercentage).forceMaterializationPercentage;
  if (snapshot.usagePercentage < forceMaterializationPercentage && !snapshot.emergencyTailScale) {
    return 0;
  }
  return recordProtectedTailNoEligibleHead(db, snapshot.sessionId);
}

export { deriveTriggerBudget, deriveHistorianChunkTokens, resolveKnownHistorianContextLimit, resolveHistorianProducerLimits, resolveHistorianContextLimit, producerSourceLocalBudget, describeBoundaryDiagnostics, deriveProtectedTailTokenTarget, selectPerRunCap, resolveProtectedTailBoundary, resolveBoundaryContext, resolveOpenCodeProtectedTailBoundary, resolveWrapupProtectedTailBoundary, getRawHistoryEligibility, hasRunnableCompartmentWindow, validateBoundarySnapshot, validateBoundarySnapshotFromSource, recordHighPressureNoEligibleHead };
