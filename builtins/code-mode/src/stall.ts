/**
 * Best-effort process-group diagnostics for a quiet background shell.
 *
 * The watch reports "no output" for a shell; whether that shell is burning CPU, parked in a
 * syscall, or already gone is the difference between "stop it" and "wait". Linux `/proc` answers
 * it without spawning anything (`ps` from the host could itself be slow or unavailable): scan
 * `/proc/<pid>/stat` for members of the leader's group, sum their user+system CPU ticks, and read
 * each member's state and wait channel. On a platform without readable procfs every read is
 * dropped and the sample says `supported: false`, so the reporter still gets an honest sentence
 * rather than an exception.
 */
import { readdirSync, readFileSync } from "node:fs";

export interface ProcessSample {
	pid: number;
	/** One-letter Linux state (R running, S sleeping, D uninterruptible, Z zombie, ...). */
	state: string;
	/** `/proc/<pid>/wchan`, or null when running / unavailable / not permitted. */
	wchan: string | null;
	/** User + system CPU ticks from `/proc/<pid>/stat`. */
	cpuTicks: number;
}

export interface GroupSample {
	/** Process-group id sampled. For a detached shell this equals its pid; otherwise the pid's group. */
	pgid: number;
	/** False on platforms or paths where `/proc` cannot be listed. */
	supported: boolean;
	/** Sum of `cpuTicks` across the processes in the group. */
	cpuTicks: number;
	processes: ProcessSample[];
}

/** Linux `USER_HZ`; `/proc/<pid>/stat` reports utime/stime in these ticks (100 on supported Linux). */
const USER_HZ = 100;

function parseStat(pid: number, text: string): { pid: number; state: string; pgrp: number; cpuTicks: number } | null {
	// `comm` is parenthesised and may itself contain spaces or parentheses; the final ')' closes it.
	const open = text.indexOf("(");
	const close = text.lastIndexOf(")");
	if (open < 0 || close < open) return null;
	const fields = text.slice(close + 1).trim().split(/\s+/);
	// After comm: 0 state, 1 ppid, 2 pgrp, ..., 11 utime, 12 stime.
	if (fields.length < 13) return null;
	const state = fields[0];
	const pgrp = Number(fields[2]);
	const utime = Number(fields[11]);
	const stime = Number(fields[12]);
	if (!state || !Number.isFinite(pgrp) || !Number.isFinite(utime) || !Number.isFinite(stime)) return null;
	return { pid, state, pgrp, cpuTicks: utime + stime };
}

function readStat(procRoot: string, pid: number) {
	try {
		return parseStat(pid, readFileSync(`${procRoot}/${pid}/stat`, "utf8"));
	} catch {
		// A process that exited between readdir and this read, or an unreadable entry, is simply absent.
		return null;
	}
}

function readWchan(procRoot: string, pid: number): string | null {
	try {
		const value = readFileSync(`${procRoot}/${pid}/wchan`, "utf8").trim();
		// `0` means the task is running / has no wait channel; `-` is not a name.
		return value && value !== "0" && value !== "-" ? value : null;
	} catch {
		return null;
	}
}

/**
 * Sample the process group containing `pid`. Best effort: never throws and returns `supported: false`
 * when `procRoot` cannot be read (non-Linux hosts, or a restricted container).
 */
export function sampleGroup(pid: number, procRoot = "/proc"): GroupSample {
	const unavailable: GroupSample = { pgid: pid, supported: false, cpuTicks: 0, processes: [] };
	if (!Number.isInteger(pid) || pid <= 0) return unavailable;
	let entries: string[];
	try {
		entries = readdirSync(procRoot);
	} catch {
		return unavailable;
	}

	// A detached shell leads its group, so its pgrp is its pid. Resolve the group from the target
	// when it exists, and keep the pid as the fallback if the leader already exited and left children.
	const target = readStat(procRoot, pid);
	const pgid = target && target.pgrp > 0 ? target.pgrp : pid;

	const processes: ProcessSample[] = [];
	let cpuTicks = 0;
	for (const entry of entries) {
		if (!/^\d+$/.test(entry)) continue;
		const memberPid = Number(entry);
		const stat = readStat(procRoot, memberPid);
		if (!stat || stat.pgrp !== pgid) continue;
		processes.push({
			pid: memberPid,
			state: stat.state,
			wchan: readWchan(procRoot, memberPid),
			cpuTicks: stat.cpuTicks,
		});
		cpuTicks += stat.cpuTicks;
	}
	processes.sort((a, b) => a.pid - b.pid);
	return { pgid, supported: true, cpuTicks, processes };
}

function seconds(ticks: number): string {
	return `${(Math.abs(ticks) / USER_HZ).toFixed(2)}s`;
}

function cpuDetail(previous: GroupSample | undefined, current: GroupSample): string {
	const total = `${(Math.max(0, current.cpuTicks) / USER_HZ).toFixed(2)}s`;
	if (previous?.supported && previous.pgid === current.pgid) {
		const delta = current.cpuTicks - previous.cpuTicks;
		const sign = delta >= 0 ? "+" : "-";
		return `CPU ${sign}${seconds(delta)} (total ${total})`;
	}
	return `CPU ${total} total`;
}

/** One line for the stall notice: process count, each state/wchan, and CPU used since `previous`. */
export function describeGroup(previous: GroupSample | undefined, current: GroupSample): string {
	if (!current.supported) {
		return `Process group ${current.pgid}: diagnostics unavailable (no readable /proc on this platform).`;
	}
	const cpu = cpuDetail(previous, current);
	if (current.processes.length === 0) {
		return `Process group ${current.pgid}: no live processes, ${cpu}.`;
	}
	const members = current.processes.map((process) => `${process.state} wchan=${process.wchan ?? "-"}`).join(", ");
	const noun = current.processes.length === 1 ? "process" : "processes";
	return `Process group ${current.pgid}: ${current.processes.length} ${noun} (${members}), ${cpu}.`;
}
