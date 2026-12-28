/**
 * Integration tests for the foreground stall handoff: a silent foreground bash call is
 * promoted to a background handle instead of holding the cell, while active commands stay
 * in the foreground and a promoted job keeps the original deadline and outlives the cell's
 * abort signal.
 */
import { describe, expect, it } from "bun:test";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createBackgroundManager, type BgHandleInfo } from "../src/background";
import { makeHost } from "../src/host";

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(predicate: () => boolean, timeoutMs = 8000): Promise<void> {
	const deadline = Date.now() + timeoutMs;
	while (Date.now() < deadline) {
		if (predicate()) return;
		await sleep(25);
	}
	throw new Error("condition not reached in time");
}

function harness(options: { stallSeconds?: number; signal?: AbortSignal } = {}) {
	const root = mkdtempSync(join(tmpdir(), "cm-stall-"));
	const finished: BgHandleInfo[] = [];
	const stalled: BgHandleInfo[] = [];
	const records: BgHandleInfo[] = [];
	const stallSeconds = options.stallSeconds ?? 0.2;
	const manager = createBackgroundManager({
		cwd: () => root,
		logDir: () => join(root, "logs"),
		cap: 8,
		stallSeconds,
		onFinish: (record) => finished.push(record),
		onStall: (record) => stalled.push(record),
		onRecord: (record) => records.push(record),
	});
	const host = makeHost({
		root,
		attachments: [],
		extra: {},
		background: manager,
		stallSeconds,
		foregroundSeconds: 10,
		signal: options.signal,
	});
	return {
		root,
		manager,
		host,
		finished,
		stalled,
		records,
		async cleanup() {
			await manager.shutdownAll();
			rmSync(root, { recursive: true, force: true });
		},
	};
}

describe("foreground stall handoff", () => {
	it("returns background info with an id after stallSeconds, keeping the pid and capturing continuing output", async () => {
		const h = harness({ stallSeconds: 0.2 });
		try {
			const pidFile = join(h.root, "pid");
			const started = Date.now();
			const handle = (await h.host.bash_host(
				`echo $$ > ${pidFile}; /bin/echo before; sleep 1.5; /bin/echo after; sleep 5`,
				10,
			)) as BgHandleInfo;
			const handoffMs = Date.now() - started;
			expect(handle.id).toMatch(/^bg-\d+$/);
			expect(handle.status).toBe("running");
			expect(handle.pid).toBeGreaterThan(0);
			expect(handoffMs).toBeGreaterThanOrEqual(100);
			expect(handoffMs).toBeLessThan(1000);
			await until(() => existsSync(pidFile), 2000);
			expect(Number(readFileSync(pidFile, "utf8").trim())).toBe(handle.pid);
			expect(h.manager.poll(handle.id).pid).toBe(handle.pid);
			await until(() => h.manager.output(handle.id).text.includes("before"), 3000);
			// The output pipe stayed with the promoted process: output written after the handoff lands
			// on the background handle's log.
			await until(() => h.manager.output(handle.id).text.includes("after"), 4000);
			expect(h.manager.poll(handle.id).status).toBe("running");
		} finally {
			await h.cleanup();
		}
	});

	it("preserves the original deadline on the promoted handle and refuses to extend it", async () => {
		const h = harness({ stallSeconds: 0.8 });
		try {
			const started = Date.now();
			const handle = (await h.host.bash_host("sleep 30", 1.2)) as BgHandleInfo;
			expect(handle.id).toMatch(/^bg-\d+$/);
			expect(handle.status).toBe("running");
			expect(handle.timeout_s).toBe(1.2);
			expect(() => h.manager.extend(handle.id, 30)).toThrow(/cannot extend/i);
			expect(h.manager.poll(handle.id).status).toBe("running");
			expect(h.manager.poll(handle.id).timeout_s).toBe(1.2);
			await until(() => h.manager.poll(handle.id).status !== "running", 3000);
			const elapsed = Date.now() - started;
			const settled = h.manager.poll(handle.id);
			expect(settled.status).toBe("timeout");
			expect(settled.reason).toContain("timed out after 1.2s");
			// A reset deadline would fire at ~stall + timeout (2s); the original deadline expires at 1.2s.
			expect(elapsed).toBeLessThan(1700);
		} finally {
			await h.cleanup();
		}
	});

	it("leaves the promoted job alive when the original cell's signal aborts", async () => {
		const controller = new AbortController();
		const h = harness({ stallSeconds: 0.2, signal: controller.signal });
		try {
			const handle = (await h.host.bash_host("sleep 30", 10)) as BgHandleInfo;
			expect(handle.id).toMatch(/^bg-\d+$/);
			expect(h.manager.poll(handle.id).status).toBe("running");
			controller.abort();
			await sleep(300);
			expect(h.manager.poll(handle.id).status).toBe("running");
			expect(() => process.kill(handle.pid!, 0)).not.toThrow();
		} finally {
			await h.cleanup();
		}
	});

	it("keeps a command that keeps producing output in the foreground", async () => {
		const h = harness({ stallSeconds: 0.3 });
		try {
			const result = (await h.host.bash_host(
				"for i in 1 2 3 4 5 6 7 8 9 10; do /bin/echo tick$i; sleep 0.05; done; /bin/echo done",
				5,
			)) as Record<string, unknown>;
			expect(result.exit_code).toBe(0);
			expect(result.killed).toBe(false);
			expect(String(result.stdout)).toContain("tick1");
			expect(String(result.stdout)).toContain("done");
			expect("id" in result).toBe(false);
			expect(h.manager.list()).toEqual([]);
			expect(h.records).toEqual([]);
		} finally {
			await h.cleanup();
		}
	});

	it("watches background handles for stalls using the manager's stallSeconds deps option", async () => {
		const h = harness({ stallSeconds: 0.2 });
		try {
			const handle = h.manager.start("sleep 5", 10);
			await until(() => h.stalled.some((record) => record.id === handle.id), 3000);
			const report = h.stalled.find((record) => record.id === handle.id)!;
			expect(report.pid).toBe(handle.pid);
			expect(report.stall).toContain("Possible stall");
			await until(() => h.stalled.length === 2, 3000);
			expect(h.manager.poll(handle.id).status).toBe("running");
		} finally {
			await h.cleanup();
		}
	});
});
