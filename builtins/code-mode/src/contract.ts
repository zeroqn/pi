/**
 * The seam between `pi-code-mode` and a package that contributes to a kernel it does not
 * own — the whole contract from The published contract (map ticket 01), recorded as
 * `docs/adr/0001-code-mode-registry-seam.md`.
 *
 * Nothing here imports pi or monty. `mount` is handed a kernel factory, and the ledger is
 * handed a base surface, so every rule in this file is testable with no kernel at all —
 * which is what makes `test/contract.test.ts` a test of the rules rather than of monty.
 *
 * Three rules are worth restating where they are enforced, because each one is a decision
 * and not a convenience:
 *
 *  - **Published at module load, first wins.** Discovery must not depend on which
 *    extension pi loaded first (02 measured that both modules exist before any handler
 *    runs), and a consumer must never capture `mount` — read it off the registry.
 *  - **Validation is all-or-nothing.** One rejected name means nothing from that call is
 *    applied. A half-contributed kernel is worse than a bare one: a prelude line whose
 *    host function was rejected is a `NameError` at call time.
 *  - **`mount` is idempotent by session key.** pi will happily host two kernels behind one
 *    session and never say a word (02 §2), so the rule has to live here, and the mount
 *    count is the observable that proves it.
 */
import { resolve } from "node:path";

/** The rendezvous. Read off `globalThis` at call time, never captured (ticket 01). */
export const REGISTRY_KEY = Symbol.for("pi-code-mode:registry");
export const PUBLISHER = "pi-code-mode";
/** An integer, bumped on any breaking change to this file's surface. pi has no version
 * query of its own, so this field is the only way a consumer can tell an old code mode
 * from an absent one (02 §5).
 *
 * A *supplier* reads it too. Code mode validates a contribution all-or-nothing, so an older code
 * mode refuses a field it does not know **whole** — which makes a slot a package must be obeyed
 * through unsafe to contribute blind. **2 added {@link Guard}, 3 added {@link SearchEngine}, 4 added
 * {@link Egress} and 5 added {@link EgressVerdict}'s fenced allowance**: a package that has to be obeyed
 * rather than merely offered reads `handle.apiVersion` first, and fails closed below the version it needs. */
export const API_VERSION = 5;

export type HostFn = (...args: unknown[]) => Promise<unknown>;

export type Notice = {
	key: string;
	content: string;
	customType?: string;
	/** A notice is dropped when this says the reader already knows — the read rule. */
	cancelled?: () => boolean;
};

/** Which journals a session replays, and which scratch to seed from. rlm owns the rule
 * (provenance, v1 ticket 13); code mode only asks (ticket 03, C4). */
export type Provenance = {
	journals: string[];
	seedScratchFrom?: string;
};

/** The one fact the provenance rule needs from code mode: this session's own file, and the
 * index of its first journaled cell. Reading journals is code mode's; the rule is rlm's. */
export type OwnSession = {
	sessionFile?: string;
	firstIndex?: number;
};

/** The cwd mount's mode. `read-only` is monty's own (`[Errno 30]` on a write); `read-write` is
 * what a session gets with no guard. */
export type MountMode = "read-only" | "read-write";

/** One host call, as the kernel is about to make it. */
export type HostCall = {
	/** The name the kernel resolved: `bash_host`, `find`, `tool`, `web_search`, … */
	name: string;
	/** What the cell passed, positionally, with a trailing kwargs object kept as the callee's
	 * `bind` reads it — deliberately unnormalized, so the guard sees what the callee will see. */
	args: unknown[];
};

/** What a guard answers for one call. Anything but an explicit refusal means "run it". */
export type GuardVerdict = { allow: false; reason: string } | { allow: true } | undefined;

/**
 * The session's policy, as its owner states it — read-only mode is the one that exists.
 *
 * **One owner only**, like `onNotice`/`provenance`: a second declarer is refused whole. Both halves
 * are optional, and a call is only refused by an explicit `{allow: false}`, so this slot decides
 * rather than observes: watching a call is the journal's job, not a guard's.
 */
export type Guard = {
	/**
	 * Asked before **every** host call a cell can make — code mode's own base functions and every
	 * contributor's. `{allow: false}` stops the call and raises the refusal in the sandbox; the call
	 * is still recorded by the journal, so a replay raises the same exception instead of running it.
	 */
	before?: (call: HostCall) => GuardVerdict | Promise<GuardVerdict>;
	/**
	 * The mode this session's cwd mount gets. Asked at kernel start and again for every feed, so an
	 * answer that changes mid-session takes effect at the next cell. `undefined` means `read-write`.
	 */
	mountMode?: () => MountMode | undefined;
};

/**
 * The words around a granted call's result, supplied by the **egress owner** and applied by code mode.
 *
 * The vocabulary is the egress subject's, not code mode's: a revision of the marker text — or a second
 * consumer with a fence of its own — never touches this file. Code mode supplies only the act
 * (`applyFence` in `host.ts`), wrapping the one call's result in these three strings.
 */
export type Fence = { open: string; preamble: string; close: string };

/**
 * What an {@link Egress.before} answers: the guard's verdict, or a **fenced allowance**.
 *
 * `{ allow: true, fence }` is the call may run **and its answer is external text**, to be wrapped with
 * the owner's words before the cell sees it. {@link GuardVerdict} is untouched — "may this call run" and
 * "is its answer external text" stay two questions, which is why the fence belongs to the egress slot
 * rather than to a second field on the guard.
 */
