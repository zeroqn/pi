/**
 * readonly-mode — a query-only mode for pi.
 *
 * pi ships the blunt version of this already: `pi --tools read,grep,find,ls`
 * starts a session with no writer tools, `--exclude-tools` prunes a denylist,
 * and `--no-builtin-tools` empties the set. What flags cannot do is what this
 * extension adds:
 *
 *   - a toggle you can hit mid-session (/readonly, Ctrl+Alt+R) or set at launch
 *     (--readonly), persisted in the session so a resume keeps the guard;
 *   - an ambient read-only prompt, so the agent answers the question instead of
 *     drifting into edits;
 *   - a gate on bash's *contents*, not just on bash's presence, which is the
 *     load-bearing part: bash is otherwise a writer with extra steps.
 *
 * Enforcement is three independent layers, because any one alone leaks:
 *
 *   - the writer tools are removed from the active set, so the model is never
 *     offered them;
 *   - a tool_call handler vetoes writers that reach the session another way: a
 *     tool registered after the mode was enabled, or a tool that activates one
 *     (pi_lens_activate_tools can activate ast_grep_replace);
 *   - a **cell** is governed where it actually acts. This extension contributes a *guard* to
 *     `pi-code-mode` (`.scratch/readonly-guard`): the session's workspace is mounted `read-only`, so
 *     monty itself refuses a sandbox write, and every host call that is not code mode's own is refused
 *     unless the exemption list below names it. Without that layer a code-mode session's `/readonly`
 *     is a prompt and a status line and nothing else — the two name-and-text layers above cannot see
 *     inside a cell.
 *
 * A guardrail against incident, not a sandbox. It reasons about tool names, command text and a
 * hand-kept list of extension capabilities, so anything it cannot reason about it blocks. See
 * bash-allowlist.ts for what that means for shell commands, and EXEMPT_HOST_CALLS for the cell lane.
 */

import { resolve } from "node:path";
import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";
import type { KernelBackground, KernelGuard, KernelGuardVerdict, KernelHandle } from "../host-bridge/src/client.ts";
import {
	API_VERSION as HOST_API_VERSION,
	registerContributor,
	sessionKey,
	sessionRecord,
	type ChildBindInput,
	type SessionInput,
} from "../host-bridge/src/convention.ts";
import { checkReadOnlyCommand } from "./bash-allowlist.ts";

const STATE_ENTRY = "readonly-mode";
const STATUS_KEY = "readonly-mode";
/** This extension's name in a kernel's receipts, records and refusals. */
const OWNER = "readonly-mode";
/** The contract version a code mode must speak for a cell to be governed: 2 added the `guard` slot. */
const GUARD_API_VERSION = 2;

/**
 * The floors: session keys a *parent* session holds read-only, and that parent's **live** answer.
 *
 * A process-global, because a child's own load of this entry is a different module instance from its
 * spawner's (`moduleCache: false`) while both may be asked about the same kernel. A floor is a getter
 * rather than a boolean so a child *follows* its spawner instead of freezing at the moment of the
 * spawn — that is what makes it an inheritance rather than a copy, and it is what stops a child ever
 * being wider than the session that spawned it.
 */
export const FLOORS_KEY = Symbol.for("pi-readonly-mode:floors");

function floors(): Map<string, () => boolean> {
	const holder = globalThis as Record<symbol, unknown>;
	const existing = holder[FLOORS_KEY];
	if (existing instanceof Map) return existing as Map<string, () => boolean>;
	const created = new Map<string, () => boolean>();
	holder[FLOORS_KEY] = created;
	return created;
}

/** Tools known to modify the workspace. Kept exact for the active-set filter. */
const WRITER_TOOLS = new Set(["edit", "write", "apply_patch", "ast_grep_replace", "ast_grep_rewrite"]);

/**
 * Fail-closed name heuristic for the tool_call veto. The active-set filter can
 * only remove writers it was told about, so a writer registered later (or one
 * that only becomes active mid-session) is caught here by name. A false
 * positive costs one tool for the length of the mode, and the block reason says
 * which tool and why.
 */
const WRITER_NAME = /(^|_)(write|edit|replace|patch|delete|rename|move|create|apply)(_|$)/;

function isWriterTool(name: string): boolean {
	return WRITER_TOOLS.has(name) || WRITER_NAME.test(name);
}

// ---------------------------------------------------------------------------
// The cell lane: what a code mode's guard answers (`.scratch/readonly-guard`)
// ---------------------------------------------------------------------------

/** Code mode's own host calls. Never a policy question here: `bash_host` has its own rule below,
 *  and the rest are reads. A guard that also had to allow-list code mode's own surface would be
 *  claiming authority it does not have. */
