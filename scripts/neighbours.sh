#!/usr/bin/env bash
# weapon against the real masscan and the real waveglass (crates/weapon-core/tests/neighbours.rs).
#
# A program is taken from WEAPON_MASSCAND and WEAPON_WAVEGLASS, else built from the pinned
# submodule under external/. A missing one is an error, never a skip. Nothing is transmitted.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"

source_of() {
    [ -e "external/$1/.git" ] || git submodule update --init --depth 1 "external/$1"
}

if [ -z "${WEAPON_MASSCAND:-}" ]; then
    source_of masscan
    make -C external/masscan -j4 >/dev/null
    cargo build --release --locked --manifest-path external/masscan/rust/Cargo.toml -p masscand
    export WEAPON_MASSCAND="$root/external/masscan/rust/target/release/masscand"
    export PATH="$root/external/masscan/bin:$PATH"
fi
if [ -z "${WEAPON_WAVEGLASS:-}" ]; then
    source_of waveglass
    # waveglass follows the current stable Rust, weapon and masscan pin theirs.
    export RUSTUP_TOOLCHAIN="${WEAPON_WAVEGLASS_RUST:-stable}"
    cargo build --release --locked --manifest-path external/waveglass/native/server/Cargo.toml
    export WEAPON_WAVEGLASS="$root/external/waveglass/native/server/target/release/waveglass"
    # Installed, it finds its data beside itself; built here, it has to be told.
    export WAVEGLASS_ROOT="$root/external/waveglass"
    export WEAPON_WAVEGLASS_CONTRACT="$root/external/waveglass/server/mcp.json"
    cargo rustc --release --locked --manifest-path external/waveglass/native/survey/Cargo.toml \
        --lib --crate-type cdylib --target wasm32-unknown-unknown
    export WEAPON_WAVEGLASS_SURVEY="$root/external/waveglass/native/survey/target/wasm32-unknown-unknown/release/waveglass_survey.wasm"
    unset RUSTUP_TOOLCHAIN
fi
: "${WEAPON_WAVEGLASS_CONTRACT:?names the server/mcp.json of that waveglass}"
: "${WEAPON_WAVEGLASS_SURVEY:?names its survey.wasm}"

cargo test --locked -p weapon-core --test neighbours -- --ignored "$@"
