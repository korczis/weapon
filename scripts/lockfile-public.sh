#!/usr/bin/env bash
# Refuses a lockfile that names any registry but the public ones, so that no private address is
# published.
#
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

# The npm lockfile is published too: a private npm mirror in ~/.npmrc writes its
# host into package-lock.json `resolved` URLs on install. Every resolved URL must
# be a public registry, and no private host marker may appear anywhere in it.
NPM_LOCK="package-lock.json"
if [[ -f "$NPM_LOCK" ]]; then
    npm_bad=$(grep -E '"resolved":' "$NPM_LOCK" \
        | grep -vcE '"resolved": "https://registry\.(npmjs\.org|yarnpkg\.com)/' || true)
    if [[ "$npm_bad" -ne 0 ]]; then
        echo "lockfile-public: FAIL — $npm_bad npm resolved URL(s) outside the public registry" >&2
        exit 1
    fi
    if grep -Eq '\.ts\.net|\.local|(^|[^0-9])100\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\.' "$NPM_LOCK"; then
        echo "lockfile-public: FAIL — private host marker in $NPM_LOCK" >&2
        exit 1
    fi
fi

echo "lockfile-public: OK — crates.io and the public npm registry only"
