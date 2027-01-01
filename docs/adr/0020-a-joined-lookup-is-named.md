---
schema: adr/v1
id: adr-0020
kind: adr
title: "A lookup of a joined server runs when the operator named it and its server says that it only reads"
status: accepted
date: 2026-12-31
tags:
  - federation
  - lookups
  - safety
provenance:
  origin: authored
---

# ADR 0020: a joined lookup is named

The owner ordered on 2026-12-31 that weapon asks public registers through prismatic, a joined server. The
order did not say how such a tool is opened. This record is the implementer's choice within that order.

## Context

A server that is honest says of a register tool that it only reads and that it reaches outside. weapon then
gives it the effect `emit`, and an `emit` ran only as a scan inside an engagement. A register of companies is
nobody's target, so no engagement covers it. The tool could not be called at all (issue #89).

ADR [0017](0017-a-caller-may-ask-passive-programs.md) had opened the passive programs of this machine to every
surface, with the modes, the token and the log that hold elsewhere.

## Decision

- An entry has a list `passive` with the names of such tools. It is empty unless the operator fills it.
- Three have to agree: the operator names the tool, its server says `readOnlyHint` and not `destructiveHint`, and
  `effects` calls it nothing worse than `read`. The start of a scanner is raised to `emit` on every server, so
  naming it opens nothing.
- The effect stays `emit`. An agent's client can therefore ask before the call.
- It needs both modes, because its answer shows what the neighbour says.
- A reactor's handler does not call it, live or not.

[`Tools.lean`](../../lean/Weapon/Tools.lean) proves the second point for every hint and every word.

## Rejected

- **Let `effects` lower an effect.** One word would then also open a scanner that declares itself.
- **Let `allow` open it.** `allow` is for what changes the server itself. A tool named there before this
  decision would have begun to reach the network.
- **An engagement for registers.** It holds addresses and ports, and a register has neither to grant.

## What stays open

weapon believes the two hints. A server that calls a scan a reading and is named in `passive` gets its call, so
the operator has to read the tool first. The contract of ADR [0005](0005-osint-tool-contract.md), with its
declared disclosure and its rules for questions about a person, is still a proposal.
