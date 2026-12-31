#!/usr/bin/env bash
# e2e.sh — end-to-end weapon demonstration against a synthetic, author-owned lab.
#
# Phases:
#   1. recon      — discover the capability surface
#   2. summary    — per-kind counts
#   3. compose    — run the recon + pivot-map Rhai pipelines
#   4. audit      — show the append-only audit trail of what ran
#   5. rules      — evaluate the detections over a recorded run, in labs of their own
#
# Nothing targets any real host or person. The lab is generated fresh and only
# echoes simulated actions. See demo/gen-lab.sh and demo/README.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LAB="${WEAPON_LAB:-$ROOT/target/weapon-lab}"
BIN="${WEAPON_BIN:-${CARGO_TARGET_DIR:-$ROOT/target}/debug/weapon}"
AUDIT="$LAB/.weapon/audit.jsonl"

say() { printf '\n\033[1;35m== %s\033[0m\n' "$1"; }

[[ -x "$BIN" ]] || { echo "build weapon first: cargo build -p weapon" >&2; exit 1; }

say "generate synthetic lab"
bash "$ROOT/demo/gen-lab.sh" "$LAB"
# Make the demo pipelines discoverable as capabilities, and audit under the lab.
mkdir -p "$LAB/.weapon/scripts"
cp "$ROOT"/demo/pipelines/*.rhai "$LAB/.weapon/scripts/"

run() { ( cd "$ROOT" && "$BIN" --root "$LAB" "$@" ); }

say "phase 1 — recon (discover)"
run discover

say "phase 2 — summary (list)"
run list

say "phase 3 — compose (Rhai pipelines)"
# Audit log lives under the lab so the demo trail is self-contained.
( cd "$LAB" && "$BIN" --root "$LAB" rhai "$ROOT/demo/pipelines/recon.rhai" )
( cd "$LAB" && "$BIN" --root "$LAB" rhai "$ROOT/demo/pipelines/pivot-map.rhai" )

say "phase 4 — audit trail"
if [[ -s "$LAB/.weapon/audit.jsonl" ]]; then
    cat "$LAB/.weapon/audit.jsonl"
else
    echo "(no audit log written — nothing ran, or the log is elsewhere)"
fi

say "phase 5 — rules (what the detections saw, missed and reported without need)"
node "$ROOT/demo/rules/run.mjs" "$BIN"

say "done — lab at $LAB (safe to delete: rm -rf $LAB)"
