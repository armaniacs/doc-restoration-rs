#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST_PATH="$ROOT_DIR/crates/doc-restoration/manifest.json"
CARGO_TOML="$ROOT_DIR/Cargo.toml"

DRY_RUN=0
ASSETS_DIR="${ASSETS_DIR:-}"
RELEASE_NOTES="${RELEASE_NOTES:-}"
SKIP_GH="${SKIP_GH:-0}"
SKIP_CRATES="${SKIP_CRATES:-0}"
ALLOW_BRANCH="${ALLOW_BRANCH:-0}"
ALLOW_DIRTY="${ALLOW_DIRTY:-0}"
VERIFY_ASSETS_ONLY=0

usage() {
  cat <<'EOF'
Usage: scripts/release.sh [options]

Automates preflight checks, packaging audit, annotated git tag push,
GitHub Release creation/asset upload, and crates.io publish for
`doc-restoration`. Safe to re-run (idempotent).

Options:
  --dry-run             Run all checks and print release actions without modifying
                        git tags, GitHub Releases, or crates.io.
  --assets-dir DIR      Directory containing model ONNX files listed in
                        crates/doc-restoration/manifest.json.
                        (Env: ASSETS_DIR)
  --notes TEXT          Release notes text. Defaults to GitHub --generate-notes.
                        (Env: RELEASE_NOTES)
  --skip-gh             Skip GitHub Release check/create/upload. (Env: SKIP_GH=1)
  --skip-crates         Skip crates.io check/publish. (Env: SKIP_CRATES=1)
  --allow-branch        Allow running outside the `main` branch. (Env: ALLOW_BRANCH=1)
  --allow-dirty         Allow dirty working tree (--dry-run only). (Env: ALLOW_DIRTY=1)
  --verify-assets-only  Validate --assets-dir against manifest.json and exit.
  -h, --help            Show this help message.

Examples:
  make release-check ASSETS_DIR=/path/to/release-assets
  make release ASSETS_DIR=/path/to/release-assets
  make release
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --assets-dir)
      [[ $# -ge 2 ]] || die "--assets-dir requires a directory path"
      ASSETS_DIR="$2"
      shift 2
      ;;
    --notes)
      [[ $# -ge 2 ]] || die "--notes requires text"
      RELEASE_NOTES="$2"
      shift 2
      ;;
    --skip-gh)
      SKIP_GH=1
      shift
      ;;
    --skip-crates)
      SKIP_CRATES=1
      shift
      ;;
    --allow-branch)
      ALLOW_BRANCH=1
      shift
      ;;
    --allow-dirty)
      ALLOW_DIRTY=1
      shift
      ;;
    --verify-assets-only)
      VERIFY_ASSETS_ONLY=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "unknown option: $1 (run with --help)"
      ;;
  esac
done

if [[ "$ALLOW_DIRTY" == "1" && "$DRY_RUN" != "1" && "$VERIFY_ASSETS_ONLY" != "1" ]]; then
  die "--allow-dirty is only permitted with --dry-run"
fi

# Read workspace version and manifest metadata via python3 stdlib (Python 3.9+ / bash 3.2 safe).
read_metadata() {
  python3 - "$CARGO_TOML" "$MANIFEST_PATH" <<'PY'
import json
import re
import sys

cargo_toml, manifest_path = sys.argv[1], sys.argv[2]
version = None
in_ws_pkg = False
with open(cargo_toml, "r", encoding="utf-8") as fh:
    for raw in fh:
        line = raw.strip()
        if line.startswith("[") and line.endswith("]"):
            in_ws_pkg = (line == "[workspace.package]")
            continue
        if in_ws_pkg:
            m = re.match(r'^version\s*=\s*"([^"]+)"', line)
            if m:
                version = m.group(1)
                break
if not version:
    sys.exit("error: could not find [workspace.package].version in Cargo.toml")

with open(manifest_path, "r", encoding="utf-8") as fh:
    manifest = json.load(fh)

print(version)
print(manifest.get("release_tag", ""))
print(manifest.get("crate_name", "doc-restoration"))
PY
}

