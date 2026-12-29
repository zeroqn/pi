import {
  inRootAsyncContext2
} from "./index-4wr4v5zx.js";

// ../plugin/src/plugin/boot-quiet.ts
var BOOT_QUIET_MS = 120000;
var bootQuietUntilMs = 0;
function beginBootQuietPeriod(now = Date.now()) {
  if (bootQuietUntilMs === 0)
    bootQuietUntilMs = now + BOOT_QUIET_MS;
}
function bootQuietRemainingMs(now = Date.now()) {
  return Math.max(0, bootQuietUntilMs - now);
}
function scheduleAfterBootQuiet(task, additionalDelayMs = 0) {
  const timer = inRootAsyncContext2(() => setTimeout(task, bootQuietRemainingMs() + Math.max(0, additionalDelayMs)));
  timer.unref?.();
  return timer;
}
function setBootQuietPeriodForTests(startAtMs) {
  bootQuietUntilMs = startAtMs === null ? 0 : startAtMs + BOOT_QUIET_MS;
}

export { beginBootQuietPeriod, scheduleAfterBootQuiet, setBootQuietPeriodForTests };