export type EgressVerdict = GuardVerdict | { allow: true; fence: Fence };

/**
 * The session's **egress** policy: may a host call leave this host?
 *
 * The sibling of {@link Guard}, asked the same way at the same moment, and deliberately a **separate
 * slot** rather than a second entry in that one. The two ask different questions — `guard` asks *may
 * this call run*, `egress` asks *may it reach the network* — and a session can hold both answers with
 * neither implying the other: read-only mode governs the workspace, while the package whose subject is
 * the network governs what leaves it (`web-access`, whose fence covers the web content that arrives).
 * One shared slot is what would force the second subject to live inside the first owner's policy,
 * because `guard` is single-owner and a package cannot be obeyed through a slot it cannot reach.
 *
 * **One owner only**, in the same all-or-nothing family as `guard`/`onNotice`/`provenance`: a second
 * declarer is refused whole rather than silently ignored. `before` sees every call and answers for the
 * ones its subject covers; anything but an explicit `{allow: false}` means "run it", so a policy that
 * does not know a call lets it through — the same fail-open shape {@link Guard.before} has.
 */
export type Egress = {
	/** Asked before every host call, under {@link Guard.before}'s rules: `{allow: false}` is a refusal,
	 * and a `{allow: true, fence}` says the answer it allows is external text. */
	before?: (call: HostCall) => EgressVerdict | Promise<EgressVerdict>;
};

/** One grep hit, as a cell reads it. Both engines are asked for the file name and the line number, so
 * neither field is ever absent — which is what lets a cell index on them without a null check. */
export type Match = { path: string; line: number; text: string };

/** What a cell asked `grep` for, in the engine's terms rather than the cell's. */
export type GrepQuery = {
	pattern: string;
	path: string;
	glob: string | null;
	ignoreCase: boolean;
	literal: boolean;
	context: number;
	limit: number;
	/**
	 * The cell asked for the index with **rg's semantics**: `literal`/`ignore_case` decide the matcher,
	 * and the answer is ordered the way this file orders every other one rather than by the engine's
	 * ranking. The result *set* is the exact one; what it is not is rg's arrival order, which no index can
	 * reproduce — an index answers from the files it has, not from a walk.
	 */
	index: boolean;
	/** The cell asked for the engine's own matching and ordering rather than rg/fd's. Implies {@link index}. */
	fuzzy: boolean;
};

/** What a cell asked `find` for, in the engine's terms rather than the cell's. */
export type FindQuery = {
	pattern: string;
	path: string;
	limit: number;
	maxDepth: number;
	type: string;
	/** As {@link GrepQuery.index}. */
	index: boolean;
	/** As {@link GrepQuery.fuzzy}. */
	fuzzy: boolean;
};

/**
 * The session's search engine, when its owner declared one — FFF is the one that exists.
 *
 * **One owner only**, in the same all-or-nothing family as `guard`/`provenance`/`onNotice`. The slot is
 * deliberately *not* a pair of host functions named `grep`/`find`: those names are code mode's own
 * (`BASE_HOST_FNS`), and a contributor that owned them would own the fallback as well. An engine answers
 * the same **normalized** questions the base functions ask rg/fd, in the same shapes, so that a cell
 * cannot tell which one answered — which is the property that makes a swap safe at all.
 *
 * **Two lanes, and the cell picks one.** `fuzzy` asks for the engine's own matching and ordering;
 * `index` asks for the index with the cell's own matcher and this file's ordering — the fast exact lane.
 * Without either, the engine is not called at all, which is what keeps rg/fd the default answer for every
 * question a cell did not ask the index for. `{@link GrepQuery.index}` and `{@link GrepQuery.fuzzy}` are
 * additive fields: a code mode that predates `index` never sets it, and an engine written against that
 * older shape sees `false` and answers exactly as it did.
 */
export type SearchEngine = {
	grep(query: GrepQuery, signal?: AbortSignal): Promise<Match[]>;
	find(query: FindQuery, signal?: AbortSignal): Promise<string[]>;
};

export type Contribution = {
	owner: string;
	hostFns?: Record<string, HostFn>;
	/** Appended after the base prelude, verbatim. */
	prelude?: string;
	/** Appended after the base description, verbatim — the contributor owns its separators. */
	description?: string;
	/** Appended after the base snippet, verbatim, for the same reason. */
	snippet?: string;
	/** Appended to the base guidelines, in owner order. */
	guidelines?: string[];
	/**
	 * How a kernel that has no rlm tells the model something.
	 *
	 * **One owner only.** A second declarer is refused, in the same shape and with the same severity
	 * a *malformed* slot already gets — see the slot check in `accept`. Silently ignoring the second
	 * declaration is the failure this rule exists to prevent; an owner may replace its own.
	 */
	onNotice?: (notice: Notice) => void;
	/** Which journals this session replays, and what to seed its scratch from. One owner only. */
	provenance?: (ctx: unknown, own: OwnSession) => Provenance;
	/** Whether a host call may run, and which mode the cwd mount gets. One owner only. */
	guard?: Guard;
	/** Whether a host call may leave the network. One owner only, and a slot of its own (see {@link Egress}). */
	egress?: Egress;
	/** What answers `grep`/`find`, when this session has an engine of its own. One owner only. */
	search?: SearchEngine;
};

export type Rejection = { name: string; reason: string };
export type Receipt = { owner: string; accepted: string[]; rejected: Rejection[] };

