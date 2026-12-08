/**
 * A fake session for the port's lanes: a registry whose `streamSimple` answers from a script, a session
 * manager holding a branch, and the message shapes `side-thread.ts` consumes.
 */
import type { AssistantMessage, Model } from "@earendil-works/pi-ai";

export const model = { provider: "deepseek", id: "deepseek-flash", reasoning: true, contextWindow: 128000 } as unknown as Model<never>;
export const otherModel = { provider: "anthropic", id: "opus", reasoning: true } as unknown as Model<never>;

export type BranchEntry = { id: string; type: string; message?: unknown };

export function userEntry(id: string, text: string): BranchEntry {
	return { id, type: "message", message: { role: "user", content: [{ type: "text", text }] } };
}

export function assistantEntry(id: string, text: string, stopReason = "stop"): BranchEntry {
	return { id, type: "message", message: { role: "assistant", stopReason, content: [{ type: "text", text }] } };
}

/** The assistant message a fake completion answers with. */
export function answer(text: string, stopReason = "stop"): AssistantMessage {
	return {
		role: "assistant",
		content: [{ type: "text", text }],
		stopReason,
		usage: { input: 10, output: 5, totalTokens: 15, cost: {} },
	} as unknown as AssistantMessage;
}

export interface FakeSessionOptions {
	branch?: BranchEntry[];
	/** What each call answers, in order; the last one repeats. */
	answers?: AssistantMessage[];
	/** Record every request the completion was asked, so a test can assert what the side thread sent. */
	requests?: Array<{ messages: Array<{ role: string; content: unknown }>; systemPrompt?: string }>;
	available?: Model<never>[];
	find?: (provider: string, id: string) => Model<never> | undefined;
	sessionFile?: string;
	sessionId?: string;
	thinkingLevel?: string;
	signal?: AbortSignal;
}

export function fakeSession(options: FakeSessionOptions = {}) {
	const branch = options.branch ?? [userEntry("e1", "Fix the failing test")];
	const answers = options.answers ?? [answer("the side answer")];
	const requests = options.requests ?? [];
	let calls = 0;
	const session = {
		model,
		thinkingLevel: (options.thinkingLevel ?? "medium") as never,
		signal: options.signal,
		modelRegistry: {
			find: (provider: string, id: string) =>
				options.find ? options.find(provider, id) : provider === model.provider && id === model.id ? model : undefined,
			getAvailable: () => options.available ?? [model],
			streamSimple: (_m: unknown, context: { messages: unknown; systemPrompt?: string }) => {
				const request = context as { messages: Array<{ role: string; content: unknown }>; systemPrompt?: string };
				requests.push(request);
				const response = answers[Math.min(calls, answers.length - 1)];
				calls += 1;
				return { result: async () => response };
			},
		},
		sessionManager: {
			getBranch: (_entryId?: string) => branch,
			getSessionFile: () => options.sessionFile ?? "memory:test",
			getSessionId: () => options.sessionId ?? "test-session",
		},
	};
	return { ctx: session as unknown as Record<string, unknown>, branch, requests, calls: () => calls };
}
