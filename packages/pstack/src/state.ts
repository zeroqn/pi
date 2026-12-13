/**
 * What a session carries: whether the mode is on, and how many loop continuations are left.
 *
 * Both are persisted as session entries, so a resumed session keeps them (ticket *Is pstack a mode*). The
 * entry types are quoted by the tests and by the acceptance bar.
 */
import { resolve } from "node:path";

import type { PstackConfig } from "./config.ts";

export const MODE_ENTRY = "pstack-mode";
export const LOOP_ENTRY = "pstack-loop";

export type SessionState = {
	mode: boolean;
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

/** The session's identity: its file, or a stable per-process stand-in for an unpersisted session. */
const unpersisted = new WeakMap<object, string>();
let nextUnpersisted = 0;

export function sessionKey(ctx: unknown): SessionKey {
	const manager = (ctx as { sessionManager?: { getSessionFile?: () => string | undefined } } | null)?.sessionManager;
	let file: string | undefined;
	try {
		file = manager?.getSessionFile?.();
	} catch {
		file = undefined;
	}
	if (typeof file === "string" && file.length > 0) return resolve(file);
	const anchor = (manager ?? ctx ?? {}) as object;
	let key = unpersisted.get(anchor);
	if (key === undefined) {
		nextUnpersisted += 1;
		key = `pstack-unpersisted#${nextUnpersisted}`;
		unpersisted.set(anchor, key);
	}
	return key;
}

const states = new Map<SessionKey, SessionState>();

/**
 * This session's state, created on first use. A fresh session starts in the mode: `/pstack off` writes
 * the entry that turns it off, a resume reads that entry back, and `--no-pstack` starts a launch out of
 * it.
 */
export function stateFor(key: SessionKey): SessionState {
	const existing = states.get(key);
	if (existing) return existing;
	const created: SessionState = { mode: true, loop: undefined, loaded: false };
	states.set(key, created);
	return created;
}

export function forget(key: SessionKey): void {
	states.delete(key);
}

type Entry = { type?: unknown; customType?: unknown; data?: unknown };

/** Rebuild a session's state from its own transcript, after a resume or a fork. */
export function restoreFrom(key: SessionKey, entries: readonly Entry[]): SessionState {
	const state = stateFor(key);
	for (const entry of entries) {
		if (entry.type !== "custom") continue;
		if (entry.customType === MODE_ENTRY) {
			const data = entry.data as { on?: unknown } | undefined;
			if (typeof data?.on === "boolean") state.mode = data.on;
		}
		if (entry.customType === LOOP_ENTRY) {
			const data = entry.data as { max?: unknown; left?: unknown; goal?: unknown } | undefined;
			if (typeof data?.max === "number" && typeof data.left === "number") {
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

/** Everything the transcript needs to rebuild this state. */
export function entriesToPersist(state: SessionState): Array<{ type: string; data: unknown }> {
	const out: Array<{ type: string; data: unknown }> = [{ type: MODE_ENTRY, data: { on: state.mode } }];
	if (state.loop) out.push({ type: LOOP_ENTRY, data: { ...state.loop } });
	return out;
}
