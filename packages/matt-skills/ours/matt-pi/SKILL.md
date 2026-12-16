---
name: matt-pi
description: Apply Wayfinder's tracker and human decision rules with pstack on pi.
disable-model-invocation: true
---

# Wayfinder on pi

Follow `await skill("wayfinder")` for charting or working a map. Use `await skill(name)` for a Skill
call. Use `pstack-pi` for the pi tools and role assignments. In Wayfinder mode, these rules override
conflicting upstream instructions. For an idea small enough for one conversation, skip the map.

## Chart a new map

Use `grilling` and `domain-modeling` to settle the destination and scope with the human.
Follow the project's tracker. For local Markdown, use `.scratch/<effort>/map.md` and `issues/NN-<slug>.md`
beside it. Keep the upstream map headings. Include this line under `## Notes` on every new map:

> On pi, use Wayfinder mode with `matt-pi` and `wayfinder-mode`. Prototype only with `pstack-prototype`. After approval, use `poteto-mode` to build and verify against `acceptance.md`.

Keep the effort's own notes. Record the observable acceptance checks and what invalidates each pass
in `acceptance.md` beside the map, or link the equivalent checks on the tracker. Separate planned
checks from measured results. Stop after charting and launching independent research.

## Work a ticket

Claim one unblocked ticket before work. For local Markdown, check `Blocked by:`, set `Status: claimed`
and `Claimed by:`, then record the answer under `## Answer` and set `Status: resolved` only when done.

- `research`: delegate independent questions with `research` when available. Cite primary evidence.
- `grilling`: use `grilling` with `domain-modeling`. Wait for the human's answer.
- `prototype`: replace the upstream `prototype` call with `await skill("pstack-prototype")`.
  Link the experiment and record the human's verdict. Follow `wayfinder-mode` for the stopping rule.
- `task`: do only the prerequisite that unlocks a decision.

Link each resolved answer from `Decisions so far`. Keep unresolved choices open. Stop after one
non-research ticket per session. Only the lead hands off the map. Follow the Wayfinder mode
instructions for the final command and wait. Children return their findings to the lead.
Closing the map does not start implementation.