/**
 * One background shell, as a consumer of the handle needs to see it: enough to name it to a human, and
 * enough for that human to judge whether it is worth stopping.
 *
 * Deliberately a projection rather than the handle's whole record — a caller deciding whether to stop a
 * shell needs to say *which* shell and *what it is doing*, and nothing else. `age_ms` and `timeout_s`
 * joined it for the footer (`.scratch/long-work` ticket 04): *what it is doing* includes how long it has
 * been at it, and against what bound. Both are computed **in the kernel, at read time** — a painter
 * subtracting two timestamps of its own would make an honest five-minute shell look an hour old after the
 * host slept, which is the rule `rlm-stop` ticket 06 measured.
 *
 * `null` for `age_ms` means *this process cannot say* — a finished handle, or one restored from an
 * earlier session — never "young".
 */
export type BackgroundInfo = {
	id: string;
	command: string;
	status: string;
	started_at: string;
	age_ms: number | null;
	timeout_s: number | null;
	/**
	 * Seconds until an **unattended** shell is killed — the lease's countdown, or `null` when there is no
	 * such deadline (a declared bound, a finished handle, one restored from an earlier session).
	 *
	 * Here rather than only on the model's own `bg_poll` because a *reader* needs it too: rlm's footer
	 * paints `age_scores/timeout_s`, and an hour-old leased shell has no `timeout_s` at all — so without
	 * this the human's line shows an age and no deadline, which is exactly the reading the lease exists to
	 * prevent (`long-work` 03's "an age says only *old*"). Optional, and unbumped: an added optional
	 * member is a shape every reader already tolerates, and an older code mode answers none.
	 */
	lease_s?: number | null;
};

/** One host call a session is waiting on, as another session can see it (rlm-stop ticket 05). */
export type KernelCall = {
	/** The host function's name — `bash_host`, `rlm_wait`, … */
	name: string;
	/** What it is doing in a few words, when it can say: `bash` reports its command's first line. */
	detail?: string;
	/** When it started, for a reader that wants to print it (`age_ms` is the number to judge by). */
	started_at: string;
	/**
	 * Its age, from the **kernel's own monotonic reference**: a wall-clock jump (a host that slept)
	 * must not make an honest call look minutes old, so a reader never compares two clocks across a
	 * process boundary (rlm-stop ticket 06's measured rule).
	 */
	age_ms: number;
	/** The bound the call declared for itself, in seconds. `null` is unbounded, and is the default. */
	timeout_s: number | null;
};

/**
 * What a kernel is waiting on right now.
 *
 * The point of publishing this rather than leaving a reader to infer it: a child session that is
 * quiet in its transcript may be computing, waiting on one long call, or wedged, and only the kernel
 * knows which. `age_ms` is how a caller separates "a call is in flight" from "a call has been in
 * flight for an hour".
 */
export type KernelActivity = {
	/** True only while monty is **executing** a cell — not while a cell is queued, and not between cells. */
	cell_running: boolean;
	/** Every outstanding call, oldest first. Empty between cells, after a rotation and after shutdown. */
	calls: KernelCall[];
	/** Epoch ms of the newest host call started in this kernel, or null before any call. */
	last_call_at?: number | null;
	/**
	 * How long the running cell has been executing, from the kernel's own monotonic reference.
	 *
	 * `calls` cannot answer this for a cell that makes **no host call** — a pure spin has an empty list —
	 * and that is the shape a human most needs to see (`long-work` ticket 09). `null` means no cell is
	 * driving: the same emptiness rule `calls` obeys, and the same *absent is not idle* rule `activity`
	 * itself keeps.
	 */
	cell_age_ms: number | null;
	/**
	 * The feed budget this kernel enforces, in seconds, so a reader's denominator is the limit that will
	 * actually kill the cell rather than a second copy of the constant that can drift
	 * (`long-work` ticket 07 decided it; 09 published it here).
	 */
	cell_budget_s: number;
};

/** What a kernel must provide for the mounter to wrap it into a handle. */
export type KernelHandleCore = {
	currentCell: () => string;
	root: () => string;
	scratch: () => string;
	/** The running cell's progress sink, for a contributor that has something to say while it
	 * works (web-access's fetches do). Undefined between cells. */
	progress: () => ((text: string) => void) | undefined;
	/** The preflight's answer. Async because the checks are: a caller that needs them (rlm,
	 * to report them on its own surface) awaits, and the answer is memoised. */
	problems: () => Promise<string[]>;
	/**
	 * The background shells this session's kernel is holding, running or finished.
	 *
	 * On the handle rather than in a contribution because a **policy** has to be able to name what it
	 * would stop: a read-only mode cannot reach a host process, so a mode that claims the workspace is
	 * frozen has to be able to see the shells that would write to it, and to say which ones to a human.
	 * Optional, so an older code mode is served exactly as it was.
	 */
	backgrounds?: () => BackgroundInfo[];
	/** Kill the running ones — all of them, or exactly `ids` — answering with what it killed. */
	killBackgrounds?: (ids?: string[]) => Promise<string[]>;
	/**
	 * Kill the process groups of the foreground calls running right now.
	 *
	 * Synchronous, because its caller is the process's `exit` handler ({@link installExitReaper}), which
	 * cannot await. Optional and unbumped, like the readers around it: an older code mode answers none, and
	 * a reaper that finds nothing is exactly a session with no foreground call in flight.
	 */
	killForegrounds?: () => void;
	/**
	 * What this kernel is waiting on *right now* (rlm-stop ticket 05), computed at read time from the
	 * driver's own future map and the per-call bounds the host functions declared.
	 *
	 * Optional, so an older code mode is served exactly as it was — and **absent means *unknown*, never
	 * *idle***: a reader that cannot tell those apart would report a wedged child as a healthy one. No
	 * apiVersion bump: `versionProblem`'s rule is that the shape is the guard, and an added optional
	 * member is a shape every reader already tolerates.
	 */
	activity?: () => KernelActivity;
	/**
	 * The signal of the run driving a cell **right now**, or `undefined` between cells
	 * (`.scratch/long-work` ticket 08).
	 *
	 * A contributor's host function that spawns its own process cannot see the run's abort otherwise —
	 * `abortable` wraps the *call*, and a spawn inside a contributor happens outside `run()`. The one
	 * real instance found the gap itself: `zvec-grep`'s executor is already signal-aware (it kills the
	 * process group on abort, SIGTERM then SIGKILL) and passed a literal `undefined`, because a
	 * contributor's host function is handed no `pi` and had no way to reach the run.
	 *
	 * The reader answers the signal of the *current* call rather than a session-level one, since pi owns
	 * one `AbortController` per run and the signal that reaches a cell is that run's. Optional, unbumped:
	 * an added optional member is a shape every reader already tolerates.
	 *
	 * **Whose work the process is** decides whether to honour it. A process producing output for the
	 * model does; a process the *human* is typing into — `ask-user-question`'s editor — does not, and
	 * that is a decision rather than an omission: their buffer survives the aborted turn, and the cell
	 * that would have read the file back is gone.
	 */
	runSignal?: () => AbortSignal | undefined;
	contribute: (contribution: Contribution) => Receipt;
};

