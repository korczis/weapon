# weapon — task runner. `just` lists recipes.
set shell := ["bash", "-euo", "pipefail", "-c"]

# Lists every recipe of the repository with its description. It is what a bare just command runs.
default:
    @just --list

# Compiles the whole Rust workspace, tests and benchmarks included, without running any of them.
build:
    @bash scripts/need.sh cargo
    cargo build --workspace --all-targets

# Runs the unit and integration tests of every crate in the workspace.
test:
    @bash scripts/need.sh cargo
    cargo test --workspace

# Checks the formatting and runs clippy over the whole workspace, treating every warning as an error.
lint:
    @bash scripts/need.sh cargo
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings

# Runs the line-coverage gate the way CI does, so that an untested line is found before the push.
coverage:
    @bash scripts/need.sh cargo cargo-llvm-cov
    bash scripts/coverage.sh

# Measures identifiers, discovery, filters, scripts, scope checks, the audit log, comparing scans, a library, cutting out addresses, open ports, cases and operations.
bench:
    @bash scripts/need.sh cargo
    cargo bench -p weapon-core -p weapon-arsenal -p weapon-cases

# Checks the proofs in Lean with the script that CI runs: no unfinished proof, no axiom of ours, the same cases as the Rust code.
lean:
    @bash scripts/need.sh lake
    bash scripts/lean.sh
    bash scripts/lean-refusals.sh

# Runs the check that both lockfiles name public registries only. Run it before every push.
lockfile-public:
    bash scripts/lockfile-public.sh

# Writes the lists in the documents that the program can print, then checks the documents against it.
docs:
    @bash scripts/need.sh cargo
    bash scripts/docs.sh --write

# `just generate --check` asks every check instead; `--all` takes also what needs Lean, the real neighbours or
# some minutes. The list is scripts/gates/generated.json.

# Writes again what a program writes here, or with --check says what is out of date. What needs Lean, neighbours or Majordomus also takes --all beside --write or --check.
generate *options="--write":
    @bash scripts/need.sh node
    node scripts/gates/generated.mjs {{options}}

# Checks the documents against the program and changes nothing. It fails on a stale list or a dead link.
docs-check:
    @bash scripts/need.sh cargo
    bash scripts/docs.sh --check

# Makes git run the checks of this repository before every commit and push of your clone.
hooks:
    @bash scripts/need.sh majordomus node cargo
    git config core.hooksPath .githooks

# Builds this website into the public folder with the script CI uses. CI also demands the results of every test and refuses stale editor files.
site:
    @bash scripts/need.sh cargo node npm
    bash scripts/site-build.sh

# Checks the built website: both languages on every page, links, titles, descriptions and structured data.
site-check:
    @bash scripts/need.sh cargo site
    cargo run -q -p weapon-site -- check site

# Clicks through the built website in a real browser, in both languages, on a phone and on a desktop.
site-e2e:
    @bash scripts/need.sh node site
    node tests/site.e2e.mjs

# Tests the gates themselves, then compares the CI model with the workflows and every feature with its surfaces.
gates:
    @bash scripts/need.sh node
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

# Runs the site audit on the built website and refuses every fault that is not in its shrinking baseline.
site-audit:
    @bash scripts/need.sh node site
    node scripts/gates/site-audit.mjs

# Tells whether a commit is on main, served by production and verified there. Anything else is not done.
done commit="HEAD":
    @bash scripts/need.sh node
    node scripts/gates/done.mjs {{commit}}

# Tests weapon against the real masscan, nmap, waveglass, Majordomus and algoglyph, a whole scan and a radio included.
neighbours:
    @bash scripts/need.sh cargo node nmap
    bash scripts/neighbours.sh

# Plays the whole demonstration, from discovery to the audit log, against a synthetic lab it generates first.
demo: build
    bash demo/e2e.sh

# Checks the demonstration: discovery, the pipelines and the audit log must all give the expected result.
demo-test: build
    bash demo/tests/e2e.test.sh

# Deletes the generated demonstration lab from the build folder. It touches nothing outside that folder.
demo-clean:
    rm -rf target/weapon-lab

# Runs the measurements of the use-case papers again and compares them with the published numbers.
experiments: build
    @bash scripts/need.sh node
    bash scripts/experiments.sh

# scripts/gates/ci-model.mjs compares it with ci/gates.yaml.

# Runs most local gates in turn, from formatting to the experiments, as the last step before a push. The benchmarks and the real neighbours have recipes of their own.
verify: lint test coverage lean lockfile-public site gates site-e2e site-audit demo-test experiments
    @echo "weapon: all gates green"

# Prints every capability found under a folder as JSON. The folder is this repository unless you name another.
discover root=".":
    @bash scripts/need.sh cargo
    cargo run -q -p weapon -- --root {{root}} discover

# Starts the HTTP server with OpenAPI and the Rhai editor. It listens on loopback unless configured otherwise and asks for a local token before it runs anything.
serve root="~/dev":
    @bash scripts/need.sh cargo
    cargo run -p weapon -- --root {{root}} serve

# Starts the MCP server on standard input and output, so that an agent can list and invoke capabilities.
mcp root="~/dev":
    @bash scripts/need.sh cargo
    cargo run -p weapon -- --root {{root}} mcp
