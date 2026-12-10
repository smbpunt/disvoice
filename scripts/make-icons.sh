#!/usr/bin/env bash
# Produces the application icons (F163) from their SVG source:
#
#   crates/client/assets/app-icon/disvoice.svg  →  disvoice.icns (macOS)
#                                               →  disvoice.ico  (Windows)
#
#   scripts/make-icons.sh
#
# The two produced files are committed: building the client does not need
# this script. Run it again after every change to the SVG.
#
# Required tools (macOS):
#   rsvg-convert   renders the SVG to PNG (Homebrew: `brew install librsvg`)
#   iconutil       assembles the .icns (ships with macOS)
#   python3        assembles the .ico, standard library only
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="$ROOT/crates/client/assets/app-icon"
SVG="$DIR/disvoice.svg"

die() {
    echo "make-icons : $*" >&2
    exit 1
}

for tool in rsvg-convert iconutil python3; do
    command -v "$tool" >/dev/null || die "outil manquant : $tool (voir l'en-tête du script)"
done
[ -f "$SVG" ] || die "source introuvable : $SVG"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# Square rendering of the SVG, as RGBA PNG.
render() {
    local size="$1" out="$2"
    rsvg-convert --width "$size" --height "$size" --format png --output "$out" "$SVG"
}

# macOS: each plain size and its @2x, names imposed by iconutil.
make_icns() {
    local set="$WORK/disvoice.iconset" size
    mkdir -p "$set"
    for size in 16 32 128 256 512; do
        render "$size" "$set/icon_${size}x${size}.png"
        render "$((size * 2))" "$set/icon_${size}x${size}@2x.png"
    done
    iconutil --convert icns --output "$DIR/disvoice.icns" "$set"
}

# Windows: an .ico whose every image is a PNG (read by Windows since
# Vista, and by rc.exe), from the smallest to the largest.
make_ico() {
    local sizes=(16 24 32 48 64 128 256) pngs=() size
    for size in "${sizes[@]}"; do
        render "$size" "$WORK/ico_$size.png"
        pngs+=("$WORK/ico_$size.png")
    done
    python3 -I - "$DIR/disvoice.ico" "${pngs[@]}" <<'PY'
import struct
import sys

out, pngs = sys.argv[1], sys.argv[2:]
images = []
for path in pngs:
    with open(path, "rb") as f:
        data = f.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        sys.exit(f"make-icons : PNG invalide : {path}")
    width, height = struct.unpack(">II", data[16:24])
    if width != height or width > 256:
        sys.exit(f"make-icons : taille refusée ({width}x{height}) : {path}")
    images.append((width, data))

# ICONDIR header, then a 16-byte ICONDIRENTRY per image (256 is written
# as 0), then the PNGs one after the other.
offset = 6 + 16 * len(images)
header = struct.pack("<HHH", 0, 1, len(images))
entries = b""
for width, data in images:
    side = width % 256
    entries += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
with open(out, "wb") as f:
    f.write(header + entries + b"".join(data for _, data in images))
PY
}

make_icns
make_ico
echo "Icônes produites : $DIR/disvoice.icns, $DIR/disvoice.ico"