export type KernelHandle = KernelHandleCore & {
	readonly publisher: string;
	readonly apiVersion: number;
	readonly sessionKey: string;
	/** 1 = the one kernel for this session; >1 = the idempotency rule doing its job. */
	readonly mounts: number;
	/**
	 * The object `create` returned — the kernel itself.
	 *
	 * It rides on the handle so that **any** code-mode instance in this process can reach a
	 * session's kernel, not only the one that created it. A child's kernel is mounted through the
	 * registry by whichever instance published it (the child loads no code-mode entry of its own),
	 * and a `/reload` or `/new` re-imports this entry, so the instance holding a kernel in a local
	 * map is not the instance that later handles that session's ctx.
	 */
	readonly kernel: KernelHandleCore;
	/**
	 * The ctx the kernel was mounted for, kept for one purpose: {@link sessionIsAlive} asks whether
	 * that session still exists. A session whose ctx has been invalidated is gone — its kernel has to
	 * be dumped and closed — while a session that is merely idle (a finished child, which `send` can
	 * still resume) must be left exactly as it is.
	 */
	readonly ctx: unknown;
};

export type RegistryEntry = {
	publisher: string;
	apiVersion: number;
	sessions: Map<string, KernelHandle>;
	mount: (pi: unknown, ctx: unknown) => KernelHandle;
	/**
	 * The factory a **spawned child** loads, when its loader can name one.
	 *
	 * A spawned child loads no ambient extensions, so without this its runner carries no code-mode
	 * instance at all: nothing running on the child can reach the kernel its spawner mounted, so no
	 * `agent_end` and no `session_shutdown` ever fires for it — the kernel is dumped neither at the
	 * end of a turn nor at its own disposal. The factory is the publisher's **own function object**,
	 * so the child's instance runs in this module instance and joins the sessions map this entry
	 * already published. Optional on purpose: an older code mode has none, and a child is then served
	 * exactly as it was before — mounted through the registry, dumped late.
	 */
	childExtension?: () => ((pi: unknown) => void) | undefined;
};

/**
 * The process-level reaper: what happens to the work a session has in flight when pi itself goes away.
 *
 * Both shapes are `detached` — that is what lets their process group be killed as a unit — so both
 * outlive pi. Every other ending is already handled: the abort leaves a background shell alone by
 * design, a read-only mode change kills it, `session_shutdown` kills it, and a later session reaps a
 * kernel whose session is gone. What none of those cover is the process simply **ending** with work
 * still running, and there the two shapes differ in a way worth stating:
 *
 *  - a **background shell** becomes an orphan nobody owns, and the *next* session's `restore` finds it;
 *  - a **foreground call** is turn-owned and has no record at all — a call writes its journal entry only
 *    when the cell returns — so a leaked one is invisible to every later session. Measured: `sleep 300`
 *    under `bash -lc` survives a SIGKILLed pi and is reparented to init. Only this hook can end it.
 */

/** Once per process, keyed like every other cross-instance rendezvous in this repo. */
const EXIT_REAPER = Symbol.for("pi-code-mode:exit-reaper");

/**
 * Kill everything running for every mounted kernel, now: background shells and the process groups of
 * foreground calls in flight.
 *
 * Both kills happen before their first `await` (`kernel.ts` has none in either), which is what makes
 * this usable at all — an `exit` handler cannot await anything. That is a property rather than an
 * accident, and `test/exit-hook.test.ts` pins it against a real shell: a later edit that puts an `await`
 * in front of a kill would leave the work running while the process died.
 */
export function reapProcesses(sessions: Map<string, KernelHandle>): void {
	const kill = (fn: (() => unknown) | undefined) => {
		try {
			void fn?.();
		} catch {
			// One session's failure must not spare the next one's processes.
		}
	};
	for (const handle of sessions.values()) {
		kill(handle.killBackgrounds);
		kill(handle.killForegrounds);
	}
}