META_OUT="$(read_metadata)"
VERSION="$(echo "$META_OUT" | sed -n '1p')"
MANIFEST_TAG="$(echo "$META_OUT" | sed -n '2p')"
CRATE_NAME="$(echo "$META_OUT" | sed -n '3p')"
TAG="v${VERSION}"

verify_assets() {
  local dir="$1"
  local write_sums="$2"
  [[ -d "$dir" ]] || die "assets directory does not exist: $dir"
  python3 - "$MANIFEST_PATH" "$dir" "$write_sums" <<'PY'
import hashlib
import json
import os
import sys

manifest_path, assets_dir, write_sums = sys.argv[1], sys.argv[2], sys.argv[3] == "1"
with open(manifest_path, "r", encoding="utf-8") as fh:
    manifest = json.load(fh)

models = manifest.get("models", [])
if not models:
    sys.exit("error: manifest.json contains no models")

expected_lines = []
for entry in models:
    filename = entry["filename"]
    expected_size = int(entry["size_bytes"])
    expected_sha = entry["sha256"].lower()
    if "/" in filename or "\\" in filename or ".." in filename or not filename.endswith(".onnx"):
        sys.exit(f"error: unsafe filename in manifest: {filename}")
    full = os.path.join(assets_dir, filename)
    if not os.path.isfile(full):
        sys.exit(f"error: missing model asset: {full}")
    actual_size = os.path.getsize(full)
    if actual_size != expected_size:
        sys.exit(
            f"error: size mismatch for {filename}: expected {expected_size} B, got {actual_size} B"
        )
    h = hashlib.sha256()
    with open(full, "rb") as fh:
        while True:
            chunk = fh.read(65536)
            if not chunk:
                break
            h.update(chunk)
    actual_sha = h.hexdigest().lower()
    if actual_sha != expected_sha:
        sys.exit(
            f"error: SHA-256 mismatch for {filename}: expected {expected_sha}, got {actual_sha}"
        )
    expected_lines.append(f"{expected_sha}  {filename}")
    print(f"asset OK: {filename} ({actual_size} B, sha256={actual_sha})")

expected_text = "\n".join(expected_lines) + "\n"
sums_path = os.path.join(assets_dir, "SHA256SUMS.txt")
if write_sums:
    with open(sums_path, "w", encoding="utf-8") as fh:
        fh.write(expected_text)
    print(f"wrote {sums_path}")
elif os.path.isfile(sums_path):
    with open(sums_path, "r", encoding="utf-8") as fh:
        actual_text = fh.read()
    if actual_text != expected_text:
        sys.exit(f"error: {sums_path} does not match manifest.json checksums")
    print(f"checksums OK: {sums_path}")
else:
    print(f"note: {sums_path} not present yet (will be generated during non-dry-run release)")
PY
}

list_manifest_files() {
  python3 - "$MANIFEST_PATH" <<'PY'
import json
import sys

with open(sys.argv[1], "r", encoding="utf-8") as fh:
    manifest = json.load(fh)
for entry in manifest.get("models", []):
    print(entry["filename"])
PY
}

check_gh_release_has_manifest_assets() {
  local tag="$1"
  local assets_json
  assets_json="$(gh release view "$tag" --json assets 2>/dev/null || true)"
  [[ -n "$assets_json" ]] || return 1
  python3 - "$MANIFEST_PATH" "$assets_json" <<'PY'
import json
import sys

with open(sys.argv[1], "r", encoding="utf-8") as fh:
    manifest = json.load(fh)
release_data = json.loads(sys.argv[2])
present = {a["name"]: a.get("size") for a in release_data.get("assets", [])}

missing = []
for entry in manifest.get("models", []):
    name = entry["filename"]
    size = int(entry["size_bytes"])
    if name not in present or present[name] != size:
        missing.append(name)
if "SHA256SUMS.txt" not in present:
    missing.append("SHA256SUMS.txt")
if missing:
    sys.stderr.write("missing or mismatched release assets: " + ", ".join(missing) + "\n")
    sys.exit(1)
PY
}

