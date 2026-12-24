/**
 * Whether the `gh` PR playbooks run on this host: `ghFlows` from `pstack.jsonc` plus, under `"auto"`,
 * a cached probe of the `gh` binary itself.
 */
import { spawnSync } from "node:child_process";
import type { GhFlows } from "./config.ts";

export const GH_PROBE_TTL_MS = 30_000;

/** Whether `gh --version` succeeds on PATH. Never throws. */
export function detectGhCli(): boolean {
	try {
		return spawnSync("gh", ["--version"], { stdio: "ignore", timeout: 3000 }).status === 0;
	} catch {
		return false;
	}
}

/**
 * Probe `gh` at most once per `ttlMs`. The config is read once per session, so this cache's clock is
 * what notices an operator installing `gh` mid-session without spawning on every turn. `now` and
 * `probe` are injectable so tests never spawn.
 */
export function makeGhDetector(
	probe: () => boolean = detectGhCli,
	now: () => number = Date.now,
	ttlMs: number = GH_PROBE_TTL_MS,
): () => boolean {
	let probedAt = Number.NEGATIVE_INFINITY;
	let last = false;
	return () => {
		const at = now();
		if (at - probedAt >= ttlMs) {
			last = probe();
			probedAt = at;
		}
		return last;
	};
}

export function ghFlowsEnabled(mode: GhFlows | undefined, ghAvailable: boolean): boolean {
	if (mode === "on") return true;
	if (mode === "off") return false;
	return ghAvailable;
}
