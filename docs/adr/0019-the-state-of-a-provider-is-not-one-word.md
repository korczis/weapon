---
schema: adr/v1
id: adr-0019
kind: adr
title: "The state of a provider is several answers, and nobody is asked for them"
status: accepted
date: 2026-12-31
tags:
  - federation
  - arsenal
provenance:
  origin: authored
---

# ADR 0019: the state of a provider is not one word

Three kinds of provider do the work behind weapon: programs of this machine, libraries that run inside it,
and joined servers. The owner's order of 2026-12-31 asks for an inventory that a machine can read, and that
no provider is judged by one flag such as `ready`.

## Decision

- One operation, `providers`, lists all three. Its list is made of the arsenal's catalogue, the table of the
  programs that read documents and the configuration, so there is no separate register to keep.
- Each question has its own answer: yes, no or not known, with the reason for the last two.
  - `installed`: the program is found on `PATH`, the library's file is there with its hash, the program of
    a server can be started. For a server at an `http` address it is not known.
  - `configured`: the entry can be used. For nmap it is an engagement that can be read and is not over.
  - `pinned`: weapon refuses a library whose file has another hash, and a server that describes its tools otherwise
    than its `contract` says. The code of a server is not held, and a program is never pinned.
  - `allowed`: the modes and `lookups` let it be asked now. Each call is judged again.
- `answered` and `failed` are the last ends of its runs in the audit log, with the time and the line. A
  run whose answer is cut counts as failed, and so does `dig` when the name server failed. A
  provider that failed after it answered shows both, and the later line says how it stands.
- `leaves` says what goes out of weapon when the provider is asked, and who gets it.
- Nobody is asked and nothing is started. The answer says so of itself, because "it answered on Monday" does
  not mean that it answers now.
- It needs introspect and orchestrate mode, like the other operations that show a neighbour. A reason names no
  path and no variable of a server that weapon starts.

## Rejected

- **Ask each provider for its health.** A question to a registry tells it a name, and one to a joined server
  starts its program. A list must not do that by itself.
- **One flag.** Whoever reads "ready" cannot tell a program that nobody has tried from one that answered.
- **A file with the state.** It would be old the next day. The log is there already.

## What it costs

- The whole log is read, as by `audit`, so the answer takes longer the longer the log is. When it cannot be
  read, the list comes all the same and `log` says why.
- The state is as true as the log. `weapon audit` says whether that is whole.
- The versions of the programs are not told, because only the programs could tell them.

## Held by

`crates/weapon-core/src/providers.rs` and `crates/weapon/tests/providers.rs`.
