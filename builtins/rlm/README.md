# rlm — delegation and the agent-side seams for pi

The agent-shaped half of the code-mode runtime: **children** (delegation), the notices that tell the
model when one finishes, and the seams to RSI (the learned-skill store in this repo) and `web-access`.

It owns **no kernel**. The kernel, the `python` tool, the prelude's base half, the host functions,
the journal, the dump and the rotation all belong to
[`pi-code-mode`](../code-mode), which rlm reaches through a process-global registry — never an
import, because pi gives every extension entry its own module graph and a child session loads no
ambient extensions at all. The reasoning is in
[`docs/adr/0001-code-mode-registry-seam.md`](../../docs/adr/0001-code-mode-registry-seam.md).

## It requires code mode, and says so when it is missing

`packages/rlm/package.json` declares `peerDependencies: { "pi-code-mode": "*" }` and there is no
runtime dependency, because rlm never resolves code mode as code. Installed without it, or against a
code mode whose contract version is older than rlm needs, a session comes up **loudly and inertly**:
no `python` tool, one sentence in the system prompt, `rlm-preflight` recording which of *absent*,
*too old* and *wrong shape* it was, and everything else — children, skills, the seams — still
working. A throwing extension factory would be a process kill (a fact measured while building this:
pi exits 1 before any session exists), so nothing here throws to "refuse to load".

## What it contributes to the kernel

One `contribute()` call, at `session_start`, before the first cell:

- **The prelude's delegation half** (`src/prelude-rlm.ts`): `_Rlm`/`rlm`, `agent_message`,
  `find_models`, and the learned-skill seam's `skills`/`skill`.
- **The host functions they name**: `rlm_spawn`, `rlm_poll`, `rlm_list`, `rlm_remove`, `rlm_send`,
  `rlm_find_models`, `rlm_tree_cost`, `agent_message_send`, `skills_host`, `skill_host` — bound to
  this session's child manager, or to the child's own `ChildKernelContext` inside a child.
- **The snippet connector and the delegation guideline**, so the composed tool surface is
  byte-identical to what it was before the split (`.scratch/code-mode/acceptance-baseline.md`
  records the hashes).
- **Provenance**: which journals this session replays and which scratch to seed from — a fork's
  fragment plus its parent's prefix, a child's own journal only.
- **The host-call observer**: `bash_host` reports every command, and RSI's counted backstop owns the
  matching. The caller identity lives in this session's closure, not in a module-level ref — which
  is a bug the split *fixed*: the old code kept one global caller for the whole process, so a
  child's report could be attributed to whichever session bound last.
- **The tool bridge**: what other extensions publish on `pi-tool-bridge`'s process-global slot
  (`Symbol.for("pi-tool-bridge:owners")`) becomes one host function named `tool`, so a cell can call
  an owner's pi tools — `await tool("ctx_reduce", drop="3-5")`, `await tool()` to list the catalogue —
  while pi's active set stays `["python"]`. Adopted through `pi-tool-bridge`'s own adopter
  (`src/adopter.ts`) after the bind and before the first cell; the matching surface rule (a name a
  cell can reach is not an active pi tool) lives in the `pi-tool-bridge` entry, which is declared
  after every owner whose tools it strips, so an owner's `session_start` re-append cannot win. Not
  adopted in a child: a child's reachable set is its owners' policy, while a publication is answered
  by the owner's own session policy, so adopting there would widen the child's bound.

## What it keeps

- **Delegation**: `await rlm.spawn(prompt, name=, model=, thinking=)` creates an in-process child
  `AgentSession` and returns a handle **immediately** — an answer is never a return value, it
  arrives later as a message, and a handle is a snapshot of what the host returned: after a
  kernel rebuild, re-read a child's status with `rlm.poll`, and a cell that died at a host call
  can leave a child reachable only through `rlm.list`. **A spawn also writes one `rlm-spawn`
  entry** into the spawner's transcript, so a session restarted on a later day lists the children
  an earlier process spawned as `gone` — named, with the transcript to read, never resumeable
  (`stop` and `send` refuse and name the file). A child's own session has no manager, so its
  grandchildren's records stay in the root's transcript. Also `rlm.poll`, `rlm.list`, `rlm.remove`, `rlm.send`,
  `rlm.tree_cost`, `find_models` and `agent_message.send(text, receiver_role=)`. Children load no
  ambient extensions; a child's kernel is mounted through the registry by rlm's own factory, in the
  parent's process and module instance. Depth is capped at 2, live children at 8.
- **The child's model and thinking level**: `model=` is pi's own model reference — `provider/id`, its
  fuzzy matching, and a `:<level>` suffix — resolved through the shared `ModelRuntime`; a resolve error
  fails the spawn instead of building a child on another model. `thinking=` (one of `off`, `minimal`,
  `low`, `medium`, `high`, `xhigh`, `max`) wins over that suffix, and an unknown level is refused by
  name before the child exists, because pi would otherwise clamp it silently. Neither given leaves pi's
  per-model override and then the session default in charge.
- **A failed mount fails the spawn.** pi's default would create a child with the built-in tools and
  no kernel — a silently different agent than the parent asked for — so rlm reads its loader's
  errors after `reload()` and abandons the spawn instead.
