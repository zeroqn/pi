/**
 * host — the turn both lanes run, and the one function a cell calls.
 *
 * There is exactly one side thread per session. `btw()` and `/btw` both drive it: a question typed by the
 * human and a question asked from a cell join the same conversation, because it is the session's side
 * thread, not the caller's. The thread lives in a `Symbol.for` slot keyed by the session, so it survives
 * `/reload`, a kernel rebuild and a new entry instance (pi gives each extension entry its own module graph),
 * and it dies with the process, as upstream's did.
 *
 * ## Mid-turn is the normal case
 *
 * A cell call happens while the agent is inside a `python` tool call. That is safe here for a reason
 * specific to this port: the side thread sees the main conversation as **text** — `conversation-context.ts`
 * flattens the branch into "User: … / Assistant: … / Tool call: x(…)" — so there is no provider-level
 * `toolCall` without a result to reject. The context is refreshed at each call: the branch past the
 * thread's anchor is appended as a quoted "main context update", and if the anchor is gone (compaction,
 * branch summary, context edit) the thread starts over on fresh context, which the returned `side_turns`
 * makes visible.
 *
 * ## Faults raise
 *
 * `runBtwTurn` returns the facts about the call or throws; a name that exists but cannot work is worse
 * than a name that does not exist, so a cell never has to check a result for an error field.
 */
import type { Api, Model, ThinkingLevel, Usage } from "@earendil-works/pi-ai";

import { fail } from "./errors.ts";
import {
	BTW_HOST_FN,
	ERR_CALL_ABORTED,
	ERR_NO_MODEL,
	errCallFailed,
	errCallThrew,
	errMissingQuestion,
	errMisconfigured,
	errUnknownArgument,
	msgStarting,
} from "./messages.ts";
import { createModelRegistryCompleteSimple, readBtwSessionId, resolveBtwModel, resolveThinkingLevel, type BtwModelRegistry } from "./model.ts";
import type { BtwConfig, BtwThinkingLevel } from "./config.ts";
import type { BtwSessionEntry } from "./conversation-context.ts";
import { buildMainContextSnapshot, captureMainContextSource } from "./main-context-snapshot.ts";
import { appendMainContextUpdate, completeSideThreadTurn, createSideThread, type SideThread } from "./side-thread.ts";

/** Where the session's side thread lives. Process-global: one per session, shared across entry instances. */
const THREADS_SYMBOL = Symbol.for("pi-btw:threads");

type Threads = Map<string, SideThread>;

function threads(): Threads {
	const global = globalThis as unknown as { [k: symbol]: Threads | undefined };
	let map = global[THREADS_SYMBOL];
	if (!map) {
		map = new Map();
		global[THREADS_SYMBOL] = map;
	}
	return map;
}

/** The key a thread is filed under: the session file when pi has one, else its id. */
export function threadKey(ctx: unknown): string {
	const manager = (ctx as { sessionManager?: { getSessionFile?: () => string | undefined; getSessionId?: () => string } })
		?.sessionManager;
	try {
		const file = manager?.getSessionFile?.();
		if (typeof file === "string" && file.length > 0) return file;
		const id = manager?.getSessionId?.();
		if (typeof id === "string" && id.length > 0) return `memory:${id}`;
	} catch {
		/* a disposed ctx throws on every getter; a fresh key is harmless, nothing was filed under it */
	}
	return "memory:unkeyed";
}

/** Forget a session's side thread (test seam, and what a shutdown handler may call). */
export function forgetBtwThread(key: string): void {
	threads().delete(key);
}

/** Test seam: forget every thread, as a fresh process would. */
export function __resetBtwThreadsForTests(): void {
	threads().clear();
}

/** What a cell gets back. Snake_case, because that is the vocabulary a cell is written in. */
export interface BtwValue {
	text: string;
	question: string;
	/** `provider:id` of the model that answered. */
	btw_model: string;
	thinking_level: BtwThinkingLevel;
	stop_reason: string;
	usage: Usage | null;
	/** Answered turns the side thread now holds — 1 for a first question; 0 proves the thread was reset. */
	side_turns: number;
}

/** The ctx surface both lanes read. Structural: a host may be older than the pinned types. */
type BtwContext = {
	model?: Model<Api>;
	thinkingLevel?: ThinkingLevel;
	modelRegistry?: BtwModelRegistry;
	sessionManager?: {
		getBranch?: (entryId?: string) => BtwSessionEntry[];
		getSessionId?: () => string;
		getLeafId?: () => string | null;
	};
	signal?: AbortSignal;
};

function signalOf(ctx: BtwContext): AbortSignal | undefined {
	try {
		return ctx.signal;
	} catch {
		return undefined; // a disposed ctx throws; an unsignalled call beats no call
	}
}

