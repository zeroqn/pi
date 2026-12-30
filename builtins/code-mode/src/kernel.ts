/**
 * The kernel: a monty session (pool, checkout, mounts), the prelude it is fed, the journal
 * and dump that outlive it, mid-feed rotation when the suspension budget nears its ceiling,
 * the host functions it reaches the host with, and the `python` tool that drives all of it.
 *
 * Everything agent-shaped has left (map ticket 03's table): children, notices, the owner seams,
 * the RSI seam, the skills block and the web hook are contributions now. What
 * stays is the sandbox and its durability — and two things the kernel *asks for* rather than
 * owns: the provenance rule (`provenance`) and a notice sink (`onNotice`).
 */
import { execFile } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import type * as MontyModule from "@pydantic/monty/node";
import { createBackgroundManager } from "./background";
import { BASE_HOST_FNS, budgetEnded, foregroundBudgetEnded, type Ledger, type KernelHandleCore, type MountMode, type Notice, type Provenance } from "./contract";
import { makeHost, bind, plainArgs, hostDeclarers, ownsProcess, DEFAULT_FOREGROUND_SECONDS, FOREGROUND_BUDGET_SECONDS, FOREGROUND_BUDGET_EXEMPT, HOST_PATIENCE_SECONDS, type Attachment, type CallDeclaration, type HostDeclarer } from "./host";
import { appendJournal, readJournal, readJournals, recordingHost, replayHost, restoredLine } from "./journal";
import type { CellRecord, HostCallRecord, HostFns, RestoreReport } from "./journal";
import { clientVersion, loadMonty } from "./monty";
import { spill, truncate } from "./output";
import { prelude } from "./prelude";
import { remedyFor } from "./remedy";
import { renderValue } from "./render";
import { shellProblem } from "./shell";
import { withToolDispatch } from "./tool-host";
import { createForegroundLedger, createProcessRegistry } from "./foreground";
import { errorText } from "./util";

// ---------------------------------------------------------------------------
// The kernel's suspension budget (see ../../kernel-budget/acceptance.md)
// ---------------------------------------------------------------------------

/**
 * monty's per-checkout host-round-trip budget. Every `bash`/`find`/`os` call, every name
 * lookup and every future resolution is one suspension, counted for the whole session;
 * when it runs out the pool aborts every later feed on its first suspension, so a session
 * that reaches it can no longer make progress.
 */
export const MAX_SUSPENSIONS = 100_000;
/**
 * Where the kernel rotates to a fresh checkout — proactively, with the last tenth held back as
 * headroom for the cell in flight and for a rotation that has to be retried.
 *
 * The rule is a function because the *derivation* is the thing worth testing, and testing it at
 * 90 000 suspensions is a twenty-minute run: `createKernel` takes an optional `limits`, whose
 * default is the constant above, so a test can drive the same code at 100. Nothing in production
 * passes it — there is still one number, and no environment knob to drift out of sync with it.
 */
export function rotateAtFor(maxSuspensions: number): number {
	return Math.floor(maxSuspensions * 0.9);
}
export const ROTATE_AT = rotateAtFor(MAX_SUSPENSIONS);
/** The reserve, split into retry steps so a broken rotation cannot retry per suspension. */
export const ROTATE_BACKOFF = Math.max(1, Math.floor((MAX_SUSPENSIONS - ROTATE_AT) / 8));
/** Consecutive failed rotations after which rotation stops until the next turn. */
export const ROTATE_FAILURE_CAP = 3;

/**
 * The protocol each monty release speaks and the oldest it still serves, read from
 * `crates/monty-proto/src/lib.rs` (`PROTOCOL_VERSION` / `MIN_SUPPORTED_PROTOCOL_VERSION`) at
 * each tag. The handshake is a *range*, not an equality: 1.4.0 serves 5-6, 1.5.0 serves 7,
 * 1.6.0 serves 7-8, and 1.7.0-beta.1 serves 7-9 with the final 1.7.0 unchanged there (protocol 9,
 * minimum 7) — so a 1.6.0 client (protocol 8) drives either 1.7.0 worker, and the equality test
 * this replaces refused exactly that pair.
 *
 * Why a table and not a query: neither side publishes its protocol on the CLI or in the
 * JavaScript package (`--version` prints a release name only), so the numbers have to be
 * written down. An unlisted release is *not* refused here — the handshake reports the truth,
 * and guessing could refuse a pair that works.
 */
export const MONTY_PROTOCOLS: Record<string, { speaks: number; serves: number }> = {
	"1.4.0": { speaks: 6, serves: 5 },
	"1.5.0": { speaks: 7, serves: 7 },
	"1.6.0": { speaks: 8, serves: 7 },
	"1.7.0-beta.1": { speaks: 9, serves: 7 },
	"1.7.0": { speaks: 9, serves: 7 },
};

/**
 * Why this client cannot drive this worker, or `null` when the pair is inside the worker's
 * range — or when either release is not in {@link MONTY_PROTOCOLS}, which defers to the
 * handshake rather than guessing.
 */
export function protocolProblem(clientRelease: string | null, workerReport: string): string | null {
	if (!clientRelease) return null;
	const worker = workerReport.replace(/^monty-runtime\s+/, "").trim();
	const client = MONTY_PROTOCOLS[clientRelease];
	const served = MONTY_PROTOCOLS[worker];
	if (!client || !served) return null;
	if (client.speaks >= served.serves && client.speaks <= served.speaks) return null;
	return `client ${clientRelease} speaks protocol ${client.speaks}, and worker ${workerReport} serves ${served.serves} to ${served.speaks} — point MONTY_BIN at a worker whose range includes protocol ${client.speaks}`;
}

/**
 * A span of seconds as this kernel's notices print it: `45s`, `12m`, `1h`.
 *
 * One definition, so a notice and the guideline that describes it cannot drift apart. rlm's footer
 * has its own for the same reason, and cannot import this one: the packages share no code
 * (`contract.ts`'s rule).
 */
function spanText(seconds: number): string {
	const value = Math.max(0, Math.round(seconds));
	if (value < 60) return `${value}s`;
	if (value < 3600) {
		const minutes = Math.floor(value / 60);
		const remainder = value % 60;
		return remainder > 0 ? `${minutes}m${remainder}s` : `${minutes}m`;
	}
	const hours = Math.floor(value / 3600);
	const minutes = Math.floor((value % 3600) / 60);
	return minutes > 0 ? `${hours}h${minutes}m` : `${hours}h`;
}

/** A duration for a background completion notice: one decimal second below a minute, then `XmYs` / `XhYm`. */
function statsDuration(ms: number): string {
	const seconds = Math.max(0, ms) / 1000;
	if (seconds < 60) return `${seconds.toFixed(1)}s`;
	const total = Math.floor(seconds);
	if (total < 3600) return `${Math.floor(total / 60)}m${total % 60}s`;
	return `${Math.floor(total / 3600)}h${Math.floor((total % 3600) / 60)}m`;
}

/** A byte count for a background completion notice: `B`, `KB` or `MB`. */
function statsBytes(bytes: number): string {
	const value = Math.max(0, Number(bytes) || 0);
	if (value < 1024) return `${Math.round(value)} B`;
	if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KB`;
	return `${(value / (1024 * 1024)).toFixed(1)} MB`;
}

/**
 * How long one **feed** — one cell — may execute before monty stops it. An hour.
 *
 * `.scratch/long-work/issues/07-what-ends-a-cell.md`. A cell that makes no host call is invisible to
 * everything else the kernel owns: {@link MAX_SUSPENSIONS} counts suspensions (a spin makes none),
 * rotation needs a suspension to snapshot at, and `activity()` can only report `cell_running`. On
 * 2026-10-09 a `bun test` that looked like thirty seconds held a cell for nineteen minutes at 39.8 %
 * CPU and 4.78 GB; a spin is that shape with nothing to name.
 *
 * monty's own doctrine is the two-layer one. `maxFeedDurationSecs` is the **in-sandbox** limit, and
 * its expiry raises a *catchable* `TimeoutError` in the cell while the kernel survives
 * (`@pydantic/monty` `dist/pool.d.ts:96-118`). The pool's `feedDurationLimitGrace` — left at its
 * **default of one second**, deliberately, so there is one number to tune — is the host backstop that
 * kills the worker when the in-sandbox check cannot fire (it only runs at interpreter checkpoints,
 * `pool.d.ts:25-34`); that surfaces as `MontyCrashedError{timedOut: true}` and takes the kernel's
 * existing crash path. `requestTimeout` stays **off**: it is the vendor's backstop for code that wedges
 * the interpreter itself, which is a different failure from a long cell.
 *
 * The clock runs only while sandboxed code executes, so a `time.sleep` loop is **not** bounded by this
 * — deliberately. `maxTotalSleepSecs` would catch it, cumulatively and uncatchably, and would end a
 * long-lived kernel's honest patience with it. A sleeper's problem is visibility, not a kill.
 *
 * An hour because the longest legitimate cell on record in this repo is 30.1 minutes (`rlm-stop`'s
 * acceptance run), so thirty would have killed honest work. And it is a *cell's* budget, not a call's:
 * a call's bound is `timeout=`, which the model declares for itself.
 */
export const MAX_FEED_SECONDS = 3600;
/**
 * What a dead cell's already-settled host calls mean for the kernel that replaces it.
 *
 * Measured 2026-11-22 with the real kernel and the real rlm host functions: a cell killed *after*
 * `await rlm_spawn(...)` returned a child is never journaled (`if (!failure) journalCell(...)` below),
 * so the next kernel has no handle — while the child exists and only `await rlm.list()` can name it.
 * A call that returned already did its work on the host, and the call in flight at the kill may
 * finish there too; neither result survives, because the cell that would own the record never
 * completed. Naming the calls is what makes the effect re-derivable instead of invisible.
 */
export function lostCallNote(names: string[]): string {
	const unique = [...new Set(names)];
	if (unique.length === 0) return "";
	const named = unique.length > 4 ? `${unique.slice(0, 4).join(", ")}, and ${unique.length - 4} more` : unique.join(", ");
	return `# This cell had already made ${unique.length === 1 ? "a host call" : "host calls"} (${named}) when it died. What they did on the host still stands, and the call it was waiting on may have finished there too.\n# No result was journaled, so the next kernel has no value for them — re-read what matters through the host function that answers for it.\n`;
}

/**
 * What the model is told when a cell's kernel had to be dropped mid-cell — two causes, two sentences.
 *
 * A protocol error is a bug's shape; a **timed-out** worker is a cell that ran past its feed budget
 * (`long-work` ticket 07). A model told the wrong one draws the wrong lesson, which is also why the
 * abort path says the process group was killed rather than abandoned.
 *
 * `calls` is `cellCalls` at the moment of the drop: the host calls this cell had already settled.
 */
export function rebuildNote(timedOut: boolean, calls: string[] = []): string {
	const cause = timedOut
		? "# the cell ran past its feed budget and the kernel has been dropped; this cell's work is lost.\n# The next cell rebuilds it from the journal and the scratch.\n"
		: "# the kernel died with a monty protocol error and has been dropped; this cell's work is lost.\n# The next cell rebuilds it from the journal and the scratch.\n";
	return cause + lostCallNote(calls);
}

