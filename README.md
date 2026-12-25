# weapon

[![ci](https://github.com/korczis/weapon/actions/workflows/ci.yml/badge.svg)](https://github.com/korczis/weapon/actions/workflows/ci.yml)
[![pages](https://github.com/korczis/weapon/actions/workflows/pages.yml/badge.svg)](https://github.com/korczis/weapon/actions/workflows/pages.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-6d28d9.svg)](LICENSE)
[![category: penetration testing](https://img.shields.io/badge/category-penetration%20testing-db2777.svg)](PAPER.md)

> **Penetration-testing software.** An extensible offensive-security toolkit for
> authorized engagements — recon and orchestration of a developer workspace's
> capabilities, scriptable with Rhai, driveable by an agent over MCP.

**A CEH / pen-test extensible Swiss-army knife for the developer workspace.**
`weapon` discovers every capability under a dev tree — `just` recipes, Cargo
binaries, scripts, federated MCP servers — and re-exposes them over **MCP**, an
**OpenAPI/Swagger** API and a CLI, composable with **Rhai** pipelines and
extensible with native plugins. Pure Rust, one static binary.

Read adversarially it is a study of the *post-access* phase: the developer
machine as attack surface, and agent-driven living-off-the-land over the tooling
a team already trusts. Run it on your **own machines or an authorized engagement
with scope** — never against a person or a system you are not cleared to test.

- **Site:** <https://korczis.github.io/weapon/>
- **Paper:** [`PAPER.md`](PAPER.md) — academic write-up (threat model, ATT&CK,
  detections, responsible-disclosure self-audit).
- **Talk:** [`TALK.md`](TALK.md) — CEH / DEFCON-style session outline.
- **Demo:** [`demo/`](demo/) — reproducible end-to-end run against a **synthetic,
  credential-free** lab, with detections. `just demo` / `just demo-test`.
- **Discovery is read-only** for file sources (it parses `justfile`, `Cargo.toml`
  and scripts); native plugins are the one native-code path and load only on an
  explicit opt-in, never during a scan.
- **Safe by default.** Loopback bind; introspection and orchestration on;
  arbitrary `exec` off unless explicitly enabled *and* protected by a token.
  Every invocation and exec is written to an append-only audit log. The exec
  gate is proven in Lean4.
- **Threat model & self-audit.** See [`PAPER.md`](PAPER.md) §6 for a frank audit
  of the tool against its own safety claims (CORS, the `sh()` token path, plugin
  loading) and the fixes.

## Architecture

```mermaid
flowchart LR
  subgraph WS["workspace + submodules"]
    J[just recipes]
    C[cargo binaries]
    S[scripts]
  end
  J & C & S --> D[discovery<br/>read-only]
  D --> R[(capability registry)]
  R --> RH[Rhai pipelines]
  R --> MCP[[MCP stdio]]
  R --> HTTP[[OpenAPI / Swagger]]
  R -. advertise .-> FED{{federated MCP:<br/>majordomus · algoglyph · …}}
  RH --> A[/audit log/]
```

One core (`weapon-core`), two front-ends and a Rhai layer (`weapon`). Adding a
new front-end or a new discovery source does not touch the others.

## Quick start

```sh
# from a public checkout: install crates from the public registry
cargo install --path crates/weapon --registry https://github.com/rust-lang/crates.io-index

weapon --root ~/dev discover          # list capabilities as JSON
weapon --root ~/dev serve             # HTTP + Swagger UI at /swagger
weapon --root ~/dev mcp               # MCP over stdio
```

Copy `weapon.example.toml` to `weapon.toml` to configure the root, modes,
federation and the audit log. Every value has a `WEAPON_*` environment override.
`exec` mode additionally requires `WEAPON_EXEC_TOKEN` (never store it in a file).

## Surfaces

| Surface | How | Entry points |
| --- | --- | --- |
| CLI | `weapon <cmd>` | `discover`, `list`, `invoke`, `rhai`, `serve`, `mcp` |
| MCP (stdio) | `weapon mcp` | `weapon_summary/discover/list/describe/invoke/rhai/exec` |
| HTTP + Swagger | `weapon serve` | `/summary`, `/capabilities`, `/invoke`, `/rhai`, `/exec`, `/openapi.json`, `/swagger` |

## Federation and submodules (DRY)

`weapon` does not re-implement its neighbours; it **federates** them. Related
modules are vendored as git submodules under `modules/` and advertised as MCP
endpoints:

- [`modules/majordomus`](https://github.com/korczis/prismatic-majordomus) — supervisory control layer
- [`modules/algoglyph`](https://github.com/korczis/algoglyph) — algorithm visualizations and MCP tools

Clone with submodules only when you need them (histories are large):

```sh
git clone https://github.com/korczis/weapon
git -C weapon submodule update --init --depth 1 modules/algoglyph
```

**Planned integrations** (same pattern — one submodule + one federation entry):
`waveglass` (browser SDR), `masscan` (scan orchestration MCP), `prismatic`
(platform). Each is discovered or federated through the existing registry; no
engine change is required.

## Quality bar (enforced from day one)

- **Line-coverage gate (target 100%)** — `just coverage` / CI gate (`cargo
  llvm-cov --fail-under-lines 100`). Documented exemptions: `crates/weapon/src/main.rs`
  (argument parsing and the stdin/stdout + socket bootstrap) and the `dlopen` FFI
  boundary; everything they call is tested. *Current measured coverage is 92.35%*
  (the tree did not compile its tests before); closing the gap to the enforced
  100% is tracked work.
- **Benchmarks** — `just bench` (Criterion: discovery, slug, filtering).
- **Lean4 proofs** — `just lean` builds `lean/`; the exec safety gate is proven
  (`execAllowed` is off unless the flag is on *and* the token is non-empty).
- **Public and clean** — no workspace data is committed; `scripts/lockfile-public.sh`
  refuses any `Cargo.lock` source outside crates.io.
- **End-to-end demo, tested** — `just demo` runs the full flow against a
  generated synthetic lab; `just demo-test` asserts discovery, both Rhai
  pipelines and the audit trail (part of `just verify`).

Run everything with `just verify`.

## Layout

```
crates/weapon-core/   discovery, capability registry, audit, Rhai engine
crates/weapon/        CLI + MCP (stdio) + HTTP (OpenAPI/Swagger)
lean/                 Lean4 specification and proofs
site/                 GitHub Pages site (Flowbite-style, Alpine, Cytoscape, ECharts, p5, Mermaid)
demo/                 end-to-end demo: synthetic lab, Rhai pipelines, detections
modules/              vendored submodules (federated)
scripts/              coverage and lockfile gates
PAPER.md              academic working paper
TALK.md               CEH / DEFCON-style talk outline
```

## Licence & scope

MIT. This is a research tool for your own authorized environment. The published
engine is generic: it embeds no workspace data, and client work is never named.