- **Notices** for a finished child or background handle, held while the parent is mid-turn and
  withdrawn only if a cell read a *finished* child first (pi cannot retract a delivered message).
  `rlm.send()` to a finished child resumes it through the same path, so that turn notifies too.
- **The child seam**: a child gets whatever the bridge's owners provide for one — the extension
  factories their owner modules inject, and the session binding they need — through
  `pi-tool-bridge`'s generic `childFactories` / `bindChild` / `childStatus`. rlm asks the seam and
  names no owner, so adding an owner is a module in that package and nothing here.
- **The skills block**: pi renders no skills for a session whose active tools are `["python"]`, so
  rlm appends the block itself — the human tier from the event plus the learned store from the RSI
  seam.
- **The web hook is gone** (`.scratch/host-bridge` ticket 07): web-access registers with the host
  bridge itself, and `web-hook.ts`, `bind.ts` and the `rlm-web` session entries are deleted. What
  follows is what the wiring *was*: `RLM_WEB_MODULE` was resolved once at load, so nothing was promised that
  cannot be called, and instantiated per kernel — a child's fetches spill into the child's own
  scratch — then contributed as `web-access`'s host functions and sentences. rlm does not import
  web-access and never learns what the functions do. The module may also export a
  `WEB_SYSTEM_PROMPT`, which rlm appends to a session's prompt whenever that session's kernel got
  the web functions; that is how a **spawned child** (which loads no ambient extensions) gets the
  untrusted-content rule, deduped against the extension entry that appends the same text in a root
  session.

## Configuration: `rlm.json`

One file, one knob:

```json
{ "allowEnvironmentOverrides": true }
```

`RLM_CHILD_PROMPT=none` is the child prompt A/B control (`childPromptFor`). An environment variable
is inherited by whatever launched pi and appears in no transcript, so it is honored only when this
file says so: **off by default**, and an override that is off is announced at session start rather
than silently ignored — a variable that does nothing looks exactly like one that was never set. Read
from `<agent dir>/rlm.json`, i.e. `~/.pi/agent/rlm.json` (`PI_CODING_AGENT_DIR` wins, the override pi
itself honors), then `<cwd>/.pi/rlm.json`, so the project wins; the project file is read only for a
trusted project, because it can loosen this posture. `src/config.ts` owns the rule.

## Tests

```bash
cd /workspace/pi/extensions/packages/rlm
bun test        # 63 tests, 0 fail
```

`test/delegation`-adjacent suites are `children.test.ts` (spawning, caps, cost, provenance and the
child prompt's two shapes), `fork-source.test.ts` (which journals a fork replays),
`prelude-tail.test.ts` (the contributed prelude names routing to host functions, in a real kernel),
`rsi-seam.test.ts`, `skills-block.test.ts`, `owner-free.test.ts` (which pins that nothing under
`src/` names an owner), `config.test.ts` and `environment.test.ts` (the `rlm.json` gate, the second
driven through the entry) and `web-hook.test.ts` (both deleted with the hook).

## Run it

`packages/host-bridge/index.ts` is the composition root and has to be loaded after rlm (the
manifest's order): it is what composes a session — mount, contribute, record — and a contributor's
host functions land only through it.

```bash
cd /workspace/pi
MONTY_BIN=$(nix build --no-link --print-out-paths /workspace/pi/monty#monty-bin)/bin/monty \
pi -ne -e /workspace/pi/extensions/packages/code-mode/index.ts \
      -e /workspace/pi/extensions/packages/rlm/index.ts \
      -e /workspace/pi/extensions/packages/host-bridge/index.ts -nbt \
   --session-dir /tmp/rlm-sessions -p "your task"
```

### Verify delegation and background handles

```bash
cd /workspace/pi
D=/tmp/rlm-surface
rm -rf $D && mkdir -p $D/sessions

pi -ne -e /workspace/pi/extensions/packages/code-mode/index.ts \
      -e /workspace/pi/extensions/packages/rlm/index.ts \
      -e /workspace/pi/extensions/packages/host-bridge/index.ts -nbt --session-dir $D/sessions -p \
  "Use the python tool exactly once, with ONE CELL: h = await rlm.spawn('Reply with exactly CHILD-OK.', name='probe'); print('spawned', h['child_id'], h['status']); b = await bash('printf hello', background=True); await bash('sleep 6'); print('bg', (await b.poll())['status'], (await b.output())['text'])"

ls $D/sessions/                        # the child's session file sits beside the parent's
head -1 $D/sessions/<child>.jsonl      # its header carries parentSession
```

Expected: the handle is `running` with no answer in it; the child's transcript appears beside the
parent's with `parentSession` in its header; the background handle reaches `done` with output
`hello`, and its completion notice is dispatched and sent (`rlm-notice-trace` entries).

Observability: `rlm-child` (the notice), `rlm-notice-trace`, `rlm-web`, `rlm-rsi`, `rlm-tools`
and `rlm-preflight` record what happened. None of them carry LLM context.

## Known limitations

- **A child cannot outlive a one-shot run.** `pi -p` exits at `agent_end`, so a child spawned in the
  final turn is killed with the process. Children need a live session.
- **A poll or list withdraws the pending notice** for a child or background handle that has
  *finished*, by design: if the model has read the result, it will not also receive a completion
  message about it. Polling a **running** child is a status check, not a read.
- **`rlm-notice-trace` entries** are written for each notice; they exist because the delivery path
  is otherwise invisible when it works.
