#!/usr/bin/env bash
# Enforce the site's SEO / social / meta bar. Runs in CI before publishing and
# locally via `just`. Fail-closed: any missing requirement stops the build.
set -euo pipefail

SITE="${1:-site}"
IDX="$SITE/index.html"
fail=0
need() { if ! grep -qiF "$1" "$IDX"; then echo "site-check: MISSING in index.html: $1" >&2; fail=1; fi; }
need_file() { if [[ ! -s "$SITE/$1" ]]; then echo "site-check: MISSING file: $1" >&2; fail=1; fi; }

[[ -f "$IDX" ]] || { echo "site-check: no $IDX" >&2; exit 1; }

# Core meta
need '<meta name="viewport"'
need '<title>'
need 'name="description"'
need 'rel="canonical"'
need 'name="theme-color"'

# Open Graph
need 'property="og:title"'
need 'property="og:description"'
need 'property="og:type"'
need 'property="og:url"'
need 'property="og:image"'
need 'property="og:image:width"'
need 'property="og:image:height"'
need 'assets/og.png'

# Twitter / X
need 'name="twitter:card"'
need 'name="twitter:title"'
need 'name="twitter:image"'

# Structured data
need 'application/ld+json'

# Required site files
need_file assets/og.png
need_file robots.txt
need_file sitemap.xml
need_file llms.txt
need_file 404.html
need_file assets/alpine.min.js

# OG image must be a real raster (social scrapers reject SVG)
if command -v file >/dev/null 2>&1; then
  if ! file "$SITE/assets/og.png" | grep -qi 'PNG image'; then
    echo "site-check: assets/og.png is not a PNG" >&2; fail=1
  fi
fi

if [[ "$fail" -ne 0 ]]; then
  echo "site-check: FAILED" >&2
  exit 1
fi
echo "site-check: OK — meta, Open Graph, Twitter, JSON-LD and site files present"
