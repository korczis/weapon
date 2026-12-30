#!/usr/bin/env bash
# Re-run the measurements the papers report. Each script exits non-zero when its result is not
# the published one, so a change to weapon cannot leave a paper with numbers that no longer hold.
# Usage: bash scripts/experiments.sh [path to the weapon binary]
set -euo pipefail
cd "$(dirname "$0")/.."
weapon="${1:-target/debug/weapon}"
[ -x "$weapon" ] || { echo "no weapon at $weapon: cargo build -p weapon"; exit 1; }
failed=0 ran=0
for script in docs/experiments/*/*.mjs; do
  # A module the experiments share exports something; an experiment does not.
  if grep -q '^export ' "$script"; then continue; fi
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
