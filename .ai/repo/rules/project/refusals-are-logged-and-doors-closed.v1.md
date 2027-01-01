---
id: project.refusals-are-logged-and-doors-closed
version: 1
kind: rule
title: Refusals are logged and the doors stay closed
description: A request weapon turns down leaves a line in the audit log, or is counted there in a flood, every HTTP request that is more than a read shows the local token, and every invocation asks the registry whether it is permitted.
statement: Never add a route, an operation or a call path that runs or changes something without the local token, that turns a request down without Audit::refuse, or that invokes a capability without the check of its danger in the registry.
status: active
class: blocking
depends_on: []
tags: [security, audit, http]
---

# Rationale

The audit of weapon against its own claims (`PAPER.md` §6) found three promises that no code kept:
any local program could drive the HTTP server (F1), the `danger` level stopped nobody (F4), and a
refused command left no trace (F5). They were closed in December 2026. Each reopens with one new
route or one early return that goes around the check.

# Required behaviour

- A new route that is not a GET passes `guard` in `crates/weapon/src/door.rs`, which refuses a
  foreign origin and asks for the local token. No route is mounted outside that layer.
- A new GET that can run or change something, as `/live` can, asks `AppState::knows` before it does.
- Every place that turns a request down goes through `Audit::refuse`; the HTTP door counts what comes
  past 60 a minute for one reason instead of listing it. The line says what was asked,
  by whom and why, and never holds a token that was shown. The request is refused also when the
  line cannot be written. A malformed request and an unknown operation are errors, not refusals; a call to a server that nobody configured is one.
- What starts something writes its line with `Audit::begin`, as a kind of `Start`, and its end with the
  `Begun` it got, on every path out of it. The end is an `Ending`: exit codes, counts and words of weapon's own, never
  the output, the text of an error or what a scanner said. A line about how something went on is a kind of `After`.
- Nothing is sent to a neighbour, a connection included, before there is a line for it. Only a stop goes on without one.
- A program is started through the `Programs` that `Begun::around` hands out, so that a server which is told to stop can end it. One that is to outlive weapon is started with `Audit::start` and does nothing before it has its word.
- Another process may hold the log for seconds, so the server writes no line on a thread that answers requests, and strangers
  take only a few of the others.
- Every invocation path goes through `Registry::judge`, which reads the files again and refuses a
  capability marked `high` outside elevated mode, and one whose hash is not the expected one. It is asked
  before the line of the call is written, so that a refusal is logged as one. A saved script is judged there
  too, and the text that was judged runs.
- The operator's reason for the danger of a capability goes into the line of its call (`Call::logged`).
- A text that claims one of these controls states its limit beside it (`docs/register.md`, rule 4).

The features this rule binds: [Audit log](../../features/audit-log.md),
[Cases](../../features/cases.md), [Exec gate](../../features/exec-gate.md), [Federation](../../features/federation.md),
[HTTP API](../../features/http-api.md), [Invocation](../../features/invocation.md),
[Libraries](../../features/libraries.md), [MCP server](../../features/mcp-server.md),
[Reactions](../../features/reactions.md), [Rhai editor](../../features/rhai-editor.md),
[Rhai pipelines](../../features/rhai-pipelines.md), [Console](../../features/scan-console.md),
[Scoped scan](../../features/scoped-scan.md).

# Failure behaviour

`cargo test` fails when a request without the token is answered, when a refusal leaves no line or
when a capability marked `high` runs outside elevated mode. The experiments `invocation-log` and
`agent-reach` exit 1 when the number of lines a request leaves changes. No check finds a new path
by itself: the author adds its refusal to the tests, and the reviewer asks for it.

# Verification

```sh
cargo test -p weapon-core -p weapon
just experiments
```

```json
{
  "gates": ["coverage", "experiments", "demo"],
  "tests": [
    "crates/weapon/src/http.rs::anything_but_a_read_needs_the_local_token_and_a_refusal_is_logged",
    "crates/weapon/src/app.rs::a_capability_marked_high_waits_for_elevated_mode",
    "crates/weapon/tests/log_first.rs::what_cannot_be_logged_does_not_start",
    "crates/weapon/tests/log_chain.rs::a_weapon_that_is_killed_leaves_a_beginning_that_is_listed",
    "crates/weapon-core/src/audit.rs::every_beginning_gets_an_end_that_names_it",
    "crates/weapon-core/src/remote.rs::a_neighbour_is_not_contacted_before_there_is_a_line",
    "crates/weapon/tests/log_chain.rs::a_server_that_is_told_to_stop_leaves_no_beginning_open",
    "crates/weapon/tests/flow.rs::a_server_that_is_told_to_stop_begins_no_flow",
    "crates/weapon-core/src/audit.rs::an_end_that_the_log_did_not_take_is_written_before_the_next_line",
    "crates/weapon/tests/log_chain.rs::a_log_that_nobody_reads_is_given_up_on_every_surface",
    "crates/weapon-core/src/audit.rs::an_end_keeps_no_text_of_others",
    "crates/weapon/src/app.rs::a_log_that_another_process_holds_stops_no_thread_that_answers",
    "docs/experiments/invocation-log/requests.mjs",
    "demo/tests/e2e.test.sh"
  ]
}
```
