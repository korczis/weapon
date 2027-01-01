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
    cargo bench -p weapon-core -p weapon-arsenal -p weapon-cases

# Build the Lean4 proofs and refuse a gap, an axiom of our own or a model that answers otherwise.
lean:
    bash scripts/lean.sh
    bash scripts/lean-refusals.sh

# Refuse any Cargo.lock entry outside the public registries.
lockfile-public:
    bash scripts/lockfile-public.sh

# Write the lists in the documents that the program can print, then judge the documents.
docs:
    bash scripts/docs.sh --write

# Write again what a program writes: scripts/gates/generated.json. `just generate --check` asks every
# check instead; `--all` takes also what needs Lean, the real neighbours or some minutes.
generate *options="--write":
    node scripts/gates/generated.mjs {{options}}

# Judge the documents against the program: links, paths, commands, options, variables, lists.
docs-check:
    bash scripts/docs.sh --check

# Run the gates on every commit and push of this clone.
hooks:
    git config core.hooksPath .githooks

# Build the site as CI does: derive, compile, render both languages with Zola, check.
site:
    bash scripts/site-build.sh

# Check the built site: both languages on every page, links, SEO.
site-check:
    cargo run -q -p weapon-site -- check site

# Click through the built site in a real browser, in both languages.
site-e2e:
    node tests/site.e2e.mjs

# Judge the gates themselves, the CI model and the features against every surface, on a built site.
gates:
    node --test --test-reporter=spec --experimental-test-coverage --test-coverage-include=scripts/gates/*.mjs --test-coverage-lines=100 tests/gates.test.mjs
    node scripts/gates/ci-model.mjs
    node scripts/gates/proofs.mjs
    node scripts/gates/rules.mjs
    node scripts/gates/generated.mjs
    node scripts/gates/numbers.mjs
    node scripts/gates/translations.mjs
    node scripts/gates/papers.mjs
    node scripts/gates/uses.mjs
    node scripts/gates/read.mjs
    node scripts/gates/existence.mjs
    node scripts/gates/operations.mjs

# Audit the built site as CI does before a deploy.
site-audit:
    node scripts/gates/site-audit.mjs

# Is a commit on main, served and verified? Exit 0 yes, 10 not yet, 12 could not tell.
done commit="HEAD":
    node scripts/gates/done.mjs {{commit}}

# weapon against the real masscan, nmap, waveglass, Majordomus and algoglyph. No scan leaves the machine.
neighbours:
    bash scripts/neighbours.sh

# End-to-end demo against a generated, synthetic, author-owned lab.
demo: build
    bash demo/e2e.sh

# Assertions over the demo flow (discovery, pipelines, audit). Fail-closed.
demo-test: build
    bash demo/tests/e2e.test.sh

# Remove the generated demo lab.
demo-clean:
    rm -rf target/weapon-lab

# The measurements of the use-case papers, run again and compared with what they publish.
experiments: build
    bash scripts/experiments.sh

# What CI runs, but for the benchmarks, the real neighbours and production: scripts/gates/ci-model.mjs
# compares it with ci/gates.yaml.
verify: lint test coverage lean lockfile-public site gates site-e2e site-audit demo-test experiments
    @echo "weapon: all gates green"

# Discovery / servers (local use).
discover root=".":
    cargo run -q -p weapon -- --root {{root}} discover

serve root="~/dev":
    cargo run -p weapon -- --root {{root}} serve

mcp root="~/dev":
    cargo run -p weapon -- --root {{root}} mcp
