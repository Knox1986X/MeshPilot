#!/usr/bin/env bash
# End-to-end smoke test for the CLI against a throw-away fixture root.
#
# Usage: tests/integration/smoke.sh [path-to-tuxforge]
# It never touches the host system: TUXFORGE_ROOT points at a temp directory.
set -euo pipefail

BIN=${1:-target/debug/tuxforge}
if [[ ! -x "$BIN" ]]; then
  echo "building $BIN"
  cargo build -p tuxforge-cli
fi

ROOT=$(mktemp -d)
trap 'rm -rf "$ROOT"' EXIT
mkdir -p "$ROOT/etc" "$ROOT/proc/sys/vm" "$ROOT/var/log"
cp "$(dirname "$0")/../fixtures/ubuntu-24.04" "$ROOT/etc/os-release"
printf '60\n' > "$ROOT/proc/sys/vm/swappiness"
printf '6.11.0-smoke\n' > "$ROOT/proc/sys/kernel/osrelease"

export TUXFORGE_ROOT="$ROOT"
export NO_COLOR=1
export TUXFORGE_ASSUME_YES=1
export TUXFORGE_LOG=off

step() { printf '\n\033[36m== %s\033[0m\n' "$*"; }

step "version"
"$BIN" --version

step "info"
"$BIN" info

step "scan"
"$BIN" scan --format json > "$ROOT/scan.json"
python3 - "$ROOT/scan.json" <<'PY'
import json, sys
data = json.load(open(sys.argv[1]))
assert data["score"]["overall"] <= 100, data["score"]
assert len(data["modules"]) > 40, len(data["modules"])
print(f"modules={len(data['modules'])} score={data['score']['overall']} grade={data['score']['grade']}")
PY

step "modules"
"$BIN" modules | head -5

step "apply --dry-run"
"$BIN" apply --module kernel --dry-run --yes --format json > "$ROOT/apply.json"
test ! -e "$ROOT/etc/sysctl.d" || { echo "dry run wrote files"; exit 1; }

step "drivers"
"$BIN" drivers --problems || true

step "rollback --list"
"$BIN" rollback --list

step "export"
"$BIN" export "$ROOT/bundle.yaml"
grep -q "distro_base: debian" "$ROOT/bundle.yaml"

echo -e "\n\033[32msmoke test passed\033[0m"