/**
 * Install {@link reapProcesses} as the process's own `exit` handler, once per process.
 *
 * **Why `exit`, and not a signal.** A listener for SIGTERM, SIGINT or SIGHUP *replaces* that signal's
 * default action — Node will not terminate on a signal that has a listener — so an extension that
 * installed one would silently change how pi shuts down, and re-raising would fight a handler pi may
 * already have. `exit` carries no such meaning: it runs on every path that ends the process through
 * `process.exit()`, including pi's own signal handling, and adding a listener changes nothing else.
 *
 * Its limits, stated rather than implied: SIGKILL reaches no handler at all, and a default-signal
 * termination runs none either. That is why a shell that does leak is *also* bounded after the fact —
 * the next session's `restore` finds it, reports it as running, and leases it (`background.ts`).
 */
export function installExitReaper(sessions: Map<string, KernelHandle>): void {
	const glob = globalThis as Record<symbol, unknown>;
	if (glob[EXIT_REAPER]) return;
	glob[EXIT_REAPER] = true;
	process.on("exit", () => reapProcesses(sessions));
}

/** The names code mode's own kernel answers. No contribution may take one. */
export const BASE_HOST_FNS = [
	"bash_host",
	"find",
	"grep",
	"read_image",
	"bg_poll",
	"bg_read",
	"bg_kill",
	"bg_list",
	"bg_extend",
	"notify_after",
	"cancel_notify",
];

/** The exact surface of a contribution: an unknown field is a typo, and a typo is loud. */
const CONTRIBUTION_FIELDS = [
	"owner",
	"hostFns",
	"prelude",
	"description",
	"snippet",
	"guidelines",
	"onNotice",
	"provenance",
	"guard",
	"egress",
	"search",
];

/** The static half of what the model and the kernel see. The *prelude's* base is not here:
 * it is a function of `ROOT` and `SCRATCH`, so the kernel builds it and the ledger only
 * appends (`preludeTail`). */
export type BaseSurface = {
	description: string;
	snippet: string;
	guidelines: string[];
};

export type SessionKeys = { of: (ctx: unknown) => string };

export type EntryLookup =
	| { status: "absent" }
	| { status: "wrong-shape"; reason: string }
	| { status: "found"; entry: RegistryEntry };

export type Mounter = {
	mount: (pi: unknown, ctx: unknown) => KernelHandle;
	retire: (ctx: unknown) => boolean;
	/** Retire by key. `retire` cannot be used on a session that is already gone: `keys.of` reads
	 * the ctx, and reading a disposed ctx throws. */
	retireKey: (key: string) => boolean;
	sessions: Map<string, KernelHandle>;
};

/**
 * The session key, resolved from `ctx.sessionManager` and never from the `ctx` object:
 * `createContext()` hands out a fresh object per call (pi's `runner.js:503-560`), so ctx
 * identity is not stable — not across the double `session_start` an RPC replacement fires,
 * and not between two handlers in one bind. An unpersisted session keys on the session
 * manager's identity instead, so it stays shareable in-process without a second kernel.
 */
export function createSessionKeys(): SessionKeys {
	// Host bridge can see a manager before this mounter does, in a different module instance.
	const slot = Symbol.for("pi:unpersisted-session-keys");
	const shared = globalThis as Record<symbol, { byManager: WeakMap<object, string>; next: number }>;
	const keys = (shared[slot] ??= { byManager: new WeakMap(), next: 0 });
	return {
		of(ctx: unknown) {
			const anyCtx = ctx as { sessionManager?: { getSessionFile?: () => string | undefined } } | null;
			const file = anyCtx?.sessionManager?.getSessionFile?.();
			if (file) return resolve(file);
			const anchor: object = (anyCtx?.sessionManager as object) ?? (ctx as object) ?? {};
			let key = keys.byManager.get(anchor);
			if (!key) {
				key = `unpersisted#${++keys.next}`;
				keys.byManager.set(anchor, key);
			}
			return key;
		},
	};
}

/**
 * Whether a ctx is still usable. pi invalidates a disposed session's runner, after which **every**
 * property of that ctx throws — `sessionManager` included — so touching one is the only probe there
 * is. It is what tells a kernel whose session is gone (reap it) from one that is merely idle (leave
 * it: a finished child is still resumable).
 */
export function sessionIsAlive(ctx: unknown): boolean {
	if (ctx === undefined || ctx === null) return false;
	try {
		void (ctx as { sessionManager?: unknown }).sessionManager;
		return true;
	} catch {
		return false;
	}
}

/** Publish, first wins. A second publisher joins the first entry rather than replacing it,
 * so a duplicate install cannot fork the session map. */
/**
 * The sessions map both the publisher and its consumers must use. Read it *before* building
 * the mounter: a second code-mode instance in one process (pi's `/reload` re-imports the
 * entry) must join the existing map rather than start a second one, or the reloaded entry
 * would mount kernels nobody can see.
 */
export function registrySessions(glob: Record<symbol, unknown> = globalThis as never): Map<string, KernelHandle> {
	const existing = glob?.[REGISTRY_KEY] as RegistryEntry | undefined;
	return existing?.sessions instanceof Map ? existing.sessions : new Map<string, KernelHandle>();
}

/**
 * Publish. A different publisher is refused outright — that is a duplicate install, and it
 * must not fork the map. The *same* publisher republishing is a reload: the fresh `mount`
 * takes over (it is the one whose handlers are live) while the sessions map, which the
 * caller obtained from `registrySessions`, is carried across untouched.
 */
