#!/usr/bin/env bash
# Wraps the `notify_probe` example in an ad hoc signed NotifyProbe.app, for
# measures (a), (b) and (d) (`UNUserNotificationCenter` needs a bundle).
#
#   crates/client/examples/notify_probe/bundle.sh
#   target/notify_probe/NotifyProbe.app/Contents/MacOS/notify_probe
#   target/notify_probe/NotifyProbe.app/Contents/MacOS/notify_probe --click 120
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
APP="$ROOT/target/notify_probe/NotifyProbe.app"

cargo build -p disvoice-client --example notify_probe --manifest-path "$ROOT/Cargo.toml"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp "$ROOT/target/debug/examples/notify_probe" "$APP/Contents/MacOS/notify_probe"
cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key>
	<string>io.github.smbpunt.disvoice.notifyprobe</string>
	<key>CFBundleName</key>
	<string>NotifyProbe</string>
	<key>CFBundleExecutable</key>
	<string>notify_probe</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>0.0.1</string>
	<key>CFBundleVersion</key>
	<string>1</string>
	<key>LSMinimumSystemVersion</key>
	<string>13.0</string>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist" >/dev/null
codesign --force --sign - "$APP"
codesign --verify --strict --verbose=2 "$APP"
echo "$APP"
