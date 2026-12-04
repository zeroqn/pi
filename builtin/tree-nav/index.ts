/**
 * Pi's in-session tree navigation, as a command a client can invoke over RPC.
 *
 * What this exists for: `navigate_tree` is not on pi's RPC command list (`rpc-types.ts`), yet
 * `--mode rpc` binds it to the extension surface (`rpc-mode.ts:348-356`), and a command handler runs to
 * completion **before** the `prompt` response is written (`agent-session.ts:2196-2197`). So a client that
 * sends this command as a request with an id learns, from that response, when the leaf has moved and can
 * then re-read `get_state`/`get_messages`. No pi file changes, and no new RPC command.
 *
 *     /rpi-tree {"to":"<entryId>","summarize":false,"instructions":null}
 *
 * The leaf move is pi's own `ctx.navigateTree`, so it is the same operation as pi's `/tree`: the same
 * session file, the same branch-summary option, the same `session_before_tree` veto. This package adds
 * no traversal of its own and holds no list of entries — the client asks the host for the tree with
 * `get_tree`, and the host is the one that decides where the leaf goes.
 *
 * Failures are spoken, never thrown: `rpi` does not read `extension_error` RPC events, so a thrown error
 * would be invisible to the person who picked the row. `ctx.ui.notify` arrives at the client as a
 * transcript notice, which is where a refusal belongs.
 *
 * The command is registered at module load, not from a `session_start` handler: a command that is
 * missing makes the wire turn the prompt into a model message, so it must not depend on an event having
 * fired. Under pi's own TUI the handler answers with a pointer to `/tree` — the TUI has the real one.
 */
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";
import { TreeRequestError, parseTreeRequest } from "./src/request.ts";

/** The command name both sides spell: rpi sends it, and nothing else should. */
export const TREE_COMMAND = "rpi-tree";

export default function treeNavExtension(pi: ExtensionAPI) {
	pi.registerCommand(TREE_COMMAND, {
		description:
			'Move pi\'s session leaf to an entry, in place, for a client that draws the tree: /rpi-tree {"to":"<entryId>","summarize":false}',
		handler: async (args, ctx) => {
			if (ctx.mode !== "rpc") {
				ctx.ui.notify("this command is the RPC client's tree navigation; use /tree here", "warning");
				return;
			}

			let request;
			try {
				request = parseTreeRequest(args);
			} catch (error) {
				ctx.ui.notify(error instanceof TreeRequestError ? error.message : String(error), "error");
				return;
			}

			// pi's own guard, spoken before the call rather than after it: navigating while a run streams
			// would throw, and the throw would be the only thing the user saw.
			if (!ctx.isIdle()) {
				ctx.ui.notify("pi is still finishing a response; nothing moved", "error");
				return;
			}

			try {
				const result = await ctx.navigateTree(request.to, {
					summarize: request.summarize,
					customInstructions: request.instructions,
				});
				if (result.cancelled) {
					ctx.ui.notify("the tree navigation was cancelled", "warning");
				}
				// Silence when it worked: the client shows its own status row, and the transcript is
				// re-read from pi rather than announced.
			} catch (error) {
				ctx.ui.notify(
					`the tree navigation failed: ${error instanceof Error ? error.message : String(error)}`,
					"error",
				);
			}
		},
	});
}
