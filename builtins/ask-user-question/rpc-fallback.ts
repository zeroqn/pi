/**
 * RPC / dialog-primitive fallback for `ask_user_question`.
 *
 * The canonical TUI path (`ctx.ui.custom()`) renders a tabbed overlay that
 * needs a real terminal. RPC-mode hosts (the VSCode pendant, ACP clients such
 * as Zed or Paseo) report `hasUI: true` because pi's dialog sub-protocol
 * (`extension_ui_request`/`extension_ui_response`) works, but `ui.custom()`
 * resolves `undefined` without rendering anything (issue #78). `ui.select()`
 * and `ui.input()` ARE functional there — the host renders them natively — so
 * this module walks the questions sequentially with those primitives and
 * returns the same `QuestionnaireResult` shapes the TUI produces, feeding the
 * shared `buildQuestionnaireResponse` envelope.
 *
 * Parity trade-offs vs the TUI, inherent to the select/input API surface: no
 * side-by-side preview pane (previews are folded into the prompt title), no
 * tabbed multi-question review (one dialog per question), and multi-select is
 * a free-text numbers input instead of checkbox rows. The "Type something."
 * escape is preserved on both variants — multi-select treats any non-index
 * input as a typed custom answer — matching
 * `ROW_INTENT_META.other.autoAppendOnMultiSelect`.
 *
 * What the walk does add, because the TUI's tabs cannot exist here — the port's own change, not upstream's
 * (the reference fallback walks forward only; `extensions/builtins/ask-user-question/README.md` lists it with
 * the other port changes):
 *
 *  - **back**: every question after the first carries a `← Previous question` row (a multi-select `input` reads
 *    `<` on its own). It re-asks the one before it, answered or not, so an answer can be revised before submit.
 *  - **the menu**: every question carries a `≡ All questions` row (any multi-select `input` reads `?`). It opens
 *    one dialog listing the whole set — answered questions marked `✓` with the answer they hold, unanswered
 *    ones `○` — and picking a row asks that question, including ones not reached yet.
 *  - **where it is**: each dialog says `(2/3)`, and a re-asked question shows `Previous answer: …`.
 *
 * Both navigation steps come back as steps of the walk (`BACK`, `MENU`), never as answers: the envelope must
 * not read a step as something the user chose. Esc inside the menu closes the menu and re-asks the question it
 * opened from, which is what a menu is for; Esc on a question still cancels the questionnaire.
 */

import { displayLabel, t } from "./state/i18n-bridge.js";
import type { QuestionAnswer, QuestionData, QuestionnaireResult, QuestionParams } from "./tool/types.js";

/**
 * Canonical-English fallbacks; resolved through `t()` at dialog time so the
 * live locale applies (top-level `const x = t(...)` would bake load-time
 * English in — see i18n-bridge.ts). The sentinel row label comes from
 * `displayLabel("other")` — same source as the TUI row.
 */
const MULTI_SELECT_INSTRUCTIONS =
	'Enter the numbers of all that apply, comma-separated (e.g. "1,3"), or type a custom answer as plain text.';
/** The extra instruction lines a multi-select `input` carries, when either step is available. */
const MULTI_SELECT_BACK_INSTRUCTIONS = 'Type "<" on its own to go back to the previous question.';
const MULTI_SELECT_MENU_INSTRUCTIONS = 'Type "?" on its own to see every question.';
const CUSTOM_ANSWER_TITLE = "Type your answer:";
const MULTI_SELECT_PLACEHOLDER = "1,3";

/**
 * The row that asks for the previous question. The arrow leads, because a client may key the step off it
 * (`rpi` answers this row on `Alt+←`), and the words after it are copy that a locale can change.
 */
export const BACK_ROW_ARROW = "← ";
const BACK_ROW_WORDS = "Previous question";
const CLOSE_MENU_WORDS = "Back to the question";

/**
 * The row that opens the menu, on every question of a set of two or more. Its arrow is the menu's own, so a
 * client can tell the two navigation rows apart by the mark they lead with.
 */
export const MENU_ROW_ARROW = "≡ ";
const MENU_ROW_WORDS = "All questions";
const MENU_TITLE = "All questions";

/** The whole answer a multi-select `input` reads as a navigation step rather than a value. */
export const BACK_TEXT = "<";
export const MENU_TEXT = "?";

