/**
 * `/rpi-tree` — pi's own `navigateTree` behind one command, and every refusal spoken as a notice.
 */
import { describe, expect, it } from "bun:test";

import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

import treeNavExtension, { TREE_COMMAND } from "../index.ts";

type Handler = (args: string, ctx: unknown) => Promise<void>;

interface Call {
	targetId: string;
	options: unknown;
}

function harness(options: { mode?: string; idle?: boolean; navigates?: (call: Call) => { cancelled: boolean } } = {}) {
	const calls: Call[] = [];
	const notices: Array<[string, string]> = [];
	let handler: Handler | undefined;
	let name: string | undefined;
	const pi = {
		registerCommand: (registered: string, registeredOptions: { handler: Handler }) => {
			name = registered;
			handler = registeredOptions.handler;
		},
	} as unknown as ExtensionAPI;

	treeNavExtension(pi);

	const ctx = {
		mode: options.mode ?? "rpc",
		isIdle: () => options.idle ?? true,
		ui: { notify: (message: string, level: string) => notices.push([message, level]) },
		navigateTree: async (targetId: string, navigateOptions: unknown) => {
			const call = { targetId, options: navigateOptions };
			calls.push(call);
			return options.navigates ? options.navigates(call) : { cancelled: false };
		},
	};

	return {
		name,
		notices,
		calls,
		run: (args: string, overrides: Record<string, unknown> = {}) => handler?.(args, { ...ctx, ...overrides }),
	};
}

describe("/rpi-tree", () => {
	it("registers one command, named for the client that sends it", () => {
		expect(harness().name).toBe(TREE_COMMAND);
		expect(TREE_COMMAND).toBe("rpi-tree");
	});

	it("moves pi's leaf with the summary option the request names", async () => {
		const h = harness();
		await h.run('{"to":"a1b2","summarize":false}');
		expect(h.calls).toEqual([{ targetId: "a1b2", options: { summarize: false, customInstructions: undefined } }]);
		// Navigated, so nothing is said: the client shows its own row and re-reads the transcript.
		expect(h.notices).toEqual([]);
	});

	it("passes custom instructions through when the request summarises", async () => {
		const h = harness();
		await h.run('{"to":"a1b2","summarize":true,"instructions":"keep the plan"}');
		expect(h.calls).toEqual([
			{ targetId: "a1b2", options: { summarize: true, customInstructions: "keep the plan" } },
		]);
	});

	it("speaks a cancellation pi's own veto caused", async () => {
		const h = harness({ navigates: () => ({ cancelled: true }) });
		await h.run('{"to":"a1b2"}');
		expect(h.notices).toEqual([["the tree navigation was cancelled", "warning"]]);
	});

	it("speaks the streaming guard instead of throwing it", async () => {
		const h = harness({ idle: false });
		await h.run('{"to":"a1b2"}');
		expect(h.calls).toEqual([]);
		expect(h.notices).toEqual([["pi is still finishing a response; nothing moved", "error"]]);
	});

	it("speaks a failure from pi's navigateTree", async () => {
		const h = harness({
			navigates: () => {
				throw new Error("Wait for the current compaction or tree navigation to finish");
			},
		});
		await h.run('{"to":"a1b2"}');
		expect(h.calls).toHaveLength(1);
		expect(h.notices).toEqual([
			["the tree navigation failed: Wait for the current compaction or tree navigation to finish", "error"],
		]);
	});

	it("speaks a malformed request without touching the session", async () => {
		const h = harness();
		await h.run("not json");
		expect(h.calls).toEqual([]);
		expect(h.notices[0]?.[1]).toBe("error");
		expect(h.notices[0]?.[0]).toMatch(/not JSON/);
	});

	it("points pi's own TUI at /tree", async () => {
		const h = harness({ mode: "tui" });
		await h.run('{"to":"a1b2"}');
		expect(h.calls).toEqual([]);
		expect(h.notices).toEqual([["this command is the RPC client\'s tree navigation; use /tree here", "warning"]]);
	});
});
