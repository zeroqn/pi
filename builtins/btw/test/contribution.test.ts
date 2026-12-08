/**
 * The gate: a session with no usable model is never told the name exists, and the reason is reported.
 */
import { describe, expect, it } from "bun:test";

import { btwAnswer } from "../src/contribution.ts";
import { BTW_HOST_FN } from "../src/messages.ts";
import { fakeSession, model, otherModel } from "./fake-session.ts";

function session(ctx: Record<string, unknown>) {
	return { ctx, sessionKey: "k", handle: {}, isChild: false, cwd: "/tmp", sessionFile: "memory:test" } as never;
}

describe("btwAnswer", () => {
	it("contributes nothing, loudly, when the session has no model", () => {
		const answer = btwAnswer(session({}));
		expect(answer?.contribution).toBeUndefined();
		expect(answer?.problems?.[0]).toContain("no active model");
	});

	it("contributes `btw` and its prose when a model is active", () => {
		const { ctx } = fakeSession({ branch: [] });
		const answer = btwAnswer(session(ctx));
		expect(Object.keys(answer?.contribution?.hostFns ?? {})).toEqual([BTW_HOST_FN]);
		expect(answer?.contribution?.description).toContain("`await btw(question)`");
		expect(answer?.contribution?.guidelines?.length).toBeGreaterThan(0);
		expect(answer?.problems).toEqual([]);
	});

	it("falls back to the session's model, and says a configured one was unavailable", () => {
		const { ctx } = fakeSession({ branch: [], available: [], find: () => otherModel });
		process.env["PI_CODING_AGENT_DIR"] = "/tmp/btw-gate";
		const dir = "/tmp/btw-gate/extension-configs/btw";
		require("node:fs").mkdirSync(dir, { recursive: true });
		require("node:fs").writeFileSync(`${dir}/btw.jsonc`, `{ "model": "anthropic/opus" }`);
		const answer = btwAnswer(session(ctx));
		expect(answer?.contribution?.hostFns).toBeDefined();
		expect(answer?.problems?.join("\n")).toContain("unavailable");
		expect(answer?.problems?.join("\n")).toContain("falling back");
		delete process.env["PI_CODING_AGENT_DIR"];
	});

	it("is contributed to a child session too — the side thread needs no renderer", () => {
		const { ctx } = fakeSession({ branch: [] });
		const answer = btwAnswer({ ctx, sessionKey: "child", handle: {}, isChild: true, cwd: "/tmp" } as never);
		expect(answer?.contribution?.hostFns).toBeDefined();
		expect(model).toBeDefined();
	});
});
