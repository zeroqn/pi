# pi-matt-skills

[Matt Pocock's agent skills](https://github.com/mattpocock/skills) at **v1.3.2** (MIT), vendored verbatim
as a pi package. The stamp in `upstream.json` covers only `skills/`. The pi adapters and local additions live in `ours/`.

## What loads

| path | what it is |
| --- | --- |
| `skills/engineering/`, `skills/productivity/` | upstream's two categories, 27 skills and 81 files, **byte-identical** to the released tag |
| `ours/matt-pi/` | [Wayfinder on pi](ours/matt-pi/SKILL.md), the adapter pstack uses for new maps and decision tickets |
| `ours/scratch-cleanup/` | [`.scratch/` cleanup](ours/scratch-cleanup/SKILL.md), local-only disk-reclaim rules and a read-only `scripts/scratch-audit.sh` audit modeled on pstack's worktree cleanup; never touches `skills/` |
| `upstream.json` | the tag, the commit, and the tree hash the copy was made from |
| `tools/tree-hash.ts`, `tools/sync.ts` | one definition of "the tree", and the copy that re-stamps it |
| `test/no-drift.test.ts` | the committed tree against its stamp, plus upstream when a checkout is present |

Upstream also ships `misc/`, `in-progress/` and `deprecated/`. This package carries neither, so a sync
copies two categories rather than the whole tree.

Root `extensions/package.json` lists both `skills/` and `ours/` for this package. Two entries in the
same manifest exclude `packages/pstack/skills/tdd` and `packages/pstack/skills/teach`: both pstack and
this package ship a skill named `tdd` and one named `teach`, and pi keeps the first of a name collision
while warning about it. The exclusion gives these copies the bare names. pstack's two files stay on disk
and reachable as `pstack-tdd` and `pstack-teach`, which its own provider publishes.

## Setup

The package loads from the installed package: run `pi install git:github.com/zeroqn/pi` once, or
`pi update` after a push. Do **not** copy these skills into `~/.pi/agent/skills` as well: a user skill
outranks a package skill in pi, so the copies would shadow this package and a bump would reach nothing.

## Wayfinder with pstack

`/skill:wayfinder <idea or map>` enters [Wayfinder mode](../pstack/README.md#wayfinder-mode) when
pstack is on. The adapter tells the charting agent what to include in `## Notes` on each new map.
It does not edit existing maps. With pstack off, the upstream Wayfinder and prototype skills run unchanged.

## The two skills poteto mode turns off

`tdd` and `teach` are here, and pstack's entry hides all four names (`tdd`, `teach`, `pstack-tdd`,
`pstack-teach`) from the skills block while poteto mode is on. The flag filters the block, never the
lookup: `skill("tdd")` and `/skill:tdd` still answer while the mode is on, and the bare names come back
when it is off.

## Cleaning up `.scratch/`

Local-markdown trackers, Wayfinder maps (`map.md` + `issues/` + `acceptance.md`), and throwaway experiments
all land in the git-ignored `.scratch/`. Deleting them is unrecoverable from git, and a closed map is still
an input to `/skill:poteto-mode implement .scratch/<effort>/map.md`.

At close, pstack's `wayfinder-implement` runs this audit read-only and reports reclaimable space without deleting.
Run `/skill:scratch-cleanup` (or audit by hand with
`bash packages/matt-skills/ours/scratch-cleanup/scripts/scratch-audit.sh .`) to get size-sorted buckets.
Only loose, unreferenced entries older than the recency window land in `safe`; open-ticket maps and
claimed tickets land in `hold-open`, and resolved maps/specs land in `review-tracker` for human review.

## Bump

```
bash tools/sync.sh --dry-run --upstream /path/to/mattpocock-skills   # what the bump would change
bash tools/sync.sh --upstream /path/to/mattpocock-skills             # copy and re-stamp
bun run --cwd packages/matt-skills test                              # the stamp, the count, upstream
```

Then set `version` in `package.json` and `tag`/`commit` in `upstream.json` to the release. The sync fills
`version` from upstream's manifest, and leaves `tag` and `commit` for the operator, because a checkout
carries neither.
