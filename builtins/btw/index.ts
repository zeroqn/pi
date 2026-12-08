/**
 * The entry: what pi loads, and what a session gets.
 *
 * This package registers **no pi tool**. It is a `pi-host-bridge` contributor — the shape `pi-advisor`,
 * `pi-ask-user-question` and `pi-web-access` established — whose offer is one host function a code-mode
 * cell can call: `await btw(question)`. The `/btw` command is registered from the factory, because it is a
 * human-facing command and the gate cannot help with that.
 *
 * Registration happens at **module load**, not from the factory: pi loads each extension entry through its
 * own jiti instance, so the factory may never run in the process that composes a session, while the
 * process-global slot host-bridge reads is written either way.
 *
 * Everything else is in `src/contribution.ts` (the gate and the prose) and `src/host.ts` (the turn both
 * lanes run). The side thread itself is upstream's, carried verbatim in `src/side-thread.ts`.
 */
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

import { registerBtwCommand } from "./src/command.ts";
import { btwRegistration } from "./src/contribution.ts";
import { forgetBtwThread } from "./src/host.ts";
import { threadKey } from "./src/host.ts";

export { BTW_OWNER, BTW_HOST_FN } from "./src/messages.ts";
export { btwRegistration } from "./src/contribution.ts";

export default function btw(pi: ExtensionAPI): void {
	registerBtwCommand(pi);

	pi.on("session_shutdown", async (_event: unknown, ctx: unknown) => {
		try {
			forgetBtwThread(threadKey(ctx));
		} catch {
			/* a session that cannot be keyed has no thread filed under a key */
		}
		return undefined;
	});
}
