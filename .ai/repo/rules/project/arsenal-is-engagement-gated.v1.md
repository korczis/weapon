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

- `clear` in `crates/weapon-arsenal/src/gate.rs` is the only maker of a `Cleared`, and `guard` in
  `crates/weapon-flow/src/guard.rs` takes nothing else.
- The gate asks `Config::may_run`, `Modes::permit` and `Engagement::permit`. It adds no second
  decision on addresses, ports, rate or time.
- A run is written to the audit log before it starts, and a refusal goes through `Audit::refuse`.
- An active program takes addresses and no names, until an engagement can name hosts.
- A program gets the environment of `surroundings.rs` and an empty home. Adding a variable to it needs a
  reason why no program reads options, targets or secrets from it.
- The guard kills the group of the program at its limit, after its end and when the wire from the
  first process closes; the first process does it when the guard is killed or does not answer. The program
  starts only after both know its group.
  Nothing that reads, parses or writes runs in the thread that decides this.
- A job outlives whoever asked for it and never its limit. Its keeper takes the place of the first process
  and refuses a configuration that differs from the one of the process that asked.
- Active programs inside one engagement take turns. A job whose events are not all there has failed.
- A passive program is asked over HTTP, MCP and Rhai only through `lookup`, which takes a tool and a target and
  no option, starts `weapon arsenal run` and refuses an active program before anything starts.
- A local program has no target and sends nothing. It gets its values only from `weapon arsenal local`, its input as
  bytes and never as a path, and no variable but those its entry of the catalog names. git alone gets the path of a
  repository, which is untrusted: a new read of git is added only when a test shows that a hostile one starts nothing,
  reaches no remote and stays as it is (ADR 0028). ffmpeg gets the one file that weapon opened for it and no path; a new
  job or format is added only when a test shows that a hostile file opens no other one and calls nobody (ADR 0029). It is refused over HTTP, MCP and Rhai until a decision record
  opens it there. So is every mode that `Mode::answers_callers` does not name.
- An active program is asked over HTTP, MCP and Rhai only as a server in `Config.locals`, so the checks of
  a federated scanner hold for it too.
- That a new active program holds its limits, and that no file or variable adds to them, is tried on the
  loopback address before it is added, and `docs/arsenal.md` says with which version.

The features this rule binds: [Arsenal](../../features/arsenal.md).

# Failure behaviour

`cargo test -p weapon-arsenal -p weapon-flow -p weapon` fails when an active entry lacks a limit, when a
refusal leaves no line, when a program outlives its time or weapon, when it gets a variable that is not
on the list and when `docs/arsenal.md` differs from the catalog. No test measures the packets on the
wire or looks for a program that starts its own session. No test finds out whether a program is rightly called passive: a reviewer asks.

# Verification

```sh
cargo test -p weapon-arsenal -p weapon-flow -p weapon
```

```json
{
  "gates": ["coverage"],
  "tests": [
    "crates/weapon-arsenal/src/catalog.rs::an_active_program_is_handed_every_limit",
    "crates/weapon-arsenal/src/gate.rs::every_refusal_says_why_and_is_logged",
    "crates/weapon-arsenal/src/surroundings.rs::little_passes",
    "crates/weapon-arsenal/src/catalog.rs::a_caller_reaches_only_the_passive_mode",
    "crates/weapon/tests/local.rs::a_local_program_is_reached_from_the_command_line_only",
    "crates/weapon/tests/git.rs::a_hostile_repository_starts_nothing_and_stays_as_it_is",
    "crates/weapon/tests/media.rs::a_file_that_names_others_opens_none_of_them",
    "crates/weapon/tests/media.rs::nobody_is_called",
    "crates/weapon/tests/arsenal.rs::whatever_ends_weapon_ends_the_program",
    "crates/weapon/tests/lookup.rs::a_program_ends_with_a_server_that_is_killed"
  ]
}
```
