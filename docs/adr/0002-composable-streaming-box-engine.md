---
schema: adr/v1
id: adr-0002
kind: adr
title: "Programs run as boxes that stream what they do, and are later composed into flows"
status: accepted
date: 2026-12-26
tags:
  - arsenal
  - streaming
  - safety
provenance:
  origin: authored
---

# ADR 0002: composable streaming boxes

Builds on ADR 0001. The owner chose the scope on 2026-12-26: the engine and one box, nmap, first.
The text was brought up to date on 2026-12-29, when the first part landed: ADR 0003 and ADR 0004 had
been decided in between, and they replace what the draft said about permission.

## Context

weapon drives scanners that are servers (`weapon scan`). The owner also wants the programs of a
tester's own machine wrapped, streamed while they run, and composed: what one finds is the input of
the next, with Rhai handlers on the events and a visual editor.

## State on 2026-12-29

| Part | State |
| --- | --- |
| Programs as data, one engine | built: `crates/weapon-arsenal`, six programs |
| Gate before a local program | built: `gate.rs`, on the engagement of ADR 0003 and the elevated mode of ADR 0004 |
| Findings read line by line | built: `parse.rs` for nmap, subfinder, gau and dnstwist |
| One box that streams its events | built: `crates/weapon-flow`, reached by `weapon arsenal run` |
| masscan as a box of this engine | planned; `weapon scan` runs it today |
| A schema for each parameter, with forms, OpenAPI, MCP and CLI derived from it | planned |
| Typed ports, projections, fan-out, flows | planned |
| Rhai handlers on the events of a box | planned; `weapon react` handles those of a scanner's job |
| Boxes over `/live`, HTTP and MCP | planned |
| Visual editor, presets, the ten composed workflows | planned |

## Decision, built

1. **A box tells events in order**: `started` with the command line, `finding`, `line`, and one of
   `exited` or `failed` at the end. A finding is told before the line it was read from.
2. **The gate rides the box.** `weapon_flow::guard` takes a `Cleared` and nothing else, and spends
   it. For an active program a `Cleared` holds the `Permit` of `weapon-core`. No new decision on
   scope was added, so `lean/Weapon/Egress.lean` stays the model of it.
3. **The run has a process of its own.** weapon starts itself again as the guard, which owns the
   program and its limit. A run inside the first process ended without its program when a signal
   killed weapon, and lasted without a limit when one suspended it. Each of the
   two hears from a socket when the other ends, and the program waits behind a gate until both know its
   process group. Reading, parsing and writing have threads apart from the one that counts the time, so a
   stalled reader or a long line does not lengthen a scan. The programs get no configuration of the user
   ([`docs/arsenal.md`](../arsenal.md)).
4. **Weapon cuts the target.** Excluded addresses are taken out and the rest is told in networks, so
   no program has to understand exclusions or ranges.

## Changed against the draft

- The draft had its own engagement file with domains, given on the command line. There is one
  engagement, and the configuration names it.
- The draft had a seam for spawning and exempted the real one from coverage. The tests start
  the built weapon with a shell script as its nmap, so the crates have
  no exemption. The few lines that join them to the command line stand in `main.rs`, which is exempt.
- httpx, nuclei, katana, nikto and naabu were in the catalog. An engagement cannot bound them
  ([`docs/arsenal.md`](../arsenal.md)).

## Planned, and what has to hold

- A box that starts once for every item of another asks the gate each time. An item found by a
  program is untrusted and never widens a permit.
- A flow names no engagement and carries no permit, so that it can be shared.
- Edges are typed, and a flow is judged whole before its first box starts.
- One declaration of a parameter gives every surface its form of it, and a test compares them.
- On HTTP a box is behind the local token, like everything that is more than a read.
