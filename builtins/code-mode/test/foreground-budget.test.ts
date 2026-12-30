/**
 * The shared foreground budget over a cell's host calls, and the background handoff for slow host
 * calls (`btw`, `advisor`).
 *
 *   SHELL=/bin/bash MONTY_BIN=<monty>/bin/monty bun test test/foreground-budget.test.ts
 */
import { afterEach, describe, expect, it } from "bun:test";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BASE_HOST_FNS, createLedger, type Notice } from "../src/contract";
import { FOREGROUND_BUDGET_SECONDS, FOREGROUND_BUDGET_EXEMPT, HOST_PATIENCE_SECONDS } from "../src/host";
import { createKernel, type Kernel } from "../src/kernel";
import { BASE_DESCRIPTION, BASE_GUIDELINES, BASE_SNIPPET } from "../src/surface";

const workerPath = process.env.MONTY_BIN ?? null;
const montyReady = workerPath !== null && spawnSync(workerPath, ["--version"], { timeout: 5_000 }).status === 0;
if (!montyReady) console.warn("skipping real-kernel foreground-budget tests: set MONTY_BIN");

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

function textOf(result: unknown): string {
	const parts = (result as { content?: Array<{ text?: string }> })?.content ?? [];
	return parts.map((part) => part.text ?? "").join("");
}

async function until(predicate: () => boolean, timeoutMs = 10_000): Promise<void> {
	const deadline = Date.now() + timeoutMs;
	while (Date.now() < deadline) {
		if (predicate()) return;
		await sleep(50);
	}
	throw new Error("condition not reached in time");
}

const cleanups: Array<() => Promise<void>> = [];
afterEach(async () => {
	for (const done of cleanups.splice(0).reverse()) await done();
});

function harness(limits: Record<string, unknown> = {}) {
	const dir = mkdtempSync(join(tmpdir(), "cm-fbudget-"));
	const sessionFile = join(dir, "fg-budget.jsonl");
	writeFileSync(sessionFile, `${JSON.stringify({ type: "session", version: 3, id: "x", timestamp: "", cwd: dir })}\n`);
	const ctx = { cwd: dir, sessionManager: { getSessionFile: () => sessionFile, getEntries: () => [] } };
	const notices: Notice[] = [];
	const ledger = createLedger({
		reserved: [...BASE_HOST_FNS],
		base: { description: BASE_DESCRIPTION, snippet: BASE_SNIPPET, guidelines: BASE_GUIDELINES },
	});
	const kernel = createKernel({
		pi: { appendEntry: () => {}, sendMessage: () => {} },
		sessionKey: sessionFile,
		ledger,
		limits: { maxFeedDurationSecs: 3600, ...limits },
	});
	cleanups.push(async () => {
		await kernel.shutdown();
		rmSync(dir, { recursive: true, force: true });
	});
	return { dir, ctx, ledger, kernel, notices };
}

describe("foreground budget and patience constants", () => {
	it("state the 60s cell budget, its exemptions, and the 10s patience for model side calls", () => {
		expect(FOREGROUND_BUDGET_SECONDS).toBe(60);
		expect(HOST_PATIENCE_SECONDS).toEqual({ btw: 10, advisor: 10 });
		expect(FOREGROUND_BUDGET_EXEMPT.has("ask_user_question")).toBe(true);
	});
});

