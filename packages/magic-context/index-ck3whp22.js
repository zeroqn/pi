import {
  log2
} from "./index-cmjan4v7.js";
import {
  getSdkWindowGeometry,
  getSdkContextLimit,
  getSdkInputLimit
} from "./index-v0428xk1.js";
import {
  localBudget,
  calibrationForModelKey
} from "./index-1vkx1s1w.js";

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

export { deriveTriggerBudget, deriveHistorianChunkTokens, resolveKnownHistorianContextLimit, resolveHistorianProducerLimits, resolveHistorianContextLimit, producerSourceLocalBudget };
