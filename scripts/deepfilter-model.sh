#!/usr/bin/env bash
# Prints the path of the DeepFilterNet 3 model, in the sources of the
# `deep_filter` dependency pinned by Cargo.toml: the very file its
# `default-model` feature embeds. Needs these sources, as a build does.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HOST="$(rustc -vV | sed -n 's/^host: //p')"
MANIFEST="$(cargo metadata --locked --format-version 1 --filter-platform "$HOST" \
    --manifest-path "$ROOT/Cargo.toml" \
    | jq -r '.packages[] | select(.name == "deep_filter") | .manifest_path')"
MODEL="$(dirname "$MANIFEST")/../models/DeepFilterNet3_onnx.tar.gz"
[ -s "$MODEL" ] || { echo "deepfilter-model: model not found: $MODEL" >&2; exit 1; }
echo "$(cd "$(dirname "$MODEL")" && pwd)/$(basename "$MODEL")"
