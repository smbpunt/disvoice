#!/usr/bin/env bash
# GitHub release of a version, created then completed (F621):
#   scripts/release/github-release.sh create <version> [<Windows .zip>]
#   scripts/release/github-release.sh add <version> <file>
#
# Always created as a pre-release, a stable version too: `promote.sh` makes it
# the "latest" one once both files are there. Can be run again: an existing
# release only gets the file it lacks, and a published file is never replaced.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=${GITHUB_REPOSITORY:?}
command=${1:?create or add}
version=${2:?version}
file=${3:-}
tag="v$version"
no_windows="Client Windows non disponible pour cette version."

releases=$(gh api --paginate --slurp "repos/$repo/releases?per_page=100" | jq 'add // []')
release=$(jq --arg tag "$tag" 'map(select(.tag_name == $tag and (.draft | not))) | first // empty' <<<"$releases")

create() {
  local start flags=(--verify-tag --prerelease --title "Disvoice $version")
  # Without a starting point GitHub picks one itself, maybe the moving tag
  # `beta`: no generated notes then.
  start=$(python3 "$here/channels.py" previous "$version" <<<"$releases")
  if [[ -n "$start" ]]; then
    flags+=(--generate-notes --notes-start-tag "$start")
  fi
  if [[ -n "$file" ]]; then
    gh release create "$tag" "$file" --repo "$repo" "${flags[@]}" --notes ""
  else
    gh release create "$tag" --repo "$repo" "${flags[@]}" --notes "$no_windows"
  fi
}

add() {
  local name state body
  name=$(basename "$file")
  state=$(jq -r --arg name "$name" '.assets[] | select(.name == $name) | .state' <<<"$release")
  if [[ "$state" == "uploaded" ]]; then
    echo "$tag already has $name: kept"
  else
    # `--clobber`: an interrupted upload leaves an unusable file.
    gh release upload "$tag" "$file" --clobber --repo "$repo"
  fi
  body=$(jq -r '.body // ""' <<<"$release")
  if [[ "$name" == *windows* && "$body" == *"$no_windows"* ]]; then
    gh release edit "$tag" --repo "$repo" --notes "${body/"$no_windows"/}"
  fi
}

if [[ -n "$file" ]] && ! python3 "$here/channels.py" files | grep -Fxq "$(basename "$file")"; then
  echo "unexpected file name: $file" >&2
  exit 1
fi
case "$command" in
  create)
    if [[ -z "$release" ]]; then create
    elif [[ -n "$file" ]]; then add
    else echo "$tag already exists"
    fi
    ;;
  add)
    if [[ -z "$release" || -z "$file" ]]; then
      echo "add: needs a published $tag and a file" >&2
      exit 1
    fi
    add
    ;;
  *) echo "unknown command: $command" >&2; exit 1 ;;
esac
