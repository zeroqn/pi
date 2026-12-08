/**
 * `await btw(question)` — the argument shape a cell is held to, and the facts a successful turn reports.
 */
import { describe, expect, it, beforeEach } from "bun:test";

import { createBtwHost, __resetBtwThreadsForTests } from "../src/host.ts";
import { answer, fakeSession } from "./fake-session.ts";

describe("createBtwHost", () => {
	beforeEach(() => __resetBtwThreadsForTests());

	it("refuses a call with no question, naming the function", async () => {
		const host = createBtwHost({ ctx: {}, config: () => ({}) });
		const error = (await host().catch((e: Error) => e)) as Error;
		expect(error.name).toBe("ValueError");
		expect(error.message).toContain("btw() needs a question");
	});

	it("refuses a keyword other than question", async () => {
		const host = createBtwHost({ ctx: {}, config: () => ({}) });
		const error = (await host({ focus: "x" }).catch((e: Error) => e)) as Error;
		expect(error.name).toBe("ValueError");
		expect(error.message).toContain("focus");
	});

	it("accepts one string, and one object carrying `question`", async () => {
		const { ctx } = fakeSession();
		const host = createBtwHost({ ctx, config: () => ({}) });
		const first = await host("what changed?");
		expect(first.text).toBe("the side answer");
		expect(first.question).toBe("what changed?");

		__resetBtwThreadsForTests();
		const second = await createBtwHost({ ctx, config: () => ({}) })({ question: "and then?" });
		expect(second.question).toBe("and then?");
	});

	it("reports the call's facts in snake_case", async () => {
		const { ctx } = fakeSession({ branch: [] });
		const { usage, ...facts } = await createBtwHost({ ctx, config: () => ({}) })("q");
		expect(facts).toEqual({
			text: "the side answer",
			question: "q",
			btw_model: "deepseek:deepseek-flash",
			thinking_level: "medium",
			stop_reason: "stop",
			side_turns: 1,
		});
		expect(usage as unknown).toEqual({ input: 10, output: 5, totalTokens: 15, cost: {} });
	});

	it("raises rather than returning a failed call", async () => {
		const { ctx } = fakeSession({ answers: [answer("", "error")] as never });
		const value = await createBtwHost({ ctx, config: () => ({}) })("q").catch((e: Error) => e as never);
		expect((value as unknown as Error).name).toBe("RuntimeError");
		expect((value as unknown as Error).message).toContain("btw call failed");
	});

	it("raises when there is no model registry to ask", async () => {
		const error = (await createBtwHost({ ctx: {}, config: () => ({}) })("q").catch((e: Error) => e)) as Error;
		expect(error.name).toBe("RuntimeError");
		expect(error.message).toContain("no model registry");
	});

	it("streams progress into the cell", async () => {
		const seen: string[] = [];
		const { ctx } = fakeSession();
		await createBtwHost({ ctx, config: () => ({}), progress: (text) => seen.push(text) })("q");
		expect(seen).toHaveLength(1);
		expect(seen[0]).toContain("deepseek:deepseek-flash");
	});
});
