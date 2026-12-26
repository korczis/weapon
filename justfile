# weapon — task runner. `just` lists recipes.
set shell := ["bash", "-euo", "pipefail", "-c"]

# List recipes.
default:
    @just --list

# Build the whole workspace.
build:
    cargo build --workspace --all-targets

# Run the test suite.
test:
    cargo test --workspace

# Formatting + clippy as a hard gate (CI runs this).
lint:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings

# 100% line coverage gate (main.rs is the one documented exemption).
coverage:
    bash scripts/coverage.sh

# Criterion benchmarks for the core.
bench:
    cargo bench -p weapon-core

# Build the Lean4 proofs.
lean:
    cd lean && lake build

# Refuse any Cargo.lock entry outside the public registries.
lockfile-public:
    bash scripts/lockfile-public.sh

# Enforce the site's meta / Open Graph / SEO bar.
site-check:
    bash scripts/site-check.sh site

# Derive the site's capability data from this repo + its submodules.
site-data:
    mkdir -p site/data
    cargo run -q -p weapon -- --root . discover > site/data/capabilities.json
    @echo "wrote site/data/capabilities.json"

# Build the public site locally: derive data, compile Tailwind 4 + Flowbite 4 CSS,
# generate one page per capability + the sitemap. Installs from the PUBLIC npm
# registry only (public-repo lockfile hygiene). The self-hosted runner has no npm,
# so CI ships the committed CSS and regenerates the entity pages from the derived
# data with node (built-ins only); keep this recipe and CI in step.
site: site-data
    npm install --no-audit --no-fund --registry https://registry.npmjs.org
    node_modules/.bin/tailwindcss --input styles/app.css --output site/assets/app.css --minify
    node build-tools/gen-pages.mjs
    @echo "built site/ (CSS + entity pages + sitemap)"

# End-to-end demo against a generated, synthetic, author-owned lab.
demo: build
    bash demo/e2e.sh

# Assertions over the demo flow (discovery, pipelines, audit). Fail-closed.
demo-test: build
    bash demo/tests/e2e.test.sh

# Remove the generated demo lab.
demo-clean:
    rm -rf target/weapon-lab

# Full local verification, mirroring CI.
verify: lint test coverage lean lockfile-public site-check site-data demo-test
    @echo "weapon: all gates green"

# Discovery / servers (local use).
discover root=".":
    cargo run -q -p weapon -- --root {{root}} discover

serve root="~/dev":
    cargo run -p weapon -- --root {{root}} serve

mcp root="~/dev":
    cargo run -p weapon -- --root {{root}} mcp
