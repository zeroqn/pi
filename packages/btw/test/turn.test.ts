/**
 * The turn both lanes run: one thread per session, refreshed against the main branch, and faults raised.
 */
import { beforeEach, describe, expect, it } from "bun:test";

import { __resetBtwThreadsForTests, runBtwTurn } from "../src/host.ts";
import { answer, assistantEntry, fakeSession, model, otherModel, userEntry } from "./fake-session.ts";

describe("runBtwTurn", () => {
	beforeEach(() => __resetBtwThreadsForTests());

	it("continues one side thread across calls, and sends the earlier turn", async () => {
		const { ctx, requests } = fakeSession();
		const first = await runBtwTurn({ ctx, question: "what changed?", config: {} });
		const second = await runBtwTurn({ ctx, question: "and then?", config: {} });
		expect(first.side_turns).toBe(1);
		expect(second.side_turns).toBe(2);
		const sent = requests[1].messages as Array<{ content: Array<{ text?: string }> }>;
		const text = sent.map((m) => (m.content ?? []).map((c) => c.text ?? "").join("")).join("\n");
		expect(text).toContain("what changed?");
		expect(text).toContain("the side answer");
		expect(text).toContain("and then?");
	});

	it("appends the main conversation it gained, as a quoted update", async () => {
		const { ctx, branch, requests } = fakeSession();
		await runBtwTurn({ ctx, question: "first", config: {} });
		branch.push(assistantEntry("e2", "I changed src.ts"));
		await runBtwTurn({ ctx, question: "second", config: {} });
		const sent = requests[1].messages as Array<{ content: Array<{ text?: string }> }>;
		const text = sent.map((m) => (m.content ?? []).map((c) => c.text ?? "").join("")).join("\n");
		expect(text).toContain("Main context update");
		expect(text).toContain("I changed src.ts");
	});

	it("starts the thread over when its anchor is gone, and says so through side_turns", async () => {
		const { ctx, branch } = fakeSession();
		await runBtwTurn({ ctx, question: "first", config: {} });
		branch.splice(0, branch.length, userEntry("gone", "unrelated task"));
		const value = await runBtwTurn({ ctx, question: "second", config: {} });
		expect(value.side_turns).toBe(1);
	});

	it("uses the configured model when it is available, and the session's model when it is not", async () => {
		const withConfig = fakeSession({
			available: [model, otherModel],
			find: (provider, id) => (provider === "anthropic" && id === "opus" ? otherModel : undefined),
		});
		const value = await runBtwTurn({
			ctx: withConfig.ctx,
			question: "q",
			config: { model: "anthropic/opus", thinkingLevel: "low" },
		});
		expect(value.btw_model).toBe("anthropic:opus");
		expect(value.thinking_level).toBe("low");

		__resetBtwThreadsForTests();
		const unavailable = fakeSession({
			available: [],
			find: (provider, id) => (provider === "anthropic" && id === "opus" ? otherModel : undefined),
		});
		const fallback = await runBtwTurn({ ctx: unavailable.ctx, question: "q", config: { model: "anthropic/opus" } });
		expect(fallback.btw_model).toBe("deepseek:deepseek-flash");
	});

	it("raises when the model was cancelled or errored", async () => {
		__resetBtwThreadsForTests();
		const aborted = fakeSession({ answers: [answer("partial", "aborted")] });
		const abortError = (await runBtwTurn({ ctx: aborted.ctx, question: "q", config: {} }).catch(
			(e: Error) => e,
		)) as Error;
		expect(abortError.name).toBe("RuntimeError");
		expect(abortError.message).toContain("cancelled");

		__resetBtwThreadsForTests();
		const errored = fakeSession({ answers: [answer("", "error")] });
		const errorError = (await runBtwTurn({ ctx: errored.ctx, question: "q", config: {} }).catch(
			(e: Error) => e,
		)) as Error;
		expect(errorError.name).toBe("RuntimeError");
		expect(errorError.message).toContain("btw call failed");
	});

	it("keeps an empty completion out of the thread", async () => {
		const { ctx, requests } = fakeSession({ answers: [answer("")] });
		const error = (await runBtwTurn({ ctx, question: "q", config: {} }).catch((e: Error) => e)) as Error;
		expect(error.name).toBe("RuntimeError");
		expect(error.message).toContain("no text content");
		expect(requests).toHaveLength(1);
		const second = await runBtwTurn({ ctx, question: "q2", config: {} }).catch((e: Error) => e);
		expect((second as Error).name).toBe("RuntimeError");
	});

	it("takes the session's thinking level when the config sets none", async () => {
		const { ctx } = fakeSession({ thinkingLevel: "high" });
		const value = await runBtwTurn({ ctx, question: "q", config: {} });
		expect(value.thinking_level).toBe("high");
	});
});
