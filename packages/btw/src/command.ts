/**
 * command — the thin `/btw`, and the entry renderer that shows its answer.
 *
 * Upstream's command opened a floating or fullscreen workspace and drove a pager component; this port
 * keeps the part a session needs and drops the workspace. The answer is delivered as a **custom session
 * entry** (`pi.appendEntry`), not as a message:
 *
 *  - it does not enter the model's context, which is the whole point of a side question;
 *  - it survives in the transcript and re-renders on restore (`registerEntryRenderer`);
 *  - and it is the one delivery route that works in **both** modes. Under `pi --mode rpc` a client
 *    receives it as an `entry_appended` event; nothing here calls `ctx.ui.custom`, so there is no factory
 *    that cannot run and no promise that never settles.
 *
 * `ctx.hasUI` guards print/json runs, which have no transcript to render an entry into. `setStatus` streams
 * progress in tui and rpc alike.
 */
import type { ExtensionAPI, ExtensionCommandContext } from "@earendil-works/pi-coding-agent";
import { Box, Text } from "@earendil-works/pi-tui";

import { loadConfig } from "./config.ts";
import { runBtwTurn } from "./host.ts";
import {
	BTW_COMMAND_NAME,
	BTW_ENTRY_TYPE,
	MSG_ASKING,
	MSG_REQUIRES_UI,
	MSG_USAGE,
} from "./messages.ts";

/** What `/btw` files in the session: enough to render, and nothing the model can read as context. */
export interface BtwEntryData {
	question: string;
	answer: string;
	btw_model: string;
	thinking_level: string;
	stop_reason: string;
}

export function registerBtwCommand(pi: ExtensionAPI): void {
	pi.registerEntryRenderer(BTW_ENTRY_TYPE, (entry, { expanded }, theme) => {
		const data = entry.data as BtwEntryData | undefined;
		const box = new Box(1, 1, (text: string) => theme.bg("customMessageBg", text));
		const model = data ? `${data.btw_model} · ${data.thinking_level}` : "";
		box.addChild(new Text(`${theme.fg("accent", "/btw")} ${theme.fg("muted", data?.question ?? "")}`));
		box.addChild(new Text(data?.answer ?? ""));
		if (model) box.addChild(new Text(theme.fg("dim", expanded ? `${model} · ${data?.stop_reason ?? ""}` : model)));
		return box;
	});

	pi.registerCommand(BTW_COMMAND_NAME, {
		description: "Ask a side question without adding it to the main conversation",
		handler: (args: string, ctx: ExtensionCommandContext) => handleBtw(pi, args, ctx),
	});
}

async function handleBtw(pi: ExtensionAPI, args: string, ctx: ExtensionCommandContext): Promise<void> {
	if (!ctx.hasUI) {
		ctx.ui.notify(MSG_REQUIRES_UI, "error");
		return;
	}
	const question = args.trim();
	if (question.length === 0) {
		ctx.ui.notify(MSG_USAGE, "warning");
		return;
	}

	const { config, warnings } = loadConfig();
	for (const warning of warnings) ctx.ui.notify(warning, "warning");

	ctx.ui.setStatus(BTW_COMMAND_NAME, MSG_ASKING);
	try {
		const value = await runBtwTurn({
			ctx,
			question,
			config,
			progress: (text) => ctx.ui.setStatus(BTW_COMMAND_NAME, text),
		});
		const data: BtwEntryData = {
			question,
			answer: value.text,
			btw_model: value.btw_model,
			thinking_level: value.thinking_level,
			stop_reason: value.stop_reason,
		};
		pi.appendEntry(BTW_ENTRY_TYPE, data);
	} catch (error) {
		ctx.ui.notify(error instanceof Error ? error.message : String(error), "error");
	} finally {
		ctx.ui.setStatus(BTW_COMMAND_NAME, undefined);
	}
}
