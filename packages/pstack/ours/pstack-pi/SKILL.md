---
name: pstack-pi
description: How pstack's skills, written for Cursor, map onto pi and this repository's code mode. Read before following any pstack skill.
disable-model-invocation: true
---

# pstack on pi

pstack's text is verbatim upstream. It names Cursor tools and Cursor paths. Read this page once, then
translate every name below as you meet it. A row you cannot find here is a row to skip and say so, not a
row to guess.

Deeper detail: `.scratch/pstack/` in this repository holds the map, the fourteen decisions and the
acceptance bar.

## Composition with local instructions

Use pstack for the workflow. Follow local instructions for scope, engineering constraints, and writing style.
A playbook does not expand the request or authorize external actions.
If a step conflicts with an explicit local constraint, adapt the step to preserve the constraint.
Apply `unslop` within the local writing rules.

## Tools

| Cursor | pi |
| --- | --- |
| `TodoWrite`, "open a todolist" | `await tool("todowrite", todos=[...])`. The payload replaces the whole list, so every call carries every item: `{content, status: "pending" \| "in_progress" \| "completed" \| "cancelled", priority?: "high" \| "medium" \| "low"}`. |
| `AskQuestion`, `AskUserQuestion` | `await ask_user_question(questions=[{question, header, options: [{label, description}], multiSelect?}])`. Root sessions with a UI only; elsewhere ask in plain text. |
| `Task` with `subagent_type: "poteto-agent"` | the spawn recipe below |
| `Task` with `subagent_type: "comment-sicko"` | the same recipe with `pstack-comment-sicko` and `readonly=True` |
| `Task` with `subagent_type: generalPurpose` | `rlm.spawn(brief, name=...)` with no definition, on the role the playbook names |
| reading a finished delegate's answer | `await rlm.wait([child_id])`; it refuses while the child is still running |
| resuming a delegate | `await rlm.send(text, child)`; a fresh child with the earlier report pasted in is the default |
| `Grep`, `Glob` | `await grep(...)`, `await find(...)`, or `bash` with `rg` |
| running a pstack skill by name | `await skill("<name>")` in a cell, or `/skill:<name>` typed by the human |
| `/deslop` from `cursor-team-kit` | this package ships it as the `deslop` skill: `await skill("deslop")` or `/skill:deslop` |

## The spawn recipe

pstack never inlines a definition; it passes a path. On pi the definition is a skill, so read it and
carry its body:

Spawn every independent child in one cell, then end the turn. Completion notices start the next
turn; `rlm.wait` refuses while a child is still running.

```python
d = (await skill("pstack-poteto-agent"))["content"]
brief = "Goal: <the goal>.\nScope: <files, pointers — never inlined context>\nReport: <what to return>"
h = await rlm.spawn(d + "\n\n" + brief, name="poteto-1", model=roles["bug-fix"])
print(h["child_id"], h["status"])          # running; the answer arrives as a message
# spawn any other independent children here, then end the turn
```

When the completion notices arrive, collect in a later cell:

```python
w = await rlm.wait([h["child_id"]])        # its last assistant text, into the kernel
# or, for one-off status while it is still running:
await rlm.poll(h["child_id"])
```

- **The model comes from the role the playbook names.** `bug-fix` spawns on `bug-fix`, an `arena
  runners` seat on that list, and `swarm workers` on the workers model. The definition's own Cursor slug
  never reaches a spawn.
- **`name=` is required** and is what the notices quote.
- **A delegate that must not write** gets `readonly=True`; its cell then cannot write, and the refusal
  comes from the kernel guard rather than from the brief's good manners. Without readonly-mode the spawn
  runs unguarded, so check `git status` after `comment-sicko` reports.

## Roles

The `pstack` system-prompt section lists every role with its model, its base level and the budget that
moved it. Read the role from there; do not invent a model. When a line says `unavailable, inherits the
session model`, omit `model=` for that role and say so in your reply.

For Arena's cross-judge, distinguish the model vendor from the provider that routes the request.
For example, a single provider can serve both GPT and Kimi models.

pstack's file takes five levels: `max`, `xhigh`, `high`, `medium`, `low`. Upstream's setup skill caps a
role at `xhigh`, so a `:max` role is a deliberate local extension, not a mistake to correct. pi gives
`max` its own provider effort, and a model may hide `xhigh` altogether, so name the level the model can
actually reach.

The operator's switch is `/pstack`: bare, it toggles poteto mode for the session. `/pstack roles` opens
the picker, `/pstack roles <role> <provider/id:level>` writes one role without a dialog, and
`/pstack show` prints the file. Every one of them writes
`~/.pi/agent/extension-configs/pstack/pstack.jsonc`, and the change reaches the next session, never the
running one.

## Paths

