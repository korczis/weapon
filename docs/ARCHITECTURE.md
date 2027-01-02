# How weapon fits together

*[Česky](ARCHITECTURE.cs.md)*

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
scripts and Rhai pipelines, and it runs nothing. A native plugin is known from the file beside its library,
in a folder the operator names outside the tree; only a call opens the library
([`discovery.rs`](../crates/weapon-core/src/discovery.rs),
[`plugin.rs`](../crates/weapon-core/src/plugin.rs)). Each capability has the hash of what defines it
([`justfile.rs`](../crates/weapon-core/src/justfile.rs) takes recipes apart) and a danger with its reasons: signs in
the text, where what is not read or not understood is one as well ([`signs.rs`](../crates/weapon-core/src/signs.rs)), then the operator's word
([`risk.rs`](../crates/weapon-core/src/risk.rs)). Before a call its files are read again.
What a capability does is read from its own file ([`says.rs`](../crates/weapon-core/src/says.rs)): the first comment of a
script or a pipeline, the comment above a recipe, the `description` of a crate. Every surface shows it as
`untrusted_text`, one short line without control characters, because whoever can write the file wrote it. It
is no instruction, and no danger is judged by it.

**Operations** are declared once, in [`operations.rs`](../crates/weapon-core/src/operations.rs). They
reach the joined servers and the libraries, or judge what they are given: `tools`, `find_tools`, `read_tools`, `call`, `scan`,
`jobs`, `records`, `engagement`, `stop`, `events`, `compare`, `library`, `lookup`, `correlate`, `react` and `audit`; or they keep a case: `cases`, `open_case`, `case`,
`add_evidence`, `evidence`, `read_evidence`, `take_over`, `working_copy`, `source`, `state`, `review`, `report`, `gather`, `handle`, `witness`, `export_case`, `measure`, `measure_state` and `forget_case`.
`providers` tells the state of the programs, libraries and joined servers and asks none of them ([`providers.rs`](../crates/weapon-core/src/providers.rs)).
Two read the workspace: `manifest` and `drift` ([`manifest.rs`](../crates/weapon-core/src/manifest.rs)). Each
has a name, one English sentence, an effect (`read`, `change` or `emit`), the JSON Schema of its input with
an example, and the function that runs it. An operation answers once; the events of a scan are read
page by page with `events`, and the socket `/live` [tells them as they come](federation.md#following-a-scan)
([`follow.rs`](../crates/weapon/src/follow.rs)).

**The arsenal** is a third, smaller list: the programs of this machine that weapon starts itself, in
[`catalog.rs`](../crates/weapon-arsenal/src/catalog.rs). `weapon arsenal` runs them and
tells the events while the program runs ([`arsenal.md`](arsenal.md)); the operation `lookup` asks a
passive one on every surface. An active one is also a scanner, `local:nmap`, on every surface, and
`local:flow` joins scanners in a line ([`flows.md`](flows.md)).

**The cases** hold what a client handed over and what is said about it. `weapon-cases` judges what may be added and
writes one folder per case beside the audit log; the operations on it live in
[`cases.rs`](../crates/weapon-core/src/cases.rs), which asks for the mode and writes the log first ([`cases.md`](cases.md)). [`evidence.rs`](../crates/weapon-core/src/evidence.rs) holds those that lead to an
export, and `weapon-verify` is the program of its recipient, which takes no code from the others.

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
   is on and its token shown. A capability marked `high` waits for `elevated`, and one whose caller expects
   another hash is refused.
3. **The effect.** `call` runs a tool that changes something only when the configuration allows it, and
   never one that may reach the network.
4. **The engagement.** `scan` and the active programs of the arsenal run only inside the operator's
   engagement: targets, ports, rate, time.
5. **The audit log.** The intent is written first; if it cannot be written, nothing starts. A second line says
   how it ended ([more](#the-audit-log)).

The engagement covers these two and nothing else. The passive programs of the arsenal, such as `whois`,
ask third parties without it. **A recipe, a script or a compiled program
of yours that touches a network is not checked against it.** weapon starts it like any other program, so
what it reaches is your responsibility.

Lean proves models of these decisions, in [`lean/Weapon/`](../lean/Weapon): the exec mode
(`Basic`), the scope of a scan (`Egress`), the networks a program of the arsenal gets once the excluded
addresses are cut out (`Exclusion`), the hosts one scanner hands to the next (`Flow`), the bounds on
reactions (`Guard`), the origins of web pages (`Live`), the effect of a joined server's tool and the modes
an operation needs (`Tools`), the approval of such a tool with the length of a page of tools (`Catalogue`), the cap on a correlation's score
(`Correlation`), the difference of two scans (`Findings`), a follow that goes on after a lost
connection (`Follow`), how the danger of a capability is settled once its signs are given (`Danger`), the
chain of the audit log (`Log`), the review of a case with what several runs say together (`Cases`), what a recipient may conclude from an export (`Evidence`), when a program of the arsenal starts (`Arsenal`), whose right is in force (`Who`), what the log tells of a provider (`Seen`), what may be entered of the material of a case (`Handling`), when a disk image is whole and may be copied (`Images`), and when a measure on a device may be sent once more (`Measures`). The proofs are about the models. The cases of
[`tests/proof-cases.json`](../tests/proof-cases.json) are written by the models, by each of them, and
put to their Rust code, so a constant or a comparison that changes on one side fails. A model that
shares no case is refused. For `Egress` an [exhaustive comparison](experiments/scope-gate/README.md)
also runs the Rust code against plain sets of addresses. What no case touches is compared by a reader.

## The audit log

One line of JSON for each record, in [`audit.rs`](../crates/weapon-core/src/audit.rs):

```json
{"action":"invoke","caller":"mcp","detail":{"args":[],"id":"local-root-just-test"},"n":12,"prev":"9c1f…","salt":"51d0…","ts":"…"}
{"action":"end","caller":"mcp","detail":{"exit":0,"ms":41},"n":13,"of":"e07a…","prev":"e07a…","salt":"c8b2…","ts":"…"}
```

- **An end for each beginning.** What starts something writes its line first and a second one when it is over:
  `of` is the hash of the first, `exit` the exit code or `error` the kind of the error, `ms` the duration, missing where another process had to write the end, and `cut`
  whether a part of the output is missing, where somebody looked. The rest are counts and the id of a job. Neither the
  output nor the text of an error is written, because either can hold the words of a scanner; the text is in the
  answer. The action is `end`, or `arsenal.end`, `flow.end` and `follow.end`. A panic of weapon leaves an end as
  well. A scan at a joined scanner ends for the log when the scanner has answered the start; the job goes on there.
- **A chain.** `n` counts the lines and `prev` is the SHA-256 of the line before, its line break included:
  `tail -n 1 .weapon/audit.jsonl | shasum -a 256` gives the `prev` of the next one. A line that cannot be read, such
  as one that a crash cut, is covered together with the line before it, or, at the beginning of the file, by the
  first line after it. In a log from before the chain, it begins with the first new line.
- **A salt.** Each line holds random bits from the system, which no answer hands out. `weapon audit` tells hashes, and without the
  salt a caller could try inputs until one fits the hash of somebody else's line.
- **A lock.** The file is locked from the reading of the last line to the end of the new one. A call waits a few
  seconds at most and then does not start; a stop waits half a second and is then sent without its line. A file that
  was moved away meanwhile gets no line any more. A pipe that nobody reads is given up in the same time. At the HTTP
  door four strangers at most wait for the log at once, and the others are only counted.
- **A server that is told to stop.** On SIGTERM and Ctrl-C `weapon serve` and `weapon mcp` start nothing more and ask
  the programs they run to end, with all that those started in their process group. When a program ends, what is
  left of its group is killed. After two seconds they kill all that is left, after another one they write "weapon was
  stopped" as the end of whatever still has none, such as a call to a neighbour, whose work may go on there. The
  exit code is 0, or 1 when the server had already failed, as when nobody reads the answers of `weapon mcp`.
- **A run that is kept as a job**, a flow or a program of the arsenal, belongs to a process of its own, its keeper
  ([`keep.rs`](../crates/weapon-flow/src/keep.rs)). The line between the two is one word. The keeper judges the
  run first, for a flow by asking every scanner for its plan, says that it is ready, and waits. The one that asked
  answers `go`, unless it was told to stop. Before the word the run belongs to the one that asked: when that one is
  told to stop, or ends in any way, the keeper ends too, writes the ends of what it had asked, and nothing starts.
  After the word the run has begun. It goes on without the server, as [ADR 0009](adr/0009-a-flow-is-a-scanner.md) says, and `weapon stop` ends it.
- **An end that the log did not take**, because another process held it for longer than the end waits, is kept in
  memory and written before the next line of this process, or when the server stops, with `late`: its time is that
  of the writing. At most 64 are kept, and `ends_lost` in the next one says how many more there were. A command that
  ends meanwhile, or a weapon that is killed, loses them.
- **What has no line of its own.** The run of a plain Rhai script, by `weapon rhai`, `/rhai`, `/live` or `weapon_rhai`, has none, neither
  for its beginning nor for its end. Each capability, command line and call to a neighbour that it makes has its
  two lines. A saved script that is run as a capability has the two lines of `invoke`.
- **What is too long.** A line has a greatest length, `MOST_LINE`. A request that would need a longer one does not start and leaves a `refused` line with its length.
- **`weapon audit`** ([`chain.rs`](../crates/weapon-core/src/chain.rs)) reads the log line by line: whether the chain is
  whole, how often it breaks, where and why, what began and has no end, the ends that belong to no beginning or to
  one that had its end, the lines from before the chain, those that cannot be read, and the hash of the last line. A
  break hides no later one. It also counts the lines that are older than the one before, as after a clock that was
  set back. One check runs at a time in a server, and it ends when its caller goes or the time of its script is over. With `--hash` or `--line` it also says whether the log still holds a line that you noted,
  and from which line on nothing before that one has changed. It exits 0 when the chain is whole, 1 when it is
  broken, the noted line is not held or the log cannot be read, and 3 when no line has a number or some cannot be read.
- **`weapon audit --witness`** has each `[[witness]]` with a `command` sign the number of lines and the hash of the last,
  with the statement, the program and the check of a case ([ADR 0023](adr/0023-an-export-is-verified-without-weapon.md)).
  Without a `case`, the operation `witness` does the same on the other surfaces, and `--signed FILE` takes a text that
  somebody signed by hand. The statements lie beside the log in `<audit_log>.statements`. `audit` then tells
  the last line that one of them `confirmed`, by whom, when and how many lines came `after`. One that the log
  contradicts is told in `denied`, the state is `broken`, and nobody is asked to sign that log again. Only statements with the right
  signature count. A witness that is away is told and stops nothing.
- **Moving the log away.** Its name in a statement is the hash of the first line of its chain. A new file is thus another log, and no
  witness says that the old one became shorter. Move `<audit_log>.statements` with the old file to check it later.
  Until then `audit` counts the logs that the statements there are about in `other_logs`. Whoever rewrites the log from the first line makes another log too. It has no confirmation, and nothing contradicts it.

**What it does not show.** Without a hash that was noted elsewhere, a cut end, a deleted file, a rewritten file and
a changed last line do not show. Whoever can write the file can do each of these, and the chain is whole after the next call or says `none`:

- write a new chain from any line on, cut the end off, or delete the file, after which a new one begins;
- change the last line, or overwrite it with something that cannot be read;
- take the numbers off all lines, so that the log looks like one from before the chain. `none` therefore means not
  checked, and has an exit code of its own.

Have a witness sign, or note `last.hash` from time to time where they cannot write (it is null for a line without a salt, whose hash could
give away what stands in it), or send the lines to another machine. There is no key,
because it would lie beside the file.

- A line is handed to the system and not forced to the disk. When the power fails, the last lines can be lost, and
  the chain is whole without them.
- A beginning without an end may be a run that still goes on, a weapon that was killed (SIGKILL), whose terminal was
  closed or that crashed, or an end that could not be written. The check cannot tell which. A program that weapon
  ran can go on after that, because nothing ends it.
- A device or a pipe as the log has no chain. A pipe takes only a line up to `PIPE_BUF` whole, whose size is the system's
  (`getconf PIPE_BUF /` tells it), and longer ones of several writers would mix. A call whose line would be longer does not start
  there and leaves a `refused` line with its length; an end that is longer keeps its reason and says `shortened`.
- The lines of an older weapon carry no number. Where one writes to the same file, the chain breaks and begins again.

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
proofs, the benchmarks and the papers' experiments, then the site, then on main the deploy and a check of production.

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
- Typed boxes joined by wires in a visual editor.
- Defaults, units and conflicts of parameters in the operations' schemas.
- A command line derived from the operations.
- A contract of its own for lookups in public registers, proposed in ADR [0005](adr/0005-osint-tool-contract.md).
  A lookup of a joined server is open since ADR [0020](adr/0020-a-joined-lookup-is-named.md).
