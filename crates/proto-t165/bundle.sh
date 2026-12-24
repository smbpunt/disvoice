#!/usr/bin/env bash
# T165: wraps a program run by hand in an ad hoc signed .app, so that macOS
# ties the permissions to the program and not to the terminal.
#
#   crates/proto-t165/bundle.sh picker|fullscreen|camera
#
# Then launch the printed command. Never launched by this script.
set -euo pipefail

NAME="${1:?picker, fullscreen or camera}"
case "$NAME" in picker | fullscreen | camera) ;; *) echo "unknown: $NAME" >&2; exit 2 ;; esac

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP="$ROOT/target/proto-t165/Proto-$NAME.app"
ID="io.github.smbpunt.disvoice.proto.$NAME"

cargo build --release -p proto-t165 --bin "$NAME" --manifest-path "$ROOT/Cargo.toml"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp "$ROOT/target/release/$NAME" "$APP/Contents/MacOS/$NAME"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key>
	<string>$ID</string>
	<key>CFBundleName</key>
	<string>Proto-$NAME</string>
	<key>CFBundleExecutable</key>
	<string>$NAME</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>0.0.1</string>
	<key>CFBundleVersion</key>
	<string>1</string>
	<key>LSMinimumSystemVersion</key>
	<string>14.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
PLIST
if [ "$NAME" = camera ]; then
    cat >> "$APP/Contents/Info.plist" <<'PLIST'
	<key>NSCameraUsageDescription</key>
	<string>Prototype T165 : mesurer l'ouverture de la caméra.</string>
	<key>NSCameraReactionEffectGesturesEnabledDefault</key>
	<false/>
PLIST
fi
printf '</dict>\n</plist>\n' >> "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" >/dev/null
# No hardened runtime here, so no entitlement; the client, hardened, needs
# com.apple.security.device.camera.
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"
echo "to launch: open -W --stdout /tmp/$NAME.txt --stderr /tmp/$NAME.txt '$APP'; the lines are in /tmp/$NAME.txt"
