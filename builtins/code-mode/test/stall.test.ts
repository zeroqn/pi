import { expect, it } from "bun:test";
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describeGroup, sampleGroup, type GroupSample } from "../src/stall";

function statLine(pid: number, comm: string, state: string, pgrp: number, utime: number, stime: number): string {
	const rest = [
		state, "1", String(pgrp), String(pgrp), "0", "-1", "4194304", "0", "0", "0", "0",
		String(utime), String(stime), "0", "0", "20", "0", "1", "0", "100", "1000", "100",
		"0", "0", "0", "0", "0", "0", "0", "0", "0", "0", "0", "17", "0", "0", "0", "0", "0", "0",
	];
	return `${pid} (${comm}) ${rest.join(" ")}\n`;
}

function fixture(): string {
	const root = mkdtempSync(join(tmpdir(), "stall-proc-"));
	const add = (pid: number, comm: string, state: string, pgrp: number, utime: number, stime: number, wchan?: string) => {
		mkdirSync(join(root, String(pid)), { recursive: true });
		writeFileSync(join(root, String(pid), "stat"), statLine(pid, comm, state, pgrp, utime, stime));
		if (wchan !== undefined) writeFileSync(join(root, String(pid), "wchan"), `${wchan}\n`);
	};
	// Group 100: leader, a sleeping child, and a running member with no wait channel.
	add(100, "bash", "S", 100, 12, 3, "ep_poll");
	add(101, "sleep", "S", 100, 5, 2, "hrtimer_nanosleep");
	add(103, "worker", "R", 100, 7, 1, "0");
	// Another group must not leak into the sample.
	add(102, "other", "S", 200, 99, 99, "do_wait");
	mkdirSync(join(root, "sys"), { recursive: true });
	return root;
}

it("samples members of the pid's process group with CPU ticks, state and wchan", () => {
	const root = fixture();
	try {
		const sample = sampleGroup(100, root);
		expect(sample.supported).toBe(true);
		expect(sample.pgid).toBe(100);
		expect(sample.processes.map((p) => p.pid)).toEqual([100, 101, 103]);
		expect(sample.processes.map((p) => p.state)).toEqual(["S", "S", "R"]);
		expect(sample.processes.map((p) => p.wchan)).toEqual(["ep_poll", "hrtimer_nanosleep", null]);
		// 15 + 7 + 8; group 200's 198 must not be included.
		expect(sample.cpuTicks).toBe(30);
		expect(sample.processes.map((p) => p.cpuTicks)).toEqual([15, 7, 8]);

		// A member pid resolves to the same group rather than being treated as the group id.
		expect(sampleGroup(101, root).pgid).toBe(100);
		expect(sampleGroup(101, root).processes.length).toBe(3);

		const next = sampleGroup(100, root);
		writeFileSync(join(root, "101", "stat"), statLine(101, "sleep", "R", 100, 15, 2));
		writeFileSync(join(root, "101", "wchan"), "0\n");
		const fieldText = describeGroup(sample, sampleGroup(100, root));
		expect(fieldText).toContain("3 processes");
		expect(fieldText).toContain("S wchan=ep_poll");
		expect(fieldText).toContain("R wchan=-");
		expect(fieldText).not.toContain("other");
		expect(fieldText).toContain("CPU +0.10s");
		expect(fieldText).toContain("total 0.40s");
		expect(next.cpuTicks).toBe(30);
	} finally {
		rmSync(root, { recursive: true, force: true });
	}
});

it("falls back cleanly when procfs is unavailable", () => {
	const missing = join(tmpdir(), `stall-no-proc-${process.pid}-${Date.now()}`);
	const sample = sampleGroup(1234, missing);
	expect(sample).toEqual({ pgid: 1234, supported: false, cpuTicks: 0, processes: [] });
	expect(describeGroup(undefined, sample)).toContain("diagnostics unavailable");
	expect(describeGroup(undefined, sample)).toContain("no readable /proc");
});

it("describes counts, state, wchan and CPU delta", () => {
	const previous: GroupSample = {
		pgid: 42, supported: true, cpuTicks: 10,
		processes: [{ pid: 42, state: "S", wchan: "ep_poll", cpuTicks: 10 }],
	};
	const current: GroupSample = {
		pgid: 42, supported: true, cpuTicks: 35,
		processes: [
			{ pid: 42, state: "S", wchan: "ep_poll", cpuTicks: 20 },
			{ pid: 43, state: "R", wchan: null, cpuTicks: 15 },
		],
	};
	const text = describeGroup(previous, current);
	expect(text).toBe("Process group 42: 2 processes (S wchan=ep_poll, R wchan=-), CPU +0.25s (total 0.35s).");
	expect(describeGroup(undefined, current)).toBe("Process group 42: 2 processes (S wchan=ep_poll, R wchan=-), CPU 0.35s total.");

	const empty: GroupSample = { pgid: 42, supported: true, cpuTicks: 35, processes: [] };
	expect(describeGroup(previous, empty)).toContain("no live processes");
	expect(describeGroup(previous, empty)).toContain("CPU +0.25s");

	// A different group's previous sample is not a baseline for this one.
	const other: GroupSample = { ...previous, pgid: 7 };
	expect(describeGroup(other, current)).toContain("CPU 0.35s total");
	expect(describeGroup(other, current)).not.toContain("CPU +");
});

it("samples the real process on Linux and sees CPU advance", () => {
	const sample = sampleGroup(process.pid);
	if (!sample.supported) {
		expect(describeGroup(undefined, sample)).toContain("diagnostics unavailable");
		return;
	}
	expect(sample.processes.some((p) => p.pid === process.pid)).toBe(true);
	expect(sample.cpuTicks).toBeGreaterThan(0);

	const before = sampleGroup(process.pid);
	const until = performance.now() + 120;
	while (performance.now() < until) {
		// burn CPU on this process so its ticks are guaranteed to advance
	}
	const after = sampleGroup(process.pid);
	expect(after.cpuTicks).toBeGreaterThan(before.cpuTicks);
	const text = describeGroup(before, after);
	expect(text).toContain("Process group");
	expect(text).toContain("wchan=");
	expect(text).toContain("CPU +");
});

it("separates a detached child's group from its parent", async () => {
	if (process.platform !== "linux") return;
	const child = spawn("/bin/sh", ["-c", "sleep 5 & wait"], { detached: true, stdio: "ignore" });
	try {
		await new Promise((resolve) => setTimeout(resolve, 80));
		const sample = sampleGroup(child.pid!);
		expect(sample.supported).toBe(true);
		expect(sample.pgid).toBe(child.pid);
		expect(sample.processes.some((p) => p.pid === child.pid)).toBe(true);
		expect(sample.processes.some((p) => p.pid === process.pid)).toBe(false);
		for (const member of sample.processes) expect(member.state).toMatch(/^[A-Z]$/);
	} finally {
		try { process.kill(-child.pid!, "SIGKILL"); } catch { /* already gone */ }
		try { child.kill("SIGKILL"); } catch { /* already gone */ }
	}
});