describe.skipIf(!montyReady)("the shared foreground budget", () => {
	it("stops a cell chaining host calls at one budget, refuses later ones, and spares the next cell", async () => {
		const h = harness({ foregroundBudgetSeconds: 1 });
		let calls = 0;
		h.ledger.accept({
			owner: "test-steps",
			hostFns: {
				slow_step: async () => {
					calls += 1;
					await sleep(300);
					return calls;
				},
			},
		});
		const started = Date.now();
		const text = textOf(
			await h.kernel.execute(
				{
					code: [
						"caught = False",
						"try:",
						"    while True:",
						"        await slow_step()",
						"except TimeoutError as e:",
						"    caught = 'foreground budget (1s)' in str(e)",
						"refused = False",
						"try:",
						"    await slow_step()",
						"except TimeoutError:",
						"    refused = True",
						"print('CAUGHT:', caught, 'REFUSED:', refused)",
					].join("\n"),
				},
				undefined,
				h.ctx,
			),
		);
		expect(Date.now() - started).toBeLessThan(6_000);
		expect(text).toContain("CAUGHT: True REFUSED: True");
		// It ended on the shared budget, not after running the loop to completion.
		expect(calls).toBeLessThan(10);

		// The budget signal belongs to this cell only: the next cell's host calls run normally.
		const next = textOf(await h.kernel.execute({ code: "n = await slow_step()\nprint('NEXT:', n)" }, undefined, h.ctx));
		expect(next).toContain("NEXT:");
	}, 20_000);

	it("kills a foreground bash process group when the shared budget runs out", async () => {
		const h = harness({ foregroundBudgetSeconds: 1 });
		const started = Date.now();
		const text = textOf(
			await h.kernel.execute(
				{
					code: [
						"try:",
						"    await bash('sleep 30', timeout=30)",
						"    print('BASH: finished')",
						"except TimeoutError as e:",
						"    print('BASH: budget', 'foreground budget' in str(e))",
					].join("\n"),
				},
				undefined,
				h.ctx,
			),
		);
		expect(Date.now() - started).toBeLessThan(10_000);
		expect(text).toContain("BASH: budget True");
	}, 20_000);

	it("lets ask_user_question run past the budget and pauses the countdown while it is open", async () => {
		const h = harness({ foregroundBudgetSeconds: 0.5 });
		h.ledger.accept({
			owner: "test-dialog",
			hostFns: {
				ask_user_question: async () => {
					await sleep(800);
					return { answer: "yes" };
				},
				quick_step: async () => "ok",
			},
		});
		const text = textOf(
			await h.kernel.execute(
				{
					code: [
						"r = await ask_user_question(questions=[])",
						"q = await quick_step()",
						"print('DIALOG:', r['answer'], 'AFTER:', q)",
					].join("\n"),
				},
				undefined,
				h.ctx,
			),
		);
		// 800ms of human thinking exceeds the 0.5s budget; had it not paused and been exempt, this failed.
		expect(text).toContain("DIALOG: yes AFTER: ok");
	}, 20_000);

	it("still allows local timer management after the budget is spent", async () => {
		const h = harness({ foregroundBudgetSeconds: 0.3 });
		h.ledger.accept({
			owner: "test-burn",
			hostFns: { burn: async () => { await sleep(600); return 1; } },
		});
		const text = textOf(
			await h.kernel.execute(
				{
					code: [
						"try:",
						"    await burn()",
						"except TimeoutError:",
						"    pass",
						"wid = await notify_after(seconds=60, label='later')",
						"ok = await cancel_notify(id=wid)",
						"print('TIMERS:', ok)",
					].join("\n"),
				},
				undefined,
				h.ctx,
			),
		);
		expect(text).toContain("TIMERS: True");
	}, 20_000);
});

describe.skipIf(!montyReady)("background handoff past a host call's patience", () => {
	it("hands a slow btw call to the background, delivers its answer by notice, and keeps the kernel", async () => {
		const h = harness({ foregroundBudgetSeconds: 10, hostPatienceSeconds: { btw: 0.2 } });
		h.ledger.accept({
			owner: "test-btw",
			hostFns: {
				btw: async () => {
					await sleep(700);
					return { text: "SIDE-THREAD-ANSWER-42", btw_model: "test/model" };
				},
			},
		});
		h.ledger.accept({ owner: "test-notices", onNotice: (notice) => { h.notices.push(notice); } });

		const started = Date.now();
		const text = textOf(
			await h.kernel.execute(
				{
					code: [
						"try:",
						"    r = await btw(question='check this')",
						"    print('UNEXPECTED:', r)",
						"except RuntimeError as e:",
						"    print('HANDOFF:', 'still running in the background' in str(e) and 'btw-' in str(e))",
					].join("\n"),
				},
				undefined,
				h.ctx,
			),
		);
		expect(Date.now() - started).toBeLessThan(600);
		expect(text).toContain("HANDOFF: True");

		await until(() => h.notices.length === 1);
		expect(h.notices[0].content).toContain("btw() finished");
		expect(h.notices[0].content).toContain("SIDE-THREAD-ANSWER-42");

		const after = textOf(await h.kernel.execute({ code: "print('KERNEL ALIVE')" }, undefined, h.ctx));
		expect(after).toContain("KERNEL ALIVE");
	}, 20_000);

	it("returns a fast btw result directly with no handoff and no notice", async () => {
		const h = harness({ hostPatienceSeconds: { btw: 5 } });
		h.ledger.accept({
			owner: "test-btw",
			hostFns: { btw: async () => ({ text: "FAST-ANSWER" }) },
		});
		h.ledger.accept({ owner: "test-notices", onNotice: (notice) => { h.notices.push(notice); } });

		const text = textOf(
			await h.kernel.execute(
				{ code: "r = await btw(question='quick')\nprint('RESULT:', r['text'])" },
				undefined,
				h.ctx,
			),
		);
		expect(text).toContain("RESULT: FAST-ANSWER");
		expect(h.notices).toHaveLength(0);
	}, 20_000);

	it("reports a failed background task in its completion notice instead of dropping it", async () => {
		const h = harness({ foregroundBudgetSeconds: 10, hostPatienceSeconds: { advisor: 0.1 } });
		h.ledger.accept({
			owner: "test-advisor",
			hostFns: {
				advisor: async () => {
					await sleep(300);
					throw new Error("provider exploded");
				},
			},
		});
		h.ledger.accept({ owner: "test-notices", onNotice: (notice) => { h.notices.push(notice); } });

		await h.kernel.execute(
			{ code: "try:\n    await advisor()\nexcept RuntimeError as e:\n    print('RAISED OK')" },
			undefined,
			h.ctx,
		);
		await until(() => h.notices.length === 1);
		expect(h.notices[0].content).toContain("advisor() failed in the background");
		expect(h.notices[0].content).toContain("provider exploded");
	}, 20_000);
});