/** How the menu marks a question, and the words it adds when the question already has an answer. */
const ANSWERED_MARK = "✓ ";
const UNANSWERED_MARK = "○ ";
const ANSWERED_WORDS = "answered: ";
/** The marker a re-asked question puts before the answer it already holds. */
const PREVIOUS_ANSWER_MARK = "Previous answer: ";

/**
 * Two steps that are not answers. Symbols, so no dialog can return one by value, and both are narrowed out
 * of a question's own `QuestionAnswer` before the walk records anything.
 */
export const BACK = Symbol("previous question");
export const MENU = Symbol("all questions");

/** What a dialog handed back: an answer, a navigation step, or `undefined` for a dismissal. */
type Step = QuestionAnswer | typeof BACK | typeof MENU | undefined;

/** Which navigation rows this question carries. */
type Navigation = { back: boolean; menu: boolean };

/** Longest preview slice folded into a select title before truncation. */
const MAX_PREVIEW_CHARS = 600;

/**
 * The dialog-primitive slice of `ExtensionUIContext` this walker needs.
 * Structural on purpose: the pinned pi 0.74 peer types predate `ctx.mode`,
 * and jiti transpiles without type-checking — `hasDialogUI` is the runtime
 * gate that makes the shape trustworthy.
 */
export type DialogUI = {
	select: (title: string, options: string[]) => Promise<string | undefined>;
	input: (title: string, placeholder?: string) => Promise<string | undefined>;
	/**
	 * The generic channel to a client that draws a whole surface: `pi`'s rpc mode sends the payload with the
	 * extension's `kind`, and a client that knows that kind answers with one JSON value. Absent on a host
	 * without the channel (the TUI, whose extensions draw their own components instead).
	 */
	request?: (kind: string, params: unknown) => Promise<unknown>;
};

/** The `kind` this extension sends its whole questionnaire under, and the value it expects back. */
export const QUESTIONNAIRE_KIND = "questionnaire";

/** True when the host implements the select/input dialog primitives. */
export function hasDialogUI(ui: unknown): ui is DialogUI {
	const u = ui as Partial<Record<"select" | "input", unknown>> | null | undefined;
	return typeof u?.select === "function" && typeof u?.input === "function";
}

type Option = QuestionData["options"][number];

function formatOptionLine(option: Option, index: number): string {
	return `${index + 1}. ${option.label} — ${option.description}`;
}

/**
 * Parse a user-entered (or select-returned) "N…" token to a 0-based option
 * index. `parseInt` reads the leading digits of "2. B — b" as 2; NaN and
 * out-of-range fail the bounds check and return null.
 */
function parseIndex(token: string, count: number): number | null {
	const i = Number.parseInt(token, 10) - 1;
	return i >= 0 && i < count ? i : null;
}

/** Previews folded into the select title — RPC has no side-by-side pane. */
function buildPreviewBlock(question: QuestionData): string {
	const blocks = question.options.flatMap((o, i) =>
		o.preview && o.preview.length > 0
			? [`--- ${i + 1}. ${o.label} preview ---\n${o.preview.slice(0, MAX_PREVIEW_CHARS)}`]
			: [],
	);
	return blocks.length > 0 ? `\n\n${blocks.join("\n\n")}` : "";
}

/**
 * Walk the questionnaire one native dialog at a time. Dismissing any dialog
 * (the primitive resolves `undefined`) cancels the whole questionnaire —
 * mirroring Esc in the TUI — and the shared envelope emits DECLINE. A
 * `QuestionAnswer` is produced per question otherwise, so the envelope is
 * identical to the TUI path's.
 *
 * The walk keeps `records` — one slot per question, holding the answer it was last given — and asks
 * whichever question holds none. `BACK` and the menu move the cursor without writing to `records`, so a
 * revision overwrites the old answer and the envelope still reads one answer per question, in order.
 */
export async function runRpcQuestionnaire(ui: DialogUI, params: QuestionParams): Promise<QuestionnaireResult> {
	const records: (QuestionAnswer | undefined)[] = new Array(params.questions.length).fill(undefined);
	const total = params.questions.length;
	let qi = nextUnanswered(records, 0);
	while (qi >= 0 && qi < total) {
		const step = await askQuestion(ui, params.questions[qi], qi, total, records[qi]);
		if (step === undefined) return { answers: collected(records), cancelled: true };
		if (step === BACK) {
			// The previous question, answered or not: that is what going back to it means.
			qi = Math.max(0, qi - 1);
			continue;
		}
		if (step === MENU) {
			const jump = await openMenu(ui, params, records);
			// Esc in the menu, or its close row, puts the walk back where the menu was opened from.
			if (jump !== undefined) qi = jump;
			continue;
		}
		records[qi] = step;
		qi = nextUnanswered(records, qi + 1);
	}
	return { answers: collected(records), cancelled: false };
}

