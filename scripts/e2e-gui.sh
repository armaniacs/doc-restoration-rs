#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_BUNDLE="$ROOT_DIR/dist/doc-restoration.app"

for asset in gui/dist/index.html gui/dist/styles.css gui/dist/app.js; do
  if [[ ! -s "$ROOT_DIR/$asset" ]]; then
    echo "error: missing or empty frontend asset: $asset" >&2
    exit 1
  fi
done

node --check "$ROOT_DIR/gui/dist/app.js"
bash -n "$ROOT_DIR/scripts/build-macos-app.sh"
bash -n "$ROOT_DIR/scripts/e2e-gui.sh"

cargo test --offline -p doc-restoration-gui --manifest-path "$ROOT_DIR/Cargo.toml"

if [[ "$(uname -s)" == "Darwin" ]]; then
  "$ROOT_DIR/scripts/build-macos-app.sh"
  plutil -lint "$APP_BUNDLE/Contents/Info.plist"
  [[ -x "$APP_BUNDLE/Contents/MacOS/doc-restoration" ]]
  file "$APP_BUNDLE/Contents/MacOS/doc-restoration" | grep -q "Mach-O"
  [[ -s "$APP_BUNDLE/Contents/Resources/icon.icns" ]]
  file "$APP_BUNDLE/Contents/Resources/icon.icns" | grep -q "Mac OS X icon"

  if [[ "${SKIP_GUI_SMOKE:-0}" != "1" ]]; then
    SMOKE_REPORT="$(mktemp -t doc-restoration-smoke-report.XXXXXX.json)"
    trap 'rm -f "$SMOKE_REPORT"' EXIT
    echo "running automated Tauri WKWebView smoke..."
    DOC_RESTORATION_SMOKE_REPORT="$SMOKE_REPORT" cargo run --offline -p doc-restoration-gui --features smoke --manifest-path "$ROOT_DIR/Cargo.toml"
    python3 -c 'import json, sys; r = json.load(open(sys.argv[1])); assert r["passed"], r; n = len(r["checks"]); ms = r["totalElapsedMs"]; print(f"smoke report OK: {n} checks, {ms} ms")' "$SMOKE_REPORT"
  fi
fi

echo "e2e-gui: OK"
