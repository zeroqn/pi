# Skills in a cell

A code-mode session's tool surface is `python`, so pi renders no `<available_skills>` block of its own.
`skill-bridge` puts the equivalent block into the system prompt as a section and adds the call form
`await skills()` / `await skill(name)` to the kernel, so pi's own skills and a provider store's skills
reach the model through one shape.

## Sub-features

- `skills-block` renders the skills section of the system prompt when the host has structured sections, a
  kernel is mounted and the surface is code-mode, so pi's loaded skills and provider entries are
  advertised.
- `skills-list` answers `await skills()` with the provider tiers' catalogue only (`[{name, description,
  location, scope}]`, first-wins by name); pi's own loaded skills are excluded.
- `skill-read` answers `await skill(name)` with `{content, files}`: pi's loaded skills first, then
  providers; a provider-claimed name is read only through that provider's `read(name)`, and a file skill
  returns its body with frontmatter stripped and `files: []`.
- `skill-provider` lets a store supply its own names and read them through its own door over the
  process-global provider slot; `rsi` is compiled into the AOT host, enabled by default, and registers a
  provider on every session (its list is empty in a throwaway store with no learned skills).

## How to get to it (user POV)

- Install a skill (`--skill <file-or-dir>`, a package, or `~/.pi/agent/skills`) and ask pi to use it: the
  model sees the block and calls `skill(name)` in a cell.
- `/skill:<name>` typed in the client loads the same body into the conversation.

## Driving it with cell.py

Preconditions:

- `tools/doctor.py` exits 0 (with no host-newer WARN; rebuild if it warns).
- `fixtures/skill/SKILL.md` is the fixture skill; its body carries `MARKER fixture-skill-body`.

- **Advertise the skill.** Run
  `python3 .agents/skills/verify-pi-extensions/tools/cell.py --host-arg=--skill --host-arg=/workspace/pi/extensions/.agents/skills/verify-pi-extensions/fixtures/skill --cell-file .agents/skills/verify-pi-extensions/fixtures/skills.py --marker "MARKER skill content" --name skills`.
  The cell prints `MARKER skill content: MARKER fixture-skill-body`, so `skill(name)` read the body
  without the frontmatter.
- **Read the block from the session file.** The run copies the host's session files into `sessions/` (they
  may sit under a nested working-directory folder); a search for `verify-fixture` there finds the system
  message's `skills` section (rendered as `<skills>`), which names the skill and its absolute `location`.
  That is the block the model was sent, not an inference about one.
- **List the provider tier.** The same cell prints `MARKER skills listed: []`: `skills()` is the
  providers' catalogue, and pi's own skills are not in it. The AOT host already has the `rsi` provider
  registered by default; the list is empty because the throwaway agent dir's learned store has no
  entries. Add a learned skill to the store (or load another provider from disk) to see a name there.
- **Proof.** `cell-out.txt` plus the `skills` section in the session file are the two halves: the call
  form answered, and the prompt carried the block.

## Gotchas

- `skills()` and `skill(name)` are host functions: both must be awaited. `skill(name)` resolves to a
  dict with `content` and `files`; indexing it without `await` is a `TypeError` on a coroutine.
- `skills()` lists the **providers'** catalogue only. A human skill installed by `--skill`, a package or
  the agent dir appears in the prompt block and is readable by `skill(name)`, but not in that list. An
  empty list is the document's stated behaviour, not proof that nothing loaded.
- `skill(name)`'s content is the body with the frontmatter stripped; assert body text, not the header.
  A provider-claimed name is read only via `provider.read(name)`; if the provider cannot read it, the call
  throws instead of falling back to a file.
- `--skill` takes a **skill file or directory**; pass an absolute path, because the host runs in the
  run's throwaway working directory, not in yours.
- A throwaway working directory with no project skill resources is trusted; once `.pi/skills` or
  `.agents/skills` exists in the project, pi requires project trust, so a fixture skill travels with
  `--skill` instead.
- A provider's `list()` is asked per turn, so a skill written mid-session appears without `/reload`;
  reading a stale copy is the run's fault, not the bridge's.
