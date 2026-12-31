#!/usr/bin/env bash
# The demo finds its synthetic lab, lists it, runs both pipelines and leaves its audit log.
#
# This is the demo's test coverage: it proves the generated lab, discovery, the
# summary, and both Rhai pipelines behave as the paper and talk claim. Exits
# non-zero on the first failed assertion (fail-closed). No network, no real
# hosts, author-owned lab only.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
LAB="$(mktemp -d "${TMPDIR:-/tmp}/weapon-lab-test.XXXXXX")"
BIN="${WEAPON_BIN:-$ROOT/target/debug/weapon}"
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

echo "weapon demo e2e test: $pass assertions passed"
