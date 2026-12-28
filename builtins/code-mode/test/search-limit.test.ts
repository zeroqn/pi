import { expect, it } from "bun:test";
import { hostDeclarers, makeHost } from "../src/host";
import { limitedSearch, SEARCH_SECONDS } from "../src/search-limit";

it("caps search commands but preserves shorter bounds and unrelated commands", () => {
	const declare = hostDeclarers().bash_host;
	expect(SEARCH_SECONDS).toBe(60);
	for (const command of ["grep needle src/a", "rg x src", "find src", "fd x src", "git log | grep x"]) {
		expect(declare([command, 600])?.timeout_s).toBe(60);
		expect(declare([command, null, true])?.timeout_s).toBe(60);
		expect(declare([command, 3])?.timeout_s).toBe(3);
	}
	expect(declare(["echo 'grep x src'", 600])?.timeout_s).toBe(600);
});

it("rejects partial shell output and gives search guidance", async () => {
	const host = makeHost({ root: process.cwd(), attachments: [], extra: {}, background: {} as never });
	await expect(host.bash_host("echo partial; sleep 5 | grep x", 0.1)).rejects.toMatchObject({
		name: "RuntimeError", message: expect.stringContaining("Narrow"),
	});
});

it("cancels a stalled index even if it ignores the signal", async () => {
	let received: AbortSignal | undefined;
	const search = limitedSearch(undefined, async signal => {
		received = signal;
		return new Promise<never>(() => {});
	}, 0.02);
	await expect(search()).rejects.toThrow("Do not retry");
	expect(received?.aborted).toBe(true);
});
