---
id: project.arsenal-is-engagement-gated
version: 1
kind: rule
title: A program of the arsenal runs only through the gate, inside the one engagement
description: weapon-arsenal holds programs as data; one that sends packets to its target runs only with a permit of the configured engagement and in elevated mode, and is handed every limit of it.
statement: Add a program as an entry of TOOLS in crates/weapon-arsenal/src/catalog.rs; mark it Active when it sends its target anything, and then hand it the permitted networks, ports and rate; leave out one that cannot hold them; run it only by spending a Cleared from weapon_arsenal::clear; and never take an engagement from a request or judge one anywhere but in weapon-core.
status: active
class: blocking
depends_on: [project.refusals-are-logged-and-doors-closed@1]
tags: [security, arsenal, engagement, audit]
---

# Rationale

ADR 0003 decides that one engagement permits local programs and federated ones alike. The first
draft of the arsenal had a second engagement format, taken from a command line option, and ran
programs whose ports and rate nobody bounded.

# Required behaviour

- `clear` in `crates/weapon-arsenal/src/gate.rs` is the only maker of a `Cleared`, and `stream` in
  `crates/weapon-flow/src/lib.rs` takes nothing else.
- The gate asks `Config::may_run`, `Modes::permit` and `Engagement::permit`. It adds no second
  decision on addresses, ports, rate or time.
- A run is written to the audit log before it starts, and a refusal goes through `Audit::refuse`.
- An active program takes addresses and no names, until an engagement can name hosts.
- That a new active program holds its limits is tried on the loopback address before it is added,
  and `docs/arsenal.md` says with which version.

# Failure behaviour

`cargo test -p weapon-arsenal -p weapon-flow` fails when an active entry lacks a limit, when a
refusal leaves no line, when a run outlives its time and when `docs/arsenal.md` differs from the
catalog. No test finds out whether a program is rightly called passive: a reviewer asks.

# Verification

```sh
cargo test -p weapon-arsenal -p weapon-flow
```
