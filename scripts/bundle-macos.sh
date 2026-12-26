#!/usr/bin/env bash
# Assembles Disvoice.app and its .dmg from the `disvoice` binary.
#
#   scripts/bundle-macos.sh                   # builds (dist profile) for this Mac, then assembles
#   scripts/bundle-macos.sh --binary <path>   # assembles a binary already built (e.g. universal)
#   scripts/bundle-macos.sh --model <path>    # noise reduction model (default: that of the sources)
#   scripts/bundle-macos.sh --out <folder>    # output folder (default: dist/)
#
# Environment variables:
#   MACOS_SIGN_IDENTITY        signing identity (default "-": ad hoc signature)
#   MACOSX_DEPLOYMENT_TARGET   oldest macOS supported (default 11.0), copied to Info.plist
#
# The model of the "Advanced" noise reduction ships once, in the resources,
# not in the binary, where each architecture would carry it: a binary for
# `--binary` is built with `--no-default-features --features deepfilter`.
#
# The shipped binary has no symbols. The one it was assembled from keeps them
# and reads the crash reports of that version (same UUID), where each line
# gives an offset in `disvoice` (`atos` does not read Rust names). <arch> is
# arm64 or x86_64, from the "Code Type" of the report:
#   lldb --arch <arch> -b -o 'image lookup --address 0x100000000+<offset>' <binary>
#
# Separate steps (build, assembly, signature, disk image): the Developer ID
# signature and the notarization will plug into `sign_app` and after
# `make_dmg` without touching the rest.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/dist"
BINARY=""
MODEL=""
MODEL_NAME="DeepFilterNet3_onnx.tar.gz"
# Of the model in the `deep_filter` revision pinned by Cargo.toml.
MODEL_SHA256="c94d91f70911001c946e0fabb4aa9adc37045f45a03b56008cb0c8244cb63616"
IDENTITY="${MACOS_SIGN_IDENTITY:--}"
MIN_MACOS="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
export MACOSX_DEPLOYMENT_TARGET="$MIN_MACOS"

die() {
    echo "bundle-macos : $*" >&2
    exit 1
}

while [ $# -gt 0 ]; do
    case "$1" in
        --binary) BINARY="${2:?--binary attend un chemin}"; shift 2 ;;
        --model) MODEL="${2:?--model attend un chemin}"; shift 2 ;;
        --out) OUT="${2:?--out attend un dossier}"; shift 2 ;;
        -h|--help) sed -n '2,25p' "$0"; exit 0 ;;
        *) die "option inconnue : $1" ;;
    esac
done

[ "$(uname -s)" = "Darwin" ] || die "à lancer sous macOS"

# Client version, as Cargo sees it (workspace version).
client_version() {
    cargo metadata --no-deps --format-version 1 --manifest-path "$ROOT/Cargo.toml" \
        | jq -r '.packages[] | select(.name == "disvoice-client") | .version'
}

build_binary() {
    cargo build --profile dist --locked -p disvoice-client \
        --no-default-features --features deepfilter --manifest-path "$ROOT/Cargo.toml"
    BINARY="$ROOT/target/dist/disvoice"
}

# Does file $1 contain the bytes of file $2?
contains() {
    perl -e '
        local $/;
        my ($file, $part) = map { open(my $f, "<:raw", $_) or die "$_: $!\n"; <$f> } @ARGV;
        exit(index($file, $part) >= 0 ? 0 : 1);
    ' "$1" "$2"
}

# The model must be there, and the binary must need it: in each of its
# architectures, it names the file and does not embed it. Before anything is
# assembled: no application is left without its model.
check_model() {
    local work arch slice
    [ -s "$MODEL" ] || die "noise reduction model not found: $MODEL"
    [ "$(shasum -a 256 "$MODEL" | cut -d ' ' -f 1)" = "$MODEL_SHA256" ] \
        || die "not the expected noise reduction model: $MODEL"
    work="$(mktemp -d)"
    # Now, not at the end: `die` leaves before. `$work` is local.
    # shellcheck disable=SC2064
    trap "rm -rf '$work'" EXIT
    printf '%s' "$MODEL_NAME" > "$work/name"
    for arch in $ARCHS; do
        slice="$BINARY"
        if [ "$ARCHS" != "$arch" ]; then
            slice="$work/$arch"
            lipo "$BINARY" -thin "$arch" -output "$slice"
        fi
        if contains "$slice" "$MODEL"; then
            die "the $arch binary embeds the noise reduction model: build it with --no-default-features --features deepfilter"
        fi
        contains "$slice" "$work/name" \
            || die "the $arch binary does not read the noise reduction model"
    done
}

