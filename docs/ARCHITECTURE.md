# How weapon fits together

This page says how the parts join. The commands and the configuration stand in the
[README](../README.md), the reasons in the [decision records](adr/), and the limits of every safety
claim in [`PAPER.md`](../PAPER.md) §6. What does not exist yet is in the last section.

```mermaid
flowchart TB
  subgraph IN["what weapon can use"]
    L["your recipes, scripts<br/>and plugins"]
    F["joined servers over MCP<br/>masscan, waveglass, majordomus"]
    W["libraries inside weapon<br/>waveglass survey, algoglyph lab"]
    P["installed programs<br/>nmap, whois, dig"]
  end
  L --> R["capability registry"]
  F --> O["operations"]
  W --> O
  P --> N["arsenal"]
  R & O & N --> G["modes, engagement, limits"]
  G --> S["command line, HTTP, MCP, Rhai"]
  G --> A[/"audit log"/]
```

## Two registries and a list of programs

**Capabilities** are found, not declared. Discovery reads the tree and lists recipes, Cargo binaries,
scripts and Rhai modules; a native plugin loads only from a folder the operator names outside the tree
([`discovery.rs`](../crates/weapon-core/src/discovery.rs),
[`plugin.rs`](../crates/weapon-core/src/plugin.rs)).

**Operations** are declared once, in [`operations.rs`](../crates/weapon-core/src/operations.rs). They
reach the joined servers and the libraries: `tools`, `call`, `scan`, `jobs`, `records`, `engagement`,
`stop`, `events`, `compare` and `library`. Each has a name, one English sentence, an effect (`read`, `change` or `emit`), the JSON Schema of its input with
an example, and the function that runs it. An operation answers once; the events of a scan are read
page by page with `events`, and the socket `/live` [tells them as they come](federation.md#following-a-scan)
([`follow.rs`](../crates/weapon/src/follow.rs)).

**The arsenal** is a third, smaller list: the programs of this machine that weapon starts itself, in
[`catalog.rs`](../crates/weapon-arsenal/src/catalog.rs). It is reached from the command line only, with
`weapon arsenal`, and tells its events while the program runs ([`arsenal.md`](arsenal.md)).

| Surface | From the operations | Written by hand |
| --- | --- | --- |
| HTTP and OpenAPI | the operations' routes, their schemas and `x-effect` | the routes over capabilities, Rhai, exec, the editor and the console |
| MCP | one `weapon_*` tool for each operation, with its hints | the tools over capabilities, `rhai` and `exec` |
| Rhai | `operate(name, input)` reaches all of them | `list`, `count`, `invoke`, `sh`, `log`, `print` |
| Browser, `/console` | a form for each operation, from its schema | the views that plan, follow and compare scans |
| Command line | the commands call the operations | the arguments of each command |

## What each neighbour does

Each is a project of its own, with its own licence and its own rules. [Joining
one](federation.md) is configuration.

- **masscan** finds open ports. Its scans run as jobs, and [reactions](reactions.md) can follow them.
- **waveglass** receives radio. weapon calls it as a server, or loads its survey library into itself.
- **algoglyph** computes: graphs, statistics, signal processing. weapon loads its lab as a
  library, and [`compare`](federation.md#comparing-two-scans) has it group the hosts of a scan.
- **majordomus** keeps rules, gates and records, for weapon's own repository too.

## What stands between a request and its effect

1. **The door.** A foreign web page is refused, and every HTTP request other than GET or HEAD needs the
   local token (ADR [0004](adr/0004-local-token-and-elevated-mode.md)). The command line and `weapon mcp`,
   which speaks over stdio, have no door: whoever starts them is already your user.
2. **The modes.** `introspect` says what may be seen; `orchestrate`, `exec` and `elevated` say what may
   run.
3. **The effect.** `call` runs a tool that changes something only when the configuration allows it, and
   never one that may reach the network.
4. **The engagement.** `scan` and the active programs of the arsenal run only inside the operator's
   engagement: targets, ports, rate, time.
5. **The audit log.** The intent is written first; if it cannot be written, nothing starts.

The engagement covers these two and nothing else. The passive programs of the arsenal, such as `whois`,
ask third parties without it. **A recipe, a script or a compiled program
of yours that touches a network is not checked against it.** weapon starts it like any other program, so
what it reaches is your responsibility.

Lean proves models of these decisions, in [`lean/Weapon/`](../lean/Weapon): the exec mode
(`Basic`), the scope of a scan (`Egress`), the bounds on reactions (`Guard`), the origins of web pages
(`Live`), the cap on a correlation's score (`Correlation`), the difference of two scans (`Findings`) and
a follow that goes on after a lost connection (`Follow`). The proofs are about the models. The
cases of [`tests/proof-cases.json`](../tests/proof-cases.json) are put to the models of `Basic`,
`Correlation`, `Guard` and `Live` and to their Rust code, so a constant or a comparison that changes on
one side fails. For `Egress` an [exhaustive comparison](experiments/scope-gate/README.md) runs the Rust
code against plain sets of addresses. `Findings` and
`Follow` have unit tests of the same facts, and nobody but a reader compares their models.

## How a change reaches the site

One workflow, `ci`, leads from the tests to the live site: the Rust gates, the real neighbours, the
proofs and the papers' experiments, then the site, then on main the deploy and a check of production.

- Nothing goes live whose tests did not pass, and no older commit replaces a newer site.
- Two merges in a row end with the newer one. The older run may stop at its deploy; its commit goes
  live with the newer.
- **Known choice: without the owner's iMac nothing is deployed.** The experiments need macOS and run only
  there, and the site waits for them as for every other test. While that machine is offline, a run
  waits for it. Publishing papers whose results were not measured again would be the alternative.

What each step refuses is in [`.ai/repo/ci/`](../.ai/repo/ci/README.md).

## Not built

- A surface for joining a radio observation with a network one. The function exists in
  [`correlation.rs`](../crates/weapon-core/src/correlation.rs), with low confidence by design; nothing
  calls it.
- Typed boxes joined by wires in a visual editor, and the arsenal on HTTP, MCP and Rhai.
- Defaults, units and conflicts of parameters in the operations' schemas.
- A command line derived from the operations.
- Lookups in public registers, proposed in ADR [0005](adr/0005-osint-tool-contract.md).
