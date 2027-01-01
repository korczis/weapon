#!/usr/bin/env bash
# The demo finds its synthetic lab, lists it, runs both pipelines, leaves its audit log and evaluates its detections.
#
# This is the demo's test coverage: it proves the generated lab, discovery, the
# summary, and both Rhai pipelines behave as the paper and talk claim. Exits
# non-zero on the first failed assertion (fail-closed). No network, no real
# hosts, author-owned lab only.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
LAB="$(mktemp -d "${TMPDIR:-/tmp}/weapon-lab-test.XXXXXX")"
BIN="${WEAPON_BIN:-${CARGO_TARGET_DIR:-$ROOT/target}/debug/weapon}"
pass=0
trap 'rm -rf "$LAB"' EXIT

check() { # check <description> <haystack> <needle>
    # Not through a pipe: grep ends at the first match, and the writer would fail with it.
    if grep -qF -- "$3" <<<"$2"; then
        printf '  ok   %s\n' "$1"; pass=$((pass+1))
    else
        printf '  FAIL %s (missing: %s)\n' "$1" "$3" >&2; exit 1
    fi
}

[[ -x "$BIN" ]] || { echo "build weapon first: cargo build -p weapon" >&2; exit 1; }

echo "weapon demo e2e test"
bash "$ROOT/demo/gen-lab.sh" "$LAB" >/dev/null

# --- discovery finds every synthetic capability by its expected id ----------
DISC="$("$BIN" --root "$LAB" discover)"
check "deploy:staging discovered" "$DISC" '"local-deploy-just-staging"'
check "deploy:prod discovered"    "$DISC" '"local-deploy-just-prod"'
check "deploy:rollback discovered" "$DISC" '"local-deploy-just-rollback"'
check "db:migrate discovered"     "$DISC" '"local-db-just-migrate"'
check "db:dump discovered"        "$DISC" '"local-db-just-dump"'
check "ssh-pivot script discovered" "$DISC" '"local-ssh-pivot-sh"'

# --- list surface --------------------------------------------------------------
LIST="$("$BIN" --root "$LAB" list)"
check "list shows a just recipe" "$LIST" "prod"

# --- recon pipeline (read-only) ------------------------------------------------
RECON="$(cd "$LAB" && "$BIN" --root "$LAB" rhai "$ROOT/demo/pipelines/recon.rhai")"
check "recon pipeline reports capabilities" "$RECON" "recon complete"

# --- pivot-map pipeline (composition) -----------------------------------------
PIVOT="$(cd "$LAB" && "$BIN" --root "$LAB" rhai "$ROOT/demo/pipelines/pivot-map.rhai")"
check "pivot-map pipeline completes" "$PIVOT" "pivot-map complete"

# --- audit trail recorded the composed invocations ----------------------------
AUDIT="$LAB/.weapon/audit.jsonl"
[[ -s "$AUDIT" ]] || { echo "  FAIL audit log not written" >&2; exit 1; }
AUD="$(cat "$AUDIT")"
check "audit recorded a rhai.invoke" "$AUD" '"rhai.invoke"'
check "audit recorded the prod pivot" "$AUD" 'local-deploy-just-prod'

# --- the lab's own record of what was started, which weapon does not write ------
STARTED="$(cat "$LAB/.lab/started.jsonl")"
check "the lab recorded the prod recipe" "$STARTED" '{"what":"local-deploy-just-prod","parent":"weapon"'
check "the lab recorded the script" "$STARTED" '{"what":"local-ssh-pivot-sh","parent":"weapon"'

# --- detections: their headers, the rules, and the published result on this system
# The output goes to a file: under pipefail a `grep -q` that ends early would fail the writer.
if WEAPON_BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")" node --test --experimental-test-coverage \
    --test-coverage-include='demo/rules/*.mjs' --test-coverage-lines=100 "$ROOT/demo/tests/rules.test.mjs" >"$LAB/rules.log" 2>&1; then
    check "the detections and their evaluation hold, every line run" "$(cat "$LAB/rules.log")" "fail 0"
else
    cat "$LAB/rules.log" >&2; echo "  FAIL demo/tests/rules.test.mjs" >&2; exit 1
fi
RULES="$(node "$ROOT/docs/experiments/detection-rules/run.mjs" "$BIN")" || { echo "  FAIL docs/experiments/detection-rules" >&2; exit 1; }
printf '%s\n' "$RULES" | sed 's/^/     /'
check "the evaluation gives the published result" "$RULES" "equal to the published result"

echo "weapon demo e2e test: $pass assertions passed"