check_crates_io_published() {
  local crate="$1"
  local version="$2"
  python3 - "$crate" "$version" <<'PY'
import json
import sys
import urllib.error
import urllib.request

crate, version = sys.argv[1], sys.argv[2]
prefix = f"{crate[:2]}/{crate[2:4]}" if len(crate) >= 4 else str(len(crate))
url = f"https://index.crates.io/{prefix}/{crate}"
req = urllib.request.Request(url, headers={"User-Agent": "doc-restoration-release-script"})
try:
    with urllib.request.urlopen(req, timeout=15) as resp:
        body = resp.read().decode("utf-8")
except urllib.error.HTTPError as exc:
    if exc.code == 404:
        print("0")
        sys.exit(0)
    sys.stderr.write(f"error: crates.io index query failed ({exc.code}): {url}\n")
    sys.exit(2)
except urllib.error.URLError as exc:
    sys.stderr.write(f"error: crates.io index unreachable: {exc}\n")
    sys.exit(2)

for line in body.splitlines():
    line = line.strip()
    if not line:
        continue
    row = json.loads(line)
    if row.get("vers") == version:
        print("1")
        sys.exit(0)
print("0")
PY
}

if [[ "$VERIFY_ASSETS_ONLY" == "1" ]]; then
  [[ -n "$ASSETS_DIR" ]] || die "--verify-assets-only requires --assets-dir DIR"
  verify_assets "$ASSETS_DIR" 0
  exit 0
fi

echo "=== doc-restoration release (${CRATE_NAME} ${VERSION} / tag ${TAG}, manifest_tag=${MANIFEST_TAG}, dry_run=${DRY_RUN}) ==="

# 1. Asset validation
NEED_MODEL_ASSETS=0
if [[ -n "$ASSETS_DIR" ]]; then
  NEED_MODEL_ASSETS=1
  if [[ "$DRY_RUN" == "1" ]]; then
    verify_assets "$ASSETS_DIR" 0
  else
    verify_assets "$ASSETS_DIR" 1
  fi
elif [[ "$MANIFEST_TAG" == "$TAG" && "$SKIP_GH" != "1" ]]; then
  if check_gh_release_has_manifest_assets "$TAG"; then
    echo "GitHub Release $TAG already has all manifest model assets and SHA256SUMS.txt"
  else
    die "manifest release_tag matches $TAG but release assets are incomplete; re-run with ASSETS_DIR=/path/to/release-assets"
  fi
else
  echo "mode: crate-only release (no model assets directory supplied)"
fi

# 2. Git preflight
cd "$ROOT_DIR"
BRANCH="$(git rev-parse --abbrev-ref HEAD)"
if [[ "$ALLOW_BRANCH" != "1" && "$BRANCH" != "main" ]]; then
  die "current branch is '$BRANCH'; switch to 'main' (or pass --allow-branch for dry-run)"
fi

if [[ "$ALLOW_DIRTY" != "1" ]]; then
  if [[ -n "$(git status --porcelain)" ]]; then
    die "working tree is dirty; commit or stash changes first"
  fi
fi

if [[ "$DRY_RUN" != "1" && "$ALLOW_BRANCH" != "1" ]]; then
  git fetch origin main --tags
  LOCAL_SHA="$(git rev-parse HEAD)"
  REMOTE_SHA="$(git rev-parse origin/main)"
  if [[ "$LOCAL_SHA" != "$REMOTE_SHA" ]]; then
    die "HEAD ($LOCAL_SHA) does not match origin/main ($REMOTE_SHA); pull/push first"
  fi
fi

# 3. Quality and package preflight
export RUSTC_WRAPPER=""
echo "--- Quality & package preflight ---"
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --doc
python3 "$ROOT_DIR/scripts/check-docs-charset.py"
if git grep -nE '(/Users/|/home/[A-Za-z0-9._-]+/)' -- ':!.github/workflows/ci.yml' ':!scripts/release.sh'; then
  die "local home path found in tracked files"
fi

PKG_LIST_TMP="$(mktemp)"
trap 'rm -f "$PKG_LIST_TMP"' EXIT

if [[ "$ALLOW_DIRTY" == "1" ]]; then
  cargo package -p "$CRATE_NAME" --list --locked --allow-dirty > "$PKG_LIST_TMP"
