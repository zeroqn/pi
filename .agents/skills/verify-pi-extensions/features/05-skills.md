# Skills in a cell

A code-mode session's tool surface is `python`, so pi renders no `<available_skills>` block of its own.
`skill-bridge` puts the equivalent block into the system prompt as a section and adds the call form
`await skills()` / `await skill(name)` to the kernel, so pi's own skills and a provider store's skills
reach the model through one shape.

## Sub-features

- `skills-block` renders the skills section of the system prompt, so pi's loaded skills are advertised.
- `skills-list` answers `await skills()` with the provider tiers' catalogue.
- `skill-read` answers `await skill(name)` with `{ content, files }` for a skill of either tier.
- `skill-provider` lets a store (rsi's learned tier) supply its own names, read through its own door.

## How to get to it (user POV)

- Install a skill (`--skill <dir>`, a package, or `~/.pi/agent/skills`) and ask pi to use it: the model
  sees the block and calls `skill(name)` in a cell.
- `/skill:<name>` typed in the client loads the same body into the conversation.

## Driving it with cell.py

Preconditions:

- `tools/doctor.py` exits 0.
- `fixtures/skill/SKILL.md` is the fixture skill; its body carries `MARKER fixture-skill-body`.

- **Advertise the skill.** Run
  `python3 .agents/skills/verify-pi-extensions/tools/cell.py --host-arg=--skill --host-arg=/workspace/pi/extensions/.agents/skills/verify-pi-extensions/fixtures/skill --cell-file .agents/skills/verify-pi-extensions/fixtures/skills.py --marker "MARKER skill content" --name skills`.
  The cell prints `MARKER skill content: MARKER fixture-skill-body`, so `skill(name)` read the body
  without the frontmatter.
- **Read the block from the session file.** The run copies the host's session into `sessions/`; a search
  for `verify-fixture` there finds the system message's `skills` section, which names the skill and its
  absolute `location`. That is the block the model was sent, not an inference about one.
- **List the provider tier.** The same cell prints `MARKER skills listed: []` while nothing supplies
  skills: `skills()` is the providers' catalogue, and pi's own skills are not in it. Install a provider
  (`rsi`) to see a name there.
- **Proof.** `cell-out.txt` plus the `skills` section in the session file are the two halves: the call
  form answered, and the prompt carried the block.

## Gotchas

- `skills()` and `skill(name)` are host functions: both must be awaited. `skill(name)` resolves to a
  dict with `content` and `files`; indexing it without `await` is a `TypeError` on a coroutine.
- `skills()` lists the **providers'** catalogue only. A human skill installed by `--skill`, a package or
  the agent dir appears in the prompt block and is readable by `skill(name)`, but not in that list. An
  empty list is the document's stated behaviour, not proof that nothing loaded.
- `skill(name)`'s content is the body with the frontmatter stripped; assert body text, not the header.
- `--skill` takes a directory; pass an absolute path, because the host runs in the run's throwaway
  working directory, not in yours.
- Project skills (`<cwd>/.pi/skills`, `.agents/skills`) are subject to pi's project trust; a throwaway
  working directory is not trusted, so a fixture skill travels with `--skill` instead.
- A provider's `list()` is asked per turn, so a skill written mid-session appears without `/reload`;
  reading a stale copy is the run's fault, not the bridge's.
