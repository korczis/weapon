---
id: project.a-finding-permits-nothing
version: 1
kind: rule
title: A finding picks among what a person permitted and permits nothing
description: What a scanner answers is untrusted; between two steps of a flow crosses only an address that was asked for and is not excluded, and every job spends a permit of the engagement as it is then.
statement: Hand from one scanner to the next only an IPv4 address that lies in the targets a person asked for and in no exclusion; read the engagement anew and spend a permit before every job; divide the rate among the steps; count a record of anything that was not asked for as a failure and end the flow at an address nobody permitted; and never let a finding or an event start a scan by itself any other way; a script that a person runs may start one with `operate`, judged like any scan.
status: active
class: blocking
depends_on: [project.arsenal-is-engagement-gated@1]
tags: [security, flows, engagement, federation]
---

# Rationale

The owner asked on 2026-12-30 for flows in which masscan discovers machines and nmap starts for each one.
A scanned machine decides what a scanner reports of it. Without this rule it could steer where weapon
sends next. [ADR 0009](../../../../docs/adr/0009-a-flow-is-a-scanner.md) records the quorum.

# Required behaviour

- `Line` in `crates/weapon-flow/src/steps.rs` is the only way from one step to the next. Its model in
  `lean/Weapon/Flow.lean` answers the same cases.
- A step is a scanner of the configuration, asked through `Hub`, so the checks of a single scan hold.
- The rate of a job is decided at its start by `lent` in the same file, so that all open jobs together stay
  within the rate. A job counts until its end was read.
- Ports come from the table and the request, never from a finding.
- A flow that did not look at everything it found says how much is left and has not succeeded.

The features this rule binds: [Flows](../../features/flows.md).

# Failure behaviour

The tests below fail when a host outside crosses a step, when a changed engagement does not end the flow
and when a stray record does not fail it. No test proves that a scanner sent nothing it does not report.

# Verification

```sh
cargo test -p weapon-flow --lib && cargo test -p weapon --test flow
```

The test with the real programs needs a closed Linux network; `scripts/neighbours.sh` runs it in `scripts/lab.sh`.

```json
{
  "gates": ["coverage", "lean", "proofs", "neighbours"],
  "tests": [
    "crates/weapon-flow/src/steps.rs::a_history_ends_as_in_the_model",
    "crates/weapon-flow/src/steps.rs::rates_and_slices_are_those_of_the_model",
    "crates/weapon/tests/flow.rs::the_jobs_of_a_flow_never_have_more_than_its_rate_and_hold_every_address_once",
    "crates/weapon/tests/flow.rs::an_engagement_that_was_changed_ends_the_flow",
    "crates/weapon/tests/flow.rs::a_flow_whose_scanner_goes_beyond_what_it_was_asked_for_has_failed",
    "crates/weapon/tests/flow.rs::a_flow_whose_scanner_leaves_the_permitted_addresses_is_stopped",
    "crates/weapon/tests/flow.rs::the_real_masscan_and_the_real_nmap_are_one_flow"
  ]
}
```
