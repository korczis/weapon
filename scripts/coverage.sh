#!/usr/bin/env bash
# 100% line-coverage gate.
#
# Documented exemptions (the only two):
#   1. crates/weapon/src/main.rs — argument parsing and the stdin/stdout + socket
#      bootstrap wiring. Everything it calls (serve_on, mcp::run, handlers, the
#      core) is covered by tests.
#   2. crates/weapon-core/src/plugin_ffi.rs — the unsafe dlopen boundary. It
#      cannot be exercised without shipping a compiled plugin per target; all
#      manifest parsing/validation lives in plugin.rs, which is fully tested.
# Benchmarks are not production code and are excluded too.
set -euo pipefail

THRESHOLD="${WEAPON_COVERAGE_MIN:-100}"
IGNORE='(crates/weapon/src/main\.rs|crates/weapon-core/src/plugin_ffi\.rs|/benches/)'

# The examples in the documentation, among them what must not compile. llvm-cov leaves them out.
cargo test -q --workspace --doc

echo "weapon coverage gate: >= ${THRESHOLD}% lines (ignoring ${IGNORE})"
cargo llvm-cov --workspace \
    --ignore-filename-regex "${IGNORE}" \
    --fail-under-lines "${THRESHOLD}" \
    "$@" || {
    status=$?
    # A run that fails names the lines, also where the report itself went to a file.
    # A function that never ran can miss lines another copy of it ran, so files are named too.
    cargo llvm-cov report --ignore-filename-regex "${IGNORE}" --show-missing-lines |
        awk '/^Uncovered/ { rest = 1 } rest || $1 == "Filename" || (/%/ && $9 > 0)'
    exit "${status}"
}
