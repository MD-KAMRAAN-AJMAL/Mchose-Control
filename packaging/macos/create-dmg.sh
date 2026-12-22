#!/usr/bin/env bash
# Build a drag-to-Applications macOS disk image from the signed app bundle.
#
# Usage:
#   ./scripts/bundle-macos.sh          # builds dist/MCHOSE Control.app
#   ./packaging/macos/create-dmg.sh    # writes dist/MCHOSE Control.dmg
#
# Optional argument: output path for the .dmg.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
app="$root/dist/MCHOSE Control.app"
out="${1:-$root/dist/MCHOSE Control.dmg}"

if [[ ! -d "$app" || ! -x "$app/Contents/MacOS/mchose-control" ]]; then
  echo "error: $app is missing; run ./scripts/bundle-macos.sh first" >&2
  exit 1
fi

if ! command -v hdiutil >/dev/null 2>&1; then
  echo "error: hdiutil is only available on macOS" >&2
  exit 1
fi

stage="$(mktemp -d "${TMPDIR:-/tmp}/mchose-control-dmg.XXXXXX")"
cleanup() {
  rm -rf "$stage"
}
trap cleanup EXIT HUP INT TERM

# Include the usual /Applications symlink so users can drag the app in.
ditto "$app" "$stage/MCHOSE Control.app"
ln -s /Applications "$stage/Applications"

mkdir -p "$(dirname "$out")"
rm -f "$out"
hdiutil create \
  -volname "MCHOSE Control" \
  -srcfolder "$stage" \
  -ov \
  -format UDZO \
  "$out" >/dev/null

echo "Built $out"
