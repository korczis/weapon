#!/usr/bin/env bash
# Builds this website: reads the capabilities, renders both languages with Zola, compiles the styles
# and checks the result.
#
# Build the site into site/public: the one build, run by `just site`, by CI on every change
# and by the deploy. It fails when a word lacks a language or the result is not whole. In CI it also
# demands the results of every test (evidence/); on a workstation without them the pages say so.
set -euo pipefail

cd "$(dirname "$0")/.."
SHA="${GITHUB_SHA:-$(git rev-parse HEAD)}"
CAPS="target/capabilities.json"
OPENAPI="target/openapi.json"
ASSETS="site/static/assets"

bash scripts/site-deps.sh

mkdir -p target "$ASSETS/vendor"
cargo run -q -p weapon -- --config site/weapon.site.toml --root . discover > "$CAPS"
cargo run -q -p weapon -- --config site/weapon.site.toml --root . openapi > "$OPENAPI"
cargo run -q -p weapon-site -- data "$CAPS" site "$SHA" "$(date -u +%FT%TZ)" "$OPENAPI" \
    evidence ${CI:+demanded}
node scripts/calls.mjs

node scripts/editor-build.mjs ${CI:+--check}
node scripts/cards.mjs --check
node --test --test-reporter=spec tests/cards.test.mjs
rm -rf "$ASSETS/files"
mkdir -p "$ASSETS/files"
cp node_modules/@fontsource/ibm-plex-{sans-condensed,sans,mono}/files/ibm-plex-*-latin{,-ext}-{400,600,700}-normal.woff2 "$ASSETS/files/"
cp node_modules/alpinejs/dist/cdn.min.js "$ASSETS/vendor/alpine.min.js"
cp node_modules/flowbite/dist/flowbite.min.js "$ASSETS/vendor/flowbite.min.js"
cp node_modules/cytoscape/dist/cytoscape.min.js "$ASSETS/vendor/cytoscape.min.js"
cp node_modules/elkjs/lib/elk.bundled.js "$ASSETS/vendor/elk.bundled.js"
node_modules/.bin/tailwindcss --input styles/app.css --output "$ASSETS/site.css" --minify

ZOLA="$(bash scripts/zola.sh)"
"$ZOLA" --root site build --force
# The step that marks Rhai is tested here, line by line, because no page may go out unmarked.
node --test --test-reporter=spec --experimental-test-coverage --test-coverage-lines=100 \
    --test-coverage-include=site/editor/rhai.mjs --test-coverage-include=scripts/site-highlight.mjs \
    tests/highlight.test.mjs
node scripts/site-highlight.mjs site/public
cargo run -q -p weapon-site -- set site
cargo run -q -p weapon-site -- check site
cargo run -q -p weapon-site -- look site
