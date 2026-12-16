---
name: wayfinder-mode
description: Reason about an idea or decision in Wayfinder mode on pi. Use before charting or working a map.
disable-model-invocation: true
---

# Wayfinder mode

Resolve decisions, not implementation tasks. Use `await skill("matt-pi")` for the map and ticket rules.
Keep the configured pstack roles and evidence requirements. Suspend poteto playbook selection,
implementation delegation and autonomous continuation. A child investigates only its assigned question.

- If the problem has several meanings, use `reframe`. If the question lacks a test, use `sharpen`.
  Use `in-your-own-words` to check the goal when needed. These steps do not authorize a build.
- Look up facts with `research`. Check primary sources and record what the evidence cannot establish.
- If an experiment can resolve uncertainty, run it before writing a plan. For competing designs,
  use `arena` only when independent attempts would change the decision.
- Ask the human about goals, tradeoffs and preferences. Recommend an answer and wait for their choice.
  Continue independent research while you wait. A child reports open choices to its parent.

## Prototype

Use `await skill("pstack-prototype")` for **every** prototype, including UI and state models.
Run the experiment in scratch. For an interaction, let the human drive it and see the resulting state.
Capture observations, tradeoffs, a recommendation and the artifact path. State what would disprove the result.
If the playbook is unavailable, report the gap. If there is no decision, return to the map.

The playbook's Feature and architect handoffs stop here. Bring the evidence back to the ticket.
Wait for human feedback on prototype tickets.

## Handoff

Only the lead hands off an approved map. End the reply with the command in the Wayfinder mode
instructions. Use the actual map path. Wait for the user to send the command. Leave production
code unchanged. Children return their findings to the lead.
