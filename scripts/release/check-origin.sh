#!/usr/bin/env bash
# Refuses a version whose commit is not in its branch (F620): `stable` for
# X.Y.Z, `main` for X.Y.Z-beta.N. Needs the whole history of both.
#
#   scripts/release/check-origin.sh <version> <commit>
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
version=${1:?version}
commit=${2:?commit}

branch=$(python3 "$here/channels.py" branch "$version")
if ! git rev-parse --verify --quiet "refs/remotes/origin/$branch^{commit}" >/dev/null; then
  echo "version $version comes from the branch $branch, which does not exist on origin" >&2
  exit 1
fi
if ! git merge-base --is-ancestor "$commit" "refs/remotes/origin/$branch"; then
  echo "version $version must come from origin/$branch, which does not contain $commit" >&2
  exit 1
fi
echo "Version $version: $commit is in origin/$branch"