const BASE_HOST_CALLS = new Set([
	"bash_host",
	"find",
	"grep",
	"read_image",
	"bg_poll",
	"bg_read",
	"bg_kill",
	"bg_list",
	// `bg_extend` grants a background shell more time (`.scratch/bg-lease/REPORT.md`). Code mode's own call
	// like the other four, and not a policy question: the mode kills every running handle when it turns on
	// (readonly-guard ticket 10) and refuses `bash_host background=True` while it is on, so there is nothing
	// here to extend — and an unlisted code-mode name would be refused as an unknown extension capability.
	"bg_extend",
]);

/**
 * Route host calls: a call whose *capability* is the name it carries rather than its own name.
 *
 * The tool bridge is the one route today — `await tool("ctx_search")` arrives as a single call named
 * `tool` whose first argument is the real name. Code mode hands the guard the call as the kernel makes
 * it (readonly-guard ticket 02), so the route's shape is read *here*, in the policy, and is never
 * taught to code mode.
 */
const ROUTES: Record<string, number> = { tool: 0 };

/**
 * The exemption list: what an extension may reach from a cell while the mode is on.
 *
 * Read-only mode is an **allowlist** (readonly-guard ticket 01, answer 1): every host call that is not
 * code mode's own is refused unless it is named here. So this list is the only place an extension's
 * capability is let through, and it is edited **by hand, with a reason per entry** — an extension
 * cannot add itself, which is the whole point: nothing is permitted silently, and a name that is
 * missing is refused rather than waved through.
 *
 * **A stale entry is the dangerous half.** When a contributor drops a name, delete its line: the
 * refusal is what proves the list is load-bearing (ticket 07's check). `ctx_*` are here because
 * Magic Context's own store is deliberately outside this mode (see the map's Out of scope).
 */
const EXEMPT_HOST_CALLS: Array<{ name: string; reason: string }> = [
	{ name: "rlm_spawn", reason: "delegates a child session; its own transcript is not the workspace" },
	{ name: "rlm_poll", reason: "reads a delegated child's progress" },
	{ name: "rlm_list", reason: "lists this session's delegated children" },
	{ name: "rlm_remove", reason: "disposes a child this session spawned" },
	{ name: "rlm_send", reason: "messages a child this session spawned" },
	{ name: "rlm_find_models", reason: "reads the model catalogue" },
	{ name: "rlm_tree_cost", reason: "reads token accounting" },
	{ name: "agent_message_send", reason: "messages a child, or the parent from inside one" },
	{ name: "web_search", reason: "reads the web; nothing but the session's own scratch is written" },
	{ name: "fetch_content", reason: "reads one page into the session's scratch" },
	{ name: "skills_host", reason: "lists learned skills" },
	{ name: "skill_host", reason: "reads one skill file" },
	{
		name: "ask_user_question",
		reason:
			"asks the user a question and waits: nothing is written, and the read-only mount still refuses any effect the answer might suggest",
	},
	{ name: "tool", reason: "the tool bridge's route; the capability it carries is judged below" },
	// pi-advisor (`.scratch/rpiv-advisor` ticket 09). It reads this session's own transcript and the model
	// registry and writes nothing — the same lane `web_search` and `fetch_content` are exempt for. The
	// reviewer call is metered, so the reason says so rather than hiding it: the cost is the price of the
	// ask, not a side effect on the workspace.
	{
		name: "advisor",
		reason:
			"consults a reviewer model about this session's own branch: it reads the transcript and the model registry, and writes nothing (the reviewer call itself is metered)",
	},
	// pi-btw (`packages/btw`). Same lane: it reads this session's branch as text and the model registry,
	// and writes nothing but its own in-memory side thread — no file is touched. Metered for the same reason
	// the advisor is, and exempted for the same reason.
	{
		name: "btw",
		reason:
			"asks this session's own model a side question about the conversation: it reads the transcript and the model registry, and writes nothing (the side call itself is metered)",
	},
	{ name: "ctx_search", reason: "reads the context store" },
	{ name: "ctx_expand", reason: "reads the context store" },
	{ name: "ctx_memory", reason: "Magic Context's own store, which this mode deliberately does not govern" },
	{ name: "ctx_note", reason: "Magic Context's own store (see ctx_memory)" },
	{ name: "ctx_reduce", reason: "Magic Context's own store (see ctx_memory)" },
	// `todowrite` joined this lane when it was published (`.scratch/one-tool-surface/` ticket 07). It is
	// session *state* rather than a workspace write — the same judgement the four `ctx_*` entries above
	// rest on — and a read-only session still plans its work: refusing it would cost the model the list
	// it tracks that work with, while changing nothing on disk. What the mode governs is the workspace's
	// content, and no todo reaches it.
	{
		name: "todowrite",
		reason:
			"records the session's own todo list, which is session state and not a workspace write (the same lane the ctx_* entries are exempt for)",
	},
	// session_search reads pi's own session transcripts and writes nothing on disk, so it joins the
	// same lane: read-only cells may look up earlier conversations without touching the workspace.
	{ name: "session_search", reason: "reads pi session transcripts and writes nothing to disk" },
	// zvec-grep (`.scratch/zvec-grep` ticket 05). The ranked search is *not* read-only and the reason
	// says so rather than hiding it: an indexed query writes inside the index's own directory, and a
	// stale index is refreshed in the background when the shared daemon is up. Measured, not assumed —
	// `tools/zg-writes/results.jsonl`, 15 rows.
	{
		name: "zvec_grep_search",
		reason:
			"searches the workspace's index; the query itself writes only inside <root>/.zvec-grep (a lock and a last-accessed stamp no flag turns off), and with the daemon up a stale index is refreshed in the background",
	},
	{
		name: "zvec_grep_rg",
		reason: "runs a bundled ripgrep over the workspace and writes nothing at all, in any mode",
	},
];

