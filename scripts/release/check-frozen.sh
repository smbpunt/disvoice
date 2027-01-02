#!/usr/bin/env bash
# Refuses a change of the frozen messages, configuration files and databases
# that a stable version published (F626, F632): only new ones are added. Needs
# the whole history and the tags.
#
#   scripts/release/check-frozen.sh
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
if [[ "$(git rev-parse --is-shallow-repository)" == true ]]; then
  echo "the whole history is needed: git fetch --unshallow --tags" >&2
  exit 1
fi

refused=0
count=0
# The stable versions that this one comes from, betas and moving tags left out.
# A later version of another branch may have frozen files of its own.
while read -r tag; do
  [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || continue
  count=$((count + 1))
  # Against the files on the disk. Nothing added counts: a file changed or gone.
  changed=$(git diff --no-renames --name-only --diff-filter=a "$tag" -- \
    crates/protocol/tests/frozen crates/server/tests/frozen)
  if [[ -n "$changed" ]]; then
    echo "published by $tag, and changed since:" >&2
    echo "$changed" >&2
    refused=1
  fi
done < <(git tag --list 'v*' --merged HEAD)

if [[ "$refused" -ne 0 ]]; then
  echo 'A frozen file never changes (docs/WORKFLOW.md, "Publier"): put it back, and correct the code.' >&2
  exit 1
fi
echo "Frozen files unchanged since $count stable version(s)"
