#!/bin/sh
# Frees the disk filled by agent worktrees under .claude/worktrees.
#
# - A worktree locked by a live process (a running agent) is never touched.
# - A clean worktree whose HEAD is already in main is removed (its branch stays).
# - Any other idle worktree only loses its target/ directory (build output),
#   once it has not been written to for IDLE_MINUTES.
#
# Run by hand or from a Claude Code hook. Safe to run often: it does nothing
# while another run is in progress.
set -u

IDLE_MINUTES=${IDLE_MINUTES:-60}
ROOT=$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel) || exit 0
cd "$ROOT" || exit 0
WT_DIR="$ROOT/.claude/worktrees"
[ -d "$WT_DIR" ] || exit 0

LOCK="$ROOT/.git/clean-worktrees.lock"
mkdir "$LOCK" 2>/dev/null || exit 0
trap 'rmdir "$LOCK"' EXIT

# True when the worktree is locked by a process that is still alive.
held_by_live_process() {
	lockfile="$ROOT/.git/worktrees/$1/locked"
	[ -f "$lockfile" ] || return 1
	pid=$(sed -n 's/.*pid \([0-9][0-9]*\).*/\1/p' "$lockfile")
	[ -n "$pid" ] && kill -0 "$pid" 2>/dev/null && return 0
	# Lock left by a finished process, or with no pid: release it.
	git worktree unlock "$WT_DIR/$1" 2>/dev/null
	return 1
}

# True when nothing under the directory changed in the last IDLE_MINUTES.
idle() {
	[ -z "$(find "$1" -path "$1/target" -prune -o -mmin "-$IDLE_MINUTES" -print 2>/dev/null | head -1)" ] &&
		[ -z "$(find "$1/target" -maxdepth 2 -mmin "-$IDLE_MINUTES" -print 2>/dev/null | head -1)" ]
}

removed=0
cleaned=0
for wt in "$WT_DIR"/*/; do
	wt=${wt%/}
	name=$(basename "$wt")
	held_by_live_process "$name" && continue
	idle "$wt" || continue

	head=$(git -C "$wt" rev-parse HEAD 2>/dev/null) || continue
	if [ -z "$(git -C "$wt" status --porcelain)" ] &&
		git merge-base --is-ancestor "$head" main; then
		git worktree remove --force "$wt" && removed=$((removed + 1))
	elif [ -d "$wt/target" ]; then
		rm -rf "$wt/target" && cleaned=$((cleaned + 1))
	fi
done
git worktree prune

echo "clean-worktrees: $removed worktree(s) removed, $cleaned target/ deleted"
