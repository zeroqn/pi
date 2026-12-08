/**
 * The entry registers at module load (so a composition root that never runs the factory still sees it) and
 * gives a session the command plus the shutdown forget.
 */
import { describe, expect, it } from "bun:test";

import btw, { btwRegistration } from "../index.ts";

describe("the entry", () => {
	it("publishes one registration, keyed and owned", () => {
		expect(btwRegistration.key).toBe("pi-btw");
		expect(btwRegistration.owner).toBe("btw");
		expect(typeof btwRegistration.session).toBe("function");
	});

	it("registers the command from the factory", () => {
		const names: string[] = [];
		const events: string[] = [];
		const pi = {
			registerCommand: (name: string) => names.push(name),
			registerEntryRenderer: () => undefined,
			on: (event: string) => events.push(event),
		} as never;
		btw(pi);
		expect(names).toEqual(["btw"]);
		expect(events).toEqual(["session_shutdown"]);
	});
});
