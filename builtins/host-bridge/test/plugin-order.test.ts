/**
 * The host build's plugin list, in the order pi will call each entry's handlers.
 *
 * Two lines of `tui/nix/aot-plugins.txt` are load-order constraints rather than names, and both are
 * silent when broken — nothing throws, a contribution simply never arrives:
 *
 *  - `host-bridge` composes a session in its own `session_start`, asking each contributor for what it
 *    files there. `rlm` files its child manager in *its* `session_start`, so it has to run first.
 *    Measured 2026-12-11 on a host built from the alphabetical list: the session's record listed every
 *    other owner and no `rlm`, and no `rlm_*` host function existed in the kernel.
 *  - `tool-bridge` corrects pi's active set at `session_start` from the record `host-bridge` writes, so
 *    it has to run after it.
 *
 * A sorting pass over the list (alphabetical, by path — the file was alphabetical from the day it was
 * written) breaks both, which is why they are pinned here rather than only in a comment.
 */
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const LIST = join(import.meta.dir, "../../../tui/nix/aot-plugins.txt");

function order(): string[] {
	return readFileSync(LIST, "utf8")
		.split("\n")
		.filter((line) => line.length > 0 && !line.startsWith("#"))
		.map((line) => line.split("\t")[0]!.trim())
		.filter((name) => name.length > 0);
}

describe("the host build's plugin order", () => {
	test("lists every entry once", () => {
		const names = order();
		expect(names.length).toBeGreaterThan(10);
		expect(new Set(names).size).toBe(names.length);
	});

	test("composes after rlm, which files its contribution in its own session_start", () => {
		const names = order();
		expect(names.indexOf("rlm")).toBeGreaterThanOrEqual(0);
		expect(names.indexOf("host-bridge")).toBeGreaterThan(names.indexOf("rlm"));
	});

	test("lets tool-bridge correct the active set after the record exists", () => {
		const names = order();
		expect(names.indexOf("tool-bridge")).toBeGreaterThan(names.indexOf("host-bridge"));
	});
});
