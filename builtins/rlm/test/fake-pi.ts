/**
 * One fake `pi` for this package's tests.
 *
 * `spawn` reaches pi through a dynamic import, which is the only thing standing between these tests
 * and a real child session. Mocking it lets the delegation paths be exercised for real — statuses,
 * withdrawal, `send`, the child's own build options — instead of only through the extracted pieces.
 *
 * It lives in one module because `mock.module` replaces a module for the whole process and bun
 * resolves a specifier to a single factory no matter which test file registered it: two files that
 * each install their own fake do not coexist, and the loser fails on whatever its rival omitted
 * (measured: the entry's child spawn reaching `ModelRuntime`, which only the manager's fake carried).
 * One factory, installed by every file that needs it, with the seams they need between them.
 *
 * ## Why the state below is not module scope
 *
 * Registering a mock also invalidates modules already loaded, so a second test file that calls
 * {@link installFakePi} makes bun **evaluate this module again**: one whole-suite run holds two
 * instances of it (measured 2026-12-11 — `bun test test/children.test.ts test/status.test.ts` loads
 * it twice). Module scope would then be per instance, and the children file would arm a held turn in
 * one instance while its own `releaseTurnNow()` read the other, armed by nothing: 23 cross-file
 * failures, with every file passing alone. The mutable state therefore lives on a process-global
 * slot — the same rendezvous the extensions themselves use — so every instance shares one.
 */
import { mock } from "bun:test";

const STATE_SYMBOL = Symbol.for("pi-rlm:fake-pi");

function hold(): Promise<void> {
	return new Promise<void>((resolve) => {
		state.releaseTurn = resolve;
	});
}

type FakeState = {
	/** Every option bag the manager handed pi, so a test can read what a child was actually built with. */
	capturedSessionOptions: any[];
	/** Every option bag given to `DefaultResourceLoader` — where a child's appended prompt is decided. */
	capturedLoaderOptions: any[];
	/** What a spawned child's session reports as its entries (rlm-wait ticket 01). */
	childEntries: unknown[];
	releaseTurn: (() => void) | null;
	turnBehavior: () => Promise<void>;
	/** Every child session `dispose()`d, by its session file — what a stop's teardown must reach. */
	disposedSessions: string[];
	/** Every `session_shutdown` a disposed session emitted, by reason. */
	shutdownReasons: string[];
	shutdownBehavior: () => Promise<void>;
	sessionCounter: number;
};

function createState(): FakeState {
	return {
		capturedSessionOptions: [],
		capturedLoaderOptions: [],
		childEntries: [],
		releaseTurn: null,
		turnBehavior: hold,
		disposedSessions: [],
		shutdownReasons: [],
		shutdownBehavior: async () => {},
		sessionCounter: 0,
	};
}

function stateSlot(): FakeState {
	const holder = globalThis as Record<symbol, unknown>;
	const existing = holder[STATE_SYMBOL];
	if (existing !== undefined && existing !== null) return existing as FakeState;
	const created = createState();
	holder[STATE_SYMBOL] = created;
	return created;
}

const state = stateSlot();

/** Every option bag the manager handed pi, so a test can read what a child was actually built with. */
export const capturedSessionOptions: any[] = state.capturedSessionOptions;

/** Every option bag given to `DefaultResourceLoader` — where a child's appended prompt is decided. */
export const capturedLoaderOptions: any[] = state.capturedLoaderOptions;

/**
 * Seed the entries the next spawned child's session reports. A child's *answer* is read from exactly
 * this source (rlm-wait ticket 01), so a test that wants a join to find one seeds it here.
 */
export function setChildEntries(entries: unknown[]): void {
	state.childEntries = entries;
}

/** The next turn blocks until released — the default. */
export function holdTurn(): void {
	state.turnBehavior = hold;
	state.releaseTurn = null;
}

/** The next turn finishes on its own. */
export function completeTurn(): void {
	state.turnBehavior = async () => {};
	state.releaseTurn = null;
}

/** The next turn does whatever the test needs (a failure, a no-op, a hold of its own). */
export function setTurnBehavior(behavior: () => Promise<void>): void {
	state.turnBehavior = behavior;
	state.releaseTurn = null;
}

/** Let the blocked turn finish. */
export function releaseTurnNow(): void {
	state.releaseTurn?.();
	state.releaseTurn = null;
}

/** Every child session `dispose()`d, by its session file — what a stop's teardown must reach. */
export const disposedSessions: string[] = state.disposedSessions;

/** Every `session_shutdown` a disposed session emitted, by reason. */
export const shutdownReasons: string[] = state.shutdownReasons;

/**
 * What a disposed session's `session_shutdown` emit does. A held emit is how a test proves a stop is
 * **detached**: the teardown's only unbounded step is the child's own handler, and a stop must not wait
 * for it (`.scratch/rlm-stop` ticket 03; a monty-spinning child never lets `abort()` resolve at all).
 */
export function setShutdownBehavior(behavior: () => Promise<void>): void {
	state.shutdownBehavior = behavior;
}

/**
 * Each spawned child gets its own session file. The tree rlm now walks is made of these strings, so a
 * constant would collapse every child onto one node (`parent_session_file`, ticket 04).
 */
export function resetFakeSessions(): void {
	state.disposedSessions.length = 0;
	state.shutdownReasons.length = 0;
	state.sessionCounter = 0;
	state.shutdownBehavior = async () => {};
}

export function installFakePi(): void {
	mock.module("@earendil-works/pi-coding-agent", () => ({
		SettingsManager: { create: () => ({}) },
		ModelRuntime: { create: () => ({}) },
		DefaultResourceLoader: class {
			constructor(options: any) {
				state.capturedLoaderOptions.push(options);
			}
			async reload() {}
		},
		SessionManager: { create: () => ({ appendCustomEntry() {} }) },
		createAgentSession: async (options: any) => {
			state.capturedSessionOptions.push(options);
			const sessionFile = `/tmp/child-${++state.sessionCounter}.jsonl`;
			// pi's `AgentSession.messages` is a live array of the child's **model** messages, each with an
			// epoch-ms `timestamp` — what the staleness floor reads. A spawned child always has at least
			// its prompt, and a held turn adds nothing.
			const messages: Array<Record<string, unknown>> = [{ role: "user", timestamp: Date.now() }];
			return {
				session: {
					sessionFile,
					messages,
					model: null,
					sessionManager: { getEntries: () => state.childEntries },
					bindExtensions: async () => {},
					prompt: () => state.turnBehavior(),
					followUp: async () => {},
					abort: async () => {},
					// `disposeChildSession` tells the child's own extensions first, through exactly this
					// property (pi does not export the emitter).
					extensionRunner: {
						hasHandlers: () => true,
						emit: async (event: any) => {
							state.shutdownReasons.push(String(event?.reason));
							await state.shutdownBehavior();
						},
					},
					dispose: () => {
						state.disposedSessions.push(sessionFile);
					},
				},
			};
		},
	}));
}
