#!/usr/bin/env bash
# Freezes the messages, the configuration file and the database of a stable
# version before it goes out (F626, F632); again as often as needed until then:
#
#   scripts/freeze.sh 0.17
#   scripts/freeze.sh 0.17.1   # a fix that changes one of them
#
# Then `cargo test -p disvoice-protocol -p disvoice-server` reads them back.
set -euo pipefail

version=${1:-}
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+(\.[0-9]+)?$ ]]; then
  echo "usage: scripts/freeze.sh X.Y, or X.Y.Z for a fix" >&2
  exit 1
fi
cd "$(dirname "${BASH_SOURCE[0]}")/.."

tag="v$version"
[[ "$version" == *.*.* ]] || tag="$tag.0"
if git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null; then
  echo "$tag is published: what it froze never changes" >&2
  exit 1
fi

FREEZE="$version" cargo test -p disvoice-protocol --test frozen_messages -- --ignored --exact freeze
FREEZE="$version" cargo test -p disvoice-server --test frozen_base -- --ignored --exact freeze
echo "Frozen in crates/protocol/tests/frozen/$version and crates/server/tests/frozen/$version"
