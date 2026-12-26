---
name: scratch-cleanup
description: Audit and reclaim disk space from a repo's local .scratch/ directory using pstack-style safety gates. Read-only audit first; never delete maps, open tickets, or recent scratch without confirmation.
disable-model-invocation: true
---

# `.scratch/` cleanup

Reclaim disk space without losing local tracker state or active evidence.
`.scratch/` is git-ignored and untracked, so `rm` on it cannot be undone from git.

Run the bundled `scripts/scratch-audit.sh` from this skill's folder (resolve its path from this
file's location, not from the current working directory). The script never deletes anything.

## Rules of the local tracker that make some `.scratch/` dirs special

Under `setup-matt-pocock-skills` (`issue-tracker-local.md`) and `matt-pi`:

- `issues/*.md` with a `Status:` line are **tickets**. Any status other than `resolved`, `wontfix`,
  or `closed` (including missing or `claimed` or triage labels such as `needs-triage`) is **open**.
- `map.md` is a **Wayfinder map**, and `acceptance.md` beside it holds its acceptance checks.
- A map stays live input to `/skill:poteto-mode implement .scratch/<effort>/map.md` even after every
  ticket is `resolved` or the map's status reads closed. `Decisions so far` in `map.md` also links
  into `issues/NN-<slug>.md`. Therefore a resolved map is `review-tracker`, never `safe`.
- `spec.md` and `issues/` are issue-tracker files. They are never loose throwaway scratch.

## Steps

1. **Snapshot and audit.** Record `df -h`, then run
   `bash <this-skill-dir>/scripts/scratch-audit.sh [-d <days>] [repo-path]` (`repo-path` defaults to
   the git top level; default window is 7 days). It classifies every direct child of `.scratch/`
   into buckets sorted by size. Read the buckets as advice, not permission.

2. **Cross-check against live work.** Before trusting any `safe` or `review-tracker` row:
   - List pinned or active sessions and check whether any runs an approved
     `implement .scratch/<effort>/map.md` or works a `Status: claimed` ticket.
   - Cross-check the frontier in `issues/` (`Status: open` or `claimed` rows) against the audit's
     `OPEN_TICKETS` column when you doubt a parse.
   - A `hold-recent` row is in use or too new to judge by age alone; do not delete it unless the user
     names it explicitly.
   - A `hold-worktree` row contains `.git`. Remove it only with `git worktree remove --force <path>`
     after confirming it holds no uncommitted work, never with `rm -rf`.
   - A `review-refs` row is named in tracked files outside `.scratch/`. Usually those are provenance
     comments, which do not block deletion; run `rg -n -F ".scratch/<name>"` and confirm no code,
     script, or test actually reads the path from disk before deleting it.
   - For a `review-tracker` row, show the map destination and `issues/` status summary, and ask the
     human whether the effort's work has landed or is still planned. If a `spec.md` or map decision
     matters beyond this machine, suggest committing or moving it to a tracked location first.

3. **Pause on irreversible loss.** Deletion of untracked files has no git recovery. Show the human
   the exact list of paths and sizes you propose to remove and get confirmation for everything
   outside `safe`. For `safe` rows, name them explicitly too; a size target never justifies touching
   a `hold-*` or `review-*` row on your own. Never delete the `.scratch/` directory itself.

4. **Delete only the confirmed set, one explicit path at a time.** Use
   `rm -rf -- "<repo>/.scratch/<confirmed-name>"` with literal paths from your confirmed list,
   never globs like `.scratch/*` and never `rm -rf .scratch`. Use `git worktree remove` for confirmed
   worktrees. Remove a confirmed symlink with `rm -- "<path>"` (no `-r`), never following it.

5. **Verify and report.** Re-check `df -h` and re-run `scratch-audit.sh` to prove only the confirmed
   rows are gone. Report: `df -h` before and after with space reclaimed, each path deleted, and a
   one-line reason for each row held back (open tickets, map still in use, recent activity, live file
   reader, worktree, or left for user decision).
