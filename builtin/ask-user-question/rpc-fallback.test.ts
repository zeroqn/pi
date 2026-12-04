import { describe, expect, it } from "bun:test";
import {
	BACK,
	BACK_TEXT,
	MENU,
	MENU_TEXT,
	hasDialogUI,
	runRpcQuestionnaire,
	type DialogUI,
} from "./rpc-fallback.js";
import type { QuestionAnswer, QuestionParams } from "./tool/types.js";

/**
 * A host that plays a script, the way a person would: each `select`/`input` call takes the next entry, and
 * the entry is either the exact string to answer with or a predicate over what the host was offered, which
 * is how a test picks a row by its text instead of by its number.
 */
type Reply = string | undefined | ((offered: string[]) => string | undefined);

function fakeUI(script: Reply[]) {
	const calls: { kind: "select" | "input"; title: string; offered: string[] }[] = [];
	let at = 0;
	const next = (kind: "select" | "input", title: string, offered: string[]) => {
		calls.push({ kind, title, offered });
		const entry = script[at++];
		if (entry === undefined) return Promise.resolve(undefined);
		return Promise.resolve(typeof entry === "function" ? entry(offered) : entry);
	};
	const ui: DialogUI = {
		select: (title, options) => next("select", title, options),
		// An `input` has no rows; its title is the whole message, so that is what the script sees.
		input: (title) => next("input", title, [title]),
	};
	return { ui, calls };
}

const twoQuestions: QuestionParams = {
	questions: [
		{
			question: "Which storage engine?",
			header: "Store",
			options: [
				{ label: "SQLite", description: "One file, no server." },
				{ label: "Postgres", description: "A real server." },
			],
		},
		{
			question: "Which features?",
			header: "Features",
			multiSelect: true,
			options: [
				{ label: "WAL", description: "write-ahead log" },
				{ label: "Backup", description: "nightly dumps" },
			],
		},
	],
};

/** Both of `twoQuestions`' questions as lists, so a back step has somewhere to go from. */
const twoSelects: QuestionParams = {
	questions: [twoQuestions.questions[0], { ...twoQuestions.questions[0], question: "Second one?", header: "Two" }],
};

/** A multi-select answer's `answer` is null and its labels are in `selected`; the envelope is what joins them. */
function answerOf(answer: QuestionAnswer): string {
	return answer.selected?.length ? answer.selected.join(", ") : (answer.answer ?? "");
}

/** The row holding `needle`, matched by its words so a test never counts rows. */
const rowWith = (needle: string) => (offered: string[]) => {
	const row = offered.find((o) => o.includes(needle));
	if (row === undefined) throw new Error(`no row holding ${needle} in ${JSON.stringify(offered)}`);
	return row;
};

describe("runRpcQuestionnaire — the walk", () => {
	it("asks every question in order and returns one answer each", async () => {
		const { ui, calls } = fakeUI([rowWith("2. Postgres"), "1"]);
		const result = await runRpcQuestionnaire(ui, twoQuestions);
		expect(result.cancelled).toBe(false);
		expect(result.answers.map(answerOf)).toEqual(["Postgres", "WAL"]);
		expect(result.answers.map((a) => a.questionIndex)).toEqual([0, 1]);
		expect(calls.map((c) => c.kind)).toEqual(["select", "input"]);
	});

	it("says where each question sits in the set, and only when there are two or more", async () => {
		const { ui, calls } = fakeUI([rowWith("1. SQLite"), "1"]);
		await runRpcQuestionnaire(ui, twoQuestions);
		expect(calls[0].title).toContain("(1/2)");
		expect(calls[1].title).toContain("(2/2)");

		const single = fakeUI([rowWith("1. SQLite")]);
		await runRpcQuestionnaire(single.ui, { questions: [twoQuestions.questions[0]] });
		expect(single.calls[0].title).not.toContain("(1/1)");
	});

	it("dismissing a dialog cancels, keeping the answers already given", async () => {
		const { ui } = fakeUI([rowWith("1. SQLite"), undefined]);
		const result = await runRpcQuestionnaire(ui, twoQuestions);
		expect(result.cancelled).toBe(true);
		expect(result.answers.map(answerOf)).toEqual(["SQLite"]);
	});
});

describe("runRpcQuestionnaire — back", () => {
	it("offers no back row on the first question, and the text on every one after it", async () => {
		const { ui, calls } = fakeUI([rowWith("1. SQLite"), "1"]);
		await runRpcQuestionnaire(ui, twoQuestions);
		expect(calls[0].offered.some((o) => o.includes("← Previous question"))).toBe(false);
		expect(calls[1].title).toContain('Type "<" on its own to go back to the previous question.');
	});

	it("a select goes back, and the re-asked question shows the answer it holds", async () => {
		const { ui, calls } = fakeUI([
			rowWith("2. Postgres"), // q1 = Postgres
			rowWith("← Previous question"), // q2: back
			rowWith("2. Postgres"), // q1 again: keep Postgres
			rowWith("1. SQLite"), // q2 = SQLite
		]);
		const result = await runRpcQuestionnaire(ui, twoSelects);
		expect(result.answers.map(answerOf)).toEqual(["Postgres", "SQLite"]);
		expect(calls[2].title).toContain("Previous answer: Postgres");
	});

	it("an answer changed after going back is the one the result carries", async () => {
		// The second question is a multi-select `input`, so its back step is the typed text.
		const { ui } = fakeUI([rowWith("2. Postgres"), BACK_TEXT, rowWith("1. SQLite"), "1"]);
		const result = await runRpcQuestionnaire(ui, twoQuestions);
		expect(result.answers.map(answerOf)).toEqual(["SQLite", "WAL"]);
		expect(result.answers.map((a) => a.questionIndex)).toEqual([0, 1]);
	});

	it('a multi-select input reads "<" on its own as back, and a later "<" is still a value', async () => {
		const { ui, calls } = fakeUI([rowWith("2. Postgres"), BACK_TEXT, rowWith("2. Postgres"), "1"]);
		const result = await runRpcQuestionnaire(ui, twoQuestions);
		expect(result.answers.map(answerOf)).toEqual(["Postgres", "WAL"]);
		expect(calls[2].title).toContain("Previous answer: Postgres");

		// The first question cannot go back, so a typed "<" there is the answer the user typed.
		const first = fakeUI([`${BACK_TEXT} ${BACK_TEXT}`]);
		const single = await runRpcQuestionnaire(first.ui, { questions: [twoQuestions.questions[1]] });
		expect(single.answers.map((a) => [a.kind, answerOf(a)])).toEqual([["custom", "< <"]]);
	});
});