else
  cargo package -p "$CRATE_NAME" --list --locked > "$PKG_LIST_TMP"
fi

if grep -E '\.(onnx|pt|pth|safetensors)$|eval-local/|private/|research/' "$PKG_LIST_TMP"; then
  die "forbidden files found in package list"
fi
for required in LICENSE-MIT LICENSE-APACHE NOTICE manifest.json; do
  grep -qx "$required" "$PKG_LIST_TMP" || die "required file missing from package list: $required"
done
echo "package list audit OK"

if [[ "$ALLOW_DIRTY" == "1" ]]; then
  cargo package -p "$CRATE_NAME" --locked --allow-dirty
else
  cargo package -p "$CRATE_NAME" --locked
fi

ALREADY_PUBLISHED=0
if [[ "$SKIP_CRATES" != "1" ]]; then
  ALREADY_PUBLISHED="$(check_crates_io_published "$CRATE_NAME" "$VERSION")"
  echo "crates.io ${CRATE_NAME} ${VERSION} published=${ALREADY_PUBLISHED}"
  if [[ "$ALREADY_PUBLISHED" != "1" ]]; then
    if [[ "$ALLOW_DIRTY" == "1" ]]; then
      cargo publish -p "$CRATE_NAME" --dry-run --locked --allow-dirty
    else
      cargo publish -p "$CRATE_NAME" --dry-run --locked
    fi
  fi
fi

# 4. Idempotent tag step
HEAD_SHA="$(git rev-parse HEAD)"
LOCAL_TAG_EXISTS=0
REMOTE_TAG_SHA=""
if git rev-parse -q --verify "refs/tags/${TAG}" >/dev/null 2>&1; then
  LOCAL_TAG_EXISTS=1
  LOCAL_TAG_COMMIT="$(git rev-parse "${TAG}^{commit}")"
  if [[ "$LOCAL_TAG_COMMIT" != "$HEAD_SHA" ]]; then
    if [[ "$ALLOW_BRANCH" == "1" ]]; then
      echo "note: existing tag $TAG points to $LOCAL_TAG_COMMIT (HEAD is $HEAD_SHA; allowed because --allow-branch)"
    else
      die "existing local tag $TAG points to $LOCAL_TAG_COMMIT, not HEAD ($HEAD_SHA)"
    fi
  fi
fi

LS_REMOTE="$(git ls-remote --tags origin "refs/tags/${TAG}" "refs/tags/${TAG}^{}" 2>/dev/null || true)"
if [[ -n "$LS_REMOTE" ]]; then
  REMOTE_TAG_SHA="$(echo "$LS_REMOTE" | awk '/\^\{\}$/ { p=$1 } !/\^\{\}$/ { d=$1 } END { if (p != "") print p; else if (d != "") print d }')"
  if [[ -n "$REMOTE_TAG_SHA" && "$REMOTE_TAG_SHA" != "$HEAD_SHA" ]]; then
    if [[ "$ALLOW_BRANCH" == "1" ]]; then
      echo "note: existing origin tag $TAG points to $REMOTE_TAG_SHA (HEAD is $HEAD_SHA; allowed because --allow-branch)"
    else
      die "existing origin tag $TAG points to $REMOTE_TAG_SHA, not HEAD ($HEAD_SHA)"
    fi
  fi
fi

if [[ "$LOCAL_TAG_EXISTS" == "0" && -z "$REMOTE_TAG_SHA" ]]; then
  if [[ "$DRY_RUN" == "1" ]]; then
    echo "[dry-run] would run: git tag -a $TAG -m \"doc-restoration $TAG\""
    echo "[dry-run] would run: git push origin $TAG"
  else
    git tag -a "$TAG" -m "doc-restoration $TAG"
    git push origin "$TAG"
  fi
elif [[ "$LOCAL_TAG_EXISTS" == "1" && -z "$REMOTE_TAG_SHA" ]]; then
  if [[ "$DRY_RUN" == "1" ]]; then
    echo "[dry-run] would run: git push origin $TAG"
  else
    git push origin "$TAG"
  fi