| Cursor | pi |
| --- | --- |
| `.cursor/skills/`, `~/.cursor/skills/` | the skills this session loaded; `await skill(name)` is the door, `skills()` lists the providers' own |
| `~/.cursor/rules/*.mdc`, `alwaysApply` | this section, plus `AGENTS.md` for a project's own rules |
| `~/.cursor/plugins/`, `.cursor-plugin/plugin.json` | the installed package: `extensions/packages/pstack/` in the checkout |
| `../<name>/SKILL.md` from `poteto-mode` | `await skill("<name>")`; the upstream file is readable with `bash` when you need its exact text |
| `~/.cursor/projects/<slug>/agent-transcripts/` | `await tool("session_search", query=...)` (searches `~/.pi/agent/sessions/` directly), or read `~/.pi/agent/sessions/<slug>/*.jsonl` with bash |
| `https://github.com/cursor/plugins/blob/main/pstack/<path>` | the local copy in the package; read it, do not fetch it |

## What is skipped, and how to say so

The features below have no host here. For each, put one line in your reply — `Skipped on pi: <step>. <reason>.`
— then go to the next step. Do not stop, do not ask, do not retry.

| Cursor | why it is skipped |
| --- | --- |
| Bugbot | its comments are ordinary review threads on the forge; with no `gh` there is nothing to poll. |
| Cursor Automations, `api2.cursor.sh`, routine wakes, `SendToUser` | no automations host. |
| Cursor cloud agents, `environment: "cloud"` | no cloud runner. `git worktree` is the nearest thing: create one, name its absolute path in the child's brief, and let the child `cd` there. |
| `/loop` | replaced by the mode's own loop: `/pstack loop on [max]`. |
| custom modes | `/pstack on` is the nearest thing: a session flag plus three routing lines. |
| `control-ui`, `control-cli` | they ship in `cursor-team-kit`, which is not ported. |
| `/bug`-style forge automation | no forge CLI. |
| transcript paths under `~/.cursor` | `session_search`, or the pi session files. |
| `beforeSubmitPrompt` and other Cursor hooks | pi's own events; nothing in a skill depends on them. |

**`gh` PR flows depend on `<pstack>`, not on the table.** The flows are **opening-a-pr**, **babysit**,
**shipping**, **autopilot-full**, and **autopilot-stack**.

- When the `<pstack>` section says `gh PR flows are enabled`, run them per their playbooks with `gh`. Do
  not print a skip line for them. If a `gh` command fails on authentication, report `gh auth login` to
  the operator rather than skipping silently. The other rows in the table still apply inside those
  playbooks: Cursor cloud agents become local `git worktree` children, `/loop` becomes
  `/pstack loop on [max]`, and `control-ui` and `control-cli` stay skipped.
- When `<pstack>` says `gh PR flows are skipped`, write `Skipped on pi: <step>. <the reason from <pstack>>.`
  for each one you would otherwise run, then go to the next step. Opening a PR by pushing and using the
  forge page is the human's step while they are skipped.

## Name collisions

**pstack's tdd and teach are published as `pstack-tdd` and `pstack-teach`**, and those are the names the
block advertises:

- **`skill("pstack-tdd")`** — pstack's TDD procedure
- **`skill("pstack-teach")** — pstack's way of teaching a body of work

The reason is precedence, not taste. pi ranks skill sources, so a user-local copy (rank 2) or a project
copy (rank 3) outranks a package (rank 4): any `tdd` or `teach` installed there wins the bare name, and
the alias keeps pstack's route fixed when that happens. No installed copy exists today, so a bare
`skill("tdd")` also answers pstack's own file. It is still not advertised, because both upstream files
carry `disable-model-invocation: true` and only the alias puts them in the block.

## Overlaps with what this repository already has

Use the mature route when a pstack skill names one of these:

| pstack | use instead |
| --- | --- |
| `recall` | `await tool("session_search", query=...)` — searches pi session transcripts (user/assistant text), plus a read mode for surrounding turns |
| `reflect`, `correct` | `rsi`'s learned store, and `/rsi review` for the approval step |
| `show-me-your-work` | `todowrite` plus the session journal |
| `setup-pstack` | `/pstack` — it writes the role config and is the only writer of it |

## The mode

When pstack is on, `/skill:wayfinder` or `await skill("wayfinder")` enters Wayfinder mode.
`/pstack wayfinder` selects it directly. Read `wayfinder-mode` and `matt-pi` instead of starting a
poteto playbook. Use `await skill("pstack-prototype")` for experiments and return to the decision.

From Wayfinder, `/skill:poteto-mode implement <map-path>` returns to poteto and starts implementation.
For an approved map, the lead follows `await skill("wayfinder-implement")` before selecting a playbook.
Children follow only their assigned briefs. Reading `wayfinder` would switch back to planning.

`/pstack on` restores poteto mode without starting work. `/pstack off` disables automatic mode selection.
The session remembers the choice on resume. While off, `/skill:poteto-mode` applies to one message
without automatic map routing.
