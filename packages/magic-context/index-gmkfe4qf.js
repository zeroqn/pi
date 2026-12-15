import {
  getHarness2
} from "./index-0h2mkab2.js";
import {
  getMagicContextStorageDir,
  sessionLog2
} from "./index-70z4rh9k.js";
import {
  modelRefLookupOrder
} from "./index-76thw0eq.js";

// ../plugin/src/shared/models-dev-cache.ts
import { readFileSync } from "node:fs";
import { join } from "node:path";

// ../plugin/src/shared/window-geometry.ts
var PROMPT_WALL_MARGIN = 4096;
var PI_OUTPUT_FLOOR = 4096;
var OPENCODE_OUTPUT_CAP = 32000;
var MIN_PLAUSIBLE_CONTEXT_LIMIT = 1024;
var OUTPUT_RESERVE_CAP_RATIO = 0.25;
function catalogOutputReserve(window, output) {
  return Math.min(output ?? 0, Math.floor(window * OUTPUT_RESERVE_CAP_RATIO));
}
var PROVIDER_GEOMETRY = {
  anthropic: "shared_truncating",
  xai: "shared_truncating",
  google: "separate",
  "google-antigravity": "separate",
  "antigravity-cli": "separate"
};
var geometryClampLogSeen = new Set;
function isFinitePositive(value) {
  return typeof value === "number" && Number.isFinite(value) && value > 0;
}
function placeholderFilteredOutput(output, context) {
  if (!isFinitePositive(output))
    return;
  if (isFinitePositive(context) && output >= context)
    return;
  return output;
}
function mergePositive(catalogValue, providerValue) {
  return isFinitePositive(providerValue) ? providerValue : catalogValue;
}
function logGeometryClampOnce(key, message, log) {
  if (geometryClampLogSeen.has(key))
    return;
  geometryClampLogSeen.add(key);
  (log ?? ((entry) => sessionLog2("global", `window-geometry: ${entry}`)))(message);
}
function deriveWindowGeometry(providerID, modelID, catalogLimit, options = {}) {
  if (!catalogLimit && !options.providerLimit)
    return;
  const providerLimit = options.providerLimit;
  const catalogContext = isFinitePositive(catalogLimit?.context) ? catalogLimit.context : undefined;
  const providerContext = isFinitePositive(providerLimit?.context) ? providerLimit.context : undefined;
  let softContext = mergePositive(catalogContext, providerContext);
  let hardContext = mergePositive(softContext, providerContext);
  const contextCap = isFinitePositive(options.contextCap) ? options.contextCap : undefined;
  const hasContextCap = contextCap !== undefined;
  if (contextCap !== undefined) {
    softContext = isFinitePositive(softContext) ? Math.min(softContext, contextCap) : contextCap;
    hardContext = isFinitePositive(hardContext) ? Math.min(hardContext, contextCap) : contextCap;
  }
  const input = mergePositive(isFinitePositive(catalogLimit?.input) ? catalogLimit.input : undefined, providerLimit?.input);
  if (!isFinitePositive(softContext) && !isFinitePositive(input))
    return;
  const catalogOutput = options.providerLimit === undefined ? isFinitePositive(catalogLimit?.output) ? catalogLimit.output : undefined : placeholderFilteredOutput(catalogLimit?.output, softContext);
  const providerOutput = placeholderFilteredOutput(providerLimit?.output, softContext);
  const output = providerOutput ?? catalogOutput;
  const geometry = PROVIDER_GEOMETRY[providerID] ?? "shared_upfront";
  const preCarvedInput = isFinitePositive(input) && (!isFinitePositive(softContext) || input < softContext);
  const outputReserveOverride = typeof options.outputReserveOverride === "number" && Number.isFinite(options.outputReserveOverride) && options.outputReserveOverride >= 0 ? options.outputReserveOverride : undefined;
  let derivationWindow = softContext ?? input;
  let usableSoft;
  let softReserve = 0;
  let reserveSource = "none";
  if (outputReserveOverride !== undefined) {
    const reserveWindow = preCarvedInput ? input : softContext ?? input;
    if (!isFinitePositive(reserveWindow))
      return;
    derivationWindow = reserveWindow;
    softReserve = outputReserveOverride;
    reserveSource = "output_config";
    const floor = Math.max(MIN_PLAUSIBLE_CONTEXT_LIMIT, reserveWindow * 0.5);
    const flooredReserve = Math.min(softReserve, Math.max(0, reserveWindow - floor));
    if (flooredReserve < softReserve) {
      logGeometryClampOnce(`soft-floor|${providerID}/${modelID}|${softReserve}|${flooredReserve}`, `output reserve clamped by the half-window floor for ${providerID}/${modelID}: reserve ${softReserve} → ${flooredReserve}`, options.log);
    }
    softReserve = flooredReserve;
    usableSoft = Math.floor(reserveWindow - softReserve);
  } else if (preCarvedInput) {
    usableSoft = input;
    if (isFinitePositive(softContext)) {
      softReserve = Math.max(0, softContext - input);
      reserveSource = "output_catalog";
    }
  } else if (isFinitePositive(softContext)) {
    if (geometry === "separate") {
      softReserve = 0;
      reserveSource = "none";
    } else {
      softReserve = output ?? 0;
      reserveSource = output === undefined ? "none" : "output_catalog";
      const cap = softContext * OUTPUT_RESERVE_CAP_RATIO;
      softReserve = Math.min(softReserve, cap);
    }
    const floor = Math.max(MIN_PLAUSIBLE_CONTEXT_LIMIT, softContext * 0.5);
    const flooredReserve = Math.min(softReserve, Math.max(0, softContext - floor));
    if (flooredReserve < softReserve) {
      logGeometryClampOnce(`soft-floor|${providerID}/${modelID}|${softReserve}|${flooredReserve}`, `output reserve clamped by the half-window floor for ${providerID}/${modelID}: reserve ${softReserve} → ${flooredReserve} (catalog context/output pair is contradictory)`, options.log);
    }
    softReserve = flooredReserve;
    usableSoft = Math.floor(softContext - softReserve);
  } else {
    usableSoft = input;
  }
  const hardWindow = hardContext ?? softContext ?? input;
  if (!isFinitePositive(hardWindow))
    return;
  const windowSource = hasContextCap ? "detected" : providerContext !== undefined ? "provider" : "catalog";
  let usableHard;
  if (geometry === "separate") {
    usableHard = hardWindow;
  } else if (geometry === "shared_truncating") {
    usableHard = hardWindow - PROMPT_WALL_MARGIN;
  } else if (options.harness === "pi" && providerID !== "openai-codex") {
    usableHard = hardWindow - PI_OUTPUT_FLOOR;
  } else if (options.harness === "pi") {
    usableHard = hardWindow - (output ?? OPENCODE_OUTPUT_CAP);
  } else {
    const requestedOutput = Math.min(output ?? OPENCODE_OUTPUT_CAP, OPENCODE_OUTPUT_CAP);
    usableHard = hardWindow - requestedOutput;
  }
  let hardWithoutInputCap;
  if (isFinitePositive(input) && input < usableHard) {
    hardWithoutInputCap = Math.max(MIN_PLAUSIBLE_CONTEXT_LIMIT, Math.floor(usableHard));
    usableHard = input;
  }
  usableHard = Math.max(MIN_PLAUSIBLE_CONTEXT_LIMIT, Math.floor(usableHard));
  if (usableHard < usableSoft) {
    logGeometryClampOnce(`${providerID}/${modelID}|${usableSoft}|${usableHard}`, `usable hard limit clamped for ${providerID}/${modelID}: ${usableHard} → ${usableSoft} (window limit inversion)`, options.log);
    usableHard = usableSoft;
  }
  const resolvedWindow = derivationWindow ?? usableSoft;
  return {
    usableSoft,
    usableHard,
    geometry,
    derivation: {
      window: Math.floor(resolvedWindow),
      reserve: Math.floor(Math.max(0, resolvedWindow - usableSoft)),
      reserveSource,
      geometry,
      windowSource,
      absoluteWall: Math.floor(hardWindow),
      ...hardWithoutInputCap !== undefined ? { hardWithoutInputCap } : {}
    }
  };
}
function hasTrustedAbsoluteWall(geometry) {
  return geometry.derivation.windowSource !== "catalog";
}
function applyProvenInputFloor(geometry, provenInputTokens) {
  if (!isFinitePositive(provenInputTokens) || provenInputTokens < MIN_PLAUSIBLE_CONTEXT_LIMIT || provenInputTokens <= geometry.usableSoft) {
    return { geometry };
  }
  if (hasTrustedAbsoluteWall(geometry) && provenInputTokens > geometry.derivation.absoluteWall) {
    return {
      geometry,
      refused: {
        reading: provenInputTokens,
        absoluteWall: geometry.derivation.absoluteWall
      }
    };
  }
  const trustedAbsoluteWall = hasTrustedAbsoluteWall(geometry);
  const window = trustedAbsoluteWall ? geometry.derivation.window : Math.max(geometry.derivation.window, provenInputTokens);
  const inputCapDisproved = geometry.derivation.hardWithoutInputCap !== undefined && provenInputTokens > geometry.usableHard;
  const hardBeforeFloor = inputCapDisproved ? geometry.derivation.hardWithoutInputCap : geometry.usableHard;
  return {
    geometry: {
      ...geometry,
      usableSoft: provenInputTokens,
      usableHard: trustedAbsoluteWall ? hardBeforeFloor : Math.max(hardBeforeFloor, provenInputTokens),
      derivation: {
        ...geometry.derivation,
        window,
        reserve: Math.max(0, window - provenInputTokens),
        absoluteWall: trustedAbsoluteWall ? geometry.derivation.absoluteWall : Math.max(geometry.derivation.absoluteWall, provenInputTokens),
        provenInputTokens
      }
    }
  };
}
function formatWindowDerivationLine(inputTokens, result) {
  const reserveLabel = result.derivation.reserveSource === "wall_margin" ? "wall margin" : result.derivation.reserveSource === "none" ? "reserve" : "output reserve";
  return `${formatCompactTokens(inputTokens)} / ${formatCompactTokens(result.usableSoft)} usable · window ${formatCompactTokens(result.derivation.window)} · ${formatCompactTokens(result.derivation.reserve)} ${reserveLabel}`;
}
function formatWindowSource(result) {
  return result?.derivation.provenInputTokens ? `provider-measured floor (${result.derivation.windowSource})` : result?.derivation.windowSource ?? "unknown";
}
function formatCompactTokens(value) {
  if (Math.abs(value) >= 1e6) {
    return `${(value / 1e6).toFixed(1).replace(/\.0$/, "")}m`;
  }
  if (Math.abs(value) >= 1000) {
    return `${(value / 1000).toFixed(1).replace(/\.0$/, "")}k`;
  }
  return Math.round(value).toLocaleString();
}

