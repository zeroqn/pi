/**
 * messages — the side thread's vocabulary: its names, its prose, and every string a cell, the model or a
 * human can be shown. Declarations only; consumed across `src/`.
 *
 * The prose is upstream's intent in the cell's grammar: the call is `await btw(question)` inside Python,
 * the answer is a dict, and a fault raises. Upstream's text described a TUI workspace; what survives here
 * is what a model needs to know to use the side thread well, and to keep it out of the main transcript.
 */

/** The host function's name, and the name every receipt, string and guideline uses. */
export const BTW_HOST_FN = "btw";
/** The owner string this package registers under. */
export const BTW_OWNER = "btw";
/** The command a human types. */
export const BTW_COMMAND_NAME = "btw";
/** The custom-entry type `/btw` appends its answer under (not in the model's context). */
export const BTW_ENTRY_TYPE = "btw";

/** The prose the model is given, overridable per field from the config's `guidance`. */
export interface BtwProse {
	description: string;
	promptSnippet: string;
	promptGuidelines: string[];
}

export const DEFAULT_DESCRIPTION =
	"Open or continue this session's side thread: `await btw(question)`. The side thread answers with the " +
	"same model, in its own conversation, and nothing it says enters your transcript or the main " +
	"conversation. Reach for it when a question is worth a second opinion but not worth spending your " +
	"own context on: a sanity check on an approach, a fact the main thread would only clutter, or a follow-up " +
	"to something you asked before. It returns a dict: `text` is the answer, and `btw_model`, " +
	"`thinking_level`, `stop_reason`, `usage` and `side_turns` describe the call. A fault raises rather " +
	"than returning — no usable model, a failed call, an empty answer or an abort is an exception, not an " +
	"answer to read as one. If a call runs past its 10s foreground patience, it keeps running in " +
	"the background and raises a catchable RuntimeError naming a task id — end the turn and wait for " +
	"its completion notice with the result rather than polling or calling again.";

export const DEFAULT_PROMPT_SNIPPET =
	"Ask a question in this session's side thread when a second opinion is worth having but not worth your context";

export const DEFAULT_PROMPT_GUIDELINES: string[] = [
	"Call `btw(question)` when the question is genuinely separate from the task — a sanity check, a fact you want without spending transcript space, a continuation of an earlier side exchange. Do not use it for a question you can answer from what you already read.",
	"The side thread keeps its own history: a second `btw()` call continues the same conversation, so ask follow-ups in it rather than restating context. `side_turns` in the result is how many answered turns it holds.",
	"The side thread sees the main conversation only as a text snapshot refreshed on each call. It cannot read files, run tools, or change anything, so ask it for judgement and reasoning, not for actions.",
	"A `btw()` answer is advice from a peer, not evidence. Verify a claim that changes the work against primary sources before you act on it, and say in your next visible reply what you took from the side thread.",
];

// Static messages (human-facing command)
export const MSG_REQUIRES_UI = "/btw needs a session with a user interface (tui or rpc)";
export const MSG_USAGE = "Usage: /btw <question>";
export const MSG_NO_MODEL = "/btw needs an active model, or a usable `model` in pi-btw.jsonc";
export const MSG_ASKING = "Asking the side thread…";

// Errors — raised, never returned. The class is the error's `.name`.
export const ERR_NO_MODEL = "No usable model for btw(): this session has no active model, and none is configured.";
export const ERR_CALL_ABORTED = "btw call was cancelled before it completed.";
export const ERR_UNKNOWN = "unknown error";

// Errors/messages (parameterized)
export const errMissingQuestion = (fn: string) => `${fn}() needs a question as its only argument: ${fn}("…")`;
export const errUnknownArgument = (fn: string, keys: string[]) =>
	`${fn}() takes one question, and nothing else, and got: ${keys.join(", ")}`;
export const errCallFailed = (err: string | undefined) => `btw call failed: ${err ?? ERR_UNKNOWN}`;
export const errCallThrew = (msg: string) => `btw call threw: ${msg}`;
export const errMisconfigured = (label: string, err: string) => `btw model (${label}) is misconfigured: ${err}`;
export const msgStarting = (label: string, level: string) => `Asking the side thread (${label}, ${level})…`;