export function publish(entry: RegistryEntry, glob: Record<symbol, unknown> = globalThis as never): {
	published: boolean;
	reason?: string;
} {
	const existing = glob?.[REGISTRY_KEY] as RegistryEntry | undefined;
	if (existing !== undefined && existing !== null) {
		if (existing.publisher !== entry.publisher) {
			return { published: false, reason: `already published by ${String(existing.publisher)}` };
		}
		if (existing.sessions instanceof Map && existing.sessions !== entry.sessions) {
			entry.sessions = existing.sessions;
		}
	}
	glob[REGISTRY_KEY] = entry;
	return { published: true };
}

export function findEntry(glob: Record<symbol, unknown> = globalThis as never): EntryLookup {
	const raw = glob?.[REGISTRY_KEY];
	if (raw === undefined || raw === null) return { status: "absent" };
	const problem = shapeProblem(raw);
	if (problem) return { status: "wrong-shape", reason: problem };
	return { status: "found", entry: raw as RegistryEntry };
}

function shapeProblem(raw: unknown): string | null {
	if (typeof raw !== "object" || raw === null) return "the registry entry is not an object";
	const entry = raw as Partial<RegistryEntry>;
	if (typeof entry.publisher !== "string") return "the entry has no publisher name";
	if (typeof entry.apiVersion !== "number") return "the entry has no numeric apiVersion";
	if (!(entry.sessions instanceof Map)) return "the entry has no sessions map";
	if (typeof entry.mount !== "function") return "the entry has no mount function";
	return null;
}

/** The consumer's version check: the entry must be at least as new as what this build
 * needs. A newer entry with an unchanged shape is fine — the shape check is the guard. */
export function versionProblem(entry: { apiVersion: number }, minimum = API_VERSION): string | null {
	if (typeof entry.apiVersion !== "number") return "the entry has no numeric apiVersion";
	if (entry.apiVersion >= minimum) return null;
	return `code mode's contract is version ${entry.apiVersion}, and this build needs ${minimum}`;
}

/**
 * The mounter: one kernel per session key, whoever asks first. `create` is called at most
 * once per key; every later call returns the same handle and counts itself.
 */
export function createMounter(options: {
	keys: SessionKeys;
	create: (pi: unknown, ctx: unknown, sessionKey: string) => KernelHandleCore;
	onExtraMount?: (sessionKey: string, mounts: number) => void;
	sessions?: Map<string, KernelHandle>;
}): Mounter {
	const sessions = options.sessions ?? new Map<string, KernelHandle>();
	const counts = new Map<string, number>();
	const wrap = (core: KernelHandleCore, key: string, ctx: unknown): KernelHandle => ({
		...core,
		// Both of these are the handle's reason to exist rather than bookkeeping: `kernel` is how an
		// instance reaches a session it did not mount, and `ctx` is how it tells a gone session from
		// an idle one (see the type).
		kernel: core,
		ctx,
		publisher: PUBLISHER,
		apiVersion: API_VERSION,
		sessionKey: key,
		get mounts() {
			return counts.get(key) ?? 1;
		},
	});
	const retireKey = (key: string): boolean => {
		counts.delete(key);
		return sessions.delete(key);
	};
	return {
		sessions,
		mount(pi: unknown, ctx: unknown) {
			const key = options.keys.of(ctx);
			const existing = sessions.get(key);
			if (existing) {
				const mounts = (counts.get(key) ?? 1) + 1;
				counts.set(key, mounts);
				options.onExtraMount?.(key, mounts);
				return existing;
			}
			counts.set(key, 1);
			const handle = wrap(options.create(pi, ctx, key), key, ctx);
			sessions.set(key, handle);
			return handle;
		},
		retire: (ctx: unknown) => retireKey(options.keys.of(ctx)),
		retireKey,
	};
}

const NAME_RE = /^[A-Za-z_][A-Za-z0-9_]*$/;

/**
 * The contribution ledger: what has been contributed, and the composed surface it adds up
 * to. Owner order is the order of first acceptance, so the composed description and
 * guidelines are deterministic across runs — which is what makes the byte-identical check
 * in `acceptance.md` mean something.
 */
