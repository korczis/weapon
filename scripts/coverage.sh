#!/usr/bin/env bash
# Runs every Rust test and refuses the change when a line outside the listed exemptions was not
# executed.
#
# 100% line-coverage gate.
#
# Documented exemptions (the only two):
#   1. crates/weapon/src/main.rs — argument parsing and the stdin/stdout + socket
#      bootstrap wiring. Everything it calls (serve_on, mcp::run, handlers, the
#      core) is covered by tests.
#   2. crates/weapon-core/src/plugin_ffi.rs — the unsafe dlopen boundary. What
#      a library can do wrong there needs one compiled for each fault; the test
#      native_plugin.rs builds a good one, and all parsing lives in plugin.rs,
#      which is fully tested.
# Benchmarks are not production code and are excluded too.
#
# Then the parts inside the covered lines: scripts/gates/regions.mjs refuses one that no test ran and
# that scripts/gates/regions.json does not list.
set -euo pipefail

IGNORE='(crates/weapon/src/main\.rs|crates/weapon-core/src/plugin_ffi\.rs|/benches/)'

# The examples in the documentation, among them what must not compile. llvm-cov leaves them out.
cargo test --workspace --doc

echo "weapon coverage gate: 100% of the lines (ignoring ${IGNORE})"
cargo llvm-cov --workspace \
    --ignore-filename-regex "${IGNORE}" \
    --fail-under-lines 100 \
    "$@" || {
    status=$?
    # A run that fails names the lines, also where the report itself went to a file.
    # A function that never ran can miss lines another copy of it ran, so files are named too.
    cargo llvm-cov report --ignore-filename-regex "${IGNORE}" --show-missing-lines |
        awk '/^Uncovered/ { rest = 1 } rest || $1 == "Filename" || (/%/ && $9 > 0)'
    exit "${status}"
}

parts="${CARGO_TARGET_DIR:-target}/regions.json"
cargo llvm-cov report --json --ignore-filename-regex "${IGNORE}" --output-path "${parts}"
node scripts/gates/regions.mjs "${parts}"