/** Every checkout, so the limits are stated once. */
export const CHECKOUT_LIMITS = {
	maxMemory: 1_000_000_000,
	maxSuspensions: MAX_SUSPENSIONS,
	maxFeedDurationSecs: MAX_FEED_SECONDS,
};
/**
 * monty 1.0's sleep policy, stated here for the reason the limits are: there is one fact.
 *
 * `time.sleep`/`asyncio.sleep` in a cell are **system** sleeps the pool worker performs, and
 * monty's default `sleepSystemMax` is 10 seconds and *silently truncates*: measured against the
 * pinned worker, `time.sleep(15)` returns in 10.0s with no error, which turns a wait the model
 * asked for into a shorter one it cannot see. `Infinity` lifts the cap (monty's own encoding
 * accepts it), so a cell waits as long as it asked.
 *
 * A sleep is still a host round trip, so each one is one suspension against
 * {@link MAX_SUSPENSIONS} — the same cost as any other call, and the reason a tight
 * `sleep`-poll loop is a budget matter rather than a free wait.
 */
export const CHECKOUT_OS_POLICY = { sleep: "call_host" } as const;
const MAX_LIVE_BACKGROUND = 8;

/**
 * The host calls a cell has made that monty is still holding as **futures**.
 *
 * Every promise-returning host call is registered by monty's driver against a call id, and a
 * dump carries the ids the worker still waits on but *not* the promises themselves — those live
 * in the driver that answered the call. A rotated session gets a fresh driver, so any id the
 * restored state still refers to is one it has never seen: `worker reported unknown pending call
 * id N`, a `ProtocolError` that poisons the new session.
 *
 * `FutureSnapshot` is the case where *every* sandbox task is blocked on a future, which is why
 * the guard skips it — but it is not the only way to hold one. A concurrent cell
 * (`asyncio.gather`) suspends on a second task's host call while the first promise is still
 * outstanding, and that suspension is a plain `FunctionSnapshot`; rotating there breaks the cell
 * too. So rotation needs the chain to *prove* the driver's map is empty, and this is the only
 * proof the client API offers: monty deletes every future that was already settled when a
 * `resolveFutures` pass ran, so a pass that was asked about at least as many ids as there are
 * outstanding calls — with all of them settled before the pass started — leaves nothing behind.
 *
 * Reading the flags strictly *before* the pass is what makes it sound: a call that settles while
 * the pass runs may or may not have been in the filter, and only the ones settled beforehand are
 * certainly delivered. Over-counting only defers a rotation; under-counting breaks the cell.
 */
function newHostChain() {
	const pending: Array<{
		settled: boolean;
		name: string;
		startedAt: number;
		startedMonotonic: number;
		timeout_s: number | null;
		detail?: string;
	}> = [];
	let lastStartedAt: number | null = null;
	return {
		/** Every host call, before its promise reaches monty — with the declaration it made. */
		answer(name: string, declared?: CallDeclaration | null): (typeof pending)[number] {
			const nowMs = Date.now();
			lastStartedAt = nowMs;
			const call = {
				settled: false,
				name,
				startedAt: nowMs,
				startedMonotonic: performance.now(),
				timeout_s: declared?.timeout_s ?? null,
				...(declared?.detail ? { detail: declared.detail } : {}),
			};
			pending.push(call);
			return call;
		},
		/** Everything still in flight, oldest first: what a reader wants to know it is waiting on. */
		outstanding(): Array<(typeof pending)[number]> {
			return pending.filter((call) => !call.settled);
		},
		/** True only when nothing is outstanding, so a dump of this chain can be reloaded. */
		empty(): boolean {
			return pending.length === 0;
		},
		/** Newest call start, retained after the call settles so quiet evidence cannot miss a short call. */
		lastStartedAt(): number | null {
			return lastStartedAt;
		},
		/** What a `resolveFutures` pass knows as it starts; monty's filter runs after this. */
		passStart(asked: number): { asked: number; count: number; allSettled: boolean } {
			return { asked, count: pending.length, allSettled: pending.every((call) => call.settled) };
		},
		/** The pass delivered every future that was done, so a full account empties the chain. */
		passEnd(pass: { asked: number; count: number; allSettled: boolean }): void {
			if (pass.asked >= pass.count && pass.allSettled) pending.length = 0;
		},
		/** A rotation (or an abort recovery) hands the work to a driver with an empty map. */
		reset(): void {
			pending.length = 0;
		},
	};
}

/** The kernel's one chain: created once, reset whenever the session it describes is replaced. */
type HostChain = ReturnType<typeof newHostChain>;

/**
 * Wraps the host surface so the chain sees every call and its settle. Deliberately **not**
 * `async`: monty has to receive the very promise its driver registers as a future, and the settle
 * handler has to be attached before monty's own so the flag is never behind it.
 */
function countHostCalls(host: HostFns, chain: HostChain, declarers: Record<string, HostDeclarer>): HostFns {
	const wrapped: HostFns = {};
	for (const [name, fn] of Object.entries(host)) {
		const wrapper = (...args: unknown[]): Promise<unknown> => {
			// Read here, **synchronously and from the arguments**, before anything runs: the alternative —
			// the callee writing into a slot the counter opened — silently loses its declaration the
			// moment an `async` wrapper (a guard's) sits between the two (`.scratch/rlm-stop`, found live
			// 2026-10-09). The declarer must be total, or a malformed call's own error would be replaced.
			const declared = declarers[name]?.(args);
			const returned = fn(...args);
			// monty registers a future only for a thenable, so a sync return never reaches the
			// driver's map and must not be counted — the count has to match that set exactly.
			if (isThenable(returned)) {
				const call = chain.answer(name, declared);
				const settled = () => {
					call.settled = true;
				};
				returned.then(settled, settled);
			}
			return returned as Promise<unknown>;
		};
		Object.defineProperty(wrapper, "name", { value: name });
		wrapped[name] = wrapper;
	}
	return wrapped;
}

function isThenable(value: unknown): value is Promise<unknown> {
	return typeof (value as { then?: unknown } | null)?.then === "function";
}

/** How many futures a `resolveFutures` pass was asked about, defensively. */
function pendingCount(snap: { pendingCallIds?: unknown }): number {
	return Array.isArray(snap.pendingCallIds) ? snap.pendingCallIds.length : 0;
}

type MontyPool = Awaited<ReturnType<typeof MontyModule.Monty.create>>;

/** What the entry needs from a mounted kernel, beyond `KernelHandleCore`. */
export type Kernel = KernelHandleCore & {
	/** The tool body. `ctx` comes from the tool call, as it always did; `signal` too, when pi gave one. */
	execute: (
		params: { code: string },
		onUpdate: unknown,
		ctx: unknown,
		signal?: AbortSignal,
	) => Promise<unknown>;
	/** The kernel's own `session_start` work: background records restored read-only, then
	 * the preflight. Returns the problems, which the entry reports (ticket 03, C7). */
	startSession: (ctx: unknown) => Promise<string[]>;
	/** `agent_end`: a new turn is a fresh chance to rotate, and the kernel is dumped. */
	endTurn: () => Promise<void>;
	/** Dump, stop the background handles, close the checkout and the pool. Code mode owns
	 * this end to end (ticket 01 §6); nothing waits on rlm's handler or is waited on by it. */
	shutdown: () => Promise<void>;
};

/**
 * The session file as an absolute host path. pi hands it over exactly as it was
 * configured, so `--session-dir sessions` yields `sessions/<id>.jsonl` — relative, and
 * monty refuses a relative *virtual* path. Every derived path (scratch, journal, dump) is
 * built from this one. rlm keeps its own three-line copy for provenance; the *key* a
 * kernel is mounted under comes from `contract.ts`.
 */
export function sessionFilePath(ctx: any): string | undefined {
	const file: string | undefined = ctx?.sessionManager?.getSessionFile?.();
	return file ? resolve(file) : undefined;
}

/**
 * Where a session's scratch lives — and, for a fork, where its source's does, which is why this is
 * a pure function of the session file and the workspace root rather than a kernel local: both
 * callers have to agree on the path.
 *
 * Beside the session file, unless that sits inside the workspace. monty 1.0 refuses two mounts
 * whose host directories nest ("overlapping mounts cannot both be registered" —
 * `limitations/filesystem.md`, because the stricter mount's mode could be bypassed through the
 * other's spelling), and a session file inside the workspace puts a read-write scratch inside the
 * workspace mount. The fallback is keyed by the session file, not the process, so a resume finds
 * the same one.
 */
export function scratchPathFor(sessionFile: string, root: string): string {
	const beside = `${sessionFile}.scratch`;
	if (!nestsWith(beside, root)) return beside;
	return scratchOutside(createHash("sha256").update(beside).digest("hex").slice(0, 16), root);
}

/**
 * A scratch directory outside `root`, under a name derived from `key`.
 *
 * The temp dir is the obvious home, but it is not necessarily outside the workspace: a repo-local
 * `TMPDIR` — direnv, a container, a build shell, or a hand-set one — puts the escape hatch inside
 * the very mount it is escaping, and then *both* mounts nest and no cell can run at all. Home is
 * the next place that is normally outside a project; if even that nests, say so, because the fix is
 * the caller's to make and monty's own message ("overlapping mounts cannot both be registered")
 * does not name it.
 */
function scratchOutside(key: string, root: string): string {
	const bases = [tmpdir(), join(homedir(), ".cache")];
	for (const base of bases) {
		const candidate = join(base, "pi-code-mode-scratch", key);
		if (!nestsWith(candidate, root)) return candidate;
	}
	throw new Error(
		`code mode cannot place a scratch directory outside the workspace ${root}: ` +
			bases.map((base) => join(base, "pi-code-mode-scratch")).join(" and ") +
			" both nest with it. Point TMPDIR (or HOME) at a directory outside the workspace.",
	);
}

/** monty's own overlap rule: equal, or one host path inside the other — `/a/bc` is not inside `/a/b`. */
function nestsWith(a: string, b: string): boolean {
	const inside = (outer: string, inner: string) =>
		inner === outer || inner.startsWith(outer.endsWith("/") ? outer : `${outer}/`);
	return inside(a, b) || inside(b, a);
}

/**
 * What a cell reached, for the extensions on the other side of the host surface.
 *
 * A cell's calls are otherwise invisible to anyone but code mode: the transcript records one `python`
 * call and its printed output, so an owner whose capability a cell used cannot tell that it was used at
 * all — which is what broke Magic Context's note and reduce readouts (zeroqn/pi
 * `.scratch/one-tool-surface/`). The trace rides the `python` result's `details`, where pi persists it
 * with the message, so a later pass and a resumed session both see it.
 *
 * **Contributed** host functions only. Code mode's own base surface (`bash`, `read_text`, `grep`, …) is
 * not what another extension needs to know about, and every cell calls it; a base name is therefore not
 * recorded, and the trace stays about the *session's* capabilities.
 *
 * Arguments are a JSON-safe copy — primitives, arrays and plain objects, one level deep, strings cut to
 * {@link CELL_CALL_ARG_CHARS} — so a huge or unserializable argument cannot bloat a transcript line. A
 * call that raised is recorded too: it happened, and a reader that wants to know whether the cell *tried*
 * something needs it. The bridge's own route is not resolved here: `tool("ctx_note", …)` is recorded as
 * `{host: "tool", args: ["ctx_note", {…}]}`, because the naming belongs to whoever reads it.
 */
const CELL_CALL_LIMIT = 24;
const CELL_CALL_ARG_CHARS = 200;

