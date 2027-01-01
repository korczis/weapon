---
schema: adr/v1
id: adr-0026
kind: adr
title: "A tool of a joined server waits until the operator approves it as it is"
status: accepted
date: 2027-01-01
tags:
  - federation
  - safety
  - context
provenance:
  origin: authored
---

# ADR 0026: a joined tool waits until it is approved

The owner ordered on 2026-12-31 that each remote tool is an entry of its own, that a new or changed one waits
for a decision, and that the size of a catalogue does not set what a model is shown (issue #92). How the decision
is kept and how long an answer may be is the implementer's choice within that order.

## Context

A server publishes its tools and may change them at any time. weapon judged each by the two hints of its server.
So a tool that appeared overnight and called itself a reading ran at once, and one whose description now told a
model to do something else ran too. `contract` pins the whole list: one corrected comma closes every tool.

A server may also publish hundreds of tools. `tools` gave all of them with their schemas in one answer, and a
model that looked for one tool read them all.

## Decision

- **An entry for each tool.** It has an id, `server/tool`, the server's own words about it (`declared`,
  `description`, schemas), apart from them the `effect` that weapon takes it to have, a hash and a `decision`.
  No server may have a slash in its name, and one that names a tool twice is not used.
- **The hash** covers the whole tool as its server tells it, the effect, the address, and the name that the server
  gives itself. A change of any of them makes another hash. A server that is a program has no address; see the end.
- **The decision** stands in the configuration, as `approved = { tool = "hash" }`. Without it the tool waits; with
  another hash it has `changed`. Neither is called, over every door alike. Both are listed with their decision;
  `read_tools` and the refusal give the reason.
- `contract` still approves all tools of a server as they are. `new_tools = "run"` says that nobody has to look,
  for a server whose next tool you would approve unread. Neither opens a tool whose line in `approved` has
  another hash. A server inside weapon is a part of it and needs no approval.
- **Nothing in weapon writes an approval.** `weapon tools <server> --approve` prints the lines, each under
  the contract that it approves, and none for a contract that it cannot show whole. A person puts
  them into the file. No operation writes one, because whoever may call could then approve. A refusal names that
  command and no line, so nobody pastes one without the contract.
- A scan asks for the approval of all it will need, before it starts: plan, start, cancel, and the list of jobs.
  Cancelling itself never waits for one, when the operator allowed the tool and the call names the job and
  nothing else.
- **A call goes over the connection on which its tool was judged.** When that one ended, the server that is met next
  is judged again, also between the plan of a scan and its start.
- **Search, read, call.** `find_tools` names at most 40 tools with a short line each, `read_tools` gives the
  contracts of at most five, and `call` judges the tool again. `tools` comes in pages. An answer of
  `find_tools`, `read_tools` or `tools` holds about 24 KiB of tools at most. What `call` answers has no such bound.

[`Catalogue.lean`](../../lean/Weapon/Catalogue.lean) proves that a changed tool is closed whatever wider word the
entry holds, and that a page stays in its room and always moves on.

## What it costs

An entry made before this decision, without `contract`, has its tools closed until they are approved. The refusal
says which command prints the contract and its line.

## Rejected

- **Let what an entry allows today run on.** It would be exactly the tool nobody looked at.
- **Remember the first hash by itself.** The first version would then run unread, and a file that weapon writes
  would decide what weapon may do.
- **Keep the approvals in a file of their own.** The entry already says what its server may do.

## What stays open

- An approval says that the operator read the contract. What the server then does, nobody checks.
- The list is read when weapon connects, and every operation connects anew. A server that changes its tools between
  that moment and the call is not noticed. `weapon react` and `weapon events --follow` keep one connection for as long
  as they run, which may be days.
- A name that a server gives itself is a claim. Another program at the same address may use it.
- For a server that is a program, the hash does not hold the command, which stays with the operator.
