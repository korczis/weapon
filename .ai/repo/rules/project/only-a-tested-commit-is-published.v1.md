---
id: project.only-a-tested-commit-is-published
version: 1
kind: rule
title: Only a tested commit is published
description: One workflow leads from the tests to the live site. No step with a gate can be skipped or ignored, no older commit replaces a newer site, and production is checked on the tree it serves.
statement: Never add a way to publish the site beside the job deploy of ci.yml, a condition, an ignored failure or a second command to a step that holds a gate, or an entry to a baseline.
status: active
class: blocking
depends_on: []
tags: [ci, deploy, site]
---

# Rationale

Until December 2026 the deploy ran beside the tests, and every merge cancelled the tests of the one
before, so commits went live that no test had passed. A review of the workflow that replaced it switched
five gates off with one line each, and both checks of its shape stayed green.

# Required behaviour

- The order is `rust`, `neighbours`, `lean` and `experiments`, then `site`, and on main `deploy` and
  *Verify production*. Only `deploy` may write.
- A step that holds a gate runs gates and nothing else, without `if` and `continue-on-error`, in a shell
  that stops at an error. A check that is added goes into `.ai/repo/ci/gates.yaml` in the same commit.
- A job on a hosted machine names nothing under `/usr/local`.
- A baseline only shrinks. Its file is one of those in `SEEDS` of `scripts/gates/baseline.mjs`.
- A file in `scripts/gates/` is imported by `tests/gates.test.mjs`, where every line of it runs.
- A site that is not older than the commit is replaced only by a person, who starts the workflow on main
  and names in `replaces` what may go.

# Failure behaviour

`cargo test` refuses the wrong order, a second writer and a loose step. `scripts/gates/ci-model.mjs`
refuses the rest of the list for the jobs. Each looks at the step that runs the other, so one line
cannot switch off both.

No check sees these, and the reviewer looks for them:

- a change to a gate itself, or to `SEEDS`, in the commit that needs it;
- a reason after "not applicable" in a feature file that is not true: every run prints the list of them,
  and the matrix shows each as `n/a`;
- a job or a step that is no gate and changes files or the environment before a gate runs.

# Verification

```sh
cargo test -p weapon --test rules
just gates
```
