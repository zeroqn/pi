# pi-pstack

[pstack](https://github.com/cursor/plugins/tree/main/pstack) (v0.15.51, MIT) on pi and this
repository's code mode. The upstream skill tree ships **verbatim**; one adapter skill maps Cursor names
onto pi; one entry writes the section, the role picker and the mode.

The decisions behind every shape here are in `.scratch/pstack/` — a closed wayfinder map with fourteen
tickets — and the bar the port must meet is `.scratch/pstack/acceptance.md`.

## What loads

| path | what it is |
| --- | --- |
| `skills/` | upstream's 60 skills, 22 playbooks and their assets, **byte-identical** to `./pstack/plugins/pstack/skills` |
| `ours/deslop/` | `cursor-team-kit`'s `deslop` skill, so poteto mode's pre-commit step runs on pi |
| `ours/wayfinder-mode/` | instructions for decisions, experiments and the handoff to poteto mode |
| `ours/wayfinder-implement/` | the lead's workflow for implementing an approved map |
| `ours/pstack-pi/` | the adapter: tools, subagent form, roles, paths, and the features pi skips |
| `ours/pstack-poteto-agent/`, `ours/pstack-comment-sicko/` | pstack's two agent definitions, as skills, so a spawn can carry a body without a path |
| `index.ts` | the entry: the `pstack` section, `/pstack`, `--no-pstack`, the visibility flip, the loop guard |

Root `extensions/package.json` names both trees under `pi.skills` and the entry under `pi.extensions`. A
session gets `/skill:poteto-mode`, `await skill("<name>")` for any of the 60, and the section that lists
the nine roles.

Two of those 60 are excluded in that same manifest, `skills/tdd` and `skills/teach`: `pi-matt-skills`
ships a skill of each name, pi keeps the first of a collision and warns about it, and matt's copies own
the bare names here. These two files stay on disk, which is what `pstack-tdd` and `pstack-teach` read,
so nothing is lost: the aliases still answer, and poteto mode hides all four names from the block.

Wayfinder mode hides `poteto-mode` and Matt's `prototype` from the skills block. The skill bridge applies
pstack's visibility rules before it renders the skills block, even when it loads first.

## Setup

The port loads from the **installed package**, exactly as Magic Context does: run
`pi install git:github.com/zeroqn/pi` once, or `pi update` after a push. A host built without the package
has no pstack — and no Magic Context either.

## Use

```
/skill:poteto-mode <task>     enter poteto from Wayfinder; one message only if pstack is off
/pstack                       toggle pstack for this session (like /readonly)
/pstack wayfinder             discuss a decision without starting a build
/skill:wayfinder <idea>       chart a new map or work an existing one
/pstack on | off              say which, rather than toggling
/pstack roles                 pick a role's model — a dialog, so it needs a UI
/pstack roles <role>          what that role holds now
/pstack roles <role> <provider/id:level>
                              write it with no dialog; the form a script can use
/pstack loop on [max] | off   keep working until the count runs out
/pstack budget large|medium|small
/pstack show                  the config path and the roles as they stand
```

A session starts in poteto mode, so `/pstack` is a toggle off and back on rather than an arming step.
`/pstack off` writes a session entry, which a resume reads back; `--no-pstack` starts one launch out of
the mode.

The footer carries the mode, the way `/readonly` carries its lock: `🚀 poteto mode` in the accent colour while
poteto mode is on, `· poteto mode off` in the muted colour once `/pstack` turned it off, and nothing at
all for a session started with `--no-pstack` or resumed with the mode off. An armed loop publishes its
count under a key of its own (`pstack-loop`, `pstack: loop 2/3`), because the count and the mode change
independently: arming a loop leaves the mode's row in place, and Wayfinder, which pauses the loop, shows no
count. A client that labels its own footer badge from the mode's row can read `pstack` and leave the
count's row alone, which is what `rpi` does.

`/pstack roles` with no argument opens a `select` dialog. An RPC client must answer the
`extension_ui_request` (or the command waits forever, which is pi's contract for dialog methods); the
argument form and every other verb need no UI.

Roles live in `<agentDir>/extension-configs/pstack/pstack.jsonc` and reach the **next** session. Nine
roles, a pi model reference each (`provider/id:level`), five levels (`max`, `xhigh`, `high`, `medium`,
`low`) and the `inherit` alias. The budget is applied when `/pstack` writes, so a hand-edited budget is reported
rather than obeyed.

A write asks the session's registry which levels the model offers, and steps past a rung it hides. pi clamps
a hidden level to the nearest one it offers, and pi's clamp searches **upward** first: kimi k3.1 pro hides
`xhigh`, so a `budget medium` write of `xhigh` would arrive as `max` — a budget that raises effort. pstack
therefore writes the offered rung nearest the target, never one above the base; when a gap straddles the
target the higher rung stands, so kimi's `high` under a `medium` budget stays `high` rather than skipping
two rungs to `low`. The section names any seat whose stored level the model does not offer, because a hand
edit can still write one.

### `gh` PR flows

`pstack.jsonc` also accepts `ghFlows`: `"auto"` (the default), `"on"`, or `"off"`. It gates five
`poteto-mode` playbooks: `opening-a-pr`, `babysit`, `shipping`, `autopilot-full`, and `autopilot-stack`.

- `"auto"` probes `gh --version` on PATH and caches the result for 30 seconds. A session picks up an
  operator installing `gh` on the next turn after the cache expires.
- `"on"` enables those playbooks without probing `gh`. `"off"` skips them even when `gh` is installed.

The `<pstack>` section states each turn whether the `gh` PR flows are enabled or skipped and why, and
`ours/pstack-pi/SKILL.md` follows that line. Config edits, including `ghFlows`, reach the next session
because config is read once per session; the `gh` probe's own 30-second cache reaches the next turn.

## Wayfinder mode

Start with `/skill:wayfinder <idea or map>` or `/pstack wayfinder`. The footer shows `🔭 wayfinder mode`.
A successful `await skill("wayfinder")` also enters this mode when pstack is on. The cell receives the
instructions immediately. Pi updates the prompt section on the next request from the user.
`/pstack off` and `--no-pstack` prevent automatic entry.

The [workflow](ours/wayfinder-mode/SKILL.md) and [map adapter](../matt-skills/ours/matt-pi/SKILL.md)
keep human decisions separate from research. The workflow survives a resume. Children inherit the workflow,
not the loop. Wayfinder pauses an armed loop without spending its count. Use `/pstack loop off` to cancel it.

`await skill("pstack-prototype")` reads the upstream [Prototype playbook](skills/poteto-mode/playbooks/prototype.md).
In Wayfinder mode, `/skill:prototype` and `await skill("prototype")` use that playbook too.
Outside Wayfinder mode, `prototype` still names Matt's skill. These are instructions, not a write guard.

When planning ends, Wayfinder gives you a command with the actual map path. For example:

```text
/skill:poteto-mode implement .scratch/receipts/map.md
```

Quote the map path if it contains spaces. Send the command to return to poteto mode.
Pi expands the [map workflow](ours/wayfinder-implement/SKILL.md) in the same turn.
The lead runs Arena for acceptance checks and delegates implementation. Only competing approaches need
a second Arena. The lead requires independent verification and Interrogate before reporting completion.
At close it also runs matt-skills' read-only `.scratch` audit and reports reclaimable space; it deletes nothing.
To return to poteto without starting work, use `/pstack on`.

## Sync

```bash
bash tools/sync.sh --dry-run     # what a bump would change
bash tools/sync.sh               # copy skills/ from ../../../pstack/plugins/pstack and re-stamp
PSTACK_UPSTREAM=/path bash tools/sync.sh
```

`upstream.json` stamps the repo, the version, a **tree hash** and the file count — there is no commit to
name, because the upstream checkout is not a git repository. The sync refuses when `skills/` no longer
matches the stamp: that is a hand edit, and it is never overwritten silently. Nothing of ours lives
inside `skills/`, so a bump has no delta to re-apply.

## Tests

```bash
bun test        # this package only (bunfig root = ./test)
bun run typecheck
```

`test/no-drift.test.ts` asserts the committed tree against the stamp, and against the upstream checkout
when `$PSTACK_UPSTREAM` (or `../../../pstack/plugins/pstack`) exists — and **skips loudly** without it, so
an installed machine is not red. `test/unit.test.ts` covers the schema arithmetic, the section text, the
visibility flip, the command grammar and the loop counter.

`bun test` from this directory does **not** walk `skills/`: its `bunfig.toml` roots discovery at `test/`.
Upstream's own `statechart` test files live under `skills/statechart/scripts/test/` and are not ours to
run.

## Provenance

- Upstream: `github.com/cursor/plugins`, plugin `pstack`, version **0.15.51**, MIT (see `LICENSE`).
- `skills/` is a copy, never edited. Every difference we need lives in `ours/`, in `index.ts`, in
  `upstream.json` and in `tools/`.
- The adapter is ours, written in this repository's register, and is hidden from the skills block: the
  section names it instead, so it costs one line per turn rather than one entry.
