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
  line cannot be written. A malformed request and an unknown name are errors, not refusals.
- Every invocation path goes through `Registry::invoke`, which refuses a capability marked `high`
  outside elevated mode. A path that writes its line first asks `Registry::permitted` before it, so
  that the refusal is logged as one. A saved script runs in the engine and not in
  `Registry::invoke`; it asks `Registry::permitted` as well.
- A script, a reaction as well, is read and run only on the thread that `with_room` in
  `crates/weapon-core/src/rhai_room.rs` makes. A stack that overflows ends the whole server. The compiler
  holds one half of this, that the thread is the right one: `End::new`, which every engine and every reading
  of a script needs, and `Reactor::load` ask for a `Room`, which only `with_room` lends. Do not give `Room`
  another way to be made. The other half, that the stack is large enough, the compiler does not see. It
  rests on bounds and on tests: no value nests deeper than `script.items`, no script keeps a function that
  holds a value or has a pointer to a function of Rhai, which could keep one for it, no value with such a
  function in it is measured, written or given away, and no function runs a text as a script, neither `eval`
  nor Rhai's own `parse_json`. A new
  function of the engine, or a new version of Rhai, that lets a script nest anything else needs a bound and
  a case in those tests.
- A text that claims one of these controls states its limit beside it (`docs/register.md`, rule 4).

The features this rule binds: [Audit log](../../features/audit-log.md),
[Exec gate](../../features/exec-gate.md), [Federation](../../features/federation.md),
[HTTP API](../../features/http-api.md), [Invocation](../../features/invocation.md),
[Libraries](../../features/libraries.md), [MCP server](../../features/mcp-server.md),
[Reactions](../../features/reactions.md), [Rhai editor](../../features/rhai-editor.md),
[Rhai pipelines](../../features/rhai-pipelines.md), [Console](../../features/scan-console.md),
[Scoped scan](../../features/scoped-scan.md).

# Failure behaviour

`cargo test` fails when a request without the token is answered, when a refusal leaves no line or
when a capability marked `high` runs outside elevated mode. It fails as well when one of the
`compile_fail` examples of `Room` compiles: making one by hand, sending it to another thread, or loading
a reaction without it. The experiments `invocation-log` and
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
    "crates/weapon-core/src/rhai_room.rs::a_thread_has_the_room_that_was_asked_for",
    "crates/weapon-core/src/rhai_engine.rs::the_deepest_script_fits_its_stack",
    "crates/weapon-core/src/rhai_engine.rs::the_deepest_value_fits_the_stack_of_a_script",
    "crates/weapon-core/src/rhai_engine.rs::json_is_read_as_data",
    "crates/weapon-core/src/rhai_engine.rs::no_function_that_holds_a_value_is_kept",
    "crates/weapon-core/src/rhai_engine.rs::a_function_that_holds_a_value_goes_nowhere",
    "crates/weapon/tests/script_bounds.rs::a_function_of_rhai_puts_no_function_into_a_map",
    "crates/weapon-core/src/rhai_room.rs::no_place_for_a_function_is_left_out",
    "docs/experiments/invocation-log/requests.mjs",
    "demo/tests/e2e.test.sh"
  ]
}
```