describe("runRpcQuestionnaire — the menu", () => {
	it("every question of a set carries the menu row, and a lone question does not", async () => {
		const { ui, calls } = fakeUI([rowWith("1. SQLite"), "1"]);
		await runRpcQuestionnaire(ui, twoQuestions);
		expect(calls[0].offered.some((o) => o.includes("≡ All questions"))).toBe(true);
		expect(calls[1].title).toContain('Type "?" on its own to see every question.');

		const single = fakeUI([rowWith("1. SQLite")]);
		await runRpcQuestionnaire(single.ui, { questions: [twoQuestions.questions[0]] });
		expect(single.calls[0].offered.some((o) => o.includes("≡ All questions"))).toBe(false);
	});

	it("the menu lists every question, marks the answered ones, and marks the ones without an answer", async () => {
		const { ui, calls } = fakeUI([
			rowWith("1. SQLite"), // q1 answered
			MENU_TEXT, // q2 opens the menu
			rowWith("○ [Features] Which features?"), // back to the question the walk was on
			"1", // q2 = WAL
		]);
		const result = await runRpcQuestionnaire(ui, twoQuestions);
		expect(result.answers.map(answerOf)).toEqual(["SQLite", "WAL"]);
		const menu = calls[2];
		expect(menu.kind).toBe("select");
		expect(menu.title).toBe("All questions");
		expect(menu.offered).toHaveLength(3); // two questions and the close row
		expect(menu.offered[0]).toBe("1. ✓ [Store] Which storage engine? — answered: SQLite");
		expect(menu.offered[1]).toBe("2. ○ [Features] Which features?");
		expect(menu.offered[2]).toContain("← Back to the question");
	});

	it("Esc in the menu closes it and re-asks the question it was opened from", async () => {
		const { ui, calls } = fakeUI([
			rowWith("2. Postgres"),
			MENU_TEXT, // q2 opens the menu
			undefined, // Esc there
			"1", // and the walk is back on q2
		]);
		const result = await runRpcQuestionnaire(ui, twoQuestions);
		expect(result.cancelled).toBe(false);
		expect(result.answers.map(answerOf)).toEqual(["Postgres", "WAL"]);
		expect(calls[3].title).toContain("(2/2)");
	});

	it("a select picks the close row, and the walk re-asks the question it was opened from", async () => {
		const { ui, calls } = fakeUI([
			rowWith("1. SQLite"), // q1
			rowWith("≡ All questions"), // q2 opens the menu
			rowWith("Back to the question"), // and closes it
			rowWith("2. Postgres"), // q2 answers
		]);
		const result = await runRpcQuestionnaire(ui, twoSelects);
		expect(result.answers.map(answerOf)).toEqual(["SQLite", "Postgres"]);
		expect(calls[3].title).toContain("(2/2)");
	});

	it("the menu asks a question the walk has not reached, and the skipped ones after it", async () => {
		const three: QuestionParams = {
			questions: [
				twoQuestions.questions[0],
				{ ...twoQuestions.questions[0], question: "Second one?", header: "Two" },
				{ ...twoQuestions.questions[0], question: "Third one?", header: "Three" },
			],
		};
		const { ui, calls } = fakeUI([
			rowWith("≡ All questions"), // open the menu from q1
			rowWith("3. ○ [Three] Third one?"), // jump over q2 to q3
			rowWith("1. SQLite"), // q3 answered
			rowWith("2. Postgres"), // q1, the one still without an answer
			rowWith("1. SQLite"), // then q2, the other one
		]);
		const result = await runRpcQuestionnaire(ui, three);
		expect(result.answers.map((a) => a.questionIndex)).toEqual([0, 1, 2]);
		expect(result.answers.map(answerOf)).toEqual(["Postgres", "SQLite", "SQLite"]);
		expect(calls[2].title).toContain("(3/3)");
		expect(calls[3].title).toContain("(1/3)");
		expect(calls[4].title).toContain("(2/3)");
	});
});

describe("hasDialogUI", () => {
	it("needs both primitives", () => {
		expect(hasDialogUI({ select: () => 1, input: () => 2 })).toBe(true);
		expect(hasDialogUI({ select: () => 1 })).toBe(false);
		expect(hasDialogUI({})).toBe(false);
		expect(hasDialogUI(undefined)).toBe(false);
	});
});

describe("navigation steps are not answers", () => {
	it("BACK and MENU are distinct symbols, so no dialog answer can be mistaken for one", () => {
		expect(typeof BACK).toBe("symbol");
		expect(typeof MENU).toBe("symbol");
		expect(BACK).not.toBe(MENU);
	});
});