const EXEMPT = new Set(EXEMPT_HOST_CALLS.map((entry) => entry.name));

/** Argument lookup with a trailing kwargs object removed — code mode's own calling shape, so the
 *  guard reads what the callee's `bind` will read. */
function kwargsOf(args: unknown[]): Record<string, unknown> | undefined {
	const last = args[args.length - 1];
	return last && typeof last === "object" && !Array.isArray(last) ? (last as Record<string, unknown>) : undefined;
}

/** The name a route call is really asking for, or `null` for introspection (`await tool()` lists). */
function routeName(args: unknown[], at: number): string | null {
	const kwargs = kwargsOf(args);
	const positional = kwargs ? args.slice(0, -1) : args;
	const value = positional[at] ?? kwargs?.["name"];
	return typeof value === "string" && value.length > 0 ? value : null;
}

/** The shell command a `bash_host` call would run. */
function commandOf(args: unknown[]): string {
	const kwargs = kwargsOf(args);
	const positional = kwargs ? args.slice(0, -1) : args;
	const value = positional[0] ?? kwargs?.["command"];
	return typeof value === "string" ? value : "";
}

/** Whether a `bash_host` call asked for a background shell, in code mode's calling shape. */
function backgroundOf(args: unknown[]): boolean {
	const kwargs = kwargsOf(args);
	const positional = kwargs ? args.slice(0, -1) : args;
	const value =
		positional[2] !== undefined && positional[2] !== null ? positional[2] : kwargs?.["background"];
	// code mode's host starts a background shell only for the boolean true.
	return value === true;
}

/**
 * The refusal an unlisted capability gets. It names the *fix*, because the fix is a hand edit to the
 * list above — and in a read-only session that is a better answer than the `NameError` the tool
 * bridge would have raised for a name it does not publish.
 */
function notListed(name: string): KernelGuardVerdict {
	return {
		allow: false,
		reason:
			`read-only mode: '${name}' is not on the read-only exemption list, so it cannot be called from a cell. ` +
			`Add it to EXEMPT_HOST_CALLS in pi-readonly-mode if it is safe to run while the workspace is read-only.`,
	};
}

const READ_ONLY_PROMPT = `## Read-only mode (active)

Answer the question. Nothing on disk may change while this mode is on.

- The write tools are disabled and mutating shell commands are blocked. Do not look for a way around that, and do not ask for the mode to be turned off unless the user asks for a change.
- If the question is ambiguous, restate it in your own words and ask one clarifying question rather than guessing at intent.
- Look before you answer. Use the read, ffgrep and fffind tools for code, and cite file paths with line numbers.
- Say you could not verify something instead of asserting it. If the answer needs execution, say what you would run.
- Answer what was asked: no unrequested implementation plan, no "want me to go ahead and fix it?".`;

/**
 * The half of the prompt a **code-mode** session needs, appended only when this session has a kernel.
 *
 * Without it the model reads "the write tools are disabled" and then finds `write_text` in the
 * prelude, tries it, and reports a contradiction: the block above is about pi's tools and shell
 * commands, and a cell is neither. Say what actually happens in there, and say why a refusal is
 * worth reporting rather than working around.
 */
const READ_ONLY_CELL_PROMPT = `- In a code-mode session your Python runs in one kernel whose workspace is mounted read-only: \`write_text\`, \`edit_text\`, \`mkdirp\` and \`open(..., "w")\` raise \`PermissionError\` there, and a mutating shell command run with \`await bash(...)\` is refused by the same allowlist as above. A bounded \`sleep\` of up to 30 seconds is allowed, so pacing a read of something another process is still writing is a supported way to answer.
- A few extension capabilities stay available inside a cell — delegation, web reads, the context store — because they do not write the workspace. That is a declared exception, not a licence: anything else is refused by name, and if you need a capability that is refused, say which one and stop rather than looking for another route.
- \`await zvec_grep_search(...)\` (ranked; needs an index) and \`await zvec_grep_rg(command)\` (exact; needs nothing) are the search to use here, and both are exempt. The second writes nothing at all. The first is *not* itself read-only: every indexed query writes a lock and a last-accessed stamp inside the workspace's \`.zvec-grep/\` directory, and with the shared daemon up a stale index is refreshed in the background. That directory is the index's own and never your sources — it is the one write this mode allows.`;

