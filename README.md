# weapon

[![ci](https://github.com/korczis/weapon/actions/workflows/ci.yml/badge.svg)](https://github.com/korczis/weapon/actions/workflows/ci.yml)
[![pages](https://github.com/korczis/weapon/actions/workflows/pages.yml/badge.svg)](https://github.com/korczis/weapon/actions/workflows/pages.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-6d28d9.svg)](LICENSE)
[![category: penetration testing](https://img.shields.io/badge/category-penetration%20testing-db2777.svg)](PAPER.md)

**Your developer workspace is an attack surface.** `weapon`
discovers every capability under a dev tree — `just` recipes, Cargo binaries,
scripts, federated MCP servers — and re-exposes them over **MCP** and an
**OpenAPI/Swagger** API. Capabilities are composed with **Rhai** pipelines:
recon on the offensive side, the same discipline turned to defence.

A research tool for ethical hacking, pure Rust, run on your **own authorized**
systems or ones you are contracted to test.

- **Site:** <https://korczis.github.io/weapon/>
- **Paper:** [`PAPER.md`](PAPER.md) — academic write-up (threat model, ATT&CK,
  detections, responsible-disclosure self-audit).
- **Talk:** [`TALK.md`](TALK.md) — CEH / DEFCON-style session outline.
- **Demo:** [`demo/`](demo/) — reproducible end-to-end run against a **synthetic,
  credential-free** lab, with detections. `just demo` / `just demo-test`.
- **Discovery is read-only** for file sources (it parses `justfile`, `Cargo.toml`
  and scripts); native plugins are the one native-code path and load only on an
  explicit opt-in, never during a scan.
- **Safe by default — with the gaps named.** Loopback bind; introspection and
  orchestration on; arbitrary `exec` off unless explicitly enabled *and*
  token-protected; the exec gate is proven in Lean4. Every invocation and `exec`
  is written to an append-only audit log. The honest limits, tracked in
  [`PAPER.md`](PAPER.md) §6: refused attempts are not yet logged and an
  audit-write failure is not fatal (F5), so the log records actions taken, not a
  fail-closed trail; the `sh()` token is checked by presence, not value (F2); and
  a foreign web page is now refused (`door.rs`), but a local program without a
  token can still drive a running server, since mutating routes are not yet
  authenticated (F1).
- **Egress chokepoint (ADR 0001 §4).** A federated tool that emits packets (a
  masscan scan) is unreachable through the ordinary call path — that path
  refuses it — and reaches the wire only through one scope-gated `emit`, which
  takes an unforgeable `EgressPermit`. The permit's single constructor,
  `egress::authorize`, grants only when the request resolved from the *actual*
  arguments lies inside the operator's signed scope, within its packet-rate and
  deadline budget, unexpired, and bound to that request by a nonce — the
  containment decision is proven in Lean4 (`lean/Weapon/Egress.lean`), and a
  static + runtime negative test proves nothing emits around the gate.
- **Cross-layer correlation, scored against chance (ADR 0001 §3).** weapon can
  join a physical (RF) [`Observation`](crates/weapon-core/src/observation.rs) to
  a network one on device identity through a time window, but a lone vendor +
  time-window coincidence is *capped* at a low confidence
  ([`VENDOR_TIME_CAP`](crates/weapon-core/src/correlation.rs)) — weak evidence
  stays weak — and the join is **refused** outright (not merely scored low) on a
  same-layer pair, a simulated-vs-real mismatch, an unknown time (a replay), or a
  clock error wider than the window. Time proximity can only lower the score,
  never raise it; a join emits nothing. The cap and the time-monotonicity are
  proven in Lean4 (`lean/Weapon/Correlation.lean`). weapon never decodes IQ: a
  physical Observation is *ingested* from a decoded frame, never produced here.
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
| MCP (stdio) | `weapon mcp` | `weapon_summary/discover/list/describe/invoke/rhai/rhai_check/rhai_functions/exec` |
| HTTP + Swagger | `weapon serve` | `/summary`, `/capabilities`, `/invoke`, `/rhai`, `/rhai/check`, `/rhai/functions`, `/exec`, `/openapi.json`, `/swagger` |
| Rhai editor | `weapon serve` | `/editor` in a browser, `/live` as its WebSocket |

## Rhai editor

`weapon serve` carries an editor for its Rhai scripts at <http://127.0.0.1:8787/editor>
(`?lang=cs` for Czech): highlighting, completion of the capabilities found, faults as you type,
run, stop and save. It talks to `/live`, a WebSocket with one JSON object per frame; the protocol
is at the top of `crates/weapon/src/live.rs`. The server accepts its own page only. Name others in
`live_origins` or `WEAPON_LIVE_ORIGINS`, separated by spaces. `sh()` in a script run there needs
exec mode and the caller's token.

```sh
weapon rhai examples/pipelines/count.rhai           # run a script
weapon rhai --check examples/pipelines/count.rhai   # only say whether it parses
```

The examples in `examples/pipelines/` are the editor's own. `node scripts/editor-build.mjs` derives
the files the server embeds (`crates/weapon/assets`), and CI refuses stale ones.

## Website

<https://korczis.github.io/weapon/> in English and <https://korczis.github.io/weapon/cs/> in Czech.
Zola renders it from `site/`, with Flowbite Pro components and Alpine.js. Every text is a pair of
languages in `site/i18n/`; the build refuses one without the other, and a new recipe, script or
server needs its sentence in both. Every tile of the landing leads to a topic (`site/i18n/topics/`):
a page with an abstract, its sources and references and, where one applies, a lab. The tests put
the labs and the Rust code to the same cases (`tests/lab-vectors.json`).

```sh
just site       # derive, render and check, into site/public
just site-e2e   # both languages in a real browser
```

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
`[[federation]]` in `weapon.toml`. `weapon` calls a neighbour's tools live — `weapon tools
<remote>` lists them and `weapon call <remote> <tool>` invokes one over JSON-RPC, and `weapon
react` follows a masscan job and runs bounded, audited Rhai handlers against its events (see
[`docs/reactions.md`](docs/reactions.md)). What it does not yet do is re-expose those tools as
first-class invocable capabilities on its own MCP/HTTP surface — there a federated endpoint
shows up only as an informational capability, so `weapon invoke` does not proxy to it.

Fetch only the submodules you need:

```sh
git clone https://github.com/korczis/weapon
cd weapon
git submodule update --init external/algoglyph external/masscan external/waveglass
```

A fetched submodule is also scanned by discovery, so its recipes and scripts become
capabilities that `weapon invoke` can run.

## Quality bar (enforced from day one)

- **Line-coverage gate (target 100%)** — `just coverage` / CI gate (`cargo
  llvm-cov --fail-under-lines 100`). Documented exemptions: `crates/weapon/src/main.rs`
  (argument parsing and the stdin/stdout + socket bootstrap) and the `dlopen` FFI
  boundary; everything they call is tested. The gate is green on CI — 100% of
  lines outside those two exemptions are covered.
- **Benchmarks** — `just bench` (Criterion: discovery, slug, filtering).
- **Lean4 proofs** — `just lean` builds `lean/`; the exec safety gate is proven
  (`execAllowed` is off unless the flag is on *and* the token is non-empty), and
  the egress scope gate (`lean/Weapon/Egress.lean`) proves a request is granted
  only when contained in scope, in budget, unexpired and nonce-matching, and
  refused every other way. The cross-layer correlation scoring
  (`lean/Weapon/Correlation.lean`) proves a vendor + time-window join is capped
  at a low confidence and that a wider temporal gap never raises it.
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
external/             pinned submodules: algoglyph, masscan, waveglass, majordomus
demo/                 end-to-end demo: a synthetic lab, Rhai pipelines, detections
scripts/              coverage and lockfile gates
PAPER.md              academic working paper
TALK.md               CEH / DEFCON-style talk outline
```

## Licence & scope

MIT. This is a research tool for your own authorized environment. The published
engine is generic: it embeds no workspace data, and client work is never named.

## AI agents

This repository is supervised by Majordomus. An agent starts at [AGENTS.md](AGENTS.md).
