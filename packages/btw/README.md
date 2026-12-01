# pi-btw

The session's **side thread**, as a host function a code-mode cell can call.

```python
r = await btw("does this approach hold up?")
```

```python
{
    "text":           "Mostly — but the retry hides the real failure …",
    "question":       "does this approach hold up?",
    "btw_model":      "deepseek:deepseek-flash",
    "thinking_level": "high",
    "stop_reason":    "stop",
    "usage":          {"input": 4210, "output": 190, "totalTokens": 4400, "cost": {}},
    "side_turns":     2,
}
```

The side thread uses the session's own model, in its own conversation. **Nothing it says enters your
transcript or the main conversation** — the answer reaches you only through this value. It keeps its
history: a second call continues the same thread, and `side_turns` tells you how many answered turns it
now holds.

It sees the main conversation as a **text** snapshot, refreshed on each call, and it cannot read files, run
tools or change anything. Ask it for judgement, not for actions.

`await btw(focus="…")` raises `ValueError`: the function takes one question and nothing else, and ignoring a
keyword would lose a request you believed you made. **A fault raises** — no usable model, a failed call,
an empty answer, an abort — so a broken side thread can never be mistaken for an answer. An empty
completion enters no turn either, so it cannot poison the next call.

## When it exists at all

`btw` is contributed to a session **only** when a model is usable: the session's active model, or the
configured one found in its registry. When it is not, the name is not in the kernel at all, and calling it is
a plain `NameError`. The same gate serves root sessions and spawned children — the side thread needs no
renderer, so a child can consult it too.

## Config

`~/.pi/agent/extension-configs/btw/btw.jsonc` — JSONC, optional, and a malformed value is a warning in the
session record rather than a failure:

```jsonc
{
  // "provider/model-id". Absent means the session's active model.
  "model": "deepseek/deepseek-flash",
  // "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max". Absent means the session's level.
  "thinkingLevel": "high",
  "guidance": { "promptGuidelines": ["…"] }
}
```

Read per call, so an edit lands on the next `btw()` rather than requiring a new session. A configured model
that is not available falls back to the session's model and says so in the session record.

## `/btw`

`/btw <question>` drives the same thread from the human side, and delivers the answer as a **custom session
entry** (type `btw`) — not a message, so it stays out of the model's context. It renders in the TUI transcript
and survives a restore; under `pi --mode rpc` a client receives it as an `entry_appended` event. Nothing here
calls `ctx.ui.custom`, so there is no factory that cannot run and no promise that never settles. Progress
streams through `ctx.ui.setStatus`. A print- or json-mode run (no `ctx.hasUI`) refuses with a notification.

## Provenance

Ported from **`@narumitw/pi-btw` v0.65.0** (<https://github.com/narumiruna/pi-extensions>, `packages/pi-btw`),
MIT, whose `LICENSE` travels here unchanged.

Carried verbatim: `src/side-thread.ts` (minus the one-shot `completeSideQuestion`), `src/conversation-context.ts`,
`src/main-context-snapshot.ts`, and `btw.ts`'s `createModelRegistryCompleteSimple` / `resolveBtwModel` /
`readBtwSessionId`. The `diff -r` base is the installed npm copy at
`~/.pi/agent/npm/node_modules/@narumitw/pi-btw` (0.65.0).

Not carried: the workspace. `floating-ui`, `fullscreen-ui`, `fullscreen-renderer`, `floating-frame`, `menu`,
`keybindings`, `transcript-pager`, `transcript-markdown`, `workspace-layout`, `bring-to-main`,
`import-main-updates`, `main-thread-updates`, `session-lifetime`, `main-tree-picker`, `settings`' write path
and the `@narumitw/pi-tui-kit` dependency. Its settings file (`pi-btw.json`) is replaced by the house
`extension-configs/btw/btw.jsonc`.

Two deliberate changes to the core: an empty completion is the error lane rather than upstream's
`"No response received."` sentinel (this port raises), and the session's active model is not
`getAvailable()`-checked before use (a virtual model routes from it, and refusing it would disable the side
thread where it is most useful).
