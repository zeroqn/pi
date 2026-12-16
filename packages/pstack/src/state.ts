/**
 * What a session carries: the active workflow, and how many loop continuations are left.
 *
 * Both are persisted as session entries, so a resumed session keeps them (ticket *Is pstack a mode*). The
 * entry types are quoted by the tests and by the acceptance bar.
 */
import type { PstackConfig } from "./config.ts";

export const MODE_ENTRY = "pstack-mode";
export const LOOP_ENTRY = "pstack-loop";

export type Mode = "off" | "poteto" | "wayfinder";

export type SessionState = {
	mode: Mode;
	child: boolean;
	loop: { max: number; left: number; goal: string } | undefined;
	/** Set once the config has been read for this session. */
	loaded: boolean;
	/** The config as read at the first turn: a hand edit lands next session, never mid-session. */
	config?: PstackConfig;
	/** Loader warnings, printed once in the section. */
	warnings?: string[];
	/** The last human prompt, restated by the loop guard. */
	goal?: string;
};

export type SessionKey = string;

export { sessionKey } from "../../../builtins/host-bridge/src/convention.ts";

const states = new Map<SessionKey, SessionState>();

/**
 * This session's state, created on first use. A fresh session starts in the mode: `/pstack off` writes
 * the entry that turns it off, a resume reads that entry back, and `--no-pstack` starts a launch out of
 * it.
 */
export function stateFor(key: SessionKey): SessionState {
	const existing = states.get(key);
	if (existing) return existing;
	const created: SessionState = { mode: "poteto", child: false, loop: undefined, loaded: false };
	states.set(key, created);
	return created;
}

export function modeFor(key: SessionKey): Mode | undefined {
	return states.get(key)?.mode;
}

export function forget(key: SessionKey): void {
	states.delete(key);
}

type Entry = { type?: unknown; customType?: unknown; data?: unknown };

/** Rebuild a session's state from its own transcript, after a resume or a fork. */
export function restoreFrom(key: SessionKey, entries: readonly Entry[], initial: Mode = "poteto"): SessionState {
	const state = stateFor(key);
	state.mode = initial;
	state.loop = undefined;
	for (const entry of entries) {
		if (entry.type !== "custom") continue;
		if (entry.customType === MODE_ENTRY) {
			const data = entry.data as { on?: unknown; workflow?: unknown } | undefined;
			if (typeof data?.on === "boolean") {
				state.mode = !data.on ? "off" : data.workflow === "wayfinder" ? "wayfinder" : "poteto";
			}
		}
		if (entry.customType === LOOP_ENTRY) {
			const data = entry.data as { max?: unknown; left?: unknown; goal?: unknown } | undefined;
			if (data?.left === 0) state.loop = undefined;
			else if (typeof data?.max === "number" && typeof data.left === "number") {
				state.loop = {
					max: data.max,
					left: data.left,
					goal: typeof data.goal === "string" ? data.goal : "",
				};
			}
		}
	}
	return state;
}

/** Keep the old on/off entry readable by earlier hosts. */
export function modeData(mode: Mode) {
	return mode === "wayfinder" ? { on: true, workflow: mode } : { on: mode === "poteto" };
}

/** Everything the transcript needs to rebuild this state. */
export function entriesToPersist(state: SessionState): Array<{ type: string; data: unknown }> {
	const out: Array<{ type: string; data: unknown }> = [{ type: MODE_ENTRY, data: modeData(state.mode) }];
	if (state.loop) out.push({ type: LOOP_ENTRY, data: { ...state.loop } });
	return out;
}
