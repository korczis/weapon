---
schema: adr/v1
id: adr-0003
kind: adr
title: "One federation path: neighbours are data, one grant, nothing emits without it"
status: accepted
date: 2026-12-27
tags:
  - federation
  - safety
  - extensibility
provenance:
  origin: authored
---

# ADR 0003: one federation path — neighbours are data, one grant, nothing emits without it

Builds on ADR 0001 and replaces its transport note (waveglass over stdio) and its list of emitting
tools. Owner's order of 2026-12-26: masscan and waveglass are integrated cleanly and reliably, every
part tested; nothing about a neighbour is hardcoded or needs a compile (introspection, dynamic
libraries, Rhai or config); every surface is derived from one registry, as Majordomus does it.

## Measured on 2026-12-26, weapon e214e9b0

1. The gate knows emitting tools by a typed list of three names. The live masscan server marks five
   as reaching the network. `masscan_scan_stream` and `masscan_system_adapter_check` are missing:
   listed in `allow`, they run with no scope check.
2. The gate requires `ranges|targets`, `rate`, `deadline_s` and `nonce`. masscan takes `range` and
   `rate`, and refuses unknown fields. No request satisfies both, so a gated scan cannot run. The
   tests used a stand-in server and could not notice.
3. masscan can also be widened by `includefile`, `infinite`, `script`, an IPv6 `range`, and can send
   results out through `redis`. The gate reads none of these.
4. `Hub::emit` has no caller. Only the command line reaches a federated tool.
5. waveglass declares no annotations, so every tool of it is rated high. Its `/mcp` exists on `web`
   and `serve`, not on `bridge`. Over HTTP each request gets a new, empty survey memory.
6. A public page could run any recipe through `weapon serve`. Closed by `door.rs`, before this.

## Decision

1. **A neighbour is one data file.** `federation/<id>.toml`, or a `.rhai` file that returns the same
   map and defines no function. It names the server's address, how to check its health, limits, and
   for an emitting tool: the plan tool, the start tool, which argument carries each field of the scan
   plan, and JSON pointers to where the plan's answer states ranges, ports and rate. Search order: the
   operator's folder, then the files installed beside the binary. The engine names no server.
2. **Compiled code builds and reads.** A script must not both build the arguments and report how they
   were understood: it could ask for everything and answer that it asked for little. The engine
   applies the mapping, and the engine reads the answer. An argument outside the mapping does not exist
   on the emitting path.
3. **An effect per tool: `read`, `change`, `emit`.** `openWorldHint` true is `emit`, whatever
   `readOnlyHint` says *(2026-12-30)*; otherwise `readOnlyHint` true is `read`; otherwise
   `openWorldHint` false is `change`; otherwise `emit`, which is what silence means in the MCP
   specification. A record may raise an effect and never lower it, with one exception that the
   operator signs by pinning: a default effect for a server that declares nothing.
4. **A pin.** `weapon federation pin <id>` writes `federation.lock`: the address, the hash of the
   record, and for each tool the hash of its schema, annotations and effect, over all pages of the
   list. An unpinned server runs nothing. A tool that is new or changed is refused until pinned again;
   the others go on. The list is read again before every `change` and `emit`.
5. **One grant.** The engagement (an operator's file: ranges, exclusions, ports, rate, duration,
   expiry, reference of the written authorisation) is the only source of permission, for local tools
   and federated ones. Its path comes from the configuration, never from a request, so no caller can
   authorise itself. `authorize(engagement, action, now)` gives a permit that cannot be copied, is
   consumed by one run, and covers targets minus exclusions, ports, rate, duration and seed.
6. **Plan, compare, record, start, compare again.** weapon asks for the neighbour's plan, computes
   itself that the planned addresses and ports lie in the permit, writes the intent to the audit log,
   and starts. If the intent cannot be written, nothing starts. The started job's plan is compared once
   more and cancelled on a difference. After a lost answer weapon looks the job up and never sends
   twice. IPv6 is refused by name until the permit can hold it. Resuming a scan is a new action.
7. **Surfaces are projections of the registry.** Tools are records of the registry, grouped by server
   and paged, taken from the pin, so discovery does no network I/O. The command line, HTTP, OpenAPI,
   Rhai and the pages are derived from it. Over MCP weapon offers one tool to list and one to call,
   because a client cannot use three hundred. The public site shows shipped records only.
8. **Neighbours fail alone.** A lock per server, never held across a call; separate limits for
   connecting and calling; a bounded answer; one retry, only for `read`.
9. **Compiled on purpose:** the grant, the permit, the comparison, the pin check and the audit.
   Configuration can narrow them and never loosen them.

## State on 2026-12-27

Built: 1, 2, 3, 5, 6 and the lock-free half of 8. Of 4 the hash of the contract is built, as a value in
the configuration (`contract`); there is no lock file and no command that writes it. Of 7 the
operations are built: one list gives the command line, HTTP, OpenAPI, MCP and Rhai (`operations.rs`).
Also built, at the owner's order that the libraries be integrated too: a library of a neighbour is a
WebAssembly module that imports nothing, pinned by its hash (`library.rs`). waveglass's survey runs
this way.
Measured on the way: in `offline` mode masscan admits a range outside its own scope, since nothing is
sent, so `admitted` is never read as scope.

## State on 2026-12-29