/** Every question that has an answer, in the order they were asked. */
function collected(records: (QuestionAnswer | undefined)[]): QuestionAnswer[] {
	return records.filter((answer): answer is QuestionAnswer => answer !== undefined);
}

/**
 * The first question with no answer, from `from` on and then from the start, or `records.length` when the
 * set is complete. A jump into the middle leaves an earlier question unanswered, and this is what finds it
 * once the rest have been asked.
 */
function nextUnanswered(records: (QuestionAnswer | undefined)[], from: number): number {
	for (let i = from; i < records.length; i++) if (records[i] === undefined) return i;
	for (let i = 0; i < from; i++) if (records[i] === undefined) return i;
	return records.length;
}

/** One question: the primitive its shape calls for, or a step the walk made. */
function askQuestion(
	ui: DialogUI,
	q: QuestionData,
	questionIndex: number,
	total: number,
	previous: QuestionAnswer | undefined,
): Promise<Step> {
	const title = questionTitle(q, questionIndex, total, previous);
	const navigation: Navigation = { back: questionIndex > 0, menu: total > 1 };
	return q.multiSelect
		? askMultiSelect(ui, q, questionIndex, title, navigation)
		: askSingleSelect(ui, q, questionIndex, title, navigation);
}

/**
 * The header, the question, where it sits in the set, its previews, and — for a question being re-asked —
 * the answer it already holds. Every part is a line: the dialog draws the whole title as rows, so nothing
 * here depends on a one-line border.
 */
function questionTitle(
	question: QuestionData,
	index: number,
	total: number,
	previous: QuestionAnswer | undefined,
): string {
	const header = question.header ? `[${question.header}] ` : "";
	const at = total > 1 ? ` (${index + 1}/${total})` : "";
	const parts = [`${header}${question.question}${at}`];
	const preview = buildPreviewBlock(question);
	if (preview.length > 0) parts.push(preview.replace(/^\n\n/, ""));
	if (previous !== undefined) parts.push(`${PREVIOUS_ANSWER_MARK}${describeAnswer(previous)}`);
	return parts.join("\n\n");
}

/**
 * A `QuestionAnswer` as one readable line: a multi-select answer's `answer` is null and its labels are in
 * `selected`, so the shown value is the joined labels.
 */
function describeAnswer(answer: QuestionAnswer): string {
	const labels = answer.selected ?? [];
	if (labels.length > 0) return labels.join(", ");
	return answer.answer ?? "";
}

/** The row a question after the first appends, numbered after the rows before it. */
function backRow(afterRows: number): string {
	return `${afterRows + 1}. ${BACK_ROW_ARROW}${BACK_ROW_WORDS}`;
}

/** The row that opens the menu, numbered after the rows before it. */
function menuRow(afterRows: number): string {
	return `${afterRows + 1}. ${MENU_ROW_ARROW}${MENU_ROW_WORDS}`;
}

/** One line of the menu: the mark, where the question sits, its text, and the answer it holds. */
function menuEntry(question: QuestionData, index: number, answer: QuestionAnswer | undefined): string {
	const mark = answer === undefined ? UNANSWERED_MARK : ANSWERED_MARK;
	const header = question.header ? `[${question.header}] ` : "";
	const why = answer === undefined ? "" : ` — ${ANSWERED_WORDS}${describeAnswer(answer)}`;
	return `${index + 1}. ${mark}${header}${question.question}${why}`;
}

/**
 * The whole set in one dialog: every question, answered or not, one row each. Picking a row returns its
 * index; Esc, or the close row, returns `undefined` and the walk re-asks the question the menu was opened
 * from.
 */
async function openMenu(
	ui: DialogUI,
	params: QuestionParams,
	records: (QuestionAnswer | undefined)[],
): Promise<number | undefined> {
	const rows = params.questions.map((q, i) => menuEntry(q, i, records[i]));
	const closeAt = rows.length;
	rows.push(`${closeAt + 1}. ${BACK_ROW_ARROW}${CLOSE_MENU_WORDS}`);
	const chosen = await ui.select(t("rpc.menu_title", MENU_TITLE), rows);
	if (chosen == null) return undefined;
	if (chosen.trim() === rows[closeAt].trim()) return undefined;
	const idx = parseIndex(chosen, rows.length);
	if (idx == null || idx >= params.questions.length) return undefined;
	return idx;
}

