# weapon

[![ci](https://github.com/korczis/weapon/actions/workflows/ci.yml/badge.svg)](https://github.com/korczis/weapon/actions/workflows/ci.yml)
[![pages](https://github.com/korczis/weapon/actions/workflows/pages.yml/badge.svg)](https://github.com/korczis/weapon/actions/workflows/pages.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-6d28d9.svg)](LICENSE)
[![category: penetration testing](https://img.shields.io/badge/category-penetration%20testing-db2777.svg)](PAPER.md)

**Your pentest tools, run as one.** `weapon` is a penetration testing tool in Rust. It drives
scanners such as masscan, a software radio and your own scripts from one command line, and opens
all of it to programs over HTTP and to agents over MCP. A scan starts only inside the
addresses, ports, rate and time the client agreed to, and every call is logged.

For your **own** systems, or ones you are contracted to test.

| Project | What it does here |
| --- | --- |
| [masscan](https://korczis.github.io/masscan/) | finds open ports; weapon runs it inside the engagement |
| [waveglass](https://korczis.github.io/waveglass/) | hears what transmits nearby; a server and a library weapon loads |
| [algoglyph](https://korczis.github.io/algoglyph/) | computes the signal inside waveglass |
| [Majordomus](https://majordomus.dev) | holds the work on all of them to its rules |

- **Site:** <https://korczis.github.io/weapon/>, with a recorded scan, papers and labs
- **Joining a tool:** [`docs/federation.md`](docs/federation.md)
- **Paper:** [`PAPER.md`](PAPER.md): threat model, ATT&CK, detections and an audit of the tool against its own claims
- **Talk:** [`TALK.md`](TALK.md)
- **Demo:** [`demo/`](demo/): a run against a synthetic lab without credentials, `just demo`

- **Discovery only reads** the `justfile`, `Cargo.toml` and scripts. A native plugin runs code when
  it is loaded, so none is loaded unless `plugins_dir` names a folder outside the workspace.
- **A recipe gets no more arguments than it takes.** `just` would run a word too many as a second
  recipe; weapon refuses it.
- **Safe by default.** Loopback bind; introspection and orchestration on;
  arbitrary `exec` off unless explicitly enabled *and* protected by a token.
  Every invocation, every exec and every refused request is written to an append-only audit log;
  a read that succeeds is not. The exec gate is proven in Lean4.
- **The HTTP server asks who is calling.** A web page of a foreign origin is refused, and anything
  but a GET or HEAD needs the local token that `weapon serve` makes at each start. Reads need no
  token, and a program that runs as you can read the file it is in.
- **High danger is refused by default.** A capability marked `high`, today those of native plugins
  and the active programs of the arsenal, runs only with `modes.elevated`. Recipes and scripts are
  all marked `medium`, whatever they do.
- **A scan only inside an engagement (ADR 0003).** weapon drives the real masscan server:
  `weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}'`.
  The operator's file (`engagement.example.toml`) says which addresses, ports, rate and time the
  client agreed to, and until when; no request can bring its own. weapon compares the scanner's
  plan with it before the start and the job with the plan after it, cancels on a difference, and
  starts nothing it cannot log. A script of yours that runs a scanner
  by itself is outside this path. What a federated tool does is read from its server's contract, and
  the ordinary path refuses every tool that is not marked read-only or closed to the outside. The decision is proven on a
  model (`lean/Weapon/Egress.lean`).
- **Programs on this machine, in the same engagement.** `weapon arsenal run nmap 192.0.2.0/28 --ports 80,443
  --rate 100 --seconds 60` runs nmap inside the same engagement and only in elevated mode, and hands it the
  permitted addresses, ports and rate. nmap has to hold the rate, and the kernel's repeated SYNs come on
  top of it. A second process of weapon kills nmap when its time is over or when weapon ends. Programs
  start without your environment, configuration and API keys. Passive ones, such as whois and dig, need no
  engagement. Command line only, limits included: [`docs/arsenal.md`](docs/arsenal.md).
- **waveglass and its library.** weapon asks the waveglass radio server what is on the air, and
  loads waveglass's survey library as a WebAssembly module: pinned by hash, importing nothing,
  limited in instructions and memory (`[[library]]`, `weapon library`).
- **Tested on the real programs.** `just neighbours` starts masscan's server and waveglass's and
  runs both paths end to end. Nothing is transmitted.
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
  of the tool against its own safety claims (CORS and the local token, the `sh()` token path, plugin
  loading, `danger`, the log of refusals), the fixes and their limits.

## Architecture

```mermaid
flowchart LR
  subgraph WS["your scripts, recipes and submodules"]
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
new front-end or a new discovery source does not touch the others. How the parts join, and
what stands between a request and its effect: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Quick start

```sh
# from a public checkout: install crates from the public registry
cargo install --path crates/weapon --registry https://github.com/rust-lang/crates.io-index

weapon --root ~/dev discover          # list capabilities as JSON
weapon --root ~/dev serve             # HTTP + Swagger UI at /swagger
weapon --root ~/dev mcp               # MCP over stdio
```

Copy `weapon.example.toml` to `weapon.toml` to configure the root, modes,
federation and the audit log. `WEAPON_ROOT`, `WEAPON_MODULES_DIR`,
`WEAPON_BIND`, `WEAPON_LIVE_ORIGINS`, `WEAPON_MAX_DEPTH`, `WEAPON_EXEC` and `WEAPON_ELEVATED`
override it from the environment. Recipes need just 1.36 or newer.
`exec` mode additionally requires `WEAPON_EXEC_TOKEN` (never store it in a tracked file).
`WEAPON_ELEVATED` permits capabilities marked `high`.

`weapon serve` writes a new local token at each start to `local-token` beside the audit log,
readable by your user alone, and prints that path. `WEAPON_LOCAL_TOKEN` sets the token instead, and
then it is neither written nor printed. With the default configuration, from the folder the server
was started in:

```sh
curl http://127.0.0.1:8787/capabilities      # a read needs no token
curl -H "authorization: Bearer $(cat .weapon/local-token)" \
  -H 'content-type: application/json' http://127.0.0.1:8787/invoke \
  -d '{"id":"local-root-just-test"}'
```

## Surfaces

| Surface | How | Entry points |
| --- | --- | --- |
| CLI | `weapon <cmd>` | `discover`, `list`, `invoke`, `rhai`, `arsenal`, `serve`, `mcp` |
| MCP (stdio) | `weapon mcp` | `weapon_summary/discover/list/describe/invoke/rhai/rhai_check/rhai_functions/exec` |
| HTTP + Swagger | `weapon serve` | `/summary`, `/capabilities`, `/invoke`, `/rhai`, `/rhai/check`, `/rhai/functions`, `/exec`, `/openapi.json`, `/swagger`; `weapon openapi` prints the same document |
| Rhai editor | `weapon serve` | `/editor` in a browser, `/live` as its WebSocket |

## Rhai editor

`weapon serve` carries an editor for its Rhai scripts at `/editor` (`?lang=cs` for Czech). Open the
address the server prints after `editor:`; it brings the local token, which `run` and `save` need.
The editor has highlighting, completion of the capabilities found, faults as you type,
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

The **use cases** (`site/i18n/use-cases/`) and **applications** (`site/i18n/applications/`) are
further entity families: the job a reader brings weapon to do, and the engagement those jobs
compose into. The **services** (`site/i18n/services/`) are what the practice offers a client: what
the client brings and receives, the lawful basis and where the service ends. The navbar's
dropdowns come from `[[menus]]` in `site/i18n/site.toml`: an entry names a family of pages, and its
label and items are derived. Each entity is one file, rendered by
`crates/weapon-site/src/cases.rs` the same way topics are.

A use case is a **paper**: a question, contributions, related work, a model, a method, an
evaluation, limits and verified references, with figures, tables and equations the build numbers,
and a button that prints it as a PDF. `crates/weapon-site/src/paper.rs` refuses one that lacks a
part (rule `project.use-case-is-a-paper`). The measurements the papers report are scripts in
`docs/experiments/`; `just experiments` runs them again and compares them with the published
numbers. An application says where weapon fits and where it does *not*. Every cross-link between a case and an
application is checked both ways, the voice is held to `docs/register.md` (name the failure, prove
the control, state the limit), and the home page routes white, grey and black readings to them.

```sh
just site       # derive, render and check, into site/public
just site-e2e   # both languages in a real browser
```

The look is one file, `styles/theme.css`: colours for light and dark, IBM Plex, corners, focus and
the parts pages are made of. `weapon-site look site` runs with every build and refuses a class, a
style or a colour outside it, and any pair of ink and ground under the contrast of WCAG 2.2 AA. The
landing opens with the live register of this repository; `?cap=<id>` in the address opens an entry.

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
`[[federation]]` in `weapon.toml`; `weapon tools` and `weapon call` then use its tools
([how](docs/federation.md)).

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
  boundary; everything they call is tested.
- **Benchmarks** — `just bench` (Criterion: discovery, slug, filtering, the arsenal).
- **Lean4 proofs** — `just lean` builds `lean/`; the exec safety gate is proven
  (`execAllowed` is off unless the flag is on *and* the token is non-empty), and
  the egress scope gate (`lean/Weapon/Egress.lean`) proves a request is granted
  only when contained in scope, in budget, unexpired and nonce-matching, and
  refused every other way. The cross-layer correlation scoring
  (`lean/Weapon/Correlation.lean`) proves a vendor + time-window join is capped
  at a low confidence and that a wider temporal gap never raises it.
- **Public and clean** — no data of yours is committed; `scripts/lockfile-public.sh`
  refuses any `Cargo.lock` source outside crates.io.
- **End-to-end demo, tested** — `just demo` runs the full flow against a
  generated synthetic lab; `just demo-test` asserts discovery, both Rhai
  pipelines and the audit trail (part of `just verify`).

Run everything with `just verify`.

## Layout

```
crates/weapon-core/   discovery, capability registry, audit, Rhai engine
crates/weapon-arsenal/ the programs of this machine as data, and the gate before them
crates/weapon-flow/   runs one of them, stops it and streams what it does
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
engine is generic: it embeds no data of its user, and client work is never named.

## AI agents

This repository is supervised by Majordomus. An agent starts at [AGENTS.md](AGENTS.md).
