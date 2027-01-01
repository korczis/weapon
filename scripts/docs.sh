#!/usr/bin/env bash
# Compares the documents with the program: links, paths, commands, options, variables and the lists
# the program can print.
#
# The documents against the program: links, paths, commands, options, recipes, variables, examples
# and the lists the program prints; and every setting, in the example and in the documents. `--write` renews those lists first. Run by the hooks, by
# `just docs`, `just docs-check` and, inside `cargo test`, by CI. The rule is
# `.ai/repo/rules/project/documents-follow-the-code.v1.md`.
set -euo pipefail

cd "$(dirname "$0")/.."
if [[ "${1:-}" == "--write" ]]; then
    export WEAPON_DOCS=write
fi
exec cargo test --locked --quiet -p weapon --test docs --test settings