/** An answer, `BACK`, `MENU`, or `undefined` for a dismissal. */
async function askSingleSelect(
	ui: DialogUI,
	q: QuestionData,
	questionIndex: number,
	title: string,
	navigation: Navigation,
): Promise<Step> {
	const options = q.options.map(formatOptionLine);
	// The sentinel row the TUI appends, so a typed answer is reachable here too.
	const otherAt = options.length;
	options.push(`${otherAt + 1}. ${displayLabel("other")}`);
	const backAt = navigation.back ? options.length : -1;
	if (navigation.back) options.push(backRow(backAt));
	const menuAt = navigation.menu ? options.length : -1;
	if (navigation.menu) options.push(menuRow(menuAt));

	const chosen = await ui.select(title, options);
	if (chosen == null) return undefined;
	// The navigation rows first, by their own strings: a client answers with the option it was given, so the
	// row's numbering comes back with it and no parse can miss.
	const trimmed = chosen.trim();
	if (backAt >= 0 && trimmed === options[backAt].trim()) return BACK;
	if (menuAt >= 0 && trimmed === options[menuAt].trim()) return MENU;
	const idx = parseIndex(chosen, options.length);
	// A host returning something outside the offered list is indistinguishable
	// from a dismissal — treat it as one rather than fabricate an answer.
	if (idx == null) return undefined;
	if (idx === backAt) return BACK;
	if (idx === menuAt) return MENU;
	if (idx < q.options.length) {
		const o = q.options[idx];
		return {
			questionIndex,
			question: q.question,
			kind: "option",
			answer: o.label,
			preview: o.preview && o.preview.length > 0 ? o.preview : undefined,
		};
	}
	if (idx !== otherAt) return undefined;
	// "Type something." sentinel → free-text follow-up.
	const typed = await ui.input(`${title}\n\n${t("rpc.custom_answer_title", CUSTOM_ANSWER_TITLE)}`, "");
	if (typed == null) return undefined;
	return { questionIndex, question: q.question, kind: "custom", answer: typed };
}

/** An answer, `BACK`, `MENU`, or `undefined` for a dismissal. */
async function askMultiSelect(
	ui: DialogUI,
	q: QuestionData,
	questionIndex: number,
	title: string,
	navigation: Navigation,
): Promise<Step> {
	const list = q.options.map(formatOptionLine).join("\n");
	const lines = [title, "", list, "", t("rpc.multi_instructions", MULTI_SELECT_INSTRUCTIONS)];
	if (navigation.back) lines.push(t("rpc.multi_back_instructions", MULTI_SELECT_BACK_INSTRUCTIONS));
	if (navigation.menu) lines.push(t("rpc.multi_menu_instructions", MULTI_SELECT_MENU_INSTRUCTIONS));
	const value = await ui.input(lines.join("\n"), MULTI_SELECT_PLACEHOLDER);
	if (value == null) return undefined;
	const trimmed = value.trim();
	if (navigation.back && trimmed === BACK_TEXT) return BACK;
	if (navigation.menu && trimmed === MENU_TEXT) return MENU;
	if (trimmed.length === 0) {
		// Deliberate empty commit — same as pressing "Next" with nothing toggled.
		return { questionIndex, question: q.question, kind: "multi", answer: null, selected: [] };
	}
	const tokens = trimmed.split(/[,\s]+/).filter((tok) => tok.length > 0);
	const indices = tokens.map((tok) => (/^\d+\.?$/.test(tok) ? parseIndex(tok, q.options.length) : null));
	if (indices.every((i): i is number => i != null)) {
		const selected: string[] = [];
		for (const i of indices) {
			const label = q.options[i].label;
			if (!selected.includes(label)) selected.push(label);
		}
		return { questionIndex, question: q.question, kind: "multi", answer: null, selected };
	}
	// Any non-index token (words, or an out-of-range number like "13" for three
	// options) means the user typed an answer, not a selection. Preserve it
	// verbatim as a custom answer instead of silently dropping their input —
	// this is also the multi-select "Type something." escape.
	return { questionIndex, question: q.question, kind: "custom", answer: trimmed };
}