function traceArg(value: unknown): unknown {
	if (typeof value === "string") {
		return value.length > CELL_CALL_ARG_CHARS ? `${value.slice(0, CELL_CALL_ARG_CHARS)}…` : value;
	}
	if (typeof value === "number" || typeof value === "boolean" || value === null) return value;
	// Monty's containers never reach here: `plainArgs` converts them at the boundary, so what a cell
	// passed is what this reduces. A `Map` that arrived anyway would reduce to `{}` rather than throw,
	// which is the failure the boundary exists to prevent (`.scratch/one-tool-surface/` ticket 08).
	if (Array.isArray(value)) return value.slice(0, 8).map(traceArg);
	if (value && typeof value === "object") {
		const out: Record<string, unknown> = {};
		for (const [key, inner] of Object.entries(value as Record<string, unknown>).slice(0, 16)) {
			out[key] = traceArg(inner);
		}
		return out;
	}
	return undefined;
}

function summarizeCellCalls(calls: readonly HostCallRecord[]): Array<{ host: string; args: unknown[] }> {
	const out: Array<{ host: string; args: unknown[] }> = [];
	for (const call of calls) {
		if (out.length >= CELL_CALL_LIMIT) break;
		if (BASE_HOST_FNS.includes(call.name)) continue;
		out.push({ host: call.name, args: (call.args ?? []).slice(0, 2).map(traceArg) });
	}
	return out;
}

