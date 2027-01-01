#!/usr/bin/env bash
# Says which tool a recipe lacks before it starts, and how to get it, so that nothing stops halfway.
#
# Usage: bash scripts/need.sh cargo node
# `site` stands for the built site. Every missing one is told, and the exit code is then 1.
set -euo pipefail
cd "$(dirname "$0")/.."

lacks=0
for name in "$@"; do
    how=""
    case "$name" in
        site)
            [ -f site/public/index.html ] || { echo "the site is not built; run \`just site\` first" >&2; lacks=1; }
            continue ;;
        cargo) how="install Rust through https://rustup.rs" ;;
        cargo-llvm-cov) how="run \`cargo install cargo-llvm-cov\`" ;;
        lake) how="install Lean through https://github.com/leanprover/elan" ;;
        node | npm) how="install Node 22 or newer from https://nodejs.org" ;;
        nmap) how="install it with brew or apt" ;;
        majordomus) how="install it from https://majordomus.dev" ;;
        *) echo "need.sh does not know how to get \`$name\`" >&2; exit 2 ;;
    esac
    command -v "$name" >/dev/null 2>&1 && continue
    echo "\`$name\` is not on PATH; $how" >&2
    lacks=1
done
exit "$lacks"
