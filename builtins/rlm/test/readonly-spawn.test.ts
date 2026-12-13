/**
 * `rlm.spawn(readonly=True)` — the one field ticket *The subagent form on rlm* added to rlm's contract.
 *
 * rlm does not enforce the flag: it carries it into the child's provenance, and the bind hands it to
 * whoever can (readonly-mode's kernel guard). What this file pins is the carrying half: the keyword
 * binds, a non-boolean is refused rather than coerced, and an absent keyword stays absent so a
 * contributor that already inherits a floor keeps it.
 */
import { describe, expect, test } from "bun:test";
import { delegationHostFns } from "../src/delegation.ts";

type Request = { name: string; readonly?: boolean };

function harness(): { fns: ReturnType<typeof delegationHostFns>; seen: Request[] } {
	const seen: Request[] = [];
	const deps = {
		manager: {
			spawn: async (request: Request) => {
				seen.push(request);
				return { child_id: "child-1", name: request.name, status: "running" };
			},
		},
		childContext: null,
		ownDepth: 0,
		sessionFile: () => "/tmp/session.jsonl",
		currentCell: () => "cell-1",
		ownSurface: () => ["python"],
	} as never;
	return { fns: delegationHostFns(deps as never), seen };
}

describe("rlm.spawn readonly", () => {
	test("carries the ask into the spawn request", async () => {
		const { fns, seen } = harness();
		await fns["rlm_spawn"]?.("prompt", "name", null, null, true);
		expect(seen[0]?.readonly).toBe(true);
	});

	test("leaves it absent when the caller says nothing", async () => {
		const { fns, seen } = harness();
		await fns["rlm_spawn"]?.("prompt", "name");
		expect(seen[0]?.readonly).toBeUndefined();
	});

	test("accepts it by keyword, the way a cell writes it", async () => {
		const { fns, seen } = harness();
		await fns["rlm_spawn"]?.("prompt", "name", { readonly: true });
		expect(seen[0]?.readonly).toBe(true);
	});

	test("refuses a non-boolean instead of coercing it", async () => {
		const { fns } = harness();
		await expect(fns["rlm_spawn"]?.("prompt", "name", null, null, "false")).rejects.toThrow(
			/readonly must be true or false/,
		);
	});
});
