#!/usr/bin/env bash
# 100% line-coverage gate.
#
# Documented exemption (the only one): crates/weapon/src/main.rs — argument
# parsing and the stdin/stdout + socket bootstrap wiring. Everything it calls
# (serve_on, mcp::run, handlers, the core) is covered by tests. Benchmarks are
# not production code and are excluded too.
set -euo pipefail

THRESHOLD="${WEAPON_COVERAGE_MIN:-100}"
IGNORE='(crates/weapon/src/main\.rs|/benches/)'

echo "weapon coverage gate: >= ${THRESHOLD}% lines (ignoring ${IGNORE})"
cargo llvm-cov --workspace \
    --ignore-filename-regex "${IGNORE}" \
    --fail-under-lines "${THRESHOLD}" \
    "$@"
