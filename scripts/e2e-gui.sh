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
    # The WKWebView smoke stalls non-deterministically (app and WebContent both
    # idle, injected driver never runs) when the machine is busy; under ambient
    # load it is not trustworthy either. Skip on a saturated machine, retry once
    # on failure, and keep the 300s in-app watchdog as the hang escape hatch.
    ncpu="$(sysctl -n hw.ncpu 2>/dev/null || echo 0)"
    load1="$(sysctl -n vm.loadavg 2>/dev/null | awk '{print int($2)}')"
    if [[ "$ncpu" -gt 0 && "$load1" -ge "$ncpu" && "${FORCE_GUI_SMOKE:-0}" != "1" ]]; then
      echo "SKIP GUI smoke: ambient load ${load1} >= cores ${ncpu}; rerun on a quieter machine or set FORCE_GUI_SMOKE=1"
    else
      SMOKE_REPORT="$(mktemp -t doc-restoration-smoke-report.XXXXXX.json)"
      trap 'rm -f "$SMOKE_REPORT"' EXIT
      smoke_attempts="${GUI_SMOKE_ATTEMPTS:-2}"
      smoke_passed=0
      for attempt in $(seq 1 "$smoke_attempts"); do
        rm -f "$SMOKE_REPORT"
        echo "running automated Tauri WKWebView smoke (attempt ${attempt}/${smoke_attempts})..."
        if DOC_RESTORATION_SMOKE_REPORT="$SMOKE_REPORT" cargo run --offline -p doc-restoration-gui --features smoke --manifest-path "$ROOT_DIR/Cargo.toml"; then
          smoke_passed=1
          break
        fi
        echo "smoke attempt ${attempt} failed; the WKWebView startup can stall under load"
      done
      if [[ "$smoke_passed" != "1" ]]; then
        echo "error: GUI smoke failed after ${smoke_attempts} attempts" >&2
        exit 1
      fi
      python3 -c 'import json, sys; r = json.load(open(sys.argv[1])); assert r["passed"], r; n = len(r["checks"]); ms = r["totalElapsedMs"]; print(f"smoke report OK: {n} checks, {ms} ms")' "$SMOKE_REPORT"
    fi
  fi
fi

echo "e2e-gui: OK"
