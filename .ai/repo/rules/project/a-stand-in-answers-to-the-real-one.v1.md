---
id: project.a-stand-in-answers-to-the-real-one
version: 1
kind: rule
title: A stand-in answers as the real program does, and a test compares them
description: A fake scanner, a hand-written record or a copied loop in a test proves only what somebody believed, so each belief is also asked of the real program or of its published contract.
statement: Never let a test pass on a stand-in that permits what the real program refuses, on data the test wrote for itself, or on a copy of the code it is meant to run, unless another test asks the real one the same question.
status: active
class: blocking
depends_on: [project.neighbours-are-stated-once@1]
tags: [testing, federation, quality]
---

# Rationale

A quorum of three readers on 2026-12-30 found tests that agreed with a mistake. The reaction example
"asked for a banner", and its test passed because the stand-in allowed a call that the real hub always
refuses. The test that "holds the record format" read lines it had written itself. A recorded run was
published with a different input from the one that was sent, and the test that repeats it repeated
the mistake.

# Required behaviour

- A stand-in refuses what the real program refuses. When it knows a tool of a neighbour by name, a test
  in `scripts/neighbours.sh` runs the same script or call against the real one.
- Names in records that a test writes by hand are compared with the `outputSchema` the neighbour
  publishes. What no contract tells, such as a banner, says so in the test.
- A test runs the code and never a copy of it. Logic in a file that coverage exempts is moved out first.
- What is recorded for a reader is written after the last change of the input, from the request that
  was sent.
- A test marked `#[ignore]` is run by `scripts/neighbours.sh`, which CI runs. A benchmark or a check that
  skips itself prints that it did, and a document that names it says when it runs.

# Failure behaviour

`crates/weapon/tests/rules.rs` fails when a file holds an ignored test that `scripts/neighbours.sh`
does not run, when a test inside a source file is ignored, since no script runs it there, or when CI does not
run that script. No check finds a stand-in that is too kind: the
reviewer asks, for each one the change touches, which test puts the same question to the real program.

# Verification

```sh
cargo test -p weapon --test rules
just neighbours
```

```json
{
  "gates": ["neighbours", "coverage"],
  "tests": [
    "crates/weapon/tests/rules.rs::every_ignored_test_runs_against_the_real_program",
    "crates/weapon/tests/neighbours.rs::the_recorded_runs_are_what_happens",
    "tests/scanner-record.mjs",
    "tests/console-record.mjs"
  ]
}
```