# Fills Disvoice.app: binary without its symbols, Info.plist, icon, license,
# noise reduction model.
# Stripping comes before `sign_app`: it breaks a signature.
assemble_app() {
    local app="$1" short="${VERSION%%-*}"
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$BINARY" "$app/Contents/MacOS/disvoice"
    chmod 755 "$app/Contents/MacOS/disvoice"
    strip "$app/Contents/MacOS/disvoice"
    sed -e "s/@VERSION@/$VERSION/g" \
        -e "s/@SHORT_VERSION@/$short/g" \
        -e "s/@MIN_MACOS@/$MIN_MACOS/g" \
        "$ROOT/crates/client/macos/Info.plist" > "$app/Contents/Info.plist"
    plutil -lint "$app/Contents/Info.plist" >/dev/null
    # Invitation link scheme, registered by LaunchServices when the
    # application is opened or copied to /Applications.
    [ "$(plutil -extract CFBundleURLTypes.0.CFBundleURLSchemes.0 raw "$app/Contents/Info.plist")" = "disvoice" ] \
        || die "schéma disvoice:// absent de Info.plist"
    # Camera (F449, F488): without its text, macOS ends the application when it
    # asks for the access; gestures must trigger no effect.
    [ -n "$(plutil -extract NSCameraUsageDescription raw "$app/Contents/Info.plist")" ] \
        || die "NSCameraUsageDescription missing from Info.plist"
    [ "$(plutil -extract NSCameraReactionEffectGesturesEnabledDefault raw "$app/Contents/Info.plist")" = "false" ] \
        || die "gesture effects not disabled in Info.plist"
    printf 'APPL????' > "$app/Contents/PkgInfo"
    # Icon (F163), produced by scripts/make-icons.sh; its name is that of
    # CFBundleIconFile, without the extension.
    local icon
    icon="$(plutil -extract CFBundleIconFile raw "$app/Contents/Info.plist")"
    cp "$ROOT/crates/client/assets/app-icon/$icon.icns" "$app/Contents/Resources/$icon.icns" \
        || die "icône $icon.icns introuvable (scripts/make-icons.sh)"
    cp "$ROOT/LICENSE" "$app/Contents/Resources/LICENSE"
    # Where `denoise/model.rs` reads it.
    cp "$MODEL" "$app/Contents/Resources/$MODEL_NAME"
    chmod 644 "$app/Contents/Resources/$MODEL_NAME"
}

# Ad hoc signature by default. For a Developer ID identity, it will also need
# `--options runtime --timestamp` and an entitlements file with
# `com.apple.security.device.audio-input` and `com.apple.security.device.camera`
# (otherwise the microphone and the camera are denied).
sign_app() {
    local app="$1"
    codesign --force --sign "$IDENTITY" "$app"
    codesign --verify --strict --verbose=2 "$app"
}

# Compressed disk image: the application and a shortcut to /Applications. ULMO
# (LZMA) needs macOS 10.15 to open; the application itself needs 11.0.
make_dmg() {
    local app="$1" dmg="$2" staging
    staging="$(mktemp -d)"
    ditto "$app" "$staging/Disvoice.app"
    ln -s /Applications "$staging/Applications"
    rm -f "$dmg"
    hdiutil create -volname "Disvoice" -srcfolder "$staging" -fs HFS+ -format ULMO -ov "$dmg" >/dev/null
    rm -rf "$staging"
    hdiutil verify "$dmg" >/dev/null
}

VERSION="$(client_version)"
[ -n "$VERSION" ] || die "version de disvoice-client introuvable"

if [ -z "$BINARY" ]; then
    build_binary
fi
[ -x "$BINARY" ] || die "binaire introuvable ou non exécutable : $BINARY"
[ -n "$MODEL" ] || MODEL="$("$ROOT/scripts/deepfilter-model.sh")"

ARCHS="$(lipo -archs "$BINARY")"
case "$ARCHS" in
    *arm64*x86_64*|*x86_64*arm64*) ARCH_LABEL="universal" ;;
    *) ARCH_LABEL="$ARCHS" ;;
esac

check_model

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
APP="$OUT/Disvoice.app"
DMG="$OUT/Disvoice-$VERSION-macos-$ARCH_LABEL.dmg"

assemble_app "$APP"
sign_app "$APP"
make_dmg "$APP" "$DMG"

echo "Version      : $VERSION ($ARCHS)"
echo "Application  : $APP"
echo "Image disque : $DMG"
if [ -n "${GITHUB_OUTPUT:-}" ]; then
    echo "dmg=$DMG" >> "$GITHUB_OUTPUT"
fi