export function createLedger(spec: { reserved: string[]; base: BaseSurface; onChange?: () => void }) {
	const accepted = new Map<string, Contribution>();
	let closed: string | null = null;

	const fieldsOf = (contribution: Contribution): string[] => {
		const names = Object.keys(contribution.hostFns ?? {});
		for (const field of CONTRIBUTION_FIELDS) {
			if (field === "owner" || field === "hostFns") continue;
			if (contribution[field as keyof Contribution] !== undefined) names.push(field);
		}
		return names;
	};

	const refuse = (owner: string, rejected: Rejection[]): Receipt => ({ owner, accepted: [], rejected });

	return {
		/** The window closes at the first cell: the prelude is fed once, so a late
		 * contribution could only half-arrive. */
		close(reason = "kernel already started") {
			closed ??= reason;
		},
		isOpen() {
			return closed === null;
		},
		owners(): string[] {
			return [...accepted.keys()];
		},
		accept(contribution: Contribution): Receipt {
			const owner = typeof contribution?.owner === "string" ? contribution.owner.trim() : "";
			if (!owner) return refuse(String(contribution?.owner ?? ""), [{ name: "owner", reason: "a contribution needs a non-empty owner" }]);
			if (closed) return refuse(owner, [{ name: "<contribution>", reason: closed }]);

			const rejected: Rejection[] = [];
			for (const key of Object.keys(contribution)) {
				if (!CONTRIBUTION_FIELDS.includes(key)) rejected.push({ name: key, reason: "unknown contribution field" });
			}
			for (const field of ["prelude", "description", "snippet"]) {
				const value = contribution[field as "prelude" | "description" | "snippet"];
				if (value !== undefined && typeof value !== "string") rejected.push({ name: field, reason: "not a string" });
			}
			if (contribution.guidelines !== undefined) {
				if (!Array.isArray(contribution.guidelines)) rejected.push({ name: "guidelines", reason: "not an array" });
				else if (contribution.guidelines.some((line) => typeof line !== "string"))
					rejected.push({ name: "guidelines", reason: "an entry is not a string" });
			}
			for (const field of ["onNotice", "provenance"]) {
				const value = contribution[field as "onNotice" | "provenance"];
				if (value !== undefined && typeof value !== "function") rejected.push({ name: field, reason: "not a function" });
			}
			// The two policy slots are validated by one rule, because they are one shape: an object whose
			// declared halves are functions. `guard` has a second half (the mount mode); `egress` does not.
			for (const [field, halves] of [
				["guard", ["before", "mountMode"]],
				["egress", ["before"]],
			] as const) {
				const policy = contribution[field];
				if (policy === undefined) continue;
				if (typeof policy !== "object" || policy === null || Array.isArray(policy)) {
					rejected.push({ name: field, reason: "not an object" });
					continue;
				}
				// An unknown key is a typo, and a typo is loud — the same rule the contribution's own
				// fields get. The one it catches is real: `mountMode` copied onto an `egress` policy,
				// which would otherwise be accepted and silently do nothing.
				for (const key of Object.keys(policy)) {
					if (!(halves as readonly string[]).includes(key))
						rejected.push({ name: `${field}.${key}`, reason: "not a field of this slot" });
				}
				for (const half of halves) {
					const value = (policy as Record<string, unknown>)[half];
					if (value !== undefined && typeof value !== "function")
						rejected.push({ name: `${field}.${half}`, reason: "not a function" });
				}
			}
			if (contribution.search !== undefined) {
				const engine = contribution.search;
				if (typeof engine !== "object" || engine === null || Array.isArray(engine))
					rejected.push({ name: "search", reason: "not an object" });
				else
					// Both halves are required: a partial engine would leave one primitive quietly on
					// rg/fd while the session believed it had been swapped, which is a half-arrived
					// surface of exactly the kind the all-or-nothing rule exists to prevent.
					for (const field of ["grep", "find"] as const) {
						if (typeof engine[field] !== "function")
							rejected.push({ name: `search.${field}`, reason: "not a function" });
					}
			}
			// Names other owners already hold: an owner may replace its own, never steal.
			const taken = new Map<string, string>();
			for (const [otherOwner, other] of accepted) {
				if (otherOwner === owner) continue;
				for (const name of Object.keys(other.hostFns ?? {})) taken.set(name, otherOwner);
			}
			for (const [name, fn] of Object.entries(contribution.hostFns ?? {})) {
				if (!NAME_RE.test(name)) rejected.push({ name, reason: "not a usable host-function name" });
				else if (spec.reserved.includes(name)) rejected.push({ name, reason: "code mode's own host function" });
				else if (taken.has(name)) rejected.push({ name, reason: `already contributed by ${taken.get(name)}` });
				else if (typeof fn !== "function") rejected.push({ name, reason: "not a function" });
			}
			// The observer slots are single-owner as well, and the check is deliberately the same
			// shape: a second declarer is **refused** rather than silently ignored, which is what a
			// slot dispatched first-owner-wins would otherwise do. An owner may still replace its own,
			// which is what keeps a second `session_start` free.
			for (const field of ["onNotice", "provenance", "guard", "egress", "search"] as const) {
				if (contribution[field] === undefined) continue;
				for (const [otherOwner, other] of accepted) {
					if (otherOwner === owner) continue;
					if (other[field] !== undefined) {
						rejected.push({ name: field, reason: `already declared by ${otherOwner}` });
						break;
					}
				}
			}
			if (rejected.length > 0) return refuse(owner, rejected);
			// Replace wholesale, keeping the owner's position: a second `session_start` costs nothing.
			accepted.set(owner, contribution);
			// The tool's description is composed from this ledger, so an accepted contribution
			// means the registration has to be re-made (ticket 01 §4).
			try {
				spec.onChange?.();
			} catch {
				/* a registration that fails must not fail the contribution */
			}
			return { owner, accepted: fieldsOf(contribution), rejected: [] };
		},
		hostFns(): Record<string, HostFn> {
			const merged: Record<string, HostFn> = {};
			for (const contribution of accepted.values()) Object.assign(merged, contribution.hostFns ?? {});
			return merged;
		},
		/** Only the contributed half: the base prelude is built from `ROOT`/`SCRATCH` at kernel
		 * start, and the kernel prepends it. */
		preludeTail(): string {
			return [...accepted.values()].map((c) => c.prelude ?? "").join("");
		},
		description(): string {
			return spec.base.description + [...accepted.values()].map((c) => c.description ?? "").join("");
		},
		snippet(): string {
			return spec.base.snippet + [...accepted.values()].map((c) => c.snippet ?? "").join("");
		},
		guidelines(): string[] {
			const lines = [...spec.base.guidelines];
			for (const contribution of accepted.values()) lines.push(...(contribution.guidelines ?? []));
			return lines;
		},
		/** The session's policy, from its one declarer. */
		guard(): Guard | undefined {
			for (const contribution of accepted.values()) {
				if (contribution.guard) return contribution.guard;
			}
			return undefined;
		},
		/** The session's egress policy, from its one declarer. */
		egress(): Egress | undefined {
			for (const contribution of accepted.values()) {
				if (contribution.egress) return contribution.egress;
			}
			return undefined;
		},
		/** The session's search engine, from its one declarer. */
		search(): SearchEngine | undefined {
			for (const contribution of accepted.values()) {
				if (contribution.search) return contribution.search;
			}
			return undefined;
		},
		/** How a kernel with no rlm reaches the model. */
		notify(notice: Notice): boolean {
			for (const contribution of accepted.values()) {
				if (contribution.onNotice) {
					contribution.onNotice(notice);
					return true;
				}
			}
			return false;
		},
		provenance(ctx: unknown, own: OwnSession = {}): Provenance | undefined {
			for (const contribution of accepted.values()) {
				if (contribution.provenance) return contribution.provenance(ctx, own);
			}
			return undefined;
		},
	};
}

