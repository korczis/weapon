#!/usr/bin/env bash
# Refuse any Cargo.lock source outside the public crates.io registry.
#
# This repository is public. A local build can route crate downloads through a
# private mirror; if a mirror host ever leaked into Cargo.lock it would publish
# an internal address. This gate fails closed without printing any offending URL.
set -euo pipefail

LOCK="${1:-Cargo.lock}"
if [[ ! -f "$LOCK" ]]; then
    echo "lockfile-public: $LOCK not found" >&2
    exit 1
fi

# Every `source = ...` line must be the public crates.io index.
bad=$(grep -E '^source = ' "$LOCK" | grep -vc 'registry+https://github.com/rust-lang/crates.io-index' || true)
if [[ "$bad" -ne 0 ]]; then
    echo "lockfile-public: FAIL — $bad source line(s) outside crates.io" >&2
    exit 1
fi

# Belt and braces: no private host markers anywhere in the lock.
if grep -Eq '\.ts\.net|\.local|(^|[^0-9])100\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\.' "$LOCK"; then
    echo "lockfile-public: FAIL — private host marker in lockfile" >&2
    exit 1
fi

echo "lockfile-public: OK — crates.io only"
