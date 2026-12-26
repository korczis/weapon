# weapon

[![ci](https://github.com/korczis/weapon/actions/workflows/ci.yml/badge.svg)](https://github.com/korczis/weapon/actions/workflows/ci.yml)
[![pages](https://github.com/korczis/weapon/actions/workflows/pages.yml/badge.svg)](https://github.com/korczis/weapon/actions/workflows/pages.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-6d28d9.svg)](LICENSE)

**A CEH / purple-team toolkit for an authorized dev workspace.** `weapon`
discovers every capability under a dev tree — `just` recipes, Cargo binaries,
scripts, federated MCP servers — and re-exposes them over **MCP** and an
**OpenAPI/Swagger** API. Capabilities are composed with **Rhai** pipelines:
recon on the offensive side, the same discipline turned to defence.

A research tool for ethical hacking, pure Rust, run on your **own authorized**
systems or ones you are contracted to test.

- **Site:** <https://korczis.github.io/weapon/>
- **Discovery is read-only.** It parses files; it never executes anything.
- **Safe by default.** Loopback bind; introspection and orchestration on;
  arbitrary `exec` off unless explicitly enabled *and* protected by a token.
  Every invocation and exec is written to an append-only audit log. The exec
  gate is proven in Lean4.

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

`weapon` does not re-implement its neighbours. Each one stays its own process, reached over
MCP, and its source is pinned as a git submodule under `external/`:

| Submodule | What it brings |
| --- | --- |
| [`external/algoglyph`](https://github.com/korczis/algoglyph) | algorithm kernels as MCP tools |
| [`external/masscan`](https://github.com/korczis/masscan) | port scans as jobs, over MCP and an HTTP API, inside an operator's scope |
| [`external/waveglass`](https://github.com/korczis/waveglass) | receive-only software-defined radio, over MCP |
| [`external/majordomus`](https://github.com/korczis/prismatic-majordomus) | supervisory control layer (several GB of history) |

A submodule is a pinned source, not a connection: configure the running server under
`[[federation]]` in `weapon.toml`. Federated endpoints are listed today; `weapon` does not
call their tools yet.

Fetch only the submodules you need:

```sh
git clone https://github.com/korczis/weapon
cd weapon
git submodule update --init external/algoglyph external/masscan external/waveglass
```

A fetched submodule is also scanned by discovery, so its recipes and scripts become
capabilities that `weapon invoke` can run.

## Quality bar (enforced from day one)

- **100% line coverage** — `just coverage` / CI gate (`cargo llvm-cov
  --fail-under-lines 100`). The single documented exemption is `crates/weapon/src/main.rs`
  (argument parsing and the stdin/stdout + socket bootstrap); everything it calls
  is tested.
- **Benchmarks** — `just bench` (Criterion: discovery, slug, filtering).
- **Lean4 proofs** — `just lean` builds `lean/`; the exec safety gate is proven
  (`execAllowed` is off unless the flag is on *and* the token is non-empty).
- **Public and clean** — no workspace data is committed; `scripts/lockfile-public.sh`
  refuses any `Cargo.lock` source outside crates.io.

Run everything with `just verify`.

## Layout

```
crates/weapon-core/   discovery, capability registry, audit, Rhai engine
crates/weapon/        CLI + MCP (stdio) + HTTP (OpenAPI/Swagger)
lean/                 Lean4 specification and proofs
site/                 GitHub Pages site (Flowbite-style, Alpine, Cytoscape, ECharts, p5, Mermaid)
external/             pinned submodules: algoglyph, masscan, waveglass, majordomus
scripts/              coverage and lockfile gates
```

## Licence & scope

MIT. This is a research tool for your own authorized environment. The published
engine is generic: it embeds no workspace data, and client work is never named.

## AI agents

This repository is supervised by Majordomus. An agent starts at [AGENTS.md](AGENTS.md).
