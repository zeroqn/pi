#!/usr/bin/env bash
# Maintain live-compact local patches as exported snapshots in patches/live-compact/.
# The patches stay applied in packages/live-compact/.
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$HERE/.." && pwd)
PDIR="$HERE/live-compact"
UPSTREAM_FILE="$PDIR/UPSTREAM"

if ! git -C "$ROOT" config user.name >/dev/null 2>&1; then
  export GIT_AUTHOR_NAME="${GIT_AUTHOR_NAME:-live-compact-sync}"
  export GIT_COMMITTER_NAME="${GIT_COMMITTER_NAME:-$GIT_AUTHOR_NAME}"
fi
if ! git -C "$ROOT" config user.email >/dev/null 2>&1; then
  export GIT_AUTHOR_EMAIL="${GIT_AUTHOR_EMAIL:-live-compact-sync@localhost}"
  export GIT_COMMITTER_EMAIL="${GIT_COMMITTER_EMAIL:-$GIT_AUTHOR_EMAIL}"
fi

patch_list() {
  local p
  for p in "$PDIR"/0*.patch; do
    [ -e "$p" ] && printf '%s\n' "$p"
  done
}

read_upstream_tag() {
  if [ -f "$UPSTREAM_FILE" ]; then
    ( . "$UPSTREAM_FILE"; printf '%s' "${UPSTREAM_TAG:-}" )
  fi
}

pkg_version() {
  python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$1/package.json"
}

cmd_check() {
  local tmp p baseline_ver expected
  mapfile -t patches < <(patch_list)
  [ "${#patches[@]}" -gt 0 ] || { echo "no patches in $PDIR" >&2; return 1; }
  expected=$(pkg_version "$ROOT/packages/live-compact")
  tmp=$(mktemp -d)
  mkdir -p "$tmp/root/packages"
  cp -a "$ROOT/packages/live-compact" "$tmp/root/packages/live-compact"
  local rev_p
  mapfile -t rev_p < <(printf '%s\n' "${patches[@]}" | tac)
  for p in "${rev_p[@]}"; do git -C "$tmp/root" apply -R "$p"; done
  baseline_ver=$(pkg_version "$tmp/root/packages/live-compact")
  if [ "$baseline_ver" != "$expected" ]; then
    echo "snapshots unapply to v$baseline_ver, but package is v$expected" >&2
    rm -rf "$tmp"
    return 1
  fi
  for p in "${patches[@]}"; do
    git -C "$tmp/root" apply --check "$p"
    git -C "$tmp/root" apply "$p"
  done
  local ok=1
  diff -r -q "$ROOT/packages/live-compact" "$tmp/root/packages/live-compact" >/dev/null || ok=0
  rm -rf "$tmp"
  [ "$ok" -eq 1 ] || { echo "snapshots do not reproduce $ROOT/packages/live-compact" >&2; return 1; }
  local utag
  utag=$(read_upstream_tag)
  echo "OK: ${#patches[@]} snapshots round-trip packages/live-compact (v$baseline_ver${utag:+, upstream $utag})"
}