export function createKernel(options: {
	pi: any;
	sessionKey: string;
	ledger: Ledger;
	/** Test seam, and only that: production passes nothing and gets the constants above. A
	 * small `maxSuspensions` lets a test cross the reserve in seconds, which is the difference
	 * between asserting the rotation's *outcomes* and waiting twenty minutes for them; a small
	 * `maxFeedDurationSecs` is the same trick for the feed budget, which is otherwise an hour long. */
	limits?: {
		maxMemory?: number;
		maxSuspensions?: number;
		maxFeedDurationSecs?: number;
		/** The background lease's two clocks, at seconds instead of an hour (`.scratch/bg-lease/REPORT.md`). */
		softBoundSeconds?: number;
		leaseGraceSeconds?: number;
		/** The bound an undeclared foreground `bash` gets (`DEFAULT_FOREGROUND_SECONDS`), for a test. */
		foregroundSeconds?: number;
		/** The shared foreground budget over a cell's host calls (`FOREGROUND_BUDGET_SECONDS`), for a test. */
		foregroundBudgetSeconds?: number;
		/** Per-host-function foreground patience before background handoff (`HOST_PATIENCE_SECONDS`). */
		hostPatienceSeconds?: Record<string, number>;
	};
}): Kernel {
	const { pi, ledger } = options;
	const maxSuspensions = options.limits?.maxSuspensions ?? MAX_SUSPENSIONS;
	const maxFeedDurationSecs = options.limits?.maxFeedDurationSecs ?? MAX_FEED_SECONDS;
	const foregroundSeconds = options.limits?.foregroundSeconds ?? DEFAULT_FOREGROUND_SECONDS;
	const foregroundBudgetSeconds = options.limits?.foregroundBudgetSeconds ?? FOREGROUND_BUDGET_SECONDS;
	const hostPatienceSeconds: Record<string, number> = { ...HOST_PATIENCE_SECONDS, ...options.limits?.hostPatienceSeconds };
	const checkoutLimits = {
		maxMemory: options.limits?.maxMemory ?? CHECKOUT_LIMITS.maxMemory,
		maxSuspensions,
		maxFeedDurationSecs,
	};
	/**
	 * Every mount's memory budget, stated rather than inherited: `@pydantic/monty` 1.4.0 halved
	 * `monty-fs`'s `DEFAULT_MEMORY_USAGE_LIMIT` from 100 MB to 50 MB, and the budget covers a mount's
	 * retained overlay data *and* its filesystem results, so a 60 MB read or a large overlay write that
	 * fitted before the upgrade would now raise `MemoryError: mount memory usage limit of 50 MB
	 * exceeded`. Pinning the old number here keeps the kernel's behaviour a property of this file
	 * rather than of the worker's release.
	 */
	const MOUNT_MEMORY_BYTES = 100_000_000;
	const checkoutOptions = { limits: checkoutLimits, osPolicy: CHECKOUT_OS_POLICY };
	const rotateAt = rotateAtFor(maxSuspensions);
	const rotateBackoff = Math.max(1, Math.floor((maxSuspensions - rotateAt) / 8));
	let pool: MontyPool | null = null;
	let session: Awaited<ReturnType<MontyPool["checkout"]>> | null = null;
	/**
	 * The workspace mount, by mode. `MountDir`'s constructor opens its host directory, so a mount is
	 * a resource rather than a value — at most two of these exist per kernel, and each is reused by
	 * every feed that wants that mode.
	 */
	const cwdMounts = new Map<MountMode, InstanceType<typeof MontyModule.MountDir>>();
	let scratchMount: InstanceType<typeof MontyModule.MountDir> | null = null;
	/** The mode the last feed ran under, so a change can be noticed rather than only observed. */
	let lastMode: MountMode | null = null;
	/** What a mode change did, waiting for the next cell to say it. */
	let modeNote: string | null = null;
	let root = "";
	let scratch = "";
	let attachments: Attachment[] = [];
	let queue: Promise<void> = Promise.resolve();
	let starting: Promise<void> | null = null;
	let journalPath = "";
	let dumpPath = "";
	let preludeDigest = "";
	let journal: CellRecord[] = [];
	let restored: RestoreReport | null = null;
	let currentProgress: ((text: string) => void) | undefined;
	/** Set when a restore stopped early, so the state is never dumped as if complete. */
	let kernelIncomplete = false;
	/** Suspensions this checkout has received; reset by every rotation, as the pool's count is. */
	let suspensions = 0;
	/** The count at which the next rotation attempt is allowed (backoff after a failure). */
	let rotateRetryAt = rotateAt < maxSuspensions ? rotateAt : Number.POSITIVE_INFINITY;
	let rotateFailures = 0;
	/** Rotations performed inside the current cell, for the notice. */
	let cellRotations = 0;
	let cellRotateFailure: string | null = null;
	let cellAbort: string | null = null;
	/** Set when a protocol failure forced the kernel to be dropped; reported instead of quietly. */
	let cellRebuild: string | null = null;
	/** What the current session's driver holds as undelivered host futures (see `newHostChain`). */
	const hostChain = newHostChain();
	let sessionCtx: any = null;
	let currentCell = "";
	let problemsPromise: Promise<string[]> | null = null;
	/** A finished handle is withdrawn from a notice queue when a cell read it (the read rule). */
	const bgReads = new Set<string>();
	/**
	 * The foreground process groups in flight, so the process's own exit can end them
	 * (`killForegrounds`, and the contract's reaper). A background handle has its manager; a foreground
	 * call has only this, because its normal reaper is the abort — which a dead process cannot send.
	 */
	const foreground = createProcessRegistry();
	/**
	 * The same processes, written down (`.scratch/bg-lease/REPORT.md`). A kill registry dies with the
	 * process, which is the half of the problem a handler-less death leaves behind; the record is what
	 * lets a *later* session find what this one was running when it was destroyed, and end it.
	 */
	const foregroundLedger = createForegroundLedger({ path: () => (journalPath ? `${journalPath}.fg` : "") });
	const background = createBackgroundManager({
		cwd: () => root || process.cwd(),
		logDir: () => (journalPath ? `${journalPath}.bg` : join(tmpdir(), `rlm-bg-${process.pid}`)),
		cap: MAX_LIVE_BACKGROUND,
		softBoundSeconds: options.limits?.softBoundSeconds,
		leaseGraceSeconds: options.limits?.leaseGraceSeconds,
		onRecord: (record) => {
			try {
				// The name stays: it is a contract with sessions already on disk (ticket 03, C5).
				pi.appendEntry("rlm-bg", record);
			} catch {
				// Bookkeeping must not fail a handle that started.
			}
		},
		onFinish: (record) => {
			const started = Date.parse(record.started_at);
			const ended = record.ended_at ? Date.parse(record.ended_at) : Number.NaN;
			const durationMs = Number.isFinite(started) && Number.isFinite(ended) ? Math.max(0, ended - started) : 0;
			const head = `[${record.id}] ${record.status}${record.reason ? ` (${record.reason})` : record.exit_code !== null ? ` (exit ${record.exit_code})` : ""} — ${record.command.split("\n")[0]?.slice(0, 120) ?? ""}`;
			let content = `${head}\n${statsDuration(durationMs)} · ${statsBytes(record.bytes_out ?? 0)}`;
			if (record.log_path) content += `\noutput: ${record.log_path}`;
			let output = "";
			if (record.log_path) {
				try {
					output = readFileSync(record.log_path, "utf8");
				} catch {
					output = "";
				}
			}
			if (!output) {
				try {
					output = background.output(record.id, Number.MAX_SAFE_INTEGER).text ?? "";
				} catch {
					output = "";
				}
			}
			if (output.trim().length > 0) {
				const normalized = output.endsWith("\n") ? output.slice(0, -1) : output;
				const allLines = normalized.length > 0 ? normalized.split("\n") : [];
				let omitted = allLines.length > 20;
				let tail = allLines.slice(-20).join("\n");
				if (Buffer.byteLength(tail, "utf8") > 2048) {
					const bytes = Buffer.from(tail, "utf8").subarray(-2048);
					let start = 0;
					while (start < bytes.length && (bytes[start]! & 0xc0) === 0x80) start += 1;
					tail = bytes.subarray(start).toString("utf8");
					omitted = true;
				}
				content += "\ntail (last 20 lines, max 2 KB):";
				if (omitted) content += `\n… truncated; full log: ${record.log_path}`;
				if (tail.length > 0) content += `\n${tail}`;
			}
			raiseNotice({
				key: `bg:${record.id}`,
				content,
				cancelled: () => bgReads.has(record.id),
			});
		},
		/**
		 * The lease's announcement (`.scratch/bg-lease/REPORT.md`): the handle is **still running**, and
		 * the countdown this sentence names has already been armed by the manager — the notice reports a
		 * deadline, it does not create one, so a session with no turn coming is still bound by it.
		 *
		 * Two sentences, one mechanism: a shell whose caller declared no bound (`undeclared`), and a shell
		 * an **earlier** session started that this one found still alive (`orphan`) — the second arrives
		 * the moment a resuming session mounts, which is the earliest anyone can be told about it.
		 *
		 * A key of its own rather than the finish notice's, because the two are not each other's
		 * replacements; and deliberately **not** withdrawn by a read the way the finish notice is: reading
		 * a handle is looking at it, and looking is not judging.
		 */
		onLease: (record, graceSeconds, why) => {
			const head =
				why === "orphan"
					? `[${record.id}] an earlier session started this shell and it is still running (pid ${record.pid}); its output is not readable here`
					: `[${record.id}] still running ${spanText((record.age_ms ?? 0) / 1000)} with no declared bound`;
			// The id form of the grant, not `h.extend`: by the time this arrives the handle may not be in the
			// namespace at all (a rotation, a resume, another cell's name for it), and the id is what survives.
			const tail = `keep it with bg_extend("${record.id}", seconds), which becomes its bound, or stop it with bg_kill("${record.id}"). It is killed in ${spanText(graceSeconds)} if you do neither.`;
			return raiseNotice({
				key: why === "orphan" ? `bg-orphan:${record.id}` : `bg-lease:${record.id}`,
				content: `${head} — ${tail}\ncommand: ${record.command.split("\n")[0]?.slice(0, 120) ?? ""}${record.log_path ? `\noutput: ${record.log_path}` : ""}`,
				cancelled: () => {
					try {
						const settled = background.poll(record.id);
						return settled.status !== "running" || settled.lease_s === null;
					} catch {
						return true;
					}
				},
			});
		},
	});

	/**
	 * Notices (ticket 03, C2). rlm's machinery dispatches them when it is present — it holds
	 * one while the agent is mid-turn, which pi cannot undo once delivered. With no
	 * contributor listening, code mode holds them until no cell is running and sends them
	 * itself, so a code-mode-only session still learns that its background handle finished.
	 */
	const ownNotices: Notice[] = [];
	/** One-shot session-local wake timers (`notify_after`), keyed by their `wake-N` id. */
	const wakeTimers = new Map<string, ReturnType<typeof setTimeout>>();
	let wakeCounter = 0;
	let sessionClosed = false;
	let cellRunning = false;
	/**
	 * Whether **monty is executing** — set around the drive itself, not around the queued cell, which is
	 * the distinction a staleness reader needs (`cellRunning` is true while a cell waits its turn, which
	 * is not work in progress). rlm-stop ticket 05.
	 */
	let cellDriving = false;
	/**
	 * When the driving cell started, against the same monotonic reference the call chain uses — so a
	 * reader gets an age rather than a chance to subtract two clocks. `null` between cells, and it
	 * lives on the kernel closure rather than the monty session because a **rotation swaps the session
	 * while the cell continues**: an age that restarted there would report a cell's life as seconds.
	 */
	let cellStartedMonotonic: number | null = null;
	/**
	 * The signal of the tool call driving a cell right now, so a contributor's host function can reach
	 * the run's abort for a process it spawns itself (`long-work` ticket 08). Set where the drive begins
	 * and cleared with it: between cells it is `undefined`, the same emptiness rule `activity()` keeps.
	 */
	let currentRunSignal: AbortSignal | undefined;
	/**
	 * How a foreground call's process is witnessed: registered for the exit reaper, and written down.
	 *
	 * Both halves in one place because they answer one event, and they fail differently — the registry is
	 * what ends the process when *this* process can still act, the record is what ends it when this process
	 * is already gone. Either alone leaves a case open, and the case they close is the same one.
	 */
	function witnessFor(label: string) {
		return (pid: number, kill: () => void) => {
			if (pid <= 0) return undefined;
			// The run's own kill, so an exit-hook kill is still reported as one (`killed: true`) rather than
			// looking like a command that exited on its own.
			const unregister = foreground.add(kill);
			const done = foregroundLedger.open(pid, label);
			return () => {
				done();
				unregister();
			};
		};
	}

	function raiseNotice(notice: Notice) {
		if (ledger.notify(notice)) return;
		ownNotices.push(notice);
		flushOwnNotices();
	}
	function flushOwnNotices() {
		if (cellRunning || ownNotices.length === 0) return;
		for (const notice of ownNotices.splice(0)) {
			if (notice.cancelled?.()) continue;
			try {
				pi.sendMessage(
					{ customType: notice.customType ?? "rlm-bg", content: notice.content, display: true },
					{ deliverAs: "steer", triggerTurn: true },
				);
			} catch {
				// A notice must never fail a cell.
			}
		}
	}

	let taskCounter = 0;

	/** The text a backgrounded host call's notice carries: `text` for a model-answer dict, JSON otherwise. */
	function taskResultText(value: unknown): string {
		if (value !== null && typeof value === "object" && typeof (value as { text?: unknown }).text === "string") {
			return (value as { text: string }).text;
		}
		if (typeof value === "string") return value;
		try {
			return JSON.stringify(value, null, 2) ?? String(value);
		} catch {
			return String(value);
		}
	}

	/** Give a slow host function (`btw`, `advisor`) a foreground patience. Inside the window its answer
	 * comes back unchanged. Past the patience the work keeps running in the host — its own model signal is
	 * untouched — and its answer or error arrives as a notice, while the cell raises a catchable
	 * `RuntimeError` now so the user message path is freed. */
	function withPatience(name: string, fn: HostFns[string], runSignal?: AbortSignal): HostFns[string] {
		const seconds = hostPatienceSeconds[name];
		if (typeof seconds !== "number" || !(seconds > 0) || !Number.isFinite(seconds)) return fn;
		const wrapped = (...args: unknown[]): Promise<unknown> => {
			const work = Promise.resolve().then(() => fn(...args));
			let handedOff = false;
			return new Promise<unknown>((resolve, reject) => {
				const timer = setTimeout(() => {
					if (sessionClosed || runSignal?.aborted) return;
					handedOff = true;
					const id = `${name}-${++taskCounter}`;
					const started = Date.now();
					work.then(
						(value) => {
							if (sessionClosed) return;
							const body = taskResultText(value);
							const cut = truncate(body);
							const path = cut.truncated ? spill(body, id) : null;
							raiseNotice({
								key: `task:${id}`,
								content: `[${id}] ${name}() finished after ${((Date.now() - started) / 1000).toFixed(1)}s in the background (past its ${seconds}s foreground patience)

${cut.text}${path ? `

Full output: ${path}` : ""}`,
							});
						},
						(error) => {
							if (sessionClosed) return;
							raiseNotice({
								key: `task:${id}`,
								content: `[${id}] ${name}() failed in the background after ${((Date.now() - started) / 1000).toFixed(1)}s:

${errorText(error)}`,
							});
						},
					);
					const error = new Error(
						`${name}() is still running in the background (task ${id}); this is not an answer. It exceeded its ${seconds}s foreground patience. ` +
							`End the turn to receive its completion notice with the result, or do other work — do not poll or repeat the same ${name}() call.`,
					);
					error.name = "RuntimeError";
					reject(error);
				}, seconds * 1000);
				timer.unref?.();
				const onRunAbort = () => clearTimeout(timer);
				runSignal?.addEventListener("abort", onRunAbort, { once: true });
				work.then(
					(value) => {
						if (handedOff) return;
						clearTimeout(timer);
						runSignal?.removeEventListener("abort", onRunAbort);
						resolve(value);
					},
					(error) => {
						if (handedOff) return;
						clearTimeout(timer);
						runSignal?.removeEventListener("abort", onRunAbort);
						reject(error);
					},
				);
			});
		};
		Object.defineProperty(wrapped, "name", { value: name });
		return wrapped;
	}

	/**
	 * The mode this session's workspace mount should have **right now**.
	 *
	 * Asked per feed rather than once, which is what makes a guard's changing answer — `/readonly` —
	 * take effect at the next cell with the kernel, its variables and its journal intact. A guard
	 * that throws is read as `read-only`: a policy that cannot say is a policy that cannot vouch for
	 * the workspace, and guessing "writable" is the one reading that loses data.
	 */
	function cwdMode(): MountMode {
		try {
			return ledger.guard()?.mountMode?.() ?? "read-write";
		} catch {
			return "read-only";
		}
	}

	/**
	 * A change of the workspace's rules, and the one thing the mount cannot do about it: a **background
	 * shell** is a host process, so a session that turns read-only while one is running would keep
	 * writing to the workspace the mode claims is frozen (readonly-guard ticket 10).
	 *
	 * Only *into* read-only, and only on a change: turning the mode off has nothing to kill — starting a
	 * shell while read-only was refused — and must not surprise anyone by killing their shells. Asked
	 * per feed **and at the end of every turn**, so a turn where the model answers without running a
	 * cell still kills; the moment is the same one the mount changes at, which is what keeps "read-only
	 * starts at the next cell" one story rather than three.
	 */
	async function noteModeChange(mode: MountMode): Promise<void> {
		const previous = lastMode;
		lastMode = mode;
		if (previous === null || previous === mode || mode !== "read-only") return;
		const killed = await background.shutdownAll("read-only mode turned on");
		if (killed.length === 0) return;
		modeNote =
			`# read-only mode turned on: ${killed.length} background shell(s) started while the workspace was writable were killed (${killed.join(", ")}).\n`;
		try {
			pi.appendEntry("code-mode-mode-change", { mode, killed });
		} catch {
			/* diagnostics only */
		}
	}

	/**
	 * The mode — and the mount — for this feed. A failure is a **refusal, never a downgrade**: a
	 * session whose policy says read-only must not fall back to a writable workspace, so the caller
	 * is handed a problem to report instead of a mount to use.
	 */
	async function mountFor(monty: typeof MontyModule): Promise<{ mount: InstanceType<typeof MontyModule.MountDir> } | { problem: string }> {
		const mode = cwdMode();
		await noteModeChange(mode);
		const existing = cwdMounts.get(mode);
		if (existing) return { mount: existing };
		try {
			const made = new monty.MountDir({
				hostPath: root,
				virtualPath: root,
				mode,
				memoryUsageLimit: MOUNT_MEMORY_BYTES,
			});
			cwdMounts.set(mode, made);
			return { mount: made };
		} catch (error) {
			return {
				problem: `this session's workspace is ${mode}, and it could not be mounted that way (${errorText(error)}). The cell was refused rather than run against a workspace it was told not to change.`,
			};
		}
	}

	/**
	 * Scratch lives beside the session file so it survives a resume, and is mounted
	 * read-write at its real host path so `bash` agrees on the path — in **every** mode: it sits
	 * outside the workspace, and journal replay and output spill both read it back. It is never
	 * deleted during the session. When the session file puts it inside the workspace anyway,
	 * `scratchPathFor` moves it out of the way the mount rule requires.
	 */
	function scratchDirFor(ctx: any, root: string): string {
		const sessionFile = sessionFilePath(ctx);
		return sessionFile
			? scratchPathFor(sessionFile, root)
			: scratchOutside(`rlm-${process.pid}`, root);
	}

	/**
	 * Which journals this kernel replays, and the fork it is seeded from when it is one. The
	 * *rule* is rlm's (v1 ticket 13: a fork's fragment plus its parent's prefix, a child's
	 * own journal only), so it arrives as a contribution; the reading is code mode's, and so
	 * is the one fact the rule needs from here: this session's own first journaled index.
	 */
	function provenanceFor(ctx: any): { records: CellRecord[]; seedFrom?: string } {
		const ownFile = sessionFilePath(ctx);
		const ownRecords = ownFile ? readJournal(`${ownFile}.rlm-journal.jsonl`) : [];
		const answer: Provenance | undefined =
			ledger.provenance(ctx, { sessionFile: ownFile, firstIndex: ownRecords[0]?.index }) ??
			// With no contributor the rule is the trivial one: this session's own journal and no
			// seeding. rlm refines it (a fork's fragment plus its parent's prefix, a child's own
			// journal only) — but "my own cells" is a fact code mode already holds, and a
			// code-mode-only resume that silently started empty instead of replaying its own
			// journal is the outcome ticket 04's Q1 forbids.
			(ownFile ? { journals: [ownFile] } : undefined);
		if (!answer || !Array.isArray(answer.journals) || answer.journals.length === 0) return { records: [] };
		return { records: readJournals(answer.journals), seedFrom: answer.seedScratchFrom };
	}

	async function startKernel(ctx: any) {
		const monty = await loadMonty();
		const cwd: string = ctx?.cwd ?? process.cwd();
		scratch = scratchDirFor(ctx, cwd);
		mkdirSync(scratch, { recursive: true });
		// One pool per kernel, and `maxCheckoutsPerWorker: null` is pinned rather than left to the
		// client's default: 1.4.0's "omitted" meant *never recycle a worker*, while 1.6.0's means
		// 1000 checkouts (`DEFAULT_MAX_CHECKOUTS_PER_WORKER`), which silently retires a worker
		// mid-life. Rotation is the only retirement this kernel wants, and it rebuilds the session
		// from the journal itself (`replaceSession`), so the pool must not do it behind our back.
		const started = await monty.Monty.create({ maxCheckoutsPerWorker: null });
		pool = started;
		session = await started.checkout(checkoutOptions);
		root = cwd;
		scratchMount = new monty.MountDir({
			hostPath: scratch,
			virtualPath: scratch,
			mode: "read-write",
			memoryUsageLimit: MOUNT_MEMORY_BYTES,
		});
		// The workspace's mode is the guard's answer, and a mount that cannot be made is a **start**
		// failure rather than a cell refusal — the kernel is not running, and the next cell rebuilds
		// it (the pinned "does not cache a failed start" contract).
		const first = await mountFor(monty);
		if ("problem" in first) throw new Error(first.problem);
		const sessionFile = sessionFilePath(ctx);
		journalPath = sessionFile ? `${sessionFile}.rlm-journal.jsonl` : "";
		dumpPath = sessionFile ? `${sessionFile}.rlm-dump.bin` : "";
		// What an earlier session was running in the *foreground* when it stopped — now that the path is
		// known. A process-owning call is written down at spawn and marked done when it returns, so an open
		// record means a process may still be out there holding a machine with nobody who knows it exists.
		// Verified strays are ended here; the report goes out with the first cell, like a lease's.
		for (const stray of foregroundLedger.resolve()) {
			const record = stray.record;
			raiseNotice({
				key: `foreground-stray:${record.pid}`,
				content:
					stray.verdict === "live"
						? `an earlier session was running this in the foreground and its process was still alive (pid ${record.pid}), so its process group has been killed — its output went with that session.\ncommand: ${record.command}`
						: `a process with pid ${record.pid} is alive, and this session cannot prove it is the one an earlier session recorded for\ncommand: ${record.command}\n— leaving it alone.`,
			});
		}
		currentProgress = undefined;
		// The window closes with the kernel: the prelude is fed once, so a contribution that
		// arrived later could only half-arrive (ticket 01 §4).
		const preludeText = prelude(cwd, scratch) + ledger.preludeTail();
		preludeDigest = createHash("sha256").update(preludeText).digest("hex");
		ledger.close();
		// The dump fast path must come first: `loadSession` refuses a session that has already
		// been fed, and a matching dump already contains the prelude's state.
		if (await restoreFromDump(ctx)) return;
		await session.feedRun(preludeText, { mount: [first.mount, scratchMount] });
		await restoreFromJournal(ctx, cwd);
	}

	/**
	 * Swaps in a fresh checkout on the same pool and closes the one it replaces. A session monty
	 * has poisoned (a failed `loadSession`) or left suspended can never be fed again, so the
	 * fallback replay needs a clean one — that is the whole reason this exists.
	 */
	async function replaceSession(): Promise<void> {
		const previous = session;
		session = await pool!.checkout(checkoutOptions);
		try {
			await previous?.close();
		} catch {
			/* the pool releases the worker either way */
		}
	}

	/**
	 * The dump fast path. A **stale** dump — the client changed, so the version-locked bytes
	 * are unreadable — is ignored silently, because replay is the fallback rather than an
	 * error. A dump that matches but still fails to load is a bug, so it is recorded.
	 *
	 * The sidecar's `schema` is a forward gate only (ticket 04): a missing value reads as 1,
	 * so every dump written before the split still loads, and the split changes no byte of
	 * what monty dumps.
	 */
	async function restoreFromDump(ctx: any): Promise<boolean> {
		const { records } = provenanceFor(ctx);
		if (records.length === 0 || !existsSync(dumpPath)) return false;
		// monty poisons the session a failed *load* was attempted on (its `failedLoad`
		// releases the worker), so the journal fallback in the catch below must not be
		// handed the corpse: `attempted` is what says whether there is one to replace.
		let attempted = false;
		try {
			const meta = JSON.parse(readFileSync(`${dumpPath}.json`, "utf8")) as {
				client?: string;
				cells?: number;
				schema?: number;
				prelude?: string;
			};
			if (meta.schema !== undefined && meta.schema !== 1) return false;
			// A dump carries the prelude state it was taken with. A prelude change (for example a
			// changed rlm wrapper) makes the old dump stale: replay rebuilds with the current one.
			if (meta.prelude !== preludeDigest) return false;
			// `cells` is what the kernel held when the dump was written, so a dump from a
			// partially rebuilt kernel (or from before a fork's fragment existed) is stale
			// here and replay is the honest path.
			if (meta.client !== clientVersion() || meta.cells !== records.length) return false;
			attempted = true;
			await session?.loadSession(readFileSync(dumpPath));
			journal = records.slice();
			restored = {
				cells: records.length,
				hostCalls: 0,
				partial: false,
				note: `restored from a dump taken at cell ${records.length}`,
			};
			return true;
		} catch (error) {
			if (attempted) await replaceSession();
			try {
				pi.appendEntry("rlm-dump", { problem: errorText(error), cells: records.length });
			} catch {
				/* diagnostics only */
			}
			return false;
		}
	}

	/** Written at `agent_end` and shutdown: per cell would serialise a trivial namespace. */
	async function dumpKernel(): Promise<void> {
		// A kernel rebuilt only in part must not be frozen into a dump: the next resume would
		// accept it as complete (the cell count matches) and the missing cells would be gone
		// for good. Replay stays the path until the session is rebuilt in full.
		if (kernelIncomplete) return;
		// A dump taken while a cell is in flight (quitting mid-cell) is a *suspended* snapshot:
		// `loadSession` refuses it, and `loadSnapshot` cannot resume it in a later process whose
		// host calls are long gone. Writing one only plants a trap for the next resume, so the
		// journal stays this cell's record and the next dump is a clean one.
		if (cellRunning) return;
		if (!session || !dumpPath || journal.length === 0) return;
		try {
			const bytes = await session.dump();
			writeFileSync(dumpPath, bytes as Uint8Array);
			writeFileSync(
				`${dumpPath}.json`,
				JSON.stringify({ schema: 1, client: clientVersion(), prelude: preludeDigest, cells: journal.length, at: new Date().toISOString() }),
			);
		} catch {
			// A dump is an optimisation; failing to write one must never fail a turn.
		}
	}

	/**
	 * Mid-feed rotation: dump the snapshot in hand, load it into a fresh checkout on the same
	 * pool, close the old session, and hand back the snapshot the new session is holding.
	 * Nothing is lost — the dump carries both the heap and the suspended frame — and the new
	 * checkout's suspension count starts at zero, which is the whole point.
	 *
	 * `snapshot.dump()` is not destructive, so a failed rotation leaves the caller holding a
	 * snapshot it can still resume in the old session.
	 */
	async function rotateKernel(snap: any, feedOptions: any): Promise<any> {
		const bytes = await snap.dump();
		const next = await pool!.checkout(checkoutOptions);
		let resumed: any;
		try {
			resumed = await next.loadSnapshot(bytes, feedOptions);
		} catch (error) {
			// A failed load poisons the session it was attempted on; the old one is untouched,
			// so only this one has to go.
			try {
				await next.close();
			} catch {
				/* already gone */
			}
			throw error;
		}
		// The new session answers from a driver with an empty map, so the old chain's
		// accounting describes nothing any more.
		hostChain.reset();
		const previous = session;
		session = next;
		try {
			await previous?.close();
		} catch {
			/* the pool releases the worker either way */
		}
		return resumed;
	}

	/**
	 * Runs one cell, rotating the kernel as its budget nears the ceiling.
	 *
	 * `feedStart` + `resumeAuto` rather than `feedRun`: `feedRun` answers every suspension
	 * internally, so neither the count nor the point of interruption is reachable from here —
	 * and a rotation has to happen *at* a suspension, with the snapshot in hand.
	 */
	async function driveCell(code: string, feedOptions: any): Promise<unknown> {
		const monty = await loadMonty();
		let snap: any = await session!.feedStart(code, feedOptions);
		while (!(snap instanceof monty.MontyComplete)) {
			suspensions += 1;
			// A FutureSnapshot's pending promises are tracked by the session that created it,
			// and `loadSnapshot` cannot restore them (monty's own note: "resolve those manually
			// with resume([...])"). Rotating there makes the resumed session's next call die on
			// `worker reported unknown pending call id N`, so the reserve is a floor rather than
			// an exact landing point. Being a plain suspension is not enough either: a concurrent
			// cell suspends on one task's host call while another promise is still outstanding,
			// and the chain has to prove its driver holds none before this is safe.
			//
			// monty 1.0's eager await. A call it offers with `allowEagerAwait` is one the scheduler
			// has no competing work for — the flag is `can_await_eagerly()`, which is
			// `ready_queue.is_empty() && pending_externals.is_empty()` — so the client settles the
			// promise *here* instead of registering it as a future (`answerAwaitedCall`), and no
			// `resolveFutures` pass ever runs. The chain's proof therefore never fires on a
			// sequential cell at all, and the reserve would blow past the budget instead of
			// rotating. Nothing is outstanding there by monty's own definition, so the chain is
			// cleared rather than merely left un-grown.
			if (snap instanceof monty.FunctionSnapshot && snap.allowEagerAwait) hostChain.reset();
			const pass = snap instanceof monty.FutureSnapshot ? hostChain.passStart(pendingCount(snap)) : null;
			const rotatable = pass === null && hostChain.empty();
			if (rotatable && suspensions >= rotateRetryAt) {
				try {
					const at = suspensions;
					snap = await rotateKernel(snap, feedOptions);
					cellRotations += 1;
					rotateFailures = 0;
					rotateRetryAt = rotateAt;
					suspensions = 0;
					rotateTrace("ok", at);
				} catch (error) {
					// The snapshot we still hold resumes in the old session, so a failed rotation
					// costs the retry and nothing else — but it must not be retried on every
					// suspension, which inside the reserve would be thousands of checkouts.
					rotateFailures += 1;
					cellRotateFailure = errorText(error);
					rotateRetryAt =
						rotateFailures >= ROTATE_FAILURE_CAP ? Number.POSITIVE_INFINITY : suspensions + rotateBackoff;
					rotateTrace("failed", suspensions, cellRotateFailure);
				}
			}
			snap = await snap.resumeAuto();
			if (pass) hostChain.passEnd(pass);
		}
		return snap.output;
	}

	/** One line per rotation attempt, for the transcript: this is the thing to grep after the fact. */
	function rotateTrace(outcome: string, at: number, reason?: string): void {
		try {
			pi.appendEntry("rlm-rotation", { outcome, at, cell: currentCell, ...(reason ? { reason } : {}) });
		} catch {
			/* diagnostics must never break a kernel */
		}
	}

	/**
	 * True for monty's own over-budget abort — a `RuntimeError` whose message names this
	 * session's limit — and for nothing else. The inner exception arrives structured, so a
	 * user's own `RuntimeError` cannot be mistaken for it.
	 */
	function isSuspensionAbort(error: unknown): boolean {
		const exception = (error as { exception?: { typeName?: string; message?: string } } | null)?.exception;
		return (
			exception?.typeName === "RuntimeError" && exception?.message === `suspension limit ${maxSuspensions} exceeded`
		);
	}

	/**
	 * Last-resort recovery. The abort leaves the worker idle and dumpable, so the session
	 * rotates reactively; if that fails the session is dropped and the next cell rebuilds it
	 * through the ordinary restore path. A kernel that silently refuses every call is the one
	 * outcome this forbids. Returns null on success, or the reason it could not be rebuilt.
	 */
	async function recoverFromAbort(): Promise<string | null> {
		try {
			const bytes = await session!.dump();
			const next = await pool!.checkout(checkoutOptions);
			await next.loadSession(bytes);
			const previous = session;
			session = next;
			hostChain.reset();
			try {
				await previous?.close();
			} catch {
				/* the pool releases the worker either way */
			}
			suspensions = 0;
			rotateFailures = 0;
			rotateRetryAt = rotateAt;
			return null;
		} catch (error) {
			await dropKernel();
			return errorText(error);
		}
	}

	/**
	 * Drops the session *and* its pool, so the next cell's `ensureKernel` rebuilds both.
	 * Closing the pool is not tidiness: `startKernel` creates a new one, so a session dropped
	 * without it leaks a whole set of workers.
	 */
	async function dropKernel(): Promise<void> {
		const doomedSession = session;
		const doomedPool = pool;
		cellDriving = false;
		cellStartedMonotonic = null;
		session = null;
		pool = null;
		starting = null;
		suspensions = 0;
		rotateFailures = 0;
		rotateRetryAt = rotateAt;
		try {
			await doomedSession?.close();
		} catch {
			/* the pool is about to go */
		}
		try {
			await doomedPool?.close();
		} catch {
			/* workers exit with it */
		}
	}

	/** Find the closing paren of a call whose opening paren is at `open`, respecting strings and nesting. */
	function matchingParen(code: string, open: number): number {
		let depth = 0;
		let quote: string | null = null;
		let triple = false;
		for (let i = open; i < code.length; i += 1) {
			const ch = code[i];
			if (quote) {
				if (ch === "\\" && !triple) {
					i += 1;
					continue;
				}
				if (triple) {
					if (code.slice(i, i + 3) === quote) {
						quote = null;
						triple = false;
						i += 2;
					}
				} else if (ch === quote) {
					quote = null;
				}
				continue;
			}
			if (ch === "'" || ch === '"') {
				quote = ch;
				triple = code.slice(i, i + 3) === ch.repeat(3);
				if (triple) i += 2;
				continue;
			}
			if (ch === "(") depth += 1;
			else if (ch === ")") {
				depth -= 1;
				if (depth === 0) return i;
			}
		}
		return code.length;
	}

	/** Split a call's argument list at top-level commas, respecting strings and nested brackets. */
	function splitArgs(inner: string): string[] {
		const args: string[] = [];
		let depth = 0;
		let quote: string | null = null;
		let triple = false;
		let start = 0;
		for (let i = 0; i < inner.length; i += 1) {
			const ch = inner[i];
			if (quote) {
				if (ch === "\\" && !triple) {
					i += 1;
					continue;
				}
				if (triple) {
					if (inner.slice(i, i + 3) === quote) {
						quote = null;
						triple = false;
						i += 2;
					}
				} else if (ch === quote) quote = null;
				continue;
			}
			if (ch === "'" || ch === '"') {
				quote = ch;
				triple = inner.slice(i, i + 3) === ch.repeat(3);
				if (triple) i += 2;
				continue;
			}
			if ("([{".includes(ch)) depth += 1;
			else if (")]}".includes(ch)) depth -= 1;
			if (ch === "," && depth === 0) {
				args.push(inner.slice(start, i));
				start = i + 1;
			}
		}
		if (inner.slice(start).trim().length > 0) args.push(inner.slice(start));
		return args;
	}

	/**
	 * Historical cells called the old rlm.wait(names, timeout=...) wrapper (journaled host calls carry
	 * two arguments). Strip that removed timeout from the replay source itself, never from the live
	 * wrapper: a current cell catching TypeError keeps its behavior, and no replay shim/alias survives.
	 */
	function replayCellCode(record: CellRecord): string {
		const oldWaits = record.hostCalls.filter((call) => call.name === "rlm_wait" && Array.isArray(call.args) && call.args.length >= 2).length;
		if (oldWaits === 0) return record.code;
		const code = record.code;
		const re = /\brlm\s*\.\s*wait\s*\(/g;
		let out = "";
		let last = 0;
		let transformed = 0;
		let match: RegExpExecArray | null;
		while ((match = re.exec(code)) !== null) {
			if (transformed >= oldWaits) break;
			const open = match.index + match[0].length - 1;
			const close = matchingParen(code, open);
			const inner = code.slice(open + 1, close);
			const args = splitArgs(inner);
			const hasTimeout = args.some((arg) => /^\s*timeout\s*=/.test(arg));
			const hasExtraPositional = args.filter((arg) => !/^\s*\w+\s*=/.test(arg)).length > 1;
			if (!hasTimeout && !hasExtraPositional) continue;
			const kept: string[] = [];
			let positional = 0;
			for (const arg of args) {
				if (/^\s*timeout\s*=/.test(arg)) continue;
				const keyword = /^\s*\w+\s*=/.test(arg);
				if (!keyword) {
					positional += 1;
					if (positional > 1) continue;
				}
				kept.push(arg);
			}
			out += code.slice(last, match.index) + `rlm.wait(${kept.join(",")})`;
			last = close + 1;
			transformed += 1;
			re.exec(code);
			re.lastIndex = last;
		}
		return out + code.slice(last);
	}

	/**
	 * Journal-and-replay. Replay is *reconstruction*: every journaled cell runs as ONE
	 * composite feed over `overlay` mounts — so it cannot write to the host — while host
	 * functions are served from the journal instead of being executed. One feed, not one per
	 * cell, because monty resets the overlay every feed and read-after-write across cells has
	 * to survive.
	 */
	async function restoreFromJournal(ctx: any, cwd: string) {
		const { records, seedFrom } = provenanceFor(ctx);
		if (records.length === 0) return;
		const monty = await loadMonty();

		// A fork gets the source's scratch. A cell that read a file `bash` produced only
		// replays against real on-disk scratch, and replay stops at the first failure, so an
		// empty fork scratch would cost the whole namespace.
		let scratchNote: string | undefined;
		if (seedFrom) {
			// Seeding is one-shot: only a fork with no journal of its own needs the copy, and
			// only then is the source's scratch the one its cells were written against. A fork
			// inherits its workspace, so its root is the source's root, which is the other half
			// of the source's scratch path.
			const sourceScratch = scratchPathFor(seedFrom, cwd);
			if (existsSync(sourceScratch)) {
				try {
					cpSync(sourceScratch, scratch, { recursive: true });
				} catch (error) {
					scratchNote = `scratch copy failed: ${errorText(error)}`;
				}
			}
		}

		const replay = replayHost(records.flatMap((record) => record.hostCalls));
		const silent = new monty.CollectStreams();
		const replayMounts = [
			new monty.MountDir({
				hostPath: cwd,
				virtualPath: cwd,
				mode: "overlay",
				memoryUsageLimit: MOUNT_MEMORY_BYTES,
			}),
			new monty.MountDir({
				hostPath: scratch,
				virtualPath: scratch,
				mode: "overlay",
				memoryUsageLimit: MOUNT_MEMORY_BYTES,
			}),
		];
		let failure: string | null = null;
		try {
			await session?.feedRun(records.map(replayCellCode).join("\n"), {
				mount: replayMounts,
				printCallback: silent,
				externalLookup: replay.host,
				// Historical sleep cells replay as no-ops; every other OS call keeps today's NOT_HANDLED rule.
				os: (name: string) =>
					name === "time.sleep" || name === "asyncio.sleep" ? null : monty.NOT_HANDLED,
			});
		} catch (error) {
			const detail =
				error instanceof monty.MontyRuntimeError || error instanceof monty.MontySyntaxError
					? error.display("type-msg")
					: errorText(error);
			failure = detail.split("\n")[0] ?? "replay failed";
		}
		const consumed = replay.consumed();
		let seen = 0;
		let failedCell: number | null = null;
		for (let index = 0; index < records.length; index += 1) {
			seen += records[index]?.hostCalls.length ?? 0;
			if (seen > consumed) {
				failedCell = index;
				break;
			}
		}
		journal = records.slice();
		kernelIncomplete = Boolean(failure);
		restored = {
			cells: records.length,
			hostCalls: consumed,
			partial: Boolean(failure),
			note:
				[scratchNote, failure ? `stopped in cell ${failedCell ?? "?"}: ${failure}` : undefined]
					.filter(Boolean)
					.join("; ") || undefined,
		};
	}

	function journalCell(code: string, hostCalls: HostCallRecord[], durationMs: number) {
		if (!journalPath) return;
		const record: CellRecord = {
			index: journal.length,
			code,
			hostCalls,
			durationMs,
			at: new Date().toISOString(),
		};
		journal.push(record);
		appendJournal(journalPath, record);
		try {
			// Metadata only, so it costs no LLM context; the payload is the file above.
			pi.appendEntry("rlm-cell", { index: record.index, hostCalls: hostCalls.length, durationMs });
		} catch {
			// The transcript entry is bookkeeping; its absence must not fail the cell.
		}
	}

	function ensureKernel(ctx: any) {
		starting ??= startKernel(ctx).catch(async (error) => {
			// A rejected start must not be cached: `starting` is the only thing between a
			// later cell and a retry, and a poisoned session or half-built pool has to go
			// first. Without this one bad start wedges every python call in the session.
			await dropKernel();
			throw error;
		});
		return starting;
	}

	/**
	 * Preflight: loud, once, and creates no pool, so the kernel stays lazy. A session with a
	 * broken kernel must never present as a working one. The checks are code mode's; the
	 * reporting is the entry's (ticket 03, C7).
	 */
	async function preflight(): Promise<string[]> {
		const found: string[] = [];
		try {
			await loadMonty();
		} catch (error) {
			found.push(
				`the monty binding did not load: ${errorText(error)} — this is the compiled-Bun hazard; the extension points NAPI_RS_NATIVE_LIBRARY_PATH at the platform .node before importing`,
			);
		}
		const shell = shellProblem();
		if (shell) found.push(shell);
		const workerPath = process.env.MONTY_BIN;
		if (rotateAt >= maxSuspensions) {
			found.push(
				`rotation is disabled: ROTATE_AT (${rotateAt}) is not below MAX_SUSPENSIONS (${maxSuspensions}), so a rotation would fire on every suspension`,
			);
		}
		if (workerPath) {
			if (!existsSync(workerPath)) {
				found.push(`MONTY_BIN does not exist: ${workerPath}`);
			} else {
				// Async with a timeout: `session_start` awaits preflight, and a `spawnSync` here would freeze
				// the event loop for as long as a wedged worker takes to answer `--version`.
				const reported = await new Promise<string>((resolveProbe) => {
					execFile(workerPath, ["--version"], { timeout: 5_000 }, (error, stdout) => {
						resolveProbe(error ? "" : String(stdout ?? "").trim());
					});
				});
				const mismatch = protocolProblem(clientVersion(), reported);
				if (mismatch) found.push(mismatch);
			}
		}
		return found;
	}

	/** The background surface: code mode's own, because the handles are (ticket 03's table). */
	function backgroundHostFns(): HostFns {
		return {
			async bg_poll(...args: unknown[]) {
				const { id } = bind(args, ["id"], "bg_poll");
				const record = background.poll(String(id ?? ""));
				if (record.status !== "running") bgReads.add(record.id);
				return record;
			},
			async bg_read(...args: unknown[]) {
				const { id, tail_bytes } = bind(args, ["id", "tail_bytes"], "bg_read");
				const record = background.poll(String(id ?? ""));
				if (record.status !== "running") bgReads.add(record.id);
				const tail = typeof tail_bytes === "number" ? tail_bytes : 0;
				return background.output(String(id ?? ""), tail || undefined);
			},
			async bg_kill(...args: unknown[]) {
				const { id } = bind(args, ["id"], "bg_kill");
				return background.kill(String(id ?? ""));
			},
			async bg_list() {
				const all = background.list();
				for (const record of all) if (record.status !== "running") bgReads.add(record.id);
				return all;
			},
			/** The judgement the lease asks for: the grant becomes the handle's bound (`background.ts`). */
			async bg_extend(...args: unknown[]) {
				const { id, seconds } = bind(args, ["id", "seconds"], "bg_extend");
				return background.extend(String(id ?? ""), typeof seconds === "number" ? seconds : Number.NaN);
			},
			/** A one-shot session-local wake timer, 1 to 3600 seconds (nonblocking-waits ticket 05). */
			async notify_after(...args: unknown[]) {
				const { seconds, label } = bind(args, ["seconds", "label"], "notify_after");
				if (sessionClosed) {
					const error = new Error("notify_after: the session is closed");
					error.name = "RuntimeError";
					throw error;
				}
				if (typeof seconds !== "number" || !Number.isFinite(seconds) || seconds < 1 || seconds > 3600) {
					const error = new Error("notify_after: seconds must be a finite number from 1 to 3600");
					error.name = "RuntimeError";
					throw error;
				}
				const trimmed = label === null || label === undefined ? "" : Array.from(String(label).trim()).slice(0, 200).join("");
				const id = `wake-${Date.now().toString(36)}-${++wakeCounter}`;
				const timer = setTimeout(() => {
					wakeTimers.delete(id);
					if (sessionClosed) return;
					const suffix = trimmed ? ` — ${trimmed}` : "";
					raiseNotice({
						key: `wake:${id}`,
						customType: "rlm-wake",
						content: `[${id}] timer fired after ${spanText(seconds)}${suffix}`,
					});
				}, seconds * 1000);
				timer.unref?.();
				wakeTimers.set(id, timer);
				return id;
			},
			async cancel_notify(...args: unknown[]) {
				const { id } = bind(args, ["id"], "cancel_notify");
				const timer = wakeTimers.get(String(id ?? ""));
				if (!timer) return false;
				clearTimeout(timer);
				wakeTimers.delete(String(id ?? ""));
				return true;
			},
		};
	}

	function enqueue<T>(work: () => Promise<T>): Promise<T> {
		const next = queue.then(work, work);
		queue = next.then(
			() => undefined,
			() => undefined,
		);
		return next;
	}

	function ensurePreflight(): Promise<string[]> {
		problemsPromise ??= preflight();
		return problemsPromise;
	}

	/**
	 * `signal` is pi's own for this tool call. It reaches the host surface and nowhere else: code mode
	 * owns no cancellation of its own, and the abort is expressed as a host call that raises
	 * (`abortable`, `host.ts`) — see `.scratch/rlm-wait/issues/06-how-an-abort-reaches-a-host-call.md`.
	 */
	async function execute(params: { code: string }, onUpdate: any, ctx: any, signal?: AbortSignal): Promise<unknown> {
		attachments = [];
		cellRunning = true;
		try {
			return await enqueue(async () => {
				// A session with a broken kernel must never present as a working one: the
				// preflight's answer comes before any cell, not as a traceback from inside one.
				const broken = await ensurePreflight();
				if (broken.length > 0) {
					return {
						content: [{ type: "text", text: `# the python kernel is not running: ${broken.join("; ")}` }],
						details: { failed: true },
					};
				}
				await ensureKernel(ctx);
				const monty = await loadMonty();
				// Per feed, and before anything else is prepared for the cell: a session that must be
				// read-only is refused here rather than run against a mount it was told not to have.
				const resolved = await mountFor(monty);
				if ("problem" in resolved) {
					return {
						content: [{ type: "text", text: `# the python kernel refused this cell: ${resolved.problem}` }],
						details: { failed: true },
					};
				}
				const streams = new monty.CollectStreams();
				const progress = (text: string) => onUpdate?.({ content: [{ type: "text", text }] });
				currentProgress = progress;
				const cellCalls: HostCallRecord[] = [];
				currentCell = String(params.code).split("\n")[0]?.slice(0, 100) ?? "";
				sessionCtx = ctx;
				const started = Date.now();
				let value: unknown;
				let failure: string | null = null;
				cellRotations = 0;
				cellRotateFailure = null;
				cellAbort = null;
				cellRebuild = null;
				// The kernel's own clock over the cell (2026-10-17). monty's budget cannot see a cell parked in
				// a host call: its in-sandbox check runs at interpreter checkpoints, and its duration backstop
				// compares a time the worker reports *on each protocol turn* — which a worker waiting on our
				// callback never makes (`monty/docs/resource-limits.md`). So the host owes its own callbacks a
				// clock: this one, at the same number, which ends the cell and kills what it was waiting on.
				const clock = new AbortController();
				const cellSignal = signal ? AbortSignal.any([signal, clock.signal]) : clock.signal;
				const budgetTimer = setTimeout(() => {
					// The call it was waiting on, so the model reads *what* ran past the budget rather than only
					// that something did — the reader in `activity()` holds the same chain.
					const waiting = hostChain.outstanding()[0];
					clock.abort(budgetEnded(maxFeedDurationSecs, waiting?.name ?? null, waiting ? ownsProcess(waiting.name) : false));
				}, maxFeedDurationSecs * 1000);
				budgetTimer.unref?.();
				// The shared foreground budget over this cell's host calls (FOREGROUND_BUDGET_SECONDS).
				// Per-call bounds alone let a cell chain N foreground calls into N times the cap. Once it
				// fires, the in-flight non-exempt call rejects and later ones refuse via the aborted signal.
				// `ask_user_question` is exempt and pauses the countdown while a person reads the dialog.
				const foregroundClock = new AbortController();
				let foregroundRemainingMs = foregroundBudgetSeconds * 1000;
				let foregroundDeadline = Date.now() + foregroundRemainingMs;
				let foregroundTimer: ReturnType<typeof setTimeout> | undefined;
				let foregroundPauses = 0;
				const fireForegroundBudget = () => {
					foregroundTimer = undefined;
					foregroundRemainingMs = 0;
					const waiting = hostChain.outstanding()[0];
					foregroundClock.abort(
						foregroundBudgetEnded(foregroundBudgetSeconds, waiting?.name ?? null, waiting ? ownsProcess(waiting.name) : false),
					);
				};
				const armForegroundTimer = () => {
					if (foregroundRemainingMs <= 0) {
						fireForegroundBudget();
						return;
					}
					foregroundDeadline = Date.now() + foregroundRemainingMs;
					foregroundTimer = setTimeout(fireForegroundBudget, foregroundRemainingMs);
					foregroundTimer.unref?.();
				};
				if (foregroundBudgetSeconds > 0) armForegroundTimer();
				const pauseForeground = () => {
					foregroundPauses += 1;
					if (foregroundPauses === 1 && foregroundTimer !== undefined) {
						clearTimeout(foregroundTimer);
						foregroundTimer = undefined;
						foregroundRemainingMs = Math.max(0, foregroundDeadline - Date.now());
					}
				};
				const resumeForeground = () => {
					foregroundPauses = Math.max(0, foregroundPauses - 1);
					if (foregroundPauses === 0 && !foregroundClock.signal.aborted && foregroundBudgetSeconds > 0) {
						armForegroundTimer();
					}
				};

				const rawExtra = withToolDispatch({ ...backgroundHostFns(), ...ledger.hostFns() }, ctx);
				const cellExtra: HostFns = {};
				for (const [name, fn] of Object.entries(rawExtra)) {
					if (name === "ask_user_question") {
						const pausing = (...args: unknown[]) => {
							pauseForeground();
							return Promise.resolve(fn(...args)).finally(resumeForeground);
						};
						Object.defineProperty(pausing, "name", { value: name });
						cellExtra[name] = pausing;
					} else {
						cellExtra[name] = withPatience(name, fn, cellSignal);
					}
				}
				const hostFns = makeHost({
					root,
					attachments,
					progress,
					// The contributed surface plus the per-cell `tool` route to MCP tools
					// (`tool-host.ts`): one name, composed here because the owner `tool` is per
					// session while the dispatch target is this cell's ctx.
					extra: cellExtra,
					background,
					guard: ledger.guard(),
					// The session's egress policy, if any owner declared one: web-access refuses a shell
					// command whose purpose is to leave the host, so the fence it owns stays the only route.
					egress: ledger.egress(),
					// The session's engine, if any owner declared one: `grep`/`find` try it first and fall
					// back to rg/fd (fff-search ticket 05).
					engine: ledger.search(),
					// This tool call's own signal, when pi passed one (rlm-wait ticket 06), composed with the
					// cell clock above: both end the cell the same way, and only one of them can be sent by a
					// process that is already gone.
					signal: cellSignal,
					foregroundSignal: foregroundBudgetSeconds > 0 ? foregroundClock.signal : undefined,
					foregroundExempt: FOREGROUND_BUDGET_EXEMPT,
					foregroundSeconds,
					witness: witnessFor,
				});
				// A guard-held call that resolves after shutdown must not start work in a closed session.
				const closedHostFns: HostFns = {};
				for (const [name, fn] of Object.entries(hostFns)) {
					const wrapper = (...args: unknown[]) => {
						if (sessionClosed) {
							const error = new Error("the session is closed — check out a new one");
							error.name = "RuntimeError";
							return Promise.reject(error);
						}
						return fn(...args);
					};
					Object.defineProperty(wrapper, "name", { value: name });
					closedHostFns[name] = wrapper;
				}
				const feedOptions = {
					mount: [resolved.mount, scratchMount],
					printCallback: streams,
					// The counting wrapper goes outside the recording one: it has to hand monty the
					// very promise its driver registers, so the settle it sees is the one that matters.
					// `plainArgs` sits outside the recording wrapper, and inside the counting one: the
					// journal and the trace record what a host *received*, so recording monty's containers
					// would have written `[{}, {}]` where the cell passed `[{"content": …}]`, while the
					// counter still has to hand monty the very promise its driver registers.
					externalLookup: countHostCalls(
						plainArgs(recordingHost(closedHostFns, (name, args, result, error) => {
							// A call that raised is journaled too, so the cell that caught it replays
							// (rlm-web ticket 11) instead of stopping the rebuild.
							cellCalls.push(error ? { name, args, error } : { name, args, result });
						})),
						hostChain,
						hostDeclarers(foregroundSeconds),
					),
					os: (name: string, args: unknown[] = []) => {
						if (/getenv|environ/i.test(name)) {
							const env: Record<string, string> = {};
							for (const [key, v] of Object.entries(process.env)) {
								if (key.startsWith("PI_") && v !== undefined) env[key] = v;
							}
							return env;
						}
						if (name === "time.sleep" || name === "asyncio.sleep") {
							const delay = Array.isArray(args) ? args[0] : undefined;
							if (typeof delay !== "number" || !Number.isFinite(delay) || delay < 0) {
								const error = new Error(`${name}: delay must be a finite, non-negative number`);
								error.name = "RuntimeError";
								throw error;
							}
							if (delay === 0) return null;
							const error = new Error(
								`${name} is not available in a cell; end the turn and wait for a completion notice, or call await notify_after(seconds, label) instead.`,
							);
							error.name = "RuntimeError";
							throw error;
						}
						return monty.NOT_HANDLED;
					},
				};
				cellDriving = true;
				cellStartedMonotonic = performance.now();
				currentRunSignal = cellSignal;
				try {
					value = await driveCell(params.code, feedOptions);
				} catch (error) {
					// A protocol error (or a crashed worker) poisons the session monty raised it on, and
					// `recoverFromAbort` cannot help: there is nothing to dump. Dropping the kernel is what
					// keeps the next cell from inheriting the corpse — a rotation that lands badly would
					// otherwise wedge every later cell in the session.
					if (error instanceof monty.ProtocolError || error instanceof monty.MontyCrashedError) {
						await dropKernel();
						cellRebuild = rebuildNote(
							error instanceof monty.MontyCrashedError && error.timedOut === true,
							// The calls this cell had settled, named in the notice: their effects stand and
							// nothing records their results (a spawn's handle is the live case, 2026-11-22).
							cellCalls.map((call) => call.name),
						);
					}
					if (isSuspensionAbort(error)) {
						const reason = await recoverFromAbort();
						rotateTrace("recovered", suspensions, reason ?? undefined);
						// The same fact as the rebuild note, for the path that keeps the kernel: this cell's
						// settled calls took effect and their results are gone with the cell.
						cellAbort =
							(reason === null
								? "# kernel budget exhausted: this cell was stopped at a host call and its work is lost.\n# The kernel has been rebuilt; your definitions and values are intact.\n"
								: `# kernel budget exhausted: this cell was stopped at a host call and its work is lost.\n# the kernel could not be rebuilt: ${reason} — the next cell will try again.\n`) +
							lostCallNote(cellCalls.map((call) => call.name));
					}
					if (error instanceof monty.MontyRuntimeError || error instanceof monty.MontySyntaxError) {
						failure = error.display("traceback");
					} else if (error instanceof monty.MontyError) {
						failure = error.display("type-msg");
					} else {
						failure = errorText(error);
					}
					// A name the sandbox does not have is a fixed event, and the model is holding the
					// traceback that names it: say what to use instead, here, rather than only in a
					// guideline it read ten thousand tokens ago (`remedy.ts`).
					if (error instanceof monty.MontyRuntimeError) {
						const remedy = remedyFor(error.exception.typeName, error.exception.message);
						if (remedy !== null) failure = failure === null ? remedy : `${failure}\n${remedy}`;
					}
				} finally {
					// The clock is the cell's, so it goes with the cell: a timer that outlived its feed would
					// abort the *next* cell's signal the moment it fired.
					clearTimeout(budgetTimer);
					if (foregroundTimer !== undefined) clearTimeout(foregroundTimer);
				}

				if (!failure) journalCell(params.code, cellCalls, Date.now() - started);

				const stdout = streams.output
					.filter((entry: any) => entry.stream === "stdout")
					.map((entry: any) => entry.text)
					.join("");
				const stderr = streams.output
					.filter((entry: any) => entry.stream === "stderr")
					.map((entry: any) => entry.text)
					.join("");

				let body = "";
				if (restored) {
					body += `${restoredLine(restored)}\n`;
					restored = null;
				}
				if (cellAbort) {
					body += cellAbort;
					cellAbort = null;
				}
				if (cellRebuild) {
					body += cellRebuild;
					cellRebuild = null;
				}
				if (modeNote) {
					body += modeNote;
					modeNote = null;
				}
				if (cellRotations > 0) {
					body += `# kernel reclaimed mid-cell (${cellRotations}x); nothing was lost.\n`;
				}
				if (cellRotateFailure) {
					body += `# kernel rotation failed (${cellRotateFailure}); the current budget is partly spent, so a later cell may fail before the next turn. Nothing was lost.\n`;
				}
				body += stdout;
				if (value !== undefined && value !== null) {
					// A Python dict arrives as a JS Map; renderValue converts it (see render.ts).
					body += `${body && !body.endsWith("\n") ? "\n" : ""}# => ${renderValue(value)}\n`;
				}
				if (failure) body += `${body.endsWith("\n") || !body ? "" : "\n"}${failure}`;

				const cut = truncate(body || "(no output)");
				let text = cut.text;
				let fullOutputPath: string | null = null;
				if (cut.truncated) {
					fullOutputPath = spill(body, "python");
					text += `\n\n[Output truncated: ${cut.shownLines} of ${cut.totalLines} lines.${fullOutputPath ? ` Full output saved to: ${fullOutputPath}]` : "]"}`;
				}

				const parts: Array<{ type: string; text?: string; data?: string; mimeType?: string }> = [
					{ type: "text", text },
				];
				for (const attachment of attachments) {
					parts.push({ type: "image", data: attachment.data, mimeType: attachment.mimeType });
				}

				return {
					content: parts,
					details: {
						cell: String(params.code).split("\n")[0].slice(0, 100),
						durationMs: Date.now() - started,
						truncated: cut.truncated,
						fullOutputPath,
						failed: Boolean(failure),
						stderr: stderr ? stderr.slice(0, 400) : undefined,
						// What this cell reached: the contributed host functions it called, in call
						// order, for the extensions whose capabilities they are.
						cellCalls: summarizeCellCalls(cellCalls),
					},
				};
			});
		} finally {
			cellRunning = false;
			cellDriving = false;
			cellStartedMonotonic = null;
			currentRunSignal = undefined;
			flushOwnNotices();
		}
	}

	async function startSession(ctx: unknown): Promise<string[]> {
		sessionCtx = ctx;
		sessionClosed = false;
		// Background handles are restored read-only: nothing is ever re-executed.
		try {
			const entries: any[] = (ctx as any)?.sessionManager?.getEntries?.() ?? [];
			const previous: any[] = [];
			for (const entry of entries) {
				if (entry?.type === "custom" && entry.customType === "rlm-bg" && entry.data) previous.push(entry.data);
			}
			if (previous.length > 0) background.restore(previous);
		} catch {
			// Restoration is best effort; a missing record must not fail a session.
		}
		return ensurePreflight();
	}

	async function endTurn(): Promise<void> {
		// The other half of the mode-change check: a turn where the model answered without running a
		// cell still ends the shells a mode change made unsafe.
		try {
			await noteModeChange(cwdMode());
		} catch {
			/* a kill that fails must not fail the turn */
		}
		// A failed rotation is usually transient (pool exhaustion), so the failure cap is per
		// turn rather than per session.
		rotateFailures = 0;
		rotateRetryAt = rotateAt < maxSuspensions ? rotateAt : Number.POSITIVE_INFINITY;
		await dumpKernel();
	}

	async function shutdown(): Promise<void> {
		sessionClosed = true;
		for (const timer of wakeTimers.values()) clearTimeout(timer);
		wakeTimers.clear();
		await dumpKernel();
		await background.shutdownAll();
		// ...and the same for whatever a foreground call is still running: the exit hook covers a process
		// that ends, but this one may not — `/new`, a fork, a mode change — and the call's own reaper is
		// the abort, which nobody sent. Its promise settles as killed, because `run()` resolves on a kill.
		foreground.killAll();
		try {
			await session?.close();
		} catch {
			/* the kernel may already be gone */
		}
		try {
			await pool?.close();
		} catch {
			/* the kernel may already be gone */
		}
		session = null;
		pool = null;
		cwdMounts.clear();
		scratchMount = null;
		starting = null;
		journal = [];
		journalPath = "";
		restored = null;
		lastMode = null;
		modeNote = null;
		ownNotices.length = 0;
	}

	return {
		execute,
		startSession,
		endTurn,
		shutdown,
		currentCell: () => currentCell,
		root: () => root,
		scratch: () => scratch,
		progress: () => currentProgress,
		/**
		 * What this kernel is waiting on right now (rlm-stop tickets 05/06): the calls monty's driver
		 * still holds futures for, oldest first, each with the bound it declared, plus whether monty is
		 * executing at all. Computed at read time from the chain, so there is no stored state to drift —
		 * and empty between cells, after a rotation and after `shutdown()`, deliberately unlike the
		 * sticky `currentCell`/`progress` above.
		 */
		runSignal: () => currentRunSignal,
		activity: () => {
			const now = performance.now();
			return {
				cell_running: cellDriving,
				calls: hostChain.outstanding().map((call) => ({
					name: call.name,
					...(call.detail ? { detail: call.detail } : {}),
					started_at: new Date(call.startedAt).toISOString(),
					age_ms: Math.max(0, Math.round(now - call.startedMonotonic)),
					timeout_s: call.timeout_s,
				})),
				last_call_at: hostChain.lastStartedAt(),
				// `calls` is empty for a cell that makes no host call, so the cell's own age is the only
				// thing a reader can show for it (09) — and the budget it is read against is published
				// here rather than duplicated in the footer (04).
				cell_age_ms:
					cellDriving && cellStartedMonotonic !== null ? Math.max(0, Math.round(now - cellStartedMonotonic)) : null,
				cell_budget_s: maxFeedDurationSecs,
			};
		},
		problems: () => ensurePreflight(),
		contribute: (contribution) => ledger.accept(contribution),
		/** What a policy needs in order to name the shells it would stop (readonly-limits ticket 03). */
		backgrounds: () =>
			background.list().map((handle) => ({
				id: handle.id,
				command: handle.command,
				status: handle.status,
				started_at: handle.started_at,
				// Straight from the record, computed there: this is the same fact the model's own
				// `bg_poll` reads, and one clock produced it (04).
				age_ms: handle.age_ms,
				timeout_s: handle.timeout_s,
				// The lease's clock, so a footer can print the deadline a leased shell has and a declared one
				// does not (see `BackgroundInfo.lease_s`).
				lease_s: handle.lease_s,
			})),
		killBackgrounds: async (ids?: string[]) => {
			const wanted = ids && ids.length > 0 ? new Set(ids.map(String)) : null;
			const killed: string[] = [];
			for (const handle of background.list()) {
				if (handle.status !== "running") continue;
				if (wanted && !wanted.has(handle.id)) continue;
				background.kill(handle.id);
				killed.push(handle.id);
			}
			return killed;
		},
		/**
		 * Kill the process groups of the foreground calls in flight right now.
		 *
		 * Synchronous and unawaited on purpose: its caller is the process's `exit` handler, which cannot
		 * await anything (`contract.ts`, `installExitReaper`). That works because each kill is a signal —
		 * the runs' own promises then settle on their own, in a process that is going away anyway.
		 */
		killForegrounds: () => foreground.killAll(),
	};
}
