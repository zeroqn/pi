---
name: wayfinder-implement
description: Lead implementation of an approved Wayfinder map in poteto mode on pi.
disable-model-invocation: true
---

# Implement an approved map

Only the lead runs this workflow, once per map or independently deliverable milestone. Children
follow their assigned briefs. Answer map questions without starting a build.

Read `await skill("pstack-pi")` and `await skill("poteto-mode")` for the pi adapter and playbook rules.
Use this sequence before ordinary playbook selection. It overrides optional panels in the playbook.
If a required panel or cross-judge is missing, stop and report it.

1. **Establish the requirements.** Read the named map as a file, not through the Wayfinder skill.
   Read the linked resolved decisions, `spec.md` if present and `acceptance.md` beside the map or
   their linked equivalents. Without a separate spec, use the approved decisions. If approval or
   requirements are missing, unresolved or contradictory, stop and take the specific gap to the human.
   Put these steps on the todo list. Use `rlm.spawn` for the panels. Record participants, outputs
   and verdicts separately from the criteria.
2. **Run acceptance Arena before production edits.** Follow `await skill("arena")`, even for one
   obvious implementation. Give the configured `arena runners` the same requirements and separate output paths.
   Each builds executable checks covering every criterion, negative cases and what invalidates a pass.
   Score each candidate against the Arena rubric, compare with the independent cross-judge and record
   both verdicts before implementation. Combine the strongest checks and run the suite. Prove it catches
   wrong behavior with a negative control. Record the baseline and fix gaps before handing off.
3. **Delegate the build.** Follow the matching `poteto-mode` playbook under these requirements.
   For one viable approach, assign one implementer. If multiple viable approaches remain, run a
   separate implementation Arena against the same checks. Authors may not weaken criteria or checks.
4. **Verify independently.** Spawn a fresh non-author on `swarm workers` who can run the checks
   against the integrated result. Have them record the revision or complete diff, commands, outputs
   and missing evidence for each criterion in a separate file. Wait for the results before review.
   A blocked command or missing output is not a pass.
5. **Always run Interrogate**, even on green checks and an uncontested design. Follow
   `await skill("interrogate")` with the configured `interrogate reviewers`. Give each reviewer
   the spec, criteria, checks, complete diff including new files, and the verifier's evidence file.
   Ask them to expose missed requirements, false passes and invalid evidence. Require a command,
   output and the approved criterion or disqualifier it breaks. Reviewers report, never fix.
   Rerun each reported failure yourself. Record confirmed and dropped findings with reasons.
   Reject new requirements and hypothetical failures outside the approved scope.
6. **Close on the final change.** Delegate confirmed fixes. Strengthen checks that gave a false pass.
   After a fix, repeat independent verification of affected checks, then Interrogate on the final diff.
   Keep the new evidence with the panel reports. If a repair makes no progress, stop and report the
   blocker. Never claim completion with a missing panel, unverified criterion or unresolved failure.
7. **Report `.scratch` disk use, never clean up.** After step 6 closes the final change (and only
   once no further Interrogate repair is pending), run the read-only audit from matt-skills:
   `bash <dir of this SKILL.md>/../../../matt-skills/ours/scratch-cleanup/scripts/scratch-audit.sh <repo-root>`.
   If that script is absent (for example pstack installed without matt-skills), say so and skip it.
   Never delete `.scratch` paths and do not run `scratch-cleanup` steps here. Even on a green ship, the
   map, `issues/`, `acceptance.md`, and verifier or panel evidence stay on disk: the human decides cleanup,
   and a later milestone may still need the map. In the closing report include:
   - the map directory's path, `du -sh` size, and its audit row (bucket and reason), noting that maps
     land in `review-tracker` or `hold-open` and never in `safe`;
   - total `safe` size and the paths of `safe` rows for this repo from the audit's `BUCKET` column;
   - the command `/skill:scratch-cleanup` for the human to run when they want to reclaim space.
