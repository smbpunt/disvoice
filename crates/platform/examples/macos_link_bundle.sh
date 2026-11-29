#!/usr/bin/env bash
# Prototype T20 (jetable) : assemble DisvoiceT20.app, signé ad hoc, avec le
# schéma d'URL disvoice:// (CFBundleURLTypes), à partir de l'exemple
# macos_link. Sert à l'essai du lien et à la mesure « deux versions à la
# suite : macOS redemande-t-il ses autorisations ? ».
#
#   crates/platform/examples/macos_link_bundle.sh [--version N] [--out DOSSIER] [--register]
#   crates/platform/examples/macos_link_bundle.sh --unregister [--out DOSSIER]
#
#   --version N    numéro gravé dans le binaire et dans Info.plist (défaut 1)
#   --out DOSSIER  dossier de sortie (défaut : target/t20)
#   --register     inscrit le bundle auprès de LaunchServices (lsregister -f)
#   --unregister   retire l'inscription (lsregister -u) et s'arrête
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
OUT="$ROOT/target/t20"
VERSION=1
REGISTER=0
UNREGISTER=0
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

while [ $# -gt 0 ]; do
    case "$1" in
        --version) VERSION="${2:?--version attend un nombre}"; shift 2 ;;
        --out) OUT="${2:?--out attend un dossier}"; shift 2 ;;
        --register) REGISTER=1; shift ;;
        --unregister) UNREGISTER=1; shift ;;
        -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
        *) echo "option inconnue : $1" >&2; exit 1 ;;
    esac
done

APP="$OUT/DisvoiceT20.app"
if [ "$UNREGISTER" = 1 ]; then
    "$LSREGISTER" -u "$APP" || true
    echo "inscription retirée : $APP"
    exit 0
fi

export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
T20_BUILD="$VERSION" cargo build --release -p disvoice-platform --example macos_link \
    --manifest-path "$ROOT/Cargo.toml"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$ROOT/target/release/examples/macos_link" "$APP/Contents/MacOS/disvoice-t20"
chmod 755 "$APP/Contents/MacOS/disvoice-t20"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>fr</string>
	<key>CFBundleDisplayName</key>
	<string>Disvoice T20</string>
	<key>CFBundleExecutable</key>
	<string>disvoice-t20</string>
	<key>CFBundleIdentifier</key>
	<string>io.github.smbpunt.disvoice.t20</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>DisvoiceT20</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>0.0.$VERSION</string>
	<key>CFBundleVersion</key>
	<string>$VERSION</string>
	<key>LSMinimumSystemVersion</key>
	<string>14.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>CFBundleURLTypes</key>
	<array>
		<dict>
			<key>CFBundleURLName</key>
			<string>io.github.smbpunt.disvoice.invite</string>
			<key>CFBundleURLSchemes</key>
			<array>
				<string>disvoice</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist" >/dev/null
printf 'APPL????' > "$APP/Contents/PkgInfo"

codesign --force --sign - "$APP"
codesign --verify --strict --verbose=2 "$APP"
CDHASH="$(codesign -dvvv "$APP" 2>&1 | sed -n 's/^CDHash=//p')"

if [ "$REGISTER" = 1 ]; then
    "$LSREGISTER" -f "$APP"
fi

echo "bundle   : $APP"
echo "version  : $VERSION"
echo "cdhash   : $CDHASH"
echo "signature: ad hoc"