This replaces the list above, which claimed too much.

- **Built:** 2, and the scan path of 6.
- **Built in part:** 1 (the table stands in `weapon.toml`; no folder is searched and no `.rhai` record
  is read), 3 (an effect can be set without a pin), 4 (`contract` is optional, and a server without it
  is used), 5 (the grant covers `scan` only and holds no seed), 7, and 8 (one time limit, no retry).
- **Not built:** looking a job up after a lost answer (the error names the run's key), the proxy that
  breaks connections, and benchmarks of the handshake, a call and the pin check.

## State on 2026-12-30

- **Built since:** the lookup of 6. A job is found by its label, because masscan lists the label and
  not the key; it is judged and cancelled like one that answered. A job that comes after the last look
  is not found, and the error says that it may still start.
- **Tightened:** a tool with the name of the one that starts scans is `emit` on every configured
  server, whatever that server says, and it has to take the
  targets, ports, rate and exclusions, since the plan is asked of another tool. A tool that says it
  reaches outside its server is `emit` also when it says that it only reads (3); until then it ran as
  `read`. The list of a server's tools is asked through the same gate as a call and leaves its line.
  Every operation that answers with a neighbour or the engagement needs introspect mode and
  orchestrate mode, `scan` and `call` included. A scan whose caller went away before the start is
  not started, and the log names the job of one that was. An address with a user or a password in it is
  refused.
- **Built in part:** the proxy. It loses a request or an answer; it does not stall, garble, oversize or
  repeat. The benchmarks are not built.
- **Beside this path:** the active programs of the arsenal, nmap first, run on this machine and not through
  a neighbour. They are judged by the same engagement, need `modes.elevated`, and are not in `allow`
  ([how](../arsenal.md)).

**Accepted on 2026-12-30**, because the code follows it: the scan path, the effects, the single engagement
and the comparison before and after the start are in force. These parts of the decision are not built:

- a folder of neighbour records that is searched, and records in `.rhai` (1);
- `weapon federation pin` and `federation.lock`, so an unpinned server is used and not refused (4);
- the seed in the permit, and the engagement for `change` calls (5);
- tools as records of the registry taken from the pin (7);
- separate limits for connecting and calling, and the retry for `read` (8);
- the benchmarks of the handshake, a call and the pin check, and a proxy that stalls, garbles, oversizes
  or repeats.

## Proof and tests

- Lean: the effect of a tool and the modes of an operation (`lean/Weapon/Tools.lean`, 2026-12-30); a permit exists only for an action inside a live engagement; a planned range outside it is
  refused; expiry holds at the start and not only at the decision. *(2026-12-30: the first two are
  proven in `lean/Weapon/Egress.lean`. The third is not: that a run ends before the engagement does is
  held by the tests of `engagement.rs`.)*
- The real servers, built from the pinned submodules, in CI: masscan with an allowed scope equal to
  the test's, an in-scope plan that must be admitted and an out-of-scope one that must not, on a host
  that cannot send raw packets; waveglass with its simulated radio.
- A proxy that cuts, stalls, garbles, oversizes and repeats between them.
- A refusal test for each reason, 100 % of lines, and benchmarks of the handshake, one call and the
  pin check.

## Needed from the neighbours first

- masscan: a `not-after` that holds while a job waits in the queue.
- waveglass: annotations and structured answers (branch ready), a survey memory held by the server,
  output schemas for `devices` and `emissions`, with bridge, run and time in the answer.

## Order of work, each step safe alone

1. Foreign pages closed (`door.rs`). 2. Effects from annotations, the name list gone, `emit` refused
everywhere. 3. One grant, durable audit. 4. The neighbours' changes. 5. Records and the pin. 6. The
harness with real servers. 7. `read` and `change` on every surface. 8. `emit`, command line first.

## Review

Round 1, 2026-12-26: four reviewers besides the author (Sonnet reading the code of all three
projects, two Claude sessions holding the masscan and the Majordomus/algoglyph context, gpt-oss:20b).

- Taken: the script must not check itself; one gate instead of two; the grant is never built from a
  request; ports, exclusions and seed in the permit; expiry in the queue; audit before the start;
  unpinned runs nothing; two MCP tools instead of hundreds; IPv6 named; the test scope that would have
  passed for the wrong reason.
- Refused: "a tool without annotations is `read`" (gpt-oss), because silence would then open the gate;
  automatic re-pinning, because the pin exists to stop unnoticed change.
- Dropped as not yet needed: a circuit breaker, reloading records while running.

## Out of scope

Transmitting by radio, starting a scan from a correlation without a person, MCP over stdio.

Since 2026-12-30 a joined server may be a program that speaks over its standard input and output
([ADR 0015](0015-a-joined-server-may-be-a-program.md)). It takes the one path of this decision.

## What the public pages may claim (owner, 2026-12-29)

The scope binds the operation `scan` only; a script run through `weapon invoke` is not compared with
it. The home page said more: "Every action runs inside an explicit, signed scope. No scope, no
action." Asked whether to change it, the owner chose "Upravit podle kódu" (change it to match the
code). A public page therefore says that the scanner starts only inside the agreed scope, and does
not say it of every action.

Since 2026-12-30 the scope also binds the active programs of the arsenal. A script run through
`weapon invoke` is still not compared with it.