make_base_commit() {
  local src="$1" parent="$2" msg="$3" tmp="$4" tree rel mode sha
  export GIT_INDEX_FILE="$tmp/index"
  git -C "$ROOT" read-tree HEAD
  git -C "$ROOT" rm -r -q --cached packages/live-compact
  while IFS= read -r -d '' rel; do
    rel=${rel#./}
    mode=100644
    [ -x "$src/$rel" ] && mode=100755
    sha=$(git -C "$ROOT" hash-object -w "$src/$rel")
    git -C "$ROOT" update-index --add --cacheinfo "$mode,$sha,packages/live-compact/$rel"
  done < <(cd "$src" && find . -type f -print0)
  tree=$(git -C "$ROOT" write-tree)
  unset GIT_INDEX_FILE
  git -C "$ROOT" commit-tree "$tree" -p "$parent" -m "$msg"
}

adopt() {
  local wt="$1" base="$2" tag="$3" commit="${4:-}"
  local tmp newp backup count ok
  tmp=$(mktemp -d)
  newp="$tmp/newpatches"
  mkdir -p "$newp"
  git -C "$wt" format-patch -q --no-signature --filename-max-length=100 "$base..HEAD" -o "$newp"
  count=$(find "$newp" -name '0*.patch' | wc -l)
  if [ "$count" -eq 0 ]; then
    echo "no patches generated" >&2
    rm -rf "$tmp"
    return 1
  fi

  backup="$tmp/backup"
  mkdir -p "$backup"
  cp -a "$ROOT/packages/live-compact" "$backup/pkg"
  cp -a "$PDIR" "$backup/patches"

  rm -rf "$ROOT/packages/live-compact"
  cp -a "$wt/packages/live-compact" "$ROOT/packages/live-compact"

  rm -f "$PDIR"/0*.patch
  cp "$newp"/0*.patch "$PDIR/"
  {
    printf 'UPSTREAM_TAG=%s\n' "$tag"
    [ -n "$commit" ] && printf 'UPSTREAM_COMMIT=%s\n' "$commit"
  } > "$UPSTREAM_FILE"

  if cmd_check; then
    ok=1
  else
    ok=0
  fi
  if [ "$ok" -eq 1 ]; then
    rm -rf "$tmp"
    echo "Updated packages/live-compact and exported $count snapshots for $tag."
  else
    echo "snapshot check failed after adopt; restoring backup" >&2
    rm -rf "$ROOT/packages/live-compact"
    cp -a "$backup/pkg" "$ROOT/packages/live-compact"
    rm -rf "$PDIR"
    cp -a "$backup/patches" "$PDIR"
    rm -rf "$tmp"
    return 1
  fi
}

cmd_rebase() {
  local newdir="$1" tag="$2" commit="${3:-}"
  [ -f "$newdir/package.json" ] || { echo "not a pristine package dir: $newdir" >&2; return 1; }
  cmd_check

  local tmp oldroot p b_old b_new old_tag br wt
  tmp=$(mktemp -d)
  oldroot="$tmp/old"
  mkdir -p "$oldroot/packages"
  cp -a "$ROOT/packages/live-compact" "$oldroot/packages/live-compact"
  local rev_p
  mapfile -t rev_p < <(patch_list | tac)
  for p in "${rev_p[@]}"; do git -C "$oldroot" apply -R "$p"; done

  old_tag=$(read_upstream_tag)
  b_old=$(make_base_commit "$oldroot/packages/live-compact" HEAD "temp: upstream $old_tag baseline" "$tmp")
  b_new=$(make_base_commit "$newdir" "$b_old" "temp: upstream $tag baseline" "$tmp")

  br="tmp/live-compact-rebase-$$"
  wt="$tmp/wt"
  git -C "$ROOT" worktree add -q -b "$br" "$wt" "$b_old"
  mapfile -t patches < <(patch_list)
  for p in "${patches[@]}"; do
    git -C "$wt" am --no-verify -q "$p"
  done

  if git -C "$wt" rebase --no-verify --onto "$b_new" "$b_old" "$br"; then
    adopt "$wt" "$b_new" "$tag" "$commit"
    git -C "$ROOT" worktree remove --force "$wt"
    git -C "$ROOT" branch -D "$br" >/dev/null
    rm -rf "$tmp"
  else
    echo "" >&2
    echo "Rebase hit conflicts. packages/live-compact and snapshots were left unchanged." >&2
    echo "Worktree: $wt" >&2
    echo "Conflicted files:" >&2
    git -C "$wt" diff --name-only --diff-filter=U >&2
    echo "" >&2
    echo "To resolve and finish:" >&2
    echo "  1. Edit conflicts in $wt, then:" >&2
    echo "     git -C $wt add -u && git -C $wt rebase --continue" >&2
    echo "  2. Run tests in $wt/packages/live-compact, then adopt:" >&2
    echo "     $HERE/sync-live-compact.sh export $wt $b_new $tag $commit" >&2
    return 1
  fi
}

case "${1:-}" in
  check)
    cmd_check
    ;;
  rebase)
    [ $# -ge 3 ] && [ $# -le 4 ] || { echo "usage: $0 rebase <pristine-new-dir> <tag> [commit]" >&2; exit 2; }
    cmd_rebase "$2" "$3" "${4:-}"
    ;;
  export)
    [ $# -ge 4 ] && [ $# -le 5 ] || { echo "usage: $0 export <worktree> <new-base-sha> <tag> [commit]" >&2; exit 2; }
    adopt "$2" "$3" "$4" "${5:-}"
    ;;
  *)
    cat >&2 <<EOF
usage:
  $0 check
  $0 rebase <pristine-new-upstream-package-dir> <tag> [commit]
  $0 export <worktree> <new-base-sha> <tag> [commit]
EOF
    exit 2
    ;;
esac
