# weapon

*[Česky](README.cs.md)*

[![ci](https://github.com/korczis/weaponized/actions/workflows/ci.yml/badge.svg)](https://github.com/korczis/weaponized/actions/workflows/ci.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-6d28d9.svg)](LICENSE)
[![category: penetration testing](https://img.shields.io/badge/category-penetration%20testing-db2777.svg)](PAPER.md)

**Your pentest tools, run as one.** `weapon` is a penetration testing tool in Rust. It drives
scanners such as masscan, a software radio and your own scripts from one command line, and opens
all of it to programs over HTTP and to agents over MCP. A scan you ask weapon for starts
only inside the addresses, ports, rate and time the client agreed to, and what weapon runs is logged.
[A recipe of yours that starts a scanner by itself](docs/federation.md#limits) is not held to them.

For your **own** systems, or ones you are contracted to test.

| Project | What it does here |
| --- | --- |
| [masscan](https://korczis.github.io/masscan/) | finds open ports; weapon runs it inside the engagement |
| [waveglass](https://korczis.github.io/waveglass/) | hears what transmits nearby; a server and a library weapon loads |
| [algoglyph](https://korczis.github.io/algoglyph/) | computes the signal inside waveglass, and groups the hosts of a scan |
| [Majordomus](https://majordomus.dev) | holds the work on all of them to its rules |

- **Site:** <https://weaponized.dev/>, with a recorded scan, papers and labs
- **Joining a tool:** [`docs/federation.md`](docs/federation.md)
- **Paper:** [`PAPER.md`](PAPER.md): threat model, ATT&CK, detections and an audit of the tool against its own claims
- **Talk:** [`TALK.md`](TALK.md)
- **Demo:** [`demo/`](demo/): a run against a synthetic lab without credentials, `just demo`

- **Discovery only reads** the `justfile`, `Cargo.toml` and scripts. A native plugin is known from the
  JSON file beside its library. The library is opened only by a call, in elevated mode, and only from a
  folder outside the workspace that `plugins_dir` names.
- **What a workspace offers can be compared.** `weapon manifest` lists every capability with its danger
  and the SHA-256 of what defines it, and says what it does not cover. `weapon drift before.json` tells
  what was added, removed or changed since, and which part changed. `weapon invoke --expect <sha256> <id>`
  runs nothing when the definition is another one ([ADR 0013](docs/adr/0013-danger-follows-the-text.md)).
- **What stands behind weapon is told without asking it.** `weapon providers` lists the programs, libraries and
  joined servers with a separate answer for installed, configured, pinned and allowed, and with the last time
  each answered or failed, according to the audit log ([ADR 0019](docs/adr/0019-the-state-of-a-provider-is-not-one-word.md)).
- **A recipe gets no more arguments than it takes.** `just` would run a word too many as a second
  recipe; weapon refuses it.
- **A recipe's arguments are plain words.** `just` writes them into the text of a shell. weapon
  passes only ASCII letters, digits and `_-.,:/@+`, with no dash first, and refuses the rest. Another
  word needs exec mode and its token: `x-weapon-token` over HTTP, `token` over MCP. Scripts,
  binaries and plugins get their arguments as a list, which no shell reads.
- **Safe by default.** Loopback bind; introspection and orchestration on;
  arbitrary `exec` off unless explicitly enabled *and* protected by a token.
  Every invocation, every exec and every refusal of a gate is written to an append-only audit log, and
  so is every call to a joined server or library. A successful read of weapon's own registry is not, nor is a
  request that weapon cannot read or that names an operation it does not know. An invocation
  that is turned down is logged as `refused`, an unknown capability too, and an input that cannot be read
  leaves nothing of itself in the log. What was started leaves a second line with its exit code or error and
  its duration. The lines form a chain of hashes, and `weapon audit` says where it breaks. Without a hash that was
  noted elsewhere, a cut end, a deleted file, a rewritten file and a changed last line do not show, so keep the hash of the last line where
  nobody who can write the file reaches it, or let a witness on another machine sign it with `weapon audit --witness`. Only your user can read the file. A flood of callers without a
  token is only counted after 60 a minute. The exec gate is proven in Lean4.
- **The HTTP server asks who is calling.** A request that names a web page of a foreign origin
  is refused, and anything but a GET or HEAD needs the local token that `weapon serve` makes at each
  start. A request without `Origin` is let in: a program sends none, and neither does a browser that
  only loads a picture. Reads need no token, and a program that runs as you can read the file it is in.
- **High danger is refused by default.** A capability marked `high` runs only with `modes.elevated`:
  native plugins, the active programs of the arsenal, and every recipe and script whose text or whose
  files show a sign: `git push`, `sudo`, `rm` outside a build folder, a download that is run, or a call
  that weapon does not understand. The refusal names the line, and the file that a text runs. A `deploy`
  recipe of your own, as it is now, is opened by `[danger."<id>"]` with a `level`, a `why` and its
  `sha256` in the configuration, or for one start by `WEAPON_ELEVATED=1`. One that was not read
  whole, for example because it starts `make` or `npm`, is opened by elevated mode only.
- **The mark is help for you and no boundary.** weapon reads it from the text and can miss a script that
  does harm. `medium` means: no listed sign in a text that weapon could follow, which is no proof that it
  does no harm. The boundaries are the exec token, elevated mode and the engagement. A saved Rhai
  script is always `medium`: it gets no shell, and each call it makes is judged on its own.
- **Code that weapon does not read is named, not judged.** A program that weapon does not know, a `.mjs`,
  a Cargo binary, and what `cargo test`, `make` or `npm test` start is `medium` and stands in
  `unread_code` of the list, the manifest and the log. Whoever can write a program into the workspace is
  not stopped by this. Commands in quotes are still looked for there, so a `.mjs` with `exec('git push')` is
  `high`. `unread_code = "high"` under `[danger]` closes all of it.
- **A scan asked of weapon only inside an engagement (ADR 0003).** weapon drives the real masscan server:
  `weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}'`.
  It needs a running masscan server and a configuration, see [docs/federation.md](docs/federation.md).
  The operator's file (`engagement.example.toml`) says which addresses, ports, rate and time the
  client agreed to, and until when; no request can bring its own. weapon compares the scanner's
  plan with it before the start and the job with the plan after it, asks the scanner to cancel on a
  difference, and starts nothing it cannot log. A script of yours that runs a scanner
  by itself is outside this path. What a federated tool does is read from its server's contract. The
  ordinary path runs a tool that only reads, runs one that changes its own server when it stands in
  `allow`, and refuses every other; tests hold that. Proven on a model (`lean/Weapon/Egress.lean`)
  is the check of a scan's addresses, rate, length and expiry, and of the planned addresses. Ports, the
  rate in the plan and `offline` are held by tests.
- **A scan followed while it runs (ADR 0007).** `weapon events masscan <job> --follow` prints each event
  as it comes, and `/live` tells it to a browser. A lost connection goes on from its cursor,
  and when a restart of the scanner lost events, the end says so.
  `weapon jobs`, `weapon records` and `weapon stop` list the jobs, read what one found and ask to end one.
- **Two scans compared (ADR 0006).** `weapon compare masscan <earlier job> <later job>` says which
  ports opened and closed, and which hosts answered alike: the same certificate, or the same open
  ports. Scans that weapon starts ask for no certificates, so their hosts are grouped by ports. weapon reads the records from masscan and refuses a list with a gap; algoglyph groups the
  hosts and sees numbers only, never an address or a text of a host
  ([how](docs/federation.md#comparing-two-scans)).
- **Programs on this machine, in the same engagement.** `weapon arsenal run nmap 192.0.2.0/28 --ports 80,443
  --rate 100 --seconds 60` runs nmap inside the same engagement and only in elevated mode, and hands it the
  permitted addresses, ports and rate. nmap has to hold the rate, and the kernel's repeated SYNs come on
  top of it. A second process of weapon kills nmap when its time is over or when weapon ends. As
  `weapon scan nmap` it runs as a job, with the same operations as masscan on every surface, and goes on
  when the weapon that asked for it ends, until its time is over or it is stopped. Programs
  start without your environment, configuration and API keys. Passive ones, such as whois and dig, need no
  engagement and are asked over HTTP, MCP and Rhai too, with `weapon lookup`.
  jq has no target: `weapon arsenal local jq filter=.name input=people.json` works on your own file, from the
  command line only, and the filter reads nothing else. Limits included: [`docs/arsenal.md`](docs/arsenal.md).
- **Scanners in a line.** A flow hands the hosts masscan finds to nmap while masscan still runs. A finding
  opens nothing: it picks a host among those that were asked for (`lean/Weapon/Flow.lean`), and every job
  spends a permit of its own: [`docs/flows.md`](docs/flows.md).
- **A case from the material to the report.** `weapon case` keeps what a client handed over under its SHA-256, and
  every statement about it cites a place that exists. It says who reviewed what, tells a source that did not answer from
  one that has no record, and writes a report with what is still open. Ten services of the cell are
  its templates. ExifTool, pdftotext, Tesseract and Pandoc read a PDF, a Word document, a web page or a picture for it. They get
  the content and no path to a file ([ADR 0021](docs/adr/0021-a-document-is-read-by-a-program-that-gets-no-path.md)). An image of a disk or a packet
  recording comes in from one folder; `ewfverify` and `capinfos` check a copy of it, and a working copy is made only of an image that was whole
  ([ADR 0025](docs/adr/0025-an-image-is-taken-over-and-copied-when-whole.md)). Whoever shows a token of their own is named beside what was typed, and `weapon case export` writes a
  folder that its recipient verifies without weapon, with `weapon-verify` or `ssh-keygen` alone: [`docs/cases.md`](docs/cases.md).
- **A measure on a managed device.** `weapon case measure` cuts a device off, connects it again or ends one process through Microsoft
  Defender for Endpoint. One person authorizes it and another one starts it. After a lost answer weapon sends nothing again by itself, and a person can do
  so only once the system says that it failed or does not list it. So far it was tried against a simulated system only ([ADR 0028](docs/adr/0028-a-measure-is-sent-once-and-by-a-second-person.md)).
- **waveglass and its library.** weapon asks the waveglass radio server what is on the air, and
  loads waveglass's survey library as a WebAssembly module: pinned by hash, importing nothing,
  limited in instructions and memory (`[[library]]`, `weapon library`).
- **Tested on the real programs.** `just neighbours` runs weapon against the real masscan,
  waveglass, majordomus, algoglyph and nmap. No packet of a scan leaves the machine.
- **Cross-layer correlation, with a capped score (ADR 0001 §3).** `weapon correlate` joins a physical (RF)
  [`Observation`](crates/weapon-core/src/observation.rs) to a network one on device identity through a time window, but a lone vendor +
  time-window coincidence is *capped* at a low confidence
  ([`VENDOR_TIME_CAP`](crates/weapon-core/src/correlation.rs)) — weak evidence
  stays weak — and the join is **refused** outright (not merely scored low) on a
  same-layer pair, a simulated-vs-real mismatch, an unknown time (a replay), or a
  clock error wider than the window. Time proximity can only lower the score,
  never raise it; a join emits nothing. HTTP, MCP, Rhai and WebMCP ask the same. The cap and the time-monotonicity are
  proven in Lean4 (`lean/Weapon/Correlation.lean`). weapon never decodes IQ: a
  person or a script writes the physical Observation from a decoded frame, and nothing feeds one in by itself.
- **Threat model & self-audit.** See [`PAPER.md`](PAPER.md) §6 for a frank audit
  of the tool against its own safety claims (CORS and the local token, the `sh()` token path, plugin
  loading, `danger`, the log of refusals), the fixes and their limits.

## Architecture

One binary (`weapon`), with a command line, HTTP, MCP and Rhai, over five libraries: `weapon-core`,
`weapon-arsenal`, `weapon-flow`, `weapon-cases` and `weapon-verify`, which is also a program of its own for the recipient of an export. How the parts join, and what stands between a request and its effect:
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## What you need

| For | Install |
| --- | --- |
| weapon itself | a Unix system with git and a C linker, and Rust through [rustup](https://rustup.rs), which takes the version that `rust-toolchain.toml` pins |
| your recipes and scripts as tools | what runs them: [just](https://just.systems), `bash` or `node` |
| `just coverage` | `cargo install cargo-llvm-cov` |
| `just lean` | Lean, through [elan](https://github.com/leanprover/elan) |
| `just site` and `just gates` | Node 22 or newer with npm; `just site-e2e` also a Chrome or Chromium |
| `just hooks` | [Majordomus](https://majordomus.dev) and Node; without them it changes nothing |
| `just neighbours` | nmap, and what masscan and waveglass are built with |

A recipe whose tool is missing says which one, and how to get it. Only the first row is needed to use weapon.

## Quick start

```sh
# from a checkout
cargo install --locked --path crates/weapon

weapon --root . discover              # list capabilities as JSON
weapon --root . serve                 # HTTP + Swagger UI at /swagger
weapon --root . mcp                   # MCP over stdio
```

An agent that works in this clone finds the same server through `.mcp.json`, which Claude Code reads and asks you to
approve. It reads this folder only and leaves `exec` and `elevated` off, but it may start recipes and scripts that are not
marked `high`. It starts the installed program: after a change of weapon, install it again.

The first scan, step by step: [`docs/federation.md`](docs/federation.md#the-first-scan-step-by-step).

weapon needs a Unix system, such as Linux or macOS: the arsenal guards its programs by process groups and signals.

In the clone, copy `weapon.example.toml` to `weapon.toml` to configure the root, modes, the bounds of a script,
federation and the audit log ([every setting with its default](docs/settings.md)), and name it with
`--config weapon.toml` or `WEAPON_CONFIG`. weapon does not look for the file by
itself, and stops when the file you name cannot be read or holds a key it does not know. A relative
path in it starts at the folder of the file, except `modules_dir` and `rhai_dir`, which start at
`root`. git ignores both `weapon.toml` and `engagement.toml`.
`WEAPON_ROOT`, `WEAPON_MODULES_DIR`, `WEAPON_BIND`, `WEAPON_LIVE_ORIGINS`, `WEAPON_MAX_DEPTH`,
`WEAPON_EXEC` and `WEAPON_ELEVATED` override it from the environment. Recipes need just 1.36 or newer.
`exec` mode additionally requires `WEAPON_EXEC_TOKEN` (never store it in a tracked file).
`WEAPON_ELEVATED` permits capabilities marked `high`. Both switches only turn a mode on.
They take `1`, `true`, `yes` or `on`, in small letters. A variable that weapon cannot read, such as
`WEAPON_ELEVATED=TRUE`, stops it with an error that names the variable.

`weapon serve` writes a new local token at each start to `local-token` beside the audit log,
readable by your user alone, and prints that path. `WEAPON_LOCAL_TOKEN` sets the token instead, and
then it is neither written nor printed. A second server beside the same log replaces the token of the
first: give it an `audit_log` in another folder. With `weapon --root . serve` started in a checkout of this
repository, and from that folder (`weapon --root . list` shows the ids):

```sh
curl http://127.0.0.1:8787/capabilities      # a read needs no token
curl -H "authorization: Bearer $(cat .weapon/local-token)" \
  -H 'content-type: application/json' http://127.0.0.1:8787/invoke \
  -d '{"id":"local-root-just-default"}'
```

The answer is 200 when the program ran; its own result stands in `exit`.
The `root` in that id is the folder you named, and the id stays the same whether you write `--root .` or its path.

## Surfaces

<!-- derived:surfaces -->
| Surface | How | Entry points |
| --- | --- | --- |
| CLI | `weapon <cmd>` | `discover`, `openapi`, `list`, `describe`, `summary`, `functions`, `invoke`, `manifest`, `providers`, `drift`, `rhai`, `tools`, `find-tools`, `read-tools`, `call`, `scan`, `library`, `jobs`, `records`, `engagement`, `audit`, `stop`, `events`, `compare`, `lookup`, `correlate`, `react`, `case`, `arsenal`, `serve`, `mcp` |
| MCP (stdio) | `weapon mcp` | `weapon_summary`, `weapon_discover`, `weapon_list`, `weapon_describe`, `weapon_invoke`, `weapon_rhai`, `weapon_rhai_check`, `weapon_rhai_functions`, `weapon_exec`, `weapon_tools`, `weapon_find_tools`, `weapon_read_tools`, `weapon_call`, `weapon_scan`, `weapon_jobs`, `weapon_records`, `weapon_engagement`, `weapon_stop`, `weapon_events`, `weapon_compare`, `weapon_library`, `weapon_lookup`, `weapon_correlate`, `weapon_react`, `weapon_audit`, `weapon_providers`, `weapon_manifest`, `weapon_drift`, `weapon_cases`, `weapon_open_case`, `weapon_case`, `weapon_add_evidence`, `weapon_evidence`, `weapon_read_evidence`, `weapon_take_over`, `weapon_working_copy`, `weapon_source`, `weapon_state`, `weapon_review`, `weapon_report`, `weapon_gather`, `weapon_handle`, `weapon_witness`, `weapon_export_case`, `weapon_measure`, `weapon_measure_state`, `weapon_forget_case` |
| HTTP + Swagger | `weapon serve` | `/add_evidence`, `/audit`, `/call`, `/capabilities`, `/capabilities/{id}`, `/case`, `/cases`, `/compare`, `/console`, `/correlate`, `/discover`, `/drift`, `/editor`, `/engagement`, `/events`, `/evidence`, `/exec`, `/export_case`, `/find_tools`, `/forget_case`, `/gather`, `/handle`, `/healthz`, `/invoke`, `/jobs`, `/library`, `/live`, `/lookup`, `/manifest`, `/measure`, `/measure_state`, `/open_case`, `/providers`, `/react`, `/read_evidence`, `/read_tools`, `/records`, `/report`, `/review`, `/rhai`, `/rhai/check`, `/rhai/functions`, `/scan`, `/source`, `/state`, `/stop`, `/summary`, `/take_over`, `/tools`, `/witness`, `/working_copy`; the page is `/swagger`, and `weapon openapi` prints the document |
| Browser | `weapon serve` | `/console` (Operations as forms, scans planned and followed, two scans compared, cases with their evidence and report; a page over the operations and /live); `/editor` (The Rhai editor, a page that talks to /live) |
| WebMCP | `/console` in a browser that has it | `weapon_tools`, `weapon_find_tools`, `weapon_read_tools`, `weapon_call`, `weapon_scan`, `weapon_jobs`, `weapon_records`, `weapon_engagement`, `weapon_stop`, `weapon_events`, `weapon_compare`, `weapon_library`, `weapon_lookup`, `weapon_correlate`, `weapon_react`, `weapon_audit`, `weapon_providers`, `weapon_manifest`, `weapon_drift`, `weapon_cases`, `weapon_open_case`, `weapon_case`, `weapon_add_evidence`, `weapon_evidence`, `weapon_read_evidence`, `weapon_take_over`, `weapon_working_copy`, `weapon_source`, `weapon_state`, `weapon_review`, `weapon_report`, `weapon_gather`, `weapon_handle`, `weapon_witness`, `weapon_export_case`, `weapon_measure`, `weapon_measure_state`, `weapon_forget_case` |
<!-- /derived -->

## Console

`weapon serve` also carries a page at `/console` (`?lang=cs` for Czech): open the address printed after
`console:`. [Try it on the site](https://weaponized.dev/topics/scan-console/), over a recorded scan
that sends nothing.

- **Scan** shows the engagement, plans a scan and starts it only from a plan of exactly the values you
  see. It lists the scanner's jobs, also those of other clients, follows one while it runs, reads the
  records of an old one, and asks before it stops one. When the connection drops, it goes on where it was;
  when the scanner does not answer for a few seconds, it says so. What you typed stays in the tab, also
  in the other language; in a browser that lets no page store anything, only until you leave the page.
- **Compare** says what opened and closed between two jobs, and which hosts answered alike, as a table
  and as a graph.
- **Cases** goes from the material to the report: what a case still lacks, statements with their reviews, the timeline,
  the relations as a graph, the runs and the sources that did not answer. A citation opens its line in the material, and a
  line shows what cites it. [docs/cases.md](docs/cases.md#in-the-browser) says more.
- **Operations** has one form for each operation above, made from its JSON Schema, and one for each tool
  of a joined server that weapon is permitted to call. It shows the same call over HTTP, MCP, Rhai and WebMCP.

In a browser that has [WebMCP](https://webmachinelearning.github.io/webmcp/), the page offers the operations
to the browser's agent. What reads runs at once. A call that changes something, and a scan the agent has
planned, waits until you allow it on the page. The rest of the page does not need it: when its script cannot
be loaded, the page says so and offers another try.
[How that was decided](docs/ARCHITECTURE.md#the-agent-of-a-browser).

Names, banners and errors come from strangers and are shown as text only. The page loads and asks nothing
but its own server. [docs/federation.md](docs/federation.md#in-the-browser) says more.

## Rhai editor

`weapon serve` carries an editor for its Rhai scripts at `/editor` (`?lang=cs` for Czech). Open the
address the server prints after `editor:`; it brings the local token, which `run` and `save` need.
The address is printed only in a terminal. Otherwise open `/editor#local=<token>` with the token from
the file.
The editor has highlighting, completion of the capabilities found, faults as you type,
run, stop and save. When CodeMirror cannot be loaded, a plain box takes its place and runs and saves the same. It talks to `/live`, a WebSocket with one JSON object per frame; the protocol
is at the top of `crates/weapon/src/live.rs`. The same socket [follows a scan](docs/federation.md#following-a-scan) while it runs. The server accepts its own page only. Name others in
`live_origins` or `WEAPON_LIVE_ORIGINS`, separated by spaces. `sh()` in a script run there needs
exec mode and the caller's token.

```sh
weapon rhai examples/pipelines/count.rhai           # run a script
weapon rhai --check examples/pipelines/count.rhai   # only say whether it parses
```

A script gets these functions and no others:

<!-- derived:functions -->
| Function | Does |
| --- | --- |
| `list() -> array` | The ids of all capabilities; introspect mode only |
| `count() -> int` | The number of capabilities; introspect mode only |
| `invoke(id, args = [], expect = none) -> string` | Run a capability; answers its result as JSON text. With `expect`, the sha256 that manifest told of it, another definition is not run |
| `sh(command) -> string` | Run a shell command; exec mode only |
| `operate(name, input) -> value` | Run an operation of weapon: tools, find_tools, read_tools, call, scan, jobs, records, engagement, stop, events, compare, library, lookup, correlate, react, audit, providers, manifest, drift, cases, open_case, case, add_evidence, evidence, read_evidence, take_over, working_copy, source, state, review, report, gather, handle, witness, export_case, measure, measure_state, forget_case |
| `log(value)` | Write a line to the audit log |
| `print(value)` | Show a value in the output |
<!-- /derived -->

What a script prints goes to standard error while it runs, and its value to standard output. Over HTTP
and MCP the answer holds both, as `printed` and `result`, and a printed text beyond 1 MiB is left out and
counted. A saved script that is called by its id answers the same, takes no arguments and gets no shell.

Text that is saved nowhere is replaced only after a question in the page, and an example never brings its
file name, so **Save** cannot write it over a script of yours.

The examples in `examples/pipelines/` are the editor's own, and each runs in
`crates/weapon/tests/examples.rs`. `plan-scan.rhai`, `follow-scan.rhai` and `compare-scans.rhai` ask a scanner. `node scripts/editor-build.mjs` derives
the files the server embeds (`crates/weapon/assets`), and CI refuses stale ones.

## Website

<https://weaponized.dev/> in English and <https://weaponized.dev/cs/> in Czech.
Zola renders it from `site/`, with Flowbite Pro components and Alpine.js. Every text is a pair of
languages in `site/i18n/`; the build refuses one without the other, and a new recipe, script or
server needs its sentence in both. The tiles about your own tools, the ways to call them and the gate
each lead to a topic (`site/i18n/topics/`):
a page with an abstract, its sources and references and, where one applies, a lab. The tests put
the labs and the Rust code to the same cases (`tests/lab-vectors.json`).

Every graph, on the site and in the console, is one component: `site/static/assets/graph.js` draws
it and `parts.js` beside it carries its controls. Buttons, a pinch or
Ctrl/⌘ and the wheel zoom it; with the focus on it, `+`, `-`, `0` and the arrow keys do the same and
move it. A plain wheel and one finger always scroll the page, and the drawing follows the size of
its box. When its libraries do not load, the figure says so and where the same stands as text, and it
can be tried again.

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
part (rule `project.use-case-is-a-paper`). The same bar holds for every service and every application, and in time for
every topic (rule `project.every-article-is-a-paper`): one template, `site/templates/paper.html`, draws them all, and
an article leads to the documents, tests, theorems, benchmarks, experiments and operations of the API that carry it, or
says why one of these cannot exist. `node scripts/gates/papers.mjs` refuses the rest; the older articles below the bar
stand in a list that only shrinks. The page of a capability shows its calls and what holds it, read from the files that
name it (rule `project.a-capability-shows-what-holds-it`); `node scripts/gates/uses.mjs` refuses one that nothing runs. The measurements the papers report are scripts in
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
landing carries the live register of this repository; `?cap=<id>` in the address opens an entry.

A sentence that rests on a test, a theorem or an experiment links to it, in `site/i18n/`
by the address `test:<suite>/<name>`, and the test links back. Every one has a row under
[What was tested](https://weaponized.dev/tests/), with its source, how it ran and how it
ended; the same as data is `data/tests.json`. The rows are read from the sources and the results from
the logs of the CI run that builds the site (`scripts/evidence.sh`), so a named test that is gone, a
failed one or an incomplete log stops the build (rule `project.a-claim-shows-its-test`). The browser
suite runs on the finished site; its log is compared with the page before the deploy. A build on
your machine has no such logs, and its pages say so.

Every piece of code on the site is one component, `Code` in `site/templates/partials/components.html`.
A fence in `site/i18n/` names its language; Rhai comes from `examples/` by path
(`rhai examples/pipelines/careful.rhai` and an empty body), so the page shows a file that a test
runs. The grammar of Rhai is one file, `site/editor/rhai.mjs`: the editor reads it, and
`scripts/site-highlight.mjs` marks the built pages with it. `weapon-site data` refuses a fence without
a language, and `weapon-site look` a block outside the component. `?example=<name>` in the address of
the editor's page opens a shipped pipeline; it does not run it.

## Federation and submodules (DRY)

`weapon` does not re-implement its neighbours. Each one stays its own project. weapon
reaches it as a server over MCP, or loads its WebAssembly library. Its source is pinned as a git
submodule under `external/`:

| Submodule | What it brings |
| --- | --- |
| [`external/algoglyph`](https://github.com/korczis/algoglyph) | algorithm kernels, loaded as a WebAssembly library |
| [`external/masscan`](https://github.com/korczis/masscan) | port scans as jobs, over MCP and an HTTP API, inside an operator's scope |
| [`external/waveglass`](https://github.com/korczis/waveglass) | receive-only software-defined radio, over MCP |
| [`external/majordomus`](https://github.com/korczis/prismatic-majordomus) | supervisory control layer (several GB of history) |

A submodule is a pinned source, not a connection: configure the running server under
`[[federation]]` in `weapon.toml`; `weapon tools` and `weapon call` then use its tools
([how](docs/federation.md)).

Fetch only the submodules you need:

```sh
git clone https://github.com/korczis/weaponized
cd weaponized
git submodule update --init external/algoglyph external/masscan external/waveglass
```

A fetched submodule is also scanned by discovery, so its recipes and scripts become
capabilities that `weapon invoke` can run, except those of a server whose folder stands in `sources`:
they are listed and not run.

## Quality bar (enforced from day one)

`just verify` runs what CI runs, but for the benchmarks, the real neighbours and production. It needs, beside the pinned Rust: just 1.36, Majordomus,
`cargo install cargo-llvm-cov`, Lean through [elan](https://github.com/leanprover/elan) (`lean/lean-toolchain` pins it),
Node 22 or newer with `npm ci`, and Google Chrome or Playwright's Chromium for the browser tests. The site build fetches the Zola that `.zola-version` pins.

- **Line-coverage gate (target 100%)** — `just coverage` / CI gate (`cargo
  llvm-cov --fail-under-lines 100`). Documented exemptions: `crates/weapon/src/main.rs`
  (argument parsing and the stdin/stdout + socket bootstrap) and the `dlopen` FFI
  boundary; everything they call is tested.
- **Benchmarks** — `just bench` (Criterion: discovery, slug, filtering, Rhai, the audit log, the engagement, the
  reading, difference and grouping of scans, a case with its report and the verification of its export, a large file of a case, the arsenal, and the
  operations, with a stand-in for each program that they ask). The benchmark of the library needs
  `WEAPON_WAVEGLASS_SURVEY` and says so when it is skipped, as in CI.
- **Lean4 proofs** — `just lean` builds `lean/`; the exec safety gate is proven
  (`execAllowed` is off unless the flag is on *and* the token is non-empty), and
  the egress scope gate (`lean/Weapon/Egress.lean`) proves a request is granted
  only when contained in scope, in budget, unexpired and nonce-matching, and
  refused every other way. `Exclusion.lean` proves that a program is handed exactly the addresses of the
  target that no exclusion holds, and `Flow.lean` that a flow hands on only permitted hosts, and none
  twice. The difference of two scans
  (`lean/Weapon/Findings.lean`) loses nothing of the records that were read, before a long list is cut, and from a
  server that gives them in order the reading returns all of them or an error. The cross-layer correlation scoring
  (`lean/Weapon/Correlation.lean`) proves a vendor + time-window join is capped
  at a low confidence and that a wider temporal gap never raises it. `Cases.lean` proves that no measure of a case is verified that nobody authorized and carried out, and that one
  run that was not whole makes the whole answer a part. `Evidence.lean` proves that an export holds only by a reference from
  outside, that a witness never signs two pasts of one case, and that an agent is no second reviewer. `Images.lean` proves that no part of a
  disk image is ever copied as the whole. `Measures.lean` proves of its model that of all orders of an action at most the newest may have done anything, if what failed or never arrived did nothing. `Guard.lean` bounds how deep and
  how often reactions fire, `Follow.lean` proves that a follow gone on from its cursor hears every
  event once while the scanner's log keeps its numbers, `Tools.lean` that no hint
  opens a tool which says it reaches outside its server, `Catalogue.lean` that no wider word opens a tool which its
  server changed, `Log.lean` what the chain of the audit log
  shows and what it cannot, `Danger.lean` how the danger of a capability is settled once its signs are given
  and that a changed definition closes again, `Arsenal.lean` that a lookup never starts a program that sends, `Who.lean` that an agent's
  right ends with that of its person, `Seen.lean` that a provider is told to have answered only when a run that asked it ended, `Handling.lean` that a receipt follows its handover, and `Live.lean` proves that a request which names
  a foreign page is refused.
- **Public and clean** — no data of yours is committed; `scripts/lockfile-public.sh`
  refuses any source outside crates.io and the public npm registry.
- **End-to-end demo, tested** — `just demo` runs the full flow against a
  generated synthetic lab; `just demo-test` asserts discovery, both Rhai
  pipelines and the audit trail (part of `just verify`).

- **Rules name what holds them** — every rule under `.ai/repo/rules/project` names its gates and tests, and
  `just gates` refuses one that does not. The site shows them on its page of rules.
- **Documents follow the code** — `just docs-check` compares the documents with the program: links,
  paths, commands, options, variables and examples. `just docs` writes the lists the program can
  print. `just hooks` runs the gate before every commit and push of your clone, and needs
  [Majordomus](https://majordomus.dev); `git config --unset core.hooksPath` undoes it. CI always runs
  the gate.
- **Documents in two languages** — a Czech document, such as [docs/reactions.cs.md](docs/reactions.cs.md), stands
  beside its English. `scripts/gates/translations.mjs` refuses it when the English has changed since, or when the two
  differ in a name, a number or a command. The documents without a Czech twin are a list that only shrinks.

- **Done means live** — `majordomus finish --outcome completed` asks `scripts/gates/done.mjs`, which
  accepts a commit only when it is on main, served by production and verified there. `just done` asks
  it by hand. One workflow leads from the tests to the live site
  ([how](docs/ARCHITECTURE.md#how-a-change-reaches-the-site)).
- **The site is audited twice** — the owner's audit judges the build before the deploy and production
  after it. Its list of tolerated faults may only shrink (`just site-audit`).
- **A claim shows its test** — the site links a sentence to the test, theorem or experiment it rests
  on. The gate proves that the named test exists and passed; whether it supports the sentence is for
  a reviewer to judge.
- **No feature without its surfaces** — `just gates` refuses a command, route, tool or Rhai function
  that no file of [`.ai/repo/features/`](.ai/repo/features/README.md) names, and a new gap in the
  matrix there. What CI and the hooks run is declared in
  [`.ai/repo/ci/`](.ai/repo/ci/README.md) and compared with the workflows.
- **No operation without what holds it** — `scripts/gates/operations.mjs` derives
  [a table](.ai/repo/features/README.md#the-operations) of the tests at every door, the benchmark and the theorems of
  each operation, and refuses an empty cell without a written reason. The site shows the same table.

So `just verify` leaves out `just bench`, `just neighbours`, `just done` and the comparison of the site's results
with the logs of every CI job (`weapon-site passed`), and a gate compares it with CI. CI runs the neighbours too, and of the benchmarks a short run, whose times the site shows beside the articles that name them.

## Layout

```
crates/weapon-core/   discovery, capability registry, audit, Rhai engine
crates/weapon-arsenal/ the programs of this machine as data, and the gate before them
crates/weapon-cases/  the case of a client: originals, statements, reviews, services as data, the report
crates/weapon-verify/ verifies an exported case without weapon, and signs as a witness
crates/weapon-flow/   runs one of them, keeps its job, stops it, and joins scanners into a flow
crates/weapon/        CLI + MCP (stdio) + HTTP (OpenAPI/Swagger)
lean/                 Lean4 specification and proofs
crates/weapon-site/   derives the website's data and checks the built site
site/                 the website: Zola, Flowbite, Alpine, Cytoscape.js with ELK
styles/               the website's one look
tests/                the website's browser tests
docs/                 architecture, joining another tool, reactions, decisions, experiments
examples/             Rhai pipelines and reactions
federation/           ready configuration for a neighbour
external/             pinned submodules: algoglyph, masscan, waveglass, majordomus
demo/                 end-to-end demo: a synthetic lab, Rhai pipelines, detections
.githooks/            what runs before a commit and a push
.github/              the one CI workflow and an action it uses
.ai/                  the rules, gates, features and workflows of this repository (Majordomus)
scripts/              gates, the site build, the neighbours, experiments and the production check
PAPER.md              academic working paper
TALK.md               CEH / DEFCON-style talk outline
```

## Licence & scope

MIT. This is a research tool for your own authorized environment. The published
engine is generic: it embeds no data of its user, and client work is never named.

## AI agents

This repository is supervised by Majordomus. An agent starts at [AGENTS.md](AGENTS.md).
