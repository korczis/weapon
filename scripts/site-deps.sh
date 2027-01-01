#!/usr/bin/env bash
# Installs the locked packages of this website from the public registry, and on request a browser
# for its tests.
#
# Install the site's locked dependencies from the public registry, never from a machine's own
# mirror. With `--browser` also fetch the Chromium the browser tests use, where this OS has one.
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ ! -x node_modules/.bin/tailwindcss || package-lock.json -nt node_modules/.package-lock.json ]]; then
    # Two distinct empty files: npm refuses one file as both configurations.
    CONF="$(mktemp -d)"
    trap 'rm -rf "$CONF"' EXIT
    : > "$CONF/user"
    : > "$CONF/global"
    npm ci --ignore-scripts --no-audit --no-fund --userconfig "$CONF/user" \
        --globalconfig "$CONF/global" --registry https://registry.npmjs.org
fi

if [[ "${1:-}" == "--browser" ]]; then
    CLI=node_modules/playwright-core/cli.js
    node "$CLI" install chromium-headless-shell || node "$CLI" install chromium \
        || echo "site-deps: no Chromium for this OS; the tests use the installed Chrome"
fi
