#!/usr/bin/env bash
# Read-only .scratch prune audit. Classifies each direct child of .scratch/
# by size, newest file age, kind, open ticket count, and references from
# tracked files outside .scratch/. Emits a TSV table sorted by size with a
# suggested bucket. Never deletes anything; deletion stays a human-gated
# step in the scratch-cleanup skill.
#
# Usage: scratch-audit.sh [-d|--days <days>] [repo-path]
#   repo-path defaults to the current git repo's top level.
#   -d sets the recency window in days (default 7). Entries whose newest
#      file is younger than that land in hold-recent.
#
# Buckets:
#   hold-worktree   contains a .git entry; remove only via git worktree remove
#   review          symlink or odd entry; inspect by hand
#   hold-open       one or more issues/*.md tickets not resolved/wontfix/closed
#   hold-recent     newest file mtime is within --days (or is a loose file
#                   modified within --days)
#   review-tracker  holds map.md, spec.md, or closed issues/*.md tickets, even
#                   when every ticket is resolved; a map is still the input to
#                   `implement <map-path>` and links point into its issues/
#   review-refs     loose entry named by tracked files outside .scratch/
#   safe            loose non-tracker entry, unreferenced and older than --days
set -u

days=7
while [ $# -gt 0 ]; do
	case "$1" in
	-d|--days) [ $# -ge 2 ] || { echo "error: $1 needs a number" >&2; exit 2; }; days="$2"; shift 2 ;;
	-h|--help) sed -n '2,/^set -u/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
	-*) echo "error: unknown option: $1" >&2; exit 2 ;;
	*) break ;;
	esac
done
case "$days" in ''|*[!0-9]*) echo "error: --days must be a non-negative integer: $days" >&2; exit 2 ;; esac

repo="${1:-$(git rev-parse --show-toplevel 2>/dev/null)}"
[ -z "$repo" ] && { echo "not in a git repo; pass a repo path" >&2; exit 1; }
repo=$(cd "$repo" 2>/dev/null && pwd -P) || { echo "error: cannot enter $repo" >&2; exit 1; }
cd "$repo" || exit 1
git rev-parse --git-dir >/dev/null 2>&1 || { echo "error: not a git repo: $repo" >&2; exit 1; }
[ -d .scratch ] || { echo "no .scratch/ in $repo" >&2; exit 0; }

# GNU coreutils and BSD stat disagree on flags, as in worktree-audit.sh.
if stat -c %Y / >/dev/null 2>&1; then
	mtime_cmd() { stat -c %Y "$1" 2>/dev/null; }
	files_mtime_cmd() { find "$1" -type f -exec stat -c %Y {} + 2>/dev/null; }
else
	mtime_cmd() { stat -f %m "$1" 2>/dev/null; }
	files_mtime_cmd() { find "$1" -type f -exec stat -f %m {} + 2>/dev/null; }
fi

now=$(date +%s)
cutoff=$(( days * 86400 ))
total_kb=$(du -sk .scratch 2>/dev/null | awk '{print $1}')
printf '# repo: %s\n# .scratch size: %s KB\n# recency window: %s days\n' "$repo" "$total_kb" "$days"
printf "SIZE\tAGE_DAYS\tKIND\tOPEN_TICKETS\tREFS\tBUCKET\tENTRY\n"

find .scratch -mindepth 1 -maxdepth 1 -print | LC_ALL=C sort | while IFS= read -r entry; do
	name=${entry#./}
	name=${name#.scratch/}
	size_kb=$(du -sk "$entry" 2>/dev/null | awk '{print $1}')
	[ -z "$size_kb" ] && size_kb=0
	if [ "$size_kb" -ge 1048576 ]; then
		size_h=$(awk -v k="$size_kb" 'BEGIN{printf "%.1fG", k/1048576}')
	elif [ "$size_kb" -ge 1024 ]; then
		size_h=$(awk -v k="$size_kb" 'BEGIN{printf "%.1fM", k/1024}')
	else
		size_h="${size_kb}K"
	fi

	# Newest file mtime beats dir mtime: editing a deep log does not touch
	# the top directory's mtime. Fall back to the entry's own mtime.
	if [ -L "$entry" ] || [ ! -d "$entry" ]; then
		ts=$(mtime_cmd "$entry")
	else
		ts=$(files_mtime_cmd "$entry" | awk 'BEGIN{m=0} {if ($1+0>m) m=$1+0} END{print (m>0?int(m):0)}')
		[ "$ts" = "0" ] && ts=$(mtime_cmd "$entry")
	fi
	[ -z "$ts" ] && ts="$now"
	age=$(( (now - ts) / 86400 ))

	open_n=0
	total_n=0
	has_tracker=0
	is_wt=no
	if [ -L "$entry" ]; then
		kind=symlink
	elif [ -d "$entry/.git" ] || [ -f "$entry/.git" ]; then
		kind=worktree
		is_wt=yes
	elif [ -d "$entry" ]; then
		if [ -f "$entry/map.md" ]; then has_tracker=1; kind=map
		elif [ -f "$entry/spec.md" ]; then has_tracker=1; kind=tracker
		elif [ -d "$entry/issues" ] && ls "$entry"/issues/*.md >/dev/null 2>&1; then has_tracker=1; kind=tracker
		else kind=loose; fi
	else
		kind=file
	fi

	if [ "$is_wt" = no ] && [ "$kind" != symlink ]; then
		for t in "$entry"/issues/*.md; do
			[ -f "$t" ] || continue
			total_n=$(( total_n + 1 ))
			# First Status: line near the top (bold markers tolerated).
			st=$(grep -i -m1 -E '^[[:space:]]*\*{0,2}Status\*{0,2}:' "$t" 2>/dev/null \
				| sed -E 's/^[[:space:]]*\*{0,2}[Ss][Tt][Aa][Tt][Uu][Ss]\*{0,2}:[[:space:]]*\*{0,2}//' \
				| tr '[:upper:]' '[:lower:]')
			case "$st" in
				resolved*|wontfix*|closed*) ;;
				*) open_n=$(( open_n + 1 )) ;;
			esac
		done
	fi

	refs=$(git grep -l -F ".scratch/$name" 2>/dev/null | grep -c -v '^\.scratch/' || true)
	refs=${refs:-0}

	if [ "$kind" = worktree ]; then bucket=hold-worktree
	elif [ "$kind" = symlink ]; then bucket=review
	elif [ "$open_n" -gt 0 ]; then bucket=hold-open
	elif [ "$(( now - ts ))" -lt "$cutoff" ]; then bucket=hold-recent
	elif [ "$has_tracker" -eq 1 ]; then bucket=review-tracker
	elif [ "$refs" -gt 0 ]; then bucket=review-refs
	else bucket=safe; fi

	tick_s="-"
	[ "$total_n" -gt 0 ] && tick_s="$open_n/$total_n"
	printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\n" "$size_h" "$age" "$kind" "$tick_s" "$refs" "$bucket" "$entry"
done | sort -t$'\t' -k1,1 -rh
