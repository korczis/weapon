---
id: project.weak-evidence-stays-weak
version: 1
kind: rule
title: A coincidence of radio and network stays weak evidence
description: A join of a radio sighting and a network one rests on a maker and a time alone; its score has a proven ceiling, a pair that would mislead is refused, and a join permits nothing.
statement: Never let a join of a radio and a network sighting score above VENDOR_TIME_CAP, never let distance in time raise it, refuse a simulated sighting beside a real one, an unknown time and a clock error wider than the window instead of scoring them low, and never start anything from a join without a person.
status: active
class: blocking
depends_on: [project.a-finding-permits-nothing@1]
tags: [correlation, evidence, radio]
---

# Rationale

[ADR 0001](../../../../docs/adr/0001-cross-layer-rf-network-federation.md) §3: sensors repeat and scans run
long, so a match in time is cheap. A score that looked like a probability would send somebody to the
wrong door.

# Required behaviour

- `correlate` in `crates/weapon-core/src/correlation.rs` is the only join, and `Desk::correlate` the only
  way to it from outside. The command, HTTP, MCP and Rhai call the operation.
- A sighting says itself whether it is simulated and how wrong its clock may be. Neither has a default.
- An empty maker or model is an unknown one, and two unknown ones do not match.
- The ceiling is a decision. A text calls it that and never a measured rate.

The features this rule binds: [Correlation](../../features/correlation.md).

# Failure behaviour

The tests below fail when a score passes the ceiling, when a pair that must be refused is scored, and when
the surfaces answer differently. No test can tell whether a sighting that somebody typed is true.

# Verification

```sh
cargo test -p weapon-core correlation && cargo test -p weapon --test surfaces && just lean
```

```json
{
  "gates": ["coverage", "lean", "proofs", "site-browser"],
  "tests": [
    "crates/weapon-core/src/correlation.rs::the_score_is_the_one_of_its_model",
    "crates/weapon-core/src/correlation.rs::refusals_are_by_rule_not_a_low_score",
    "crates/weapon-core/src/operations.rs::a_radio_and_a_network_sighting_are_joined_weakly_or_refused",
    "crates/weapon/tests/surfaces.rs::a_pair_of_sightings_is_judged_alike_on_every_surface"
  ]
}
```