export type Ledger = ReturnType<typeof createLedger>;

/**
 * The exception a guard's refusal becomes in the sandbox.
 *
 * `PermissionError` on purpose, and it is the **name** that does the work rather than the type:
 * monty maps a thrown JS error onto a Python exception by `.name` when that name is a known Python
 * exception (`@pydantic/monty` `dist/session.js`, `jsErrorParts`), and `PermissionError` is on that
 * list — the same exception the read-only mount itself raises (`[Errno 30]` is one). The journal
 * records the name, so a replay raises the same exception rather than a `RuntimeError`.
 */
export function refusal(reason: string): Error {
	const error = new Error(reason);
	error.name = "PermissionError";
	return error;
}

/**
 * The exception an aborted turn becomes in the sandbox.
 *
 * `KeyboardInterrupt` on purpose, and again the **name** does the work rather than the type: monty
 * maps a thrown JS error onto a Python exception by `.name` when that name is a known Python
 * exception (`@pydantic/monty` `dist/session.js`, `jsErrorParts`, the same list `refusal` uses), and
 * `KeyboardInterrupt` is a direct `BaseException` subclass — so a cell's `except Exception` cannot
 * swallow an abort (`crates/monty-types/src/exceptions.rs:411`). That is the semantics the rlm-wait
 * map chose (`.scratch/rlm-wait/issues/06-how-an-abort-reaches-a-host-call.md`): the abort ends the
 * cell, and the only way to keep running is to catch a `BaseException`, which code mode refuses
 * anyway by rejecting every later call. The journal records the name, so a replay raises the same
 * exception rather than a `RuntimeError`.
 *
 * `killedProcess` is the half `.scratch/long-work/issues/01-the-aborts-kill.md` added, and it exists
 * because *abandoned* and *killed* are now different outcomes: a foreground shell is turn-owned and its
 * process group dies with the turn, while a promise — a join, a child, a background handle — is still
 * abandoned, not cancelled. The model is holding this message and nothing else, so it has to say which
 * one happened.
 */
/**
 * The abort reason the **kernel's own cell clock** raises, recognized by `abortable`.
 *
 * An abort may carry a reason, and this is the only reason this repo raises: a bare
 * `controller.abort()` produces a DOM `AbortError`, whose `.name` monty does not know as a Python
 * exception (`jsErrorParts`, the list `refusal`/`aborted` rely on), so replacing the standard abort
 * message with *any* reason would break the abort path. `TimeoutError` is on that list, is what monty
 * itself raises for a cell that overran its budget, and is catchable — which is fine here, and
 * deliberately unlike `aborted`: a cell that catches it can keep computing, but every later host call in
 * that cell is refused (the signal stays aborted) and monty's own clock ends it at the same number.
 */
export function budgetEnded(seconds: number, who: string | null, killedProcess: boolean): Error {
	const waiting = who ? ` while waiting for ${who}(...)` : "";
	const error = new Error(
		`the cell ran past its feed budget (${seconds}s)${waiting}${killedProcess ? "; its process group was killed" : ""}`,
	);
	error.name = "TimeoutError";
	return error;
}

/** The cell's shared foreground budget over its host calls. Like `budgetEnded` it raises `TimeoutError`,
 * so a cell can catch it — and every later non-exempt host call in that cell is refused. */
export function foregroundBudgetEnded(seconds: number, who: string | null, killedProcess: boolean): Error {
	const waiting = who ? ` while waiting for ${who}(...)` : "";
	const error = new Error(
		`the cell ran past its foreground budget (${seconds}s)${waiting}${killedProcess ? "; its process group was killed" : ""}; ` +
			"run longer work with background=True or end the turn — later foreground host calls in this cell are refused",
	);
	error.name = "TimeoutError";
	return error;
}

/**
 * The reason an abort carries, when it is one of this repo's own — the one case in which the standard
 * message is replaced (`abortable` asks; see {@link budgetEnded} for why the check is by name).
 */
export function abortReason(signal: AbortSignal): Error | null {
	const reason: unknown = signal.reason;
	return reason instanceof Error && reason.name === "TimeoutError" ? reason : null;
}

export function aborted(who: string, waited: boolean, killedProcess = false): Error {
	const error = new Error(
		waited
			? `aborted while waiting for ${who}(...)${killedProcess ? "; its process group was killed" : ""}`
			: `this cell was aborted; ${who}(...) was not run`,
	);
	error.name = "KeyboardInterrupt";
	return error;
}
