#!/usr/bin/env bash
# Moves the channels to the versions really published (F619, F621). The only
# place that moves a moving tag:
#   - Docker Hub, server and music: `stable` and `latest`, `beta`;
#   - GitHub: the "latest" release, and the `beta` pre-release.
#
#   scripts/release/promote.sh <version>            after publishing <version>
#   scripts/release/promote.sh --dry-run <version>  says what it would decide if
#                                                   <version> were published
#
# The version only says what must be there: `channels.py` decides from the
# releases, so running an old job again moves nothing back. Everything is read
# and downloaded before the first change, and each change can be made again:
# after a stop halfway, running it again ends in the right state.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=${GITHUB_REPOSITORY:?}
image_prefix=docker.io/smbpunt/disvoice
mode=--expect
if [[ "${1:-}" == "--dry-run" ]]; then
  mode=--assume
  shift
fi
version=${1:?version}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Version a Docker channel points to, from the label of its image; nothing if
# the channel does not exist yet. The images move first: nothing is ahead of them.
current_version() {
  local ref="$image_prefix-server:$1" config
  if config=$(docker buildx imagetools inspect "$ref" --format '{{json .Image}}' 2>"$work/error"); then
    jq -r '[.. | objects | .["org.opencontainers.image.version"]? // empty] | unique
      | if length == 1 then .[0] else error("no single version label") end' <<<"$config"
  elif ! grep -qF "$ref: not found" "$work/error"; then
    cat "$work/error" >&2
    return 1
  fi
}

# Digest of a file of a release, or nothing.
file_digest() {
  jq -r --arg tag "$1" --arg name "$2" '.[] | select(.tag_name == $tag and (.draft | not))
    | .assets[] | select(.name == $name) | .digest // empty' <<<"$releases"
}

# Both images of a version, pinned by digest before anything moves.
read_images() {
  local image
  for image in server music; do
    docker buildx imagetools inspect "$image_prefix-$image:$1" \
      --format '{{.Manifest.Digest}}' >"$work/$image-$1"
  done
}

# Copies the manifests of a version under the tags given: nothing is built.
move_images() {
  local from=$1 image tag tags
  shift
  for image in server music; do
    tags=()
    for tag in "$@"; do tags+=(-t "$image_prefix-$image:$tag"); done
    docker buildx imagetools create "${tags[@]}" "$image_prefix-$image@$(cat "$work/$image-$from")"
  done
}

# Downloads, from the numbered release, the files that `beta` does not have
# yet, under the name `next-…`, and lists them in `$work/stale`.
fetch_beta_files() {
  local name digest
  : >"$work/stale"
  while read -r name; do
    digest=$(file_digest "v$beta" "$name")
    if [[ -n "$digest" && "$digest" == "$(file_digest beta "$name")" ]]; then continue; fi
    gh release download "v$beta" --repo "$repo" --dir "$work" --pattern "$name"
    if [[ "sha256:$(sha256sum <"$work/$name" | cut -d ' ' -f 1)" != "$digest" ]]; then
      echo "$name of v$beta: the file does not have the digest given by GitHub" >&2
      return 1
    fi
    echo "$name" >>"$work/stale"
  done < <(python3 "$here/channels.py" files)
}

# The new files are uploaded beside the old ones, then take their names: a
# file is missing only between two requests, not during an upload.
replace_beta_files() {
  local name release old new
  while read -r name; do
    mv "$work/$name" "$work/next-$name"
    gh release upload beta "$work/next-$name" --clobber --repo "$repo" </dev/null
  done <"$work/stale"
  release=$(gh api "repos/$repo/releases/tags/beta")
  while read -r name; do
    old=$(jq -r --arg name "$name" '.assets[] | select(.name == $name) | .id' <<<"$release")
    new=$(jq -er --arg name "next-$name" '.assets[] | select(.name == $name) | .id' <<<"$release")
    if [[ -n "$old" ]]; then
      gh api --method DELETE "repos/$repo/releases/assets/$old" </dev/null
    fi
    gh api --method PATCH "repos/$repo/releases/assets/$new" -f name="$name" --silent </dev/null
  done <"$work/stale"
}

# GitHub refuses a workflow's token a tag on a commit whose workflows differ
# from those of `main`. So the release is created on the head of `main`, and
# the tag moves last: refused, the files are right all the same.
move_beta_tag() {
  local commit
  commit=$(gh api "repos/$repo/commits/v$beta" | jq -er .sha)
  if [[ "$(gh api "repos/$repo/git/ref/tags/beta" | jq -r .object.sha)" == "$commit" ]]; then return; fi
  if ! gh api --method PATCH "repos/$repo/git/refs/tags/beta" -f sha="$commit" -F force=true --silent; then
    echo "::error::the files of beta are those of $beta, but its git tag did not move. By hand: git push --force origin $commit:refs/tags/beta"
    return 1
  fi
}

move_beta_release() {
  local title="Disvoice bêta ($beta)" notes
  notes="Version contenue : [$beta](https://github.com/$repo/releases/tag/v$beta). Ces fichiers sont remplacés à chaque nouvelle version."
  if jq -e 'any(.tag_name == "beta" and (.draft | not))' <<<"$releases" >/dev/null; then
    if [[ -s "$work/stale" ]]; then replace_beta_files; fi
    gh release edit beta --repo "$repo" --prerelease --title "$title" --notes "$notes"
  else
    local files=() name
    while read -r name; do files+=("$work/$name"); done <"$work/stale"
    gh release create beta "${files[@]}" --repo "$repo" --prerelease --title "$title" --notes "$notes"
  fi
  move_beta_tag
}

report() {
  local target=${2:-"not moved (nothing complete, or it would go back)"}
  echo "- \`$1\`: ${3:-none} → $target" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
}

releases=$(gh api --paginate --slurp "repos/$repo/releases?per_page=100" | jq 'add // []')
current_stable=$(current_version stable)
current_beta=$(current_version beta)
plan=$(python3 "$here/channels.py" plan "$mode" "$version" \
  --current-stable "$current_stable" --current-beta "$current_beta" <<<"$releases")
stable=$(jq -r '.stable // empty' <<<"$plan")
beta=$(jq -r '.beta // empty' <<<"$plan")

echo "Complete versions: $(jq -r '.complete | join(", ")' <<<"$plan")"
report "stable, latest" "$stable" "$current_stable"
report beta "$beta" "$current_beta"
if [[ "$mode" == "--assume" ]]; then
  echo "Dry run, as if $version were published with its files: nothing moved."
  exit 0
fi

if [[ -n "$stable" ]]; then read_images "$stable"; fi
if [[ -n "$beta" ]]; then
  read_images "$beta"
  fetch_beta_files
fi

if [[ -n "$stable" ]]; then move_images "$stable" stable latest; fi
if [[ -n "$beta" ]]; then move_images "$beta" beta; fi

if [[ -n "$stable" ]]; then
  gh release edit "v$stable" --repo "$repo" --prerelease=false --latest
fi
# Older stable versions, published after a higher one: complete, never "latest".
for finished in $(jq -r '.finish[]' <<<"$plan"); do
  gh release edit "v$finished" --repo "$repo" --prerelease=false --latest=false
done
if [[ -n "$beta" ]]; then move_beta_release; fi
