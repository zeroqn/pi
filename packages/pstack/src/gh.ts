/**
 * Whether the `gh` PR playbooks run on this host: `ghFlows` from `pstack.jsonc` plus, under `"auto"`,
 * a cached probe of the `gh` binary itself.
 */
import { execFile } from "node:child_process";
import type { GhFlows } from "./config.ts";

export const GH_PROBE_TTL_MS = 30_000;

/** Whether `gh --version` succeeds on PATH. Never rejects. */
export async function detectGhCli(): Promise<boolean> {
	return new Promise((resolve) => {
		try {
			execFile("gh", ["--version"], { timeout: 3000 }, (error) => resolve(error === null));
		} catch {
			resolve(false);
		}
	});
}

/**
 * Probe `gh` at most once per `ttlMs`. The in-flight or resolved probe is cached, so concurrent
 * callers share one spawn and cache hits resolve without probing. The config is read once per
 * session, so this cache's clock is what notices an operator installing `gh` mid-session without
 * spawning on every turn. `now` and `probe` are injectable so tests never spawn.
 */
export function makeGhDetector(
	probe: () => boolean | Promise<boolean> = detectGhCli,
	now: () => number = Date.now,
	ttlMs: number = GH_PROBE_TTL_MS,
): () => Promise<boolean> {
	let probedAt = Number.NEGATIVE_INFINITY;
	let cached: Promise<boolean> | undefined;
	return () => {
		const at = now();
		if (cached && at - probedAt < ttlMs) return cached;
		probedAt = at;
		let next: boolean | Promise<boolean>;
		try {
			next = probe();
		} catch {
			next = false;
		}
		cached = Promise.resolve(next).then(
			(value) => Boolean(value),
			() => false,
		);
		return cached;
	};
}

export function ghFlowsEnabled(mode: GhFlows | undefined, ghAvailable: boolean): boolean {
	if (mode === "on") return true;
	if (mode === "off") return false;
	return ghAvailable;
}
