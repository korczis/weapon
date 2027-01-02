---
schema: adr/v1
id: adr-0030
kind: adr
title: "jq also answers over MCP, on data that the caller sends"
status: accepted
date: 2027-01-02
tags:
  - arsenal
  - mcp
  - safety
provenance:
  origin: authored
---

# ADR 0030: jq also answers over MCP, on data that the caller sends

[ADR 0027](0027-a-local-program-runs-from-the-command-line-only.md) closed the local programs to every caller and
left each further door to a decision of its own. The owner decided on 2027-01-02 that jq, git and ffmpeg shall also
answer over MCP (issue #107). HTTP and Rhai were not asked and stay closed. This record opens jq, and for MCP only.

A caller over MCP is a language model. It may follow instructions that are hidden in a page, a file or a
repository, and it may send any value, often and in parallel. weapon runs as the user. Two designs were made apart
from each other and then argued against each other, and an independent reviewer accepted what follows.

## Decision

- **A tool of its own, `weapon_jq`.** It is written by hand and no entry of `OPERATIONS`, from which the HTTP routes,
  the tools of a page and Rhai's `operate` derive. A run of a local program carries a typed door, and the value
  `Door::Mcp` is made inside `mcp::run` alone. The name of the caller, which is a text, decides nothing. The guard
  judges the key and the door itself, not only the server.
- **A weapon that joined this one does not reach it.** It would offer the tool over its own HTTP and to its scripts, and log
  the arguments whole. So `weapon_jq` is in no list of tools that only read, and it says that it may reach an open
  world. An outer weapon reads that as sending and refuses it, also where its operator approved the tool.
- **Closed until a key opens it**: `jq = true` under `[mcp]`. weapon never writes that line, no configuration in this
  repository has it active, and a refusal names it. ADR 0017 left the passive lookups open; here an update would have added a
  program that a model can start and programme. `modes.orchestrate` has to be on as well.
- **Data, never a path.** The call carries the JSON text, at most 256 KiB, the filter and the six switches. Without
  `input` it is refused; weapon never reads its own stdin for it.
- **The filter is the caller's**, within the checks of ADR 0027. A few fixed questions would tell a model nothing that it
  cannot read in its own data.
- **A wider reach needs a new key.** A test holds the fields of the tool and the command line of jq, so an update
  cannot widen what the key had opened.

### How the input crosses

The stdin of such a run says by its being open that somebody waits, so the input cannot use it. It is one end of a
socket. The server first sends the reading end of a pipe over it, with the number of bytes to come, and a thread
of its own writes the input, since a pipe holds less. When the pipe ends before that number, the run has failed and
there is no answer: jq takes an input that broke off for a whole one. When jq closes its side first, as
`first(inputs)` does, that is no failure. Nothing is written to the disk.

### Bounds

| What | Bound |
| --- | --- |
| One message to `weapon mcp`, whatever the tool | 2 MiB, as over HTTP. The rest of the line is read over, and the answer is an error with the id `null`, since nobody read the id. A larger manifest for `weapon_drift` is refused by this |
| Calls that a server has taken | 32, with 16 MiB together. One more is told at once that weapon is busy |
| Runs of jq over MCP | one at a time for each user of the machine, whatever number of servers there is. Two more wait in each server, at most 10 seconds, before they take a turn from the other tools. Nobody at the command line waits for them |
| Time | 10 seconds, and 10 seconds of processor time |
| Output of jq | 1 MiB |
| The answer | 256 KiB as the client gets it. `cut` says that something is missing and why |
| Memory | 1 GiB. Linux bounds the address space, and the run does not start where that fails. macOS refuses such a bound, so the guard reads the memory five times a second and stops the program |

### The log

It holds the door, who asked, the tool, the names of those values that the tool declares, how many bytes came and went, the
exit code, the duration and the reason of a refusal or a cut. It holds no input, filter or output, no hash of one
and no name that the caller made up: an unknown field is answered as "unknown field". The same holds for
the error output of the server, which a client may keep in a file.

## Measured

On a Mac with Apple silicon, jq 1.8.2, on 2027-01-02, under load (load average 40 to 55), so these are no limits of the design:

- A list that grows without end was stopped after 0.7 to 1.4 seconds. The most that a reading every few
  hundredths of a second saw was 902 MiB.
- Outside weapon, the same jq took 1.3 GB within 1.3 seconds of processor time, and a text that doubles itself took 1.8 GB
  within 0.26 seconds, which is shorter than two looks of the guard are apart.
- A filter that only spins was stopped after 10.3 seconds.

## What stays open

- **jq is native code without a sandbox.** A free filter exercises more of it than a fixed one would, and a jq with a
  hole can read and send what your account can.
- **On macOS a fast filter passes the memory bound** between two looks. What the system has compressed or written
  to the disk does not count there.
- **The list of processes shows the filter** to other users of the machine.
- **The words forbidden in a filter are a list** in front of a program that can read files. They follow from the
  grammar of jq 1.7 and 1.8; a later version has to be tried again.
- **The time is not exact.** The 10 seconds count from the start of the program. The server waits 5 seconds longer for
  the two processes before it.

## Rejected

- **An entry of `OPERATIONS`.** It would have opened HTTP, the page and Rhai with it.
- **The name of the caller as the door.** Each caller writes it itself.
- **A path, or a handle to a file.** The model would then read what the user can.
- **The input in a temporary file.** It would stay when weapon is killed.

## Not decided

git and ffmpeg. Each gets a change and a key of its own, and git a decision of its own.

## Held by

`crates/weapon/tests/jq_over_mcp.rs`, with the real jq; it is installed in CI, where a missing one is an error. `jq.rs`,
`frames.rs` and `mcp.rs` in weapon, `gate.rs` in weapon-arsenal, and `local.rs`, `memory.rs`, `input.rs` and
`turn.rs` in weapon-flow. [`Arsenal.lean`](../../lean/Weapon/Arsenal.lean) states it as
`a_local_one_has_a_hand_or_the_open_door`: a local program runs because a hand started it, or because it is jq, its
values came by the door of MCP and the key is set. That is about what weapon starts and not about what jq does.