// ../plugin/src/shared/models-dev-cache.ts
var MIN_SANE_LIMIT = 20000;
var MAX_SANE_LIMIT = 1e7;
var DEFAULT_CONTEXT_LIMIT = 200000;
function isSaneLimit(limit) {
  return typeof limit === "number" && limit >= MIN_SANE_LIMIT && limit <= MAX_SANE_LIMIT;
}
var rejectedModelLimitsSeen = new Set;
function logRejectedModelLimit(modelKey, field, value, fallback, kind = "window") {
  if (typeof value !== "number")
    return;
  const key = `${modelKey}|${value}`;
  if (rejectedModelLimitsSeen.has(key))
    return;
  rejectedModelLimitsSeen.add(key);
  if (kind === "window" && !isFinitePositive2(value)) {
    sessionLog2("global", `models-dev-cache: catalog gives no window for ${modelKey} (${field} ${value}); using ${fallback ?? "no usable limit"}`);
    return;
  }
  sessionLog2("global", `models-dev-cache: rejected ${field} ${value} for ${modelKey}; using ${fallback ?? "no usable limit"} instead`);
}
var catalogLimitIssues = new Map;
function rememberCatalogLimitIssue(issues, modelKey, field, value) {
  if (typeof value !== "number" || isSaneLimit(value))
    return;
  const fields = issues.get(modelKey) ?? new Map;
  fields.set(field, value);
  issues.set(modelKey, fields);
}
function belowFloorProducerHint(limit) {
  if (isSaneLimit(limit?.context) || isSaneLimit(limit?.input))
    return;
  const small = (value) => value !== undefined && Number.isInteger(value) && value > 0 && value < MIN_SANE_LIMIT;
  const context = small(limit?.context) ? limit.context : undefined;
  const input = small(limit?.input) ? limit.input : undefined;
  if (context === undefined && input === undefined)
    return;
  const output = limit?.output;
  return {
    context,
    input,
    output: output !== undefined && Number.isInteger(output) && output > 0 ? output : undefined
  };
}
var SEPARATE_OUTPUT_QUOTA_PROVIDERS = new Set([
  "google",
  "google-antigravity",
  "antigravity-cli"
]);
var MIN_PLAUSIBLE_CONTEXT_LIMIT2 = 1024;
var OUTPUT_RESERVE_CAP_RATIO2 = 0.25;
var outputReserveConfig;
var reserveClampLogSeen = new Set;
var apiCache = null;
var producerHints = new Map;
var producerModeHints = new Map;
var v2DraftModelLimits = new Map;
var v2DraftModelLimitLogged = new Set;
var persistSeedLoaded = false;
function persistFilePath() {
  return join(getMagicContextStorageDir(), `model-context-limits-${getHarness2()}.json`);
}
function loadPersistedApiCacheOnce() {
  if (persistSeedLoaded || apiCache !== null)
    return;
  persistSeedLoaded = true;
  try {
    const raw = readFileSync(persistFilePath(), "utf-8");
    const obj = JSON.parse(raw);
    const map = new Map;
    const issues = new Map;
    for (const [key, persisted] of Object.entries(obj)) {
      const limit = typeof persisted === "number" ? persisted : persisted.limit;
      const contextLimit = typeof persisted === "number" ? undefined : persisted.contextLimit;
      const inputLimit = typeof persisted === "number" ? undefined : persisted.inputLimit;
      const outputLimit = typeof persisted === "number" ? undefined : persisted.outputLimit;
      const vision = typeof persisted === "number" ? false : persisted.vision === true;
      rememberCatalogLimitIssue(issues, key, "persisted limit", limit);
      rememberCatalogLimitIssue(issues, key, "persisted contextLimit", contextLimit);
      rememberCatalogLimitIssue(issues, key, "persisted inputLimit", inputLimit);
      if (isSaneLimit(contextLimit) || isSaneLimit(limit)) {
        map.set(key, {
          limit: isSaneLimit(limit) ? limit : undefined,
          contextLimit: isSaneLimit(contextLimit) ? contextLimit : undefined,
          inputLimit: isSaneLimit(inputLimit) ? inputLimit : undefined,
          outputLimit: isFinitePositive2(outputLimit) ? outputLimit : undefined,
          vision
        });
      }
    }
    if (map.size > 0) {
      apiCache = map;
      sessionLog2("global", `models-dev-cache: seeded ${map.size} entries from persisted cache (cold start)`);
    }
    catalogLimitIssues = issues;
  } catch {}
}
function isFinitePositive2(value) {
  return typeof value === "number" && Number.isFinite(value) && value > 0;
}
function modelKeyLookupOrder(providerID, modelID) {
  const candidates = [...modelRefLookupOrder(`${providerID}/${modelID}`), modelID];
  const colon = modelID.lastIndexOf(":");
  if (colon > 0) {
    const bareModel = modelID.slice(0, colon);
    candidates.push(...modelRefLookupOrder(`${providerID}/${bareModel}`), bareModel);
  }
  return [...new Set(candidates)];
}
function resolveOutputReserve(providerID, modelID, config = outputReserveConfig) {
  if (typeof config === "number")
    return Number.isFinite(config) && config >= 0 ? config : undefined;
  if (!config)
    return;
  for (const candidate of modelKeyLookupOrder(providerID, modelID)) {
    const value = config[candidate];
    if (typeof value === "number" && Number.isFinite(value) && value >= 0)
      return value;
  }
  return Number.isFinite(config.default) && config.default >= 0 ? config.default : undefined;
}
function logReserveClampOnce(key, message) {
  if (reserveClampLogSeen.has(key))
    return;
  reserveClampLogSeen.add(key);
  sessionLog2("global", `models-dev-cache: ${message}`);
}
function setOutputReserveConfig(config) {
  outputReserveConfig = config;
}
function resolveLimit(limit, providerID, modelID, reserveConfig = outputReserveConfig) {
  if (!limit)
    return;
  const context = isFinitePositive2(limit.context) ? limit.context : undefined;
  const input = isFinitePositive2(limit.input) ? limit.input : undefined;
  if (input !== undefined && (context === undefined || input < context))
    return input;
  if (context === undefined)
    return;
  const configuredReserve = resolveOutputReserve(providerID, modelID, reserveConfig);
  let reserve;
  if (configuredReserve !== undefined) {
    reserve = configuredReserve;
  } else if (SEPARATE_OUTPUT_QUOTA_PROVIDERS.has(providerID)) {
    reserve = 0;
  } else {
    const output = isFinitePositive2(limit.output) ? limit.output : 0;
    const cap = context * OUTPUT_RESERVE_CAP_RATIO2;
    reserve = Math.min(output, cap);
    if (output > cap) {
      logReserveClampOnce(`cap|${providerID}/${modelID}|${context}|${output}`, `output reserve capped at 25% for ${providerID}/${modelID}: ${output} → ${cap}`);
    }
  }
  const floor = Math.max(MIN_PLAUSIBLE_CONTEXT_LIMIT2, context * 0.5);
  const maxReserve = Math.max(0, context - floor);
  if (reserve > maxReserve) {
    logReserveClampOnce(`floor|${providerID}/${modelID}|${context}|${reserve}`, `output reserve clamped for ${providerID}/${modelID}: ${reserve} → ${maxReserve} (usable floor ${floor})`);
    reserve = maxReserve;
  }
  return Math.floor(context - reserve);
}
function windowMetadata(providerID, modelID) {
  loadPersistedApiCacheOnce();
  return (getHarness2() === "opencode2" ? v2DraftModelLimits.get(`${providerID}/${modelID}`) : undefined) ?? lookupMetadataWithTagFallback(apiCache, providerID, modelID);
}
function getSdkWindowGeometry(providerID, modelID, detectedContextLimit, options) {
  const metadata = windowMetadata(providerID, modelID);
  if (!metadata)
    return;
  const rawContext = metadata.contextLimit ?? metadata.limit;
  const promptOnlyDetected = options?.detectedLimitProvenance === "prompt_only" && isFinitePositive2(detectedContextLimit) ? detectedContextLimit : undefined;
  const result = deriveWindowGeometry(providerID, modelID, {
    context: rawContext,
    input: metadata.inputLimit,
    output: metadata.outputLimit
  }, {
    outputReserveOverride: resolveOutputReserve(providerID, modelID),
    harness: options?.harness ?? "opencode",
    contextCap: promptOnlyDetected === undefined && isFinitePositive2(detectedContextLimit) ? detectedContextLimit : undefined
  });
  if (!result || promptOnlyDetected === undefined)
    return result;
  const usableSoft = isFinitePositive2(metadata.inputLimit) ? Math.min(promptOnlyDetected, result.usableSoft) : promptOnlyDetected;
  return {
    ...result,
    usableSoft,
    usableHard: Math.max(usableSoft, Math.min(result.usableHard, promptOnlyDetected))
  };
}
function getSdkContextLimit(providerID, modelID, detectedContextLimit, options) {
  if (options?.reservation !== "none") {
    return getSdkWindowGeometry(providerID, modelID, detectedContextLimit, {
      detectedLimitProvenance: options?.detectedLimitProvenance
    })?.usableSoft;
  }
  const metadata = windowMetadata(providerID, modelID);
  if (!metadata)
    return;
  const rawContext = metadata.contextLimit ?? metadata.limit;
  const promptOnlyDetected = options?.detectedLimitProvenance === "prompt_only" && isFinitePositive2(detectedContextLimit) ? detectedContextLimit : undefined;
  const context = promptOnlyDetected === undefined && isFinitePositive2(detectedContextLimit) && isFinitePositive2(rawContext) ? Math.min(rawContext, detectedContextLimit) : promptOnlyDetected === undefined && isFinitePositive2(detectedContextLimit) ? detectedContextLimit : rawContext;
  const inputCandidates = [metadata.inputLimit, promptOnlyDetected].filter(isFinitePositive2);
  const input = inputCandidates.length > 0 ? Math.min(...inputCandidates) : undefined;
  return resolveLimit({
    context,
    input,
    output: metadata.outputLimit
  }, providerID, modelID, options?.reservation === "none" ? 0 : undefined);
}
function modelSupportsVision(providerID, modelID) {
  loadPersistedApiCacheOnce();
  if (!apiCache)
    return false;
  const exact = apiCache.get(`${providerID}/${modelID}`);
  if (exact?.vision === true)
    return true;
  const colon = modelID.lastIndexOf(":");
  return colon > 0 ? apiCache.get(`${providerID}/${modelID.slice(0, colon)}`)?.vision === true : false;
}
function getSdkOutputLimit(providerID, modelID) {
  loadPersistedApiCacheOnce();
  return lookupMetadataWithTagFallback(apiCache, providerID, modelID)?.outputLimit;
}
function getSdkBelowFloorProducerHint(providerID, modelID) {
  const exact = `${providerID}/${modelID}`;
  const hintFor = (key) => producerHints.has(key) ? producerHints.get(key) : producerModeHints.get(key);
  const hint = hintFor(exact);
  if (hint !== undefined)
    return hint ?? undefined;
  const colon = modelID.lastIndexOf(":");
  return colon > 0 ? hintFor(`${providerID}/${modelID.slice(0, colon)}`) ?? undefined : undefined;
}
function getSdkInputLimit(providerID, modelID) {
  loadPersistedApiCacheOnce();
  if (!apiCache)
    return;
  const direct = apiCache.get(`${providerID}/${modelID}`)?.inputLimit;
  if (isSaneLimit(direct))
    return direct;
  const colon = modelID.indexOf(":");
  if (colon > 0) {
    const tagless = apiCache.get(`${providerID}/${modelID.slice(0, colon)}`)?.inputLimit;
    if (isSaneLimit(tagless))
      return tagless;
  }
  return;
}
function lookupMetadataWithTagFallback(cache, providerID, modelID) {
  if (!cache)
    return;
  const exact = cache.get(`${providerID}/${modelID}`);
  if (exact)
    return exact;
  const colonIdx = modelID.lastIndexOf(":");
  if (colonIdx > 0) {
    return cache.get(`${providerID}/${modelID.slice(0, colonIdx)}`);
  }
  return;
}

export { OPENCODE_OUTPUT_CAP, MIN_PLAUSIBLE_CONTEXT_LIMIT, catalogOutputReserve, deriveWindowGeometry, hasTrustedAbsoluteWall, applyProvenInputFloor, formatWindowDerivationLine, formatWindowSource, MAX_SANE_LIMIT, DEFAULT_CONTEXT_LIMIT, isSaneLimit, logRejectedModelLimit, belowFloorProducerHint, resolveOutputReserve, setOutputReserveConfig, getSdkWindowGeometry, getSdkContextLimit, modelSupportsVision, getSdkOutputLimit, getSdkBelowFloorProducerHint, getSdkInputLimit };
