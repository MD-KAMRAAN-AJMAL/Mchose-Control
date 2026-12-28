#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
cargo build --release --locked
app="$root/dist/MCHOSE Control.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/target/release/mchose-control" "$app/Contents/MacOS/mchose-control"
cp "$root/assets/AppIcon.icns" "$app/Contents/Resources/AppIcon.icns"
cp "$root/assets/logo.png" "$app/Contents/Resources/logo.png"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>MCHOSE Control</string>
<key>CFBundleDisplayName</key><string>MCHOSE Control</string>
<key>CFBundleIdentifier</key><string>dev.local.mchose-control</string>
<key>CFBundleVersion</key><string>1.0.0</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
<key>CFBundleExecutable</key><string>mchose-control</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAudioCaptureUsageDescription</key><string>MCHOSE Control captures system audio playback to drive audio-reactive keyboard lighting.</string>
</dict></plist>
PLIST
signing_identity="$(security find-identity -v -p codesigning 2>/dev/null | awk '/Apple Development:/ { sub(/^[[:space:]]*[0-9]+\) [A-Fa-f0-9]+ /, ""); gsub(/^"|"$/, ""); print; exit }')"
if [[ -n "$signing_identity" ]]; then
  codesign --force --deep --sign "$signing_identity" "$app"
  echo "Signed with stable local identity: $signing_identity"
else
  codesign --force --deep --sign - "$app"
  echo "No Apple Development identity found; signed ad hoc"
fi
echo "Built $app"