/**
 * One side-thread turn: resolve the model and level, refresh the thread's view of the main conversation,
 * ask, and answer with the facts. Throws `RuntimeError` on anything that is not an answer.
 */
export async function runBtwTurn(input: {
	ctx: unknown;
	question: string;
	config: BtwConfig;
	progress?: (text: string) => void;
}): Promise<BtwValue> {
	const ctx = input.ctx as BtwContext | null | undefined;
	const question = input.question.trim();
	if (question.length === 0) throw fail("ValueError", errMissingQuestion(BTW_HOST_FN));

	const registry = ctx?.modelRegistry;
	if (!registry?.streamSimple) {
		throw fail("RuntimeError", errMisconfigured("this session", "it exposes no model registry"));
	}
	const resolved = resolveBtwModel({ config: input.config, currentModel: ctx?.model, modelRegistry: registry });
	if (!resolved) throw fail("RuntimeError", ERR_NO_MODEL);
	const model = resolved.model;
	const thinkingLevel = resolveThinkingLevel(model, input.config.thinkingLevel, ctx?.thinkingLevel);

	let key = threadKey(ctx);
	let thread = threads().get(key);
	const manager = ctx?.sessionManager;
	if (!thread) {
		const source = manager?.getBranch ? captureMainContextSource(manager as never) : { conversationContext: "", anchor: undefined };
		thread = createSideThread(source.conversationContext, source.anchor);
		threads().set(key, thread);
	} else if (manager?.getBranch) {
		// Refresh: what the main conversation gained since this thread was opened (or last refreshed).
		const snapshot = buildMainContextSnapshot(manager as never, thread.source);
		if (snapshot.kind === "ready") {
			appendMainContextUpdate(thread, snapshot);
		} else if (snapshot.kind === "unavailable") {
			const source = captureMainContextSource(manager as never);
			thread = createSideThread(source.conversationContext, source.anchor);
			threads().set(key, thread);
		}
	}
	const active = thread;

	input.progress?.(msgStarting(resolved.label, thinkingLevel));
	try {
		const result = await completeSideThreadTurn({
			thread: active,
			model,
			question,
			thinkingLevel,
			signal: signalOf(ctx as BtwContext),
			completeSimple: createModelRegistryCompleteSimple(registry),
			sessionId: readBtwSessionId(manager),
		});
		if (result.kind === "aborted") throw fail("RuntimeError", ERR_CALL_ABORTED);
		if (result.kind === "error") throw fail("RuntimeError", errCallFailed(result.message));
		const stopReason = result.response.stopReason ?? "stop";
		return {
			text: result.answer,
			question,
			btw_model: resolved.label,
			thinking_level: thinkingLevel,
			stop_reason: stopReason,
			usage: result.response.usage ?? null,
			side_turns: active.turns.length,
		};
	} catch (error) {
		if ((error as { name?: string })?.name === "RuntimeError" || (error as { name?: string })?.name === "ValueError") {
			throw error;
		}
		const message = error instanceof Error ? error.message : String(error);
		throw fail("RuntimeError", errCallThrew(message));
	}
}

/**
 * The host function a cell calls: `await btw(question)`.
 *
 * monty hands a host function's keyword arguments as one trailing plain object, so the parse is
 * deliberately two-shaped: one string is the question, and one object must carry `question` and nothing
 * else. Anything else raises `ValueError` before the model is called — a keyword that silently did nothing
 * is how a cell loses a request it believed it made (the same rule `advisor()` holds).
 */
export function createBtwHost(input: {
	ctx: unknown;
	/** The running cell's progress sink, when a cell is in flight. */
	progress?: (text: string) => void;
	/** Read per call, so a config edit lands without a new session. */
	config: () => BtwConfig;
}): (...args: unknown[]) => Promise<BtwValue> {
	return async (...args: unknown[]): Promise<BtwValue> => {
		const question = questionFrom(args);
		return runBtwTurn({ ctx: input.ctx, question, config: input.config(), progress: input.progress });
	};
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

function questionFrom(args: unknown[]): string {
	if (args.length === 0) throw fail("ValueError", errMissingQuestion(BTW_HOST_FN));
	if (args.length === 1) {
		const only = args[0];
		if (typeof only === "string") return only;
		if (isPlainObject(only)) {
			const keys = Object.keys(only);
			if (keys.length === 1 && keys[0] === "question" && typeof only["question"] === "string") {
				return only["question"];
			}
			throw fail("ValueError", errUnknownArgument(BTW_HOST_FN, keys.length > 0 ? keys : ["question"]));
		}
		throw fail("ValueError", errUnknownArgument(BTW_HOST_FN, ["<positional>"]));
	}
	const last = args[args.length - 1];
	throw fail(
		"ValueError",
		errUnknownArgument(BTW_HOST_FN, isPlainObject(last) ? Object.keys(last) : ["<positional>"]),
	);
}
