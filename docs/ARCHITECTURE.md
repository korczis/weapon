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
scripts and Rhai pipelines; a native plugin loads only from a folder the operator names outside the tree
([`discovery.rs`](../crates/weapon-core/src/discovery.rs),
[`plugin.rs`](../crates/weapon-core/src/plugin.rs)).

**Operations** are declared once, in [`operations.rs`](../crates/weapon-core/src/operations.rs). They
reach the joined servers and the libraries, or judge what they are given: `tools`, `call`, `scan`,
`jobs`, `records`, `engagement`, `stop`, `events`, `compare`, `library`, `correlate` and `react`. Each
has a name, one English sentence, an effect (`read`, `change` or `emit`), the JSON Schema of its input with
an example, and the function that runs it. An operation answers once; the events of a scan are read
page by page with `events`, and the socket `/live` [tells them as they come](federation.md#following-a-scan)
([`follow.rs`](../crates/weapon/src/follow.rs)).

**The arsenal** is a third, smaller list: the programs of this machine that weapon starts itself, in
[`catalog.rs`](../crates/weapon-arsenal/src/catalog.rs). Its passive programs are reached from
the command line only, with `weapon arsenal`, which tells the events while the program runs
([`arsenal.md`](arsenal.md)). An active one is also a scanner, `local:nmap`, on every surface, and
`local:flow` joins scanners in a line ([`flows.md`](flows.md)).

| Surface | From the operations | Written by hand |
| --- | --- | --- |
| HTTP and OpenAPI | the operations' routes, their schemas and `x-effect` | the routes over capabilities, Rhai, exec, the editor and the console |
| MCP | one `weapon_*` tool for each operation, with its hints | the tools over capabilities, `rhai` and `exec` |
| WebMCP, `/console` | the same `weapon_*` tools of the operations, as `tools/list` tells them | how the interface of the browser is called |
| Rhai | `operate(name, input)` reaches all of them | `list`, `count`, `invoke`, `sh`, `log`, `print` |
| Browser, `/console` | a form for each operation, from its schema | the views that plan, follow and compare scans |
| Command line | the commands call the operations | the arguments of each command |

## The agent of a browser

[WebMCP](https://webmachinelearning.github.io/webmcp/) lets a page offer tools to an agent that runs in
the reader's browser. The page `/console` offers the operations that way
([`webmcp.js`](../crates/weapon/assets/webmcp.js)). Such an agent acts with the token of the page and also
reads what scanned hosts wrote, so a banner could try to give it orders. That decided the following:

- **Only the operations are offered.** The page has a form for each of them, and an agent gets no more than
  the forms give. `exec`, Rhai (its `sh()` starts programs) and `invoke` are not offered.
  The list comes from `tools/list`; a test names every tool that is left out, with its reason.
- **What reads runs at once. The rest waits for a person.** `call`, `stop` and the start of a `scan` show on
  the page what the agent sends, with **Allow this once** and **Refuse**. The first button opens a
  second after the panel appears, and a press made by a script of the page does not count.
- **A scan starts only from a plan.** The agent has to plan exactly the same action first; one plan allows
  one start.
- **The server decides as always.** A call is the request the form sends: same door, token, `allow`,
  engagement and audit log. The log calls it `webmcp`. That name is the client's own word, so nothing is
  allowed or refused by it.
- **Every answer says that it is untrusted**, in the tool's hints and in the answer itself.
- **Nothing is offered without a connection.** The tools go when the connection does, and what waits is
  refused. Without the token they are listed, and each call is refused.
- **The public site offers nothing**, because it has no server.

This holds an agent that uses the tools. It does not hold one that also moves the mouse in your browser: it
can press **Allow** as it can press **Start**. What bounds that one is what bounds you: the engagement and
`allow`.

The specification names `window.toolManager`. The Chrome that CI runs (153) has `document.modelContext` instead, behind a
flag or an origin trial. The page knows both, and says so when the browser has neither. The tests
call the second in a real browser, and the call shown on the page is the one for Chrome 155 and newer; the first has only a stand-in that takes what the specification says.

## What each neighbour does

Each is a project of its own, with its own licence and its own rules. [Joining
one](federation.md) is configuration: the address of its server, or the command that weapon
[starts it by](federation.md#a-server-that-is-a-program).

- **masscan** finds open ports. Its scans run as jobs, and [reactions](reactions.md) can follow them.
- **waveglass** receives radio. weapon calls it as a server, or loads its survey library into itself.
- **algoglyph** computes: graphs, statistics, signal processing. weapon loads its lab as a
  library, and [`compare`](federation.md#comparing-two-scans) has it group the hosts of a scan.
- **majordomus** keeps rules, gates and records, for weapon's own repository too.

## What stands between a request and its effect

1. **The door.** A request that names a foreign web page as its origin is refused, and every HTTP
   request other than GET or HEAD needs the local token (ADR
   [0004](adr/0004-local-token-and-elevated-mode.md)). A GET without `Origin` is answered, and only reads. The command line and `weapon mcp`,
   which speaks over stdio, have no door: whoever starts them is already your user.
2. **The modes.** `introspect` says what may be seen; `orchestrate`, `exec` and `elevated` say what may
   run. An operation that runs and shows a neighbour or the engagement needs the first two. A script that
   may run ends at the bounds of `[script]`, and when its caller goes away; a scan whose caller is gone is
   not started. A recipe, whose arguments `just` puts into a shell, gets plain words only, unless exec mode
   is on and its token shown.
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
(`Basic`), the scope of a scan (`Egress`), the networks a program of the arsenal gets once the excluded
addresses are cut out (`Exclusion`), the hosts one scanner hands to the next (`Flow`), the bounds on
reactions (`Guard`), the origins of web pages (`Live`), the effect of a joined server's tool and the modes
an operation needs (`Tools`), the cap on a correlation's score
(`Correlation`), the difference of two scans (`Findings`) and a follow that goes on after a lost
connection (`Follow`). The proofs are about the models. The cases of
[`tests/proof-cases.json`](../tests/proof-cases.json) are written by the models, by each of them, and
put to their Rust code, so a constant or a comparison that changes on one side fails. A model that
shares no case is refused. For `Egress` an [exhaustive comparison](experiments/scope-gate/README.md)
also runs the Rust code against plain sets of addresses. What no case touches is compared by a reader.

## From a sentence to its test

The site shows what its sentences rest on. `crates/weapon-site` reads the tests, theorems and
experiments from their sources (`suites.rs`) and how they ended from the logs that the jobs of the same
CI run kept (`results.rs`). The two have to hold the same tests, so neither a new test nor a lost line
goes unnoticed. A text names a test, and the page of its suite lists the sentences that do.

A result says how it was won: on the real code, with the real neighbour, with a stand-in, for a model,
or measured. It says that the test passed before this version was published. It does not say that the
sentence follows from the test, which a reviewer judges, or that anything was tried on a reader's
network.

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

- A way for a neighbour to pass a radio observation in. `weapon correlate` judges a pair that a person or a
  script wrote ([`correlation.rs`](../crates/weapon-core/src/correlation.rs)).
- Typed boxes joined by wires in a visual editor, and the passive programs of the arsenal on HTTP, MCP
  and Rhai.
- Defaults, units and conflicts of parameters in the operations' schemas.
- A command line derived from the operations.
- Lookups in public registers, proposed in ADR [0005](adr/0005-osint-tool-contract.md).
