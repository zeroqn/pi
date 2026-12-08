/**
 * `/btw` — the thin command: one entry appended, no `custom()` call, and the two refusals.
 */
import { beforeEach, describe, expect, it } from "bun:test";

import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

import { registerBtwCommand } from "../src/command.ts";
import { __resetBtwThreadsForTests } from "../src/host.ts";
import { BTW_ENTRY_TYPE } from "../src/messages.ts";
import { answer, fakeSession } from "./fake-session.ts";

type Handler = (args: string, ctx: unknown) => Promise<void>;

function harness(sessionOptions: Parameters<typeof fakeSession>[0] = {}) {
	const { ctx } = fakeSession(sessionOptions);
	const entries: Array<{ type: string; data: unknown }> = [];
	const statuses: Array<[string, string | undefined]> = [];
	const notifications: Array<[string, string]> = [];
	const renderers: string[] = [];
	let handler: Handler | undefined;
	const pi = {
		registerCommand: (_name: string, options: { handler: Handler }) => {
			handler = options.handler;
		},
		registerEntryRenderer: (type: string) => {
			renderers.push(type);
		},
		appendEntry: (type: string, data: unknown) => {
			entries.push({ type, data });
		},
	} as unknown as ExtensionAPI;

	registerBtwCommand(pi);
	const commandCtx = {
		...ctx,
		hasUI: sessionOptions === undefined ? true : true,
		ui: {
			notify: (message: string, level: string) => notifications.push([message, level]),
			setStatus: (key: string, text: string | undefined) => statuses.push([key, text]),
		},
	};
	return { run: (args: string, overrides: Record<string, unknown> = {}) => handler?.(args, { ...commandCtx, ...overrides }), entries, statuses, notifications, renderers };
}

describe("registerBtwCommand", () => {
	beforeEach(() => __resetBtwThreadsForTests());

	it("registers the command and the entry renderer", () => {
		const h = harness();
		expect(h.renderers).toEqual([BTW_ENTRY_TYPE]);
	});

	it("appends the answer as a custom entry, and clears the status", async () => {
		const h = harness();
		await h.run("what changed?");
		expect(h.entries).toHaveLength(1);
		expect(h.entries[0]?.type).toBe(BTW_ENTRY_TYPE);
		expect(h.entries[0]?.data).toEqual({
			question: "what changed?",
			answer: "the side answer",
			btw_model: "deepseek:deepseek-flash",
			thinking_level: "medium",
			stop_reason: "stop",
		});
		expect(h.statuses.at(-1)).toEqual(["btw", undefined]);
		expect(h.notifications).toEqual([]);
	});

	it("refuses a session with no user interface (print/json)", async () => {
		const h = harness();
		await h.run("q", { hasUI: false });
		expect(h.entries).toHaveLength(0);
		expect(h.notifications[0]?.[0]).toContain("needs a session with a user interface");
	});

	it("asks for a question when the command has none", async () => {
		const h = harness();
		await h.run("   ");
		expect(h.notifications[0]?.[0]).toBe("Usage: /btw <question>");
	});

	it("reports a failed call as a notification, appending nothing", async () => {
		const h = harness({ answers: [answer("", "error")] });
		await h.run("q");
		expect(h.entries).toHaveLength(0);
		expect(h.notifications[0]?.[1]).toBe("error");
		expect(h.notifications[0]?.[0]).toContain("btw call failed");
	});
});