else
  echo "tag $TAG already exists on origin; skipping tag/push"
fi

# 5. Idempotent GitHub Release step
if [[ "$SKIP_GH" != "1" ]]; then
  UPLOAD_FILES=()
  if [[ "$NEED_MODEL_ASSETS" == "1" ]]; then
    while IFS= read -r fname; do
      [[ -n "$fname" ]] && UPLOAD_FILES+=("$ASSETS_DIR/$fname")
    done < <(list_manifest_files)
    if [[ -f "$ASSETS_DIR/SHA256SUMS.txt" || "$DRY_RUN" != "1" ]]; then
      UPLOAD_FILES+=("$ASSETS_DIR/SHA256SUMS.txt")
    fi
  fi

  RELEASE_JSON="$(gh release view "$TAG" --json tagName,assets 2>/dev/null || true)"
  if [[ -z "$RELEASE_JSON" ]]; then
    NOTES_ARGS=()
    if [[ -n "$RELEASE_NOTES" ]]; then
      NOTES_ARGS=(--notes "$RELEASE_NOTES")
    else
      NOTES_ARGS=(--generate-notes)
    fi
    if [[ "$DRY_RUN" == "1" ]]; then
      echo "[dry-run] would run: gh release create $TAG --title \"doc-restoration $TAG\" ${NOTES_ARGS[*]} ${UPLOAD_FILES[*]+"${UPLOAD_FILES[*]}"}"
    else
      gh release create "$TAG" --title "doc-restoration $TAG" "${NOTES_ARGS[@]}" ${UPLOAD_FILES[@]+"${UPLOAD_FILES[@]}"}
    fi
  elif [[ "$NEED_MODEL_ASSETS" == "1" ]]; then
    MISSING_FILES=()
    for fpath in ${UPLOAD_FILES[@]+"${UPLOAD_FILES[@]}"}; do
      bname="$(basename "$fpath")"
      has_asset="$(python3 - "$RELEASE_JSON" "$bname" <<'PY'
import json
import sys
data = json.loads(sys.argv[1])
names = {a["name"] for a in data.get("assets", [])}
print("1" if sys.argv[2] in names else "0")
PY
)"
      if [[ "$has_asset" != "1" ]]; then
        MISSING_FILES+=("$fpath")
      fi
    done
    if [[ "${#MISSING_FILES[@]}" -gt 0 ]]; then
      if [[ "$DRY_RUN" == "1" ]]; then
        echo "[dry-run] would run: gh release upload $TAG ${MISSING_FILES[*]}"
      else
        gh release upload "$TAG" "${MISSING_FILES[@]}"
      fi
    else
      echo "GitHub Release $TAG already complete; skipping"
    fi
  else
    echo "GitHub Release $TAG already exists; skipping"
  fi

  if [[ "$DRY_RUN" != "1" ]]; then
    gh release view "$TAG" --json tagName,url,assets
    if [[ "$NEED_MODEL_ASSETS" == "1" ]]; then
      if check_gh_release_has_manifest_assets "$TAG"; then
        echo "verified GitHub Release $TAG manifest assets via gh"
      else
        die "post-release asset verification failed for $TAG"
      fi
      gh release download "$TAG" -p SHA256SUMS.txt -O - | diff -u "$ASSETS_DIR/SHA256SUMS.txt" -
      echo "verified GitHub Release $TAG SHA256SUMS.txt content matches local"
    fi
  fi
fi

# 6. Idempotent crates.io publish step
if [[ "$SKIP_CRATES" != "1" ]]; then
  if [[ "$ALREADY_PUBLISHED" == "1" ]]; then
    echo "${CRATE_NAME} ${VERSION} is already published on crates.io; skipping"
  elif [[ "$DRY_RUN" == "1" ]]; then
    echo "[dry-run] would run: RUSTC_WRAPPER=\"\" cargo publish -p $CRATE_NAME --locked"
  else
    RUSTC_WRAPPER="" cargo publish -p "$CRATE_NAME" --locked
  fi
fi

echo "=== release workflow complete (dry_run=${DRY_RUN}) ==="
