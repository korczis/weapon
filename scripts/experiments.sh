#!/usr/bin/env bash
# Runs every script in docs/experiments and fails when a result differs from its paper.
#
# Re-run the measurements the papers report. Each script exits non-zero when its result is not
# the published one, so a change to weapon cannot leave a paper with numbers that no longer hold.
# Usage: bash scripts/experiments.sh [path to the weapon binary]
set -euo pipefail
cd "$(dirname "$0")/.."
weapon="${1:-${CARGO_TARGET_DIR:-target}/debug/weapon}"
[ -x "$weapon" ] || { echo "no weapon at $weapon: cargo build -p weapon"; exit 1; }
failed=0 ran=0
for script in docs/experiments/*/*.mjs; do
  # Only its name says that a file is a module the experiments share.
  case "$script" in *.shared.mjs) continue ;; esac
  echo "== $script"
  ran=$((ran + 1))
  began=$SECONDS
  if node "$script" "$weapon"; then
    echo "passed: $script in $((SECONDS - began))s"
  else
    echo "FAILED: $script"
    failed=$((failed + 1))
  fi
done
echo "$ran experiments, $failed failed"
[ "$ran" -gt 0 ] && [ "$failed" -eq 0 ]