/** The section tag the ambient read-only prompt is written under. */
const READ_ONLY_SECTION = "read_only_mode";

interface ReadOnlyState {
	enabled: boolean;
	toolsBefore?: string[];
}

/**
 * The marker a spawner writes into **a child's** transcript: the mode it spawned that child under.
 *
 * It is read back by the child's own instance when that child is resumed — which is the case the live
 * floor cannot cover, because a floor is the spawner's *live* answer and a child resumed in a later
 * process has no spawner to ask. Written every time this session answers for a child, so a relaxation
 * rewrites it rather than leaving a read-only record behind.
 */
interface InheritedState {
	enabled: boolean;
	/** The session that wrote it, so a reader can see where a hold came from. */
	from?: string;
}

const INHERITED_ENTRY = "readonly-mode-inherited";

export default function readonlyModeExtension(pi: ExtensionAPI): void {
	/** This session's own decision — the flag, a toggle, or a restored state entry. `undefined` means
	 *  it has none, which is what lets a *remembered* hold apply without winning over a real choice. */
	let own: boolean | undefined;
	/** The hold this session was spawned under, read from its own transcript (see {@link InheritedState}). */
	let inherited = false;
	let toolsBefore: string[] | undefined;
	/** This session's key, once the seam has asked it for one. */
	let ownKey: string | undefined;
	/** This session's kernel, kept for the one thing a policy cannot reach any other way: its shells. */
	let kernel: KernelHandle | undefined;
	/**
	 * How many shells the mode is waiting for. Set when the user answers *wait* instead of *kill*, and
	 * cleared when nothing is running — so the mode is never on while something can still write.
	 */
	let pending: number | null = null;
	/**
	 * Set when this session's kernel cannot be governed — a code mode too old to know the `guard`, or a
	 * seam that would not take the registration. It is the only thing that can make a session's
	 * `/readonly` a lie, so the `python` tool is refused while it is set (ticket 01, answer 6: the
	 * floor is fail-closed, and it costs the cell rather than the workspace).
	 */
	let unenforceable: string | null = null;
	/**
	 * Whether this session actually has a governed kernel: `"mounted"` once the guard has been
	 * contributed, `"unenforceable"` when the kernel cannot be governed, `null` while nothing has asked
	 * (a session with no code mode at all). Only the first earns the cell half of the prompt.
	 */
	let cellLane: "mounted" | "unenforceable" | null = null;
	const floor = floors();
	/** Child sessions this registration serves, keyed as the seam keys them. */
	const children = new Set<string>();
	/**
	 * Children whose **spawner asked for them read-only** (`rlm.spawn(readonly=True)`), keyed by the
	 * child's session file. Separate from `children`, which is only "the seam told us this one is mine":
	 * a spawner in normal mode holds no floor, and this set is what makes one child read-only while its
	 * siblings write.
	 */
	const forced = new Set<string>();

	/**
	 * The live hold over a session: a spawner in **this process**, whose answer is read live so its
	 * toggle reaches its children. `undefined` when nothing holds it.
	 */
	function holdOn(forKey: string): boolean | undefined {
		return floor.get(forKey)?.();
	}

	/**
	 * Whether the kernel for `forKey` is read-only, in the order that decides who may change it:
	 *
	 *   1. **a live hold** — a spawner in this process. It wins over everything, so a child cannot lift
	 *      it from inside; the toggle says so rather than reporting an "off" that would not take.
	 *   2. **this session's own decision**, when it has one.
	 *   3. **the inherited marker** — the fallback when nobody can be asked, which is the whole point of
	 *      writing it into the child's own transcript.
	 */
	function stateFor(forKey: string): boolean {
		// A child whose spawn asked for read-only. **Before** the live hold on purpose: the hold is the
		// spawner's own answer, and a read-only delegate of a writable session is the case
		// `comment-sicko` exists for — the ask is narrower than the parent's mode, never wider.
		if (forced.has(forKey)) return true;
		const held = holdOn(forKey);
		if (held !== undefined) return held;
		if (forKey === ownKey) return own ?? inherited;
		return false;
	}

	/** The background shells still running in this session's kernel. Empty without one, or without the
	 *  handle members an older code mode does not have. */
	function runningShells(): KernelBackground[] {
		try {
			return (kernel?.backgrounds?.() ?? []).filter((handle) => handle.status === "running");
		} catch {
			return [];
		}
	}

	/** One shell, for a human: what it is, and what it is doing. */
	function describe(handle: KernelBackground): string {
		const line = handle.command.split("\n")[0]?.slice(0, 80) ?? "";
		return `${handle.id} — ${line} (started ${handle.started_at})`;
	}

	/**
	 * This session's own answer, for the layers that are about *this session* rather than a kernel: the
	 * tool filter, the prompt, the vetoes, the status line.
	 *
	 * The fallback is for the window before the seam has keyed this session (a command or a turn cannot
	 * arrive before `session_start`, but a test drives the factory without one), and it is the same
	 * answer the two would give.
	 */
	function on(): boolean {
		if (ownKey !== undefined) return stateFor(ownKey);
		return own ?? inherited;
	}
	/** Sessions the seam told us are roots: the inventory check's stale half is only sound there. */
	const roots = new Set<string>();
	/** Sessions the inventory has been *asked about* — a record that was not there yet does not count. */
	const checked = new Set<string>();
	/** Session keys whose missing guard has already been reported, so one broken session says so once. */
	const guardReported = new Set<string>();

	/** The policy for one session's kernel. Both answers are read live — this session's flag, or the
	 *  floor a parent holds over it — so a toggle lands on the next cell with no rebuild. */
	function guardFor(forKey: string): KernelGuard {
		return {
			mountMode: () => (stateFor(forKey) ? "read-only" : "read-write"),
			before: (call) => {
				if (!stateFor(forKey)) return undefined;
				const route = ROUTES[call.name];
				if (route !== undefined) {
					// A route call with no name is introspection (`await tool()` lists what is published),
					// which asks for nothing; anything else is judged on the name it carries.
					const capability = routeName(call.args, route);
					return capability === null || EXEMPT.has(capability) ? undefined : notListed(capability);
				}
				if (BASE_HOST_CALLS.has(call.name)) {
					if (call.name !== "bash_host") return undefined;
					if (backgroundOf(call.args)) {
						return {
							allow: false,
							reason:
								"read-only mode: background shell commands are not allowed; run a foreground read-only command instead",
						};
					}
					const verdict = checkReadOnlyCommand(commandOf(call.args));
					return verdict.ok ? undefined : { allow: false, reason: `read-only mode: ${verdict.reason}` };
				}
				return EXEMPT.has(call.name) ? undefined : notListed(call.name);
			},
		};
	}

	/**
	 * Register this session with the seam that mounts its kernel.
	 *
	 * Keyed by the session's own key, because the registry is a process-global and this factory runs
	 * once per load: a constant key would mean the last load wins, and the earlier session would then be
	 * governed by a flag that is not its own (the trap `.scratch/child-surface` ticket 03 measured on
	 * the child detector).
	 */
	/**
	 * The inventory check: the exemption list is hand-edited, and both ways a hand edit goes wrong are
	 * otherwise silent.
	 *
	 * A **live name that is not listed** is refused in a read-only cell — the model reports a missing
	 * capability and nobody knows why. A **listed name nothing contributes any more** is the more
	 * dangerous one: it keeps a name permitted, and the next contributor to take that name inherits a
	 * permission nobody decided was safe.
	 *
	 * Neither refuses the session: refusing to run because a contributor was added would be a worse
	 * failure than the hole. Both are said once, to the human and in the transcript.
	 *
	 * The stale half is only asked of a **root** session. A child's surface is narrowed by design, so a
	 * name's absence there is not evidence that it is gone.
	 */
	function checkInventory(key: string, ctx: ExtensionContext): void {
		const record = sessionRecord(key);
		if (!record?.mounted) return;
		const live = new Set([...(record.installed ?? []), ...(record.reaches ?? [])]);
		const unlisted = [...live].filter((name) => !EXEMPT.has(name)).sort();
		const stale = roots.has(key) ? [...EXEMPT].filter((name) => !live.has(name)).sort() : [];
		if (unlisted.length === 0 && stale.length === 0) return;
		const lines = [
			...unlisted.map(
				(name) =>
					`${name} is contributed in this session and is not on the read-only exemption list, so a read-only cell will refuse it — add it to EXEMPT_HOST_CALLS in pi-readonly-mode if that is safe`,
			),
			...stale.map(
				(name) =>
					`${name} is on the read-only exemption list and nothing contributes it in this session — remove the line`,
			),
		];
		for (const line of lines) {
			try {
				ctx.ui.notify(`readonly-mode: ${line}`, "warning");
			} catch {
				/* a notice must never fail a turn */
			}
		}
		try {
			pi.appendEntry("readonly-mode-inventory", { unlisted, stale });
		} catch {
			/* diagnostics only */
		}
	}

	/**
	 * The one failure the mode cannot survive in silence, and the one its own load order makes possible:
	 * the session has a kernel, the mode is on, and this extension's guard never reached it.
	 *
	 * `registerForSession` publishes the guard as a **contributor**, and `pi-host-bridge` draws every
	 * contributor that is registered when it composes the session's kernel. Which comes first is load
	 * order, and the wrong order used to be silent: the session showed the read-only prompt, the status
	 * line, and a kernel that refused nothing. Measured, `.scratch/mc-0441` check 12 — with
	 * `-e pi-host-bridge` before `-e pi-readonly-mode`, a cell's `touch` succeeded under `--readonly`.
	 *
	 * The seam's own record is the observable: `mounted` says this session has a kernel, and `owners`
	 * says whose contributions reached it (host-bridge writes both *after* the contributions land, never
	 * before). A kernel with no `readonly-mode` among its owners, in a session whose mode is on, is a
	 * cell that can write. The floor is the existing one — {@link unenforceable}, which refuses the
	 * `python` tool — because an ungoverned cell is exactly what that state exists for.
	 */
	function checkGuardLanded(key: string, ctx: ExtensionContext): void {
		if (unenforceable !== null || guardReported.has(key)) return;
		const record = sessionRecord(key);
		if (record?.mounted !== true || record.owners.includes(OWNER)) return;
		guardReported.add(key);
		unenforceable =
			"Read-only mode is not enforced in this session: its kernel was mounted before this extension " +
			"could contribute the guard, so a cell could write to the workspace. The python tool is refused " +
			"while the mode is on; declare pi-readonly-mode before pi-host-bridge to fix it.";
		try {
			ctx.ui.notify(`readonly-mode: ${unenforceable}`, "warning");
		} catch {
			/* a warning must not fail a turn */
		}
		try {
			pi.appendEntry("readonly-mode-unguarded", { sessionKey: key, owners: record.owners });
		} catch {
			/* diagnostics only */
		}
	}

	function registerForSession(ctx: ExtensionContext): void {
		const key = sessionKey(ctx);
		ownKey = key;
		const registered = registerContributor({
			key: `${OWNER}@${key}`,
			owner: OWNER,
			apiVersion: HOST_API_VERSION,
			session: (input: SessionInput) => {
				const mine = input.sessionKey === key;
				// A **spawned child** loads no ambient extension, so its kernel would be mounted with
				// nobody's answer to inherit if this registration did not give it one.
				if (!mine && !children.has(input.sessionKey)) return {};
				if (mine) {
					kernel = input.handle;
					if (input.isChild) roots.delete(key);
					else roots.add(key);
				} else {
					// The marker that outlives this process: written into the **child's** transcript, every
					// time, so a resume in a later process finds the mode it was spawned under.
					writeInherited(input.ctx, stateFor(input.sessionKey));
				}
				if (input.handle.apiVersion < GUARD_API_VERSION) {
					// A contribution is validated all-or-nothing, so an older code mode refuses the guard
					// *whole* and the session never learns: it would show the read-only prompt, the status
					// line, and a writable workspace. That is the one failure this check exists to prevent.
					const problem =
						`Read-only mode cannot be enforced inside a cell: this code mode speaks contract version ` +
						`${input.handle.apiVersion}, and a guard needs ${GUARD_API_VERSION}. The python tool is refused while the mode is on.`;
					// Only a session's own instance can refuse its own tool, so the flag is only set for
					// this session: an ungovernable child is reported, and its own instance refuses its tool.
					if (mine) {
						cellLane = "unenforceable";
						unenforceable = problem;
					}
					return { problems: [problem] };
				}
				if (mine) cellLane = "mounted";
				return { contribution: { owner: OWNER, guard: guardFor(input.sessionKey) } };
			},
			/**
			 * Told about a child of this session by the spawner: rlm binds every contributor from its own
			 * `session_start`, which runs before the composition root asks them (`.scratch/host-bridge`
			 * ticket 05), so the binding is in place by the time the child's kernel is mounted.
			 *
			 * The floor is this session's **effective** answer rather than its raw flag, so a grandchild
			 * inherits through a child — whose own flag is false while what holds it is its spawner's floor.
			 */
			bindChild: (input: ChildBindInput) => {
				if (!input.childSessionFile) return;
				if (!input.parentSessionFile || resolve(input.parentSessionFile) !== key) return;
				const childKey = resolve(input.childSessionFile);
				children.add(childKey);
				// The spawn's own ask outranks the spawner's mode for that child: a read-only delegate of a
				// writable session is the case `comment-sicko` exists for.
				if (input.readonly === true) forced.add(childKey);
				else forced.delete(childKey);
				floor.set(childKey, () => stateFor(key));
			},
		});
		if (registered.registered) return;
		unenforceable = `Read-only mode cannot reach the kernel seam: ${registered.reason}. The python tool is refused while the mode is on.`;
		try {
			ctx.ui.notify(`readonly-mode: ${unenforceable}`, "warning");
		} catch {
			/* a warning must not fail a session start */
		}
	}

	/**
	 * Write this session's answer into a child's own transcript. Best effort: a marker that cannot be
	 * written must not fail the mount that asked for it, and its absence degrades to what the child had
	 * before this existed — its own state, or nothing.
	 */
	function writeInherited(ctx: unknown, held: boolean): void {
		try {
			const manager = (ctx as { sessionManager?: { appendCustomEntry?: (type: string, data?: unknown) => string } } | null)
				?.sessionManager;
			manager?.appendCustomEntry?.(INHERITED_ENTRY, { enabled: held, from: ownKey } satisfies InheritedState);
		} catch {
			/* a marker is a convenience for a later resume, never a precondition */
		}
	}

	function updateStatus(ctx: ExtensionContext): void {
		if (on()) {
			ctx.ui.setStatus(STATUS_KEY, ctx.ui.theme.fg("warning", "🔒 read-only"));
			return;
		}
		if (pending !== null) {
			// Asked for, and not on yet: saying just "read-only" here would be the lie this state exists
			// to avoid.
			ctx.ui.setStatus(STATUS_KEY, ctx.ui.theme.fg("warning", `🔒 read-only (waiting for ${pending} shell(s))`));
			return;
		}
		ctx.ui.setStatus(STATUS_KEY, undefined);
	}

	function persist(): void {
		pi.appendEntry<ReadOnlyState>(STATE_ENTRY, { enabled: own === true, toolsBefore });
	}

	function applyReadOnlyTools(): void {
		const active = pi.getActiveTools();
		if (toolsBefore === undefined) toolsBefore = active;
		pi.setActiveTools(active.filter((name) => !isWriterTool(name)));
	}

	/**
	 * Settle the shells the mode cannot reach, before it turns on.
	 *
	 * A background shell is a host process, so the read-only mount cannot touch it: the mode either stops
	 * it or does not start. With a dialog-capable UI the user answers — kill them now, or wait for them to
	 * finish — and **wait means the mode waits** rather than starting with a writer inside it. With no UI
	 * nobody can be asked and the answer is *kill*, because enabling the mode is the decision (`ctx.hasUI`
	 * is false in print and RPC, where pi's `confirm` is a stub that always answers no).
	 *
	 * Answers whether the mode may turn on now.
	 */
	async function disposeOfShells(running: KernelBackground[], ctx: ExtensionContext): Promise<boolean> {
		if (ctx.hasUI === true) {
			let kill = true;
			try {
				kill = await ctx.ui.confirm(
					"Read-only mode",
					`${running.length} background shell(s) are still running and can write to the workspace:\n\n` +
						`${running.map(describe).join("\n")}\n\n` +
						"Kill them now? Answering no keeps read-only mode off until they finish.",
					{ timeout: 60_000 },
				);
			} catch {
				// Nobody answered. The mode's promise is the freeze, so it is not the shells that win.
				kill = true;
			}
			if (!kill) return false;
		}
		let killed: string[] = [];
		try {
			killed = (await kernel?.killBackgrounds?.(running.map((handle) => handle.id))) ?? [];
		} catch {
			/* a kill that fails is a shell that keeps running; the mode still turns on below */
		}
		ctx.ui.notify(
			`Read-only mode: killed ${killed.length} background shell(s) started while the workspace was writable` +
				(killed.length > 0 ? ` (${killed.join(", ")})` : "") +
				". Consider running /readonly again later if a shell is still finishing.",
			"warning",
		);
		return true;
	}

	/**
	 * Whether a pending read-only may start now — asked at the turn boundary, before the model runs, so
	 * the turn it resolves on is the first read-only one. Not a timer: a session that goes idle with
	 * shells still running is a session where nothing is running cells either.
	 */
	async function resolvePending(ctx: ExtensionContext): Promise<void> {
		if (pending === null || runningShells().length > 0) return;
		pending = null;
		await setEnabled(true, ctx);
	}

	async function setEnabled(next: boolean, ctx: ExtensionContext): Promise<void> {
		// A **live** hold is not this session's to lift (`../readonly-guard` ticket 05: a child can never
		// be wider than the session that spawned it). Saying "off" while the guard keeps refusing would be
		// exactly the lie the tri-state exists to avoid, so the toggle says why instead.
		if (!next && ownKey !== undefined && holdOn(ownKey) === true) {
			ctx.ui.notify(
				"Read-only mode is held by the session that spawned this one, so it cannot be turned off here.",
				"warning",
			);
			return;
		}
		if (next === on()) return;
		if (next) {
			const running = runningShells();
			if (running.length > 0 && !(await disposeOfShells(running, ctx))) {
				pending = running.length;
				updateStatus(ctx);
				ctx.ui.notify(
					`Read-only mode is off until ${running.length} background shell(s) finish: ${running.map((h) => h.id).join(", ")}. ` +
						"Run /readonly again to cancel the wait.",
					"info",
				);
				return;
			}
		}
		pending = null;
		own = next;

		if (on()) {
			applyReadOnlyTools();
			ctx.ui.notify("Read-only mode on: write tools disabled, shell commands gated.");
		} else {
			if (toolsBefore !== undefined) pi.setActiveTools(toolsBefore);
			toolsBefore = undefined;
			ctx.ui.notify("Read-only mode off: full access restored.");
		}

		updateStatus(ctx);
		persist();
	}

	pi.registerFlag("readonly", {
		description: "Start in read-only mode (no file modifications)",
		type: "boolean",
		default: false,
	});

	/** The toggle, with the one answer that is not simply on-or-off: a second press while the mode is
	 *  waiting cancels the wait rather than asking again. */
	async function toggle(ctx: ExtensionContext): Promise<void> {
		if (pending !== null) {
			pending = null;
			updateStatus(ctx);
			ctx.ui.notify("Read-only mode: the wait was cancelled, so the mode is off.", "info");
			return;
		}
		await setEnabled(!on(), ctx);
	}

	pi.registerCommand("readonly", {
		description: "Toggle read-only mode (no file modifications)",
		handler: async (_args, ctx) => toggle(ctx),
	});

	pi.registerShortcut("ctrl+alt+r", {
		description: "Toggle read-only mode",
		handler: async (ctx) => toggle(ctx),
	});

	// Layer 1's backstop, plus the bash gate, plus the cell lane's floor.
	pi.on("tool_call", async (event) => {
		if (!on()) return undefined;

		// A cell the kernel cannot govern must not be offered at all: a session that shows the
		// read-only prompt and runs a writable kernel is worse than one that refuses.
		if (event.toolName === "python" && unenforceable) {
			return { block: true, reason: unenforceable };
		}

		if (isWriterTool(event.toolName)) {
			return {
				block: true,
				reason: `Read-only mode: ${event.toolName} can modify the workspace. Run /readonly to leave the mode first.`,
			};
		}

		if (event.toolName === "pi_lens_activate_tools") {
			const requested = (event.input as { tools?: unknown }).tools;
			const writers = (Array.isArray(requested) ? requested : []).map(String).filter(isWriterTool);
			if (writers.length > 0) {
				return {
					block: true,
					reason: `Read-only mode: refusing to activate writer tool(s): ${writers.join(", ")}.`,
				};
			}
		}

		if (event.toolName === "bash") {
			const verdict = checkReadOnlyCommand((event.input as { command?: string }).command ?? "");
			if (!verdict.ok) {
				return { block: true, reason: `Read-only mode: ${verdict.reason}` };
			}
		}

		return undefined;
	});

	// Layer 1's instruction half: ambient, per turn, so it costs nothing to
	// leave the transcript clean when the mode goes off.
	pi.on("before_agent_start", async (event, ctx) => {
		// Before the early return: a pending mode is *off*, and this boundary is where the wait ends.
		await resolvePending(ctx);
		if (!on()) return undefined;
		// The cell half only where there is a governed kernel to describe. A plain pi session has no
		// cell, and telling it about a mount it does not have is how a prompt starts lying.
		const cell = cellLane === "mounted" ? `\n${READ_ONLY_CELL_PROMPT}` : "";
		// Once per session, and only while the mode is on: the list matters exactly when it is being
		// used, and a session that never turns the mode on is not the one paying for a notice.
		const key = sessionKey(ctx);
		// Once per session, and only once there is a record to ask about. The seam writes a session's
		// record when it composes the kernel — another extension's `session_start`, so before this
		// boundary in every order observed — but a once-token spent before that would silence the
		// inventory for the session's whole life, which is how a check turns into a formality.
		if (!checked.has(key) && sessionRecord(key)?.mounted === true) {
			checked.add(key);
			checkInventory(key, ctx);
		}
		// Every turn, not once: the record is written when the kernel mounts, and a mount that happened
		// before this extension was asked about anything is exactly the case being caught.
		checkGuardLanded(key, ctx);
		const text = `${READ_ONLY_PROMPT}${cell}`;
		// A section and never a replacement prompt: a returned `systemPrompt` would drop every other
		// extension's section from the request, so a host without sections is left alone.
		const sections = (event as { systemPromptOptions?: { sections?: unknown } }).systemPromptOptions?.sections;
		if (!sections || typeof sections !== "object") return undefined;
		(sections as Record<string, string>)[READ_ONLY_SECTION] = text.trim();
	});

	pi.on("session_start", async (_event, ctx) => {
		// A launch flag is a decision by the user about *this* session, so it is an opinion rather than
		// an inheritance — it beats a marker, exactly as a toggle would.
		if (pi.getFlag("readonly") === true) own = true;

		const entries = ctx.sessionManager.getEntries();
		let sawOwn = false;
		for (let i = entries.length - 1; i >= 0; i--) {
			const entry = entries[i] as {
				type?: string;
				customType?: string;
				data?: ReadOnlyState & InheritedState;
			};
			if (entry.type !== "custom") continue;
			// Newest of each kind wins, and the two are read independently: a child can carry both the
			// hold it was spawned under and a decision it made itself afterwards.
			if (entry.customType === STATE_ENTRY && !sawOwn) {
				sawOwn = true;
				own = entry.data?.enabled ?? own;
				toolsBefore = entry.data?.toolsBefore ?? toolsBefore;
			}
			if (entry.customType === INHERITED_ENTRY && !inherited) {
				inherited = entry.data?.enabled === true;
			}
		}

		if (on()) applyReadOnlyTools();
		// After the state is restored and before `host-bridge` composes this session (it is declared
		// later in the manifest), so the kernel is mounted with this session's answer already in place.
		registerForSession(ctx);
		updateStatus(ctx);
	});
}
