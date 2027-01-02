#!/usr/bin/env bash
# Runs weapon against the real masscan, nmap, waveglass, Majordomus and algoglyph; all but nmap are
# built or downloaded if missing. No packet of a scan leaves the machine.
#
# weapon against the real neighbours: masscan and waveglass (crates/weapon/tests/neighbours.rs),
# majordomus (crates/weapon/tests/majordomus.rs) and algoglyph (crates/weapon/tests/algoglyph.rs).
#
# A program is taken from WEAPON_MASSCAND, WEAPON_WAVEGLASS, WEAPON_MAJORDOMUS and
# WEAPON_ALGOGLYPH_LAB, else built from the pinned submodule under external/ (masscan, waveglass, algoglyph) or installed as a pinned release
# (majordomus). A missing one is an error, never a skip. nmap has to be
# installed; it is asked for this machine only (crates/weapon/tests/arsenal.rs), or for a network inside it
# (scripts/lab.sh), and nothing leaves it. ExifTool, pdftotext, Tesseract and Pandoc read constructed documents
# (crates/weapon/tests/documents.rs). ewfverify, ewfexport and capinfos work on an image and recordings that the
# test makes (crates/weapon/tests/images.rs). PowerShell runs the script that ends one process, on processes that the
# test starts (crates/weapon/tests/measures.rs).
#
# Last, the console of `weapon serve` runs in a browser against the real masscan and algoglyph, and the
# record that its other tests answer with (tests/scanner.json) is compared with the real scanner, and so
# is the recording that the site plays (site/scan-recording.json).
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"

for reader in exiftool pdftotext tesseract pandoc ewfverify ewfexport ewfacquirestream capinfos pwsh; do
    command -v "$reader" || { echo "$reader is missing: docs/cases.md says how to install it" >&2; exit 1; }
done
nmap --version | head -1 || { echo "nmap is missing: install it with brew or apt" >&2; exit 1; }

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

if [ -z "${WEAPON_MAJORDOMUS:-}" ]; then
    # The released binary, pinned to a version; the installer verifies its published SHA-256.
    # Building prismatic-majordomus from source is too heavy for CI, so the release is taken.
    mj_ver="${WEAPON_MAJORDOMUS_VERSION:-1.5.1}"
    mj_home="$root/external/.majordomus"
    if [ ! -x "$mj_home/bin/majordomus" ]; then
        curl -fsSL https://majordomus.dev/install.sh \
            | sh -s -- --version "$mj_ver" --install-dir "$mj_home/bin" --prefix "$mj_home/versions"
    fi
    export WEAPON_MAJORDOMUS="$mj_home/bin/majordomus"
fi
: "${WEAPON_MAJORDOMUS:?names a majordomus binary (install it or set the variable)}"

if [ -z "${WEAPON_ALGOGLYPH_LAB:-}" ]; then
    source_of algoglyph
    # algoglyph has no toolchain pin, so its lab builds under weapon's pinned Rust (rust-toolchain
    # .toml). The CI runner installs the wasm target only for stable, so make sure weapon's
    # toolchain has it too; harmless when it already does (and skipped without rustup, e.g. asdf).
    command -v rustup >/dev/null 2>&1 && rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
    # algoglyph's lab: the capability runtime as a no-imports wasm module (memory capped at 1 GiB).
    # LTO is off here: this is a test fixture, not a shipped artifact, and the lab's own release
    # LTO turns a few-minute build into a ~34-minute one that overruns CI. The module is otherwise
    # the same, and the test asserts a value, not a size.
    CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
        cargo rustc --release --locked --manifest-path external/algoglyph/crates/algoglyph-lab/Cargo.toml \
        --lib --crate-type cdylib --target wasm32-unknown-unknown -- -C link-arg=--max-memory=1073741824
    export WEAPON_ALGOGLYPH_LAB="$root/external/algoglyph/target/wasm32-unknown-unknown/release/algoglyph_lab.wasm"
fi
: "${WEAPON_ALGOGLYPH_LAB:?names algoglyph_lab.wasm}"

cargo test --locked -p weapon --test neighbours -- --ignored "$@"
cargo test --locked -p weapon --test majordomus -- --ignored "$@"
cargo test --locked -p weapon --test algoglyph -- --ignored "$@"
cargo test --locked -p weapon --test arsenal -- --ignored "$@"
cargo test --locked -p weapon --test documents -- --ignored "$@"
cargo test --locked -p weapon --test images -- --ignored "$@"
cargo test --locked -p weapon --test measures -- --ignored "$@"
# Nothing may stand between this line and the next test: that one prints no name of its program, so the site
# takes its result for one of the program named last.
cargo test --locked -p weapon --test flow -- --ignored the_real_nmap_is
# The real masscan and nmap as one flow. Both send, inside a network that this machine makes for them and
# that has no way out; only Linux can make one.
if [ "$(uname)" = Linux ]; then
    flow="$(cargo test --locked -p weapon --test flow --no-run --message-format=json 2>/dev/null \
        | jq -r 'select(.target.name == "flow" and .executable != null) | .executable')"
    # By name, because not every sudo hands the variables on.
    sudo env "PATH=$PATH" "WEAPON_MASSCAND=$WEAPON_MASSCAND" bash scripts/lab.sh "$flow" --ignored --exact the_real_masscan_and_the_real_nmap_are_one_flow
fi
cargo test --locked -p weapon --test examples -- --ignored "$@"
# The one benchmark that needs a neighbour; the job of the others leaves it out.
cargo bench --locked -p weapon-core --bench discovery -- library_survey_frame_1024 --warm-up-time 1 --measurement-time 2 --sample-size 10

bash scripts/site-deps.sh --browser
cargo build --locked -p weapon
# Each has a row on the site, by its name here, and the log says when it passed
# (crates/weapon-site/src/scripts.rs and results.rs).
# Each runs as a command of its own, so that the gates see it; an error stops the script before its line.
passed() {
    echo "passed: $1 in $((SECONDS - began))s"
    began=$SECONDS
}
began=$SECONDS
node tests/scanner-record.mjs --check
passed tests/scanner-record.mjs
node tests/console-record.mjs --check
passed tests/console-record.mjs
node tests/console.neighbours.mjs
passed tests/console.neighbours.mjs
