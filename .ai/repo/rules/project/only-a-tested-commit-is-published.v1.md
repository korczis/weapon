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
five gates off with one line each, and both checks of its shape stayed green. A second review did it
again, with spellings that the longer list of forbidden ones did not have.

# Required behaviour

- The order is `rust`, `neighbours`, `lean` and `experiments`, then `site`, and on main `deploy` and
  *Verify production*. Only `deploy` may write.
- A step that holds a gate runs gates and nothing else, without `if` and `continue-on-error`, in a shell
  that stops at an error. A check that is added goes into `.ai/repo/ci/gates.yaml` in the same commit.
- `ci-model.mjs` lists what a workflow may hold beside its gates: variables with their values, shells,
  runners, actions, setup lines. A new one is a line in that list. `ci.yml` is the only workflow.
- A hook is what `gates.yaml` makes of it, line for line, and it is executable.
- A job on a hosted machine names nothing under `/usr/local`.
- A baseline only shrinks. Its file is one of those in `SEEDS` of `scripts/gates/baseline.mjs`.
- A file in `scripts/gates/` is imported by `tests/gates.test.mjs`, where every line of it runs.
- A blocking rule ends its section *Verification* with one JSON block that names the gates and tests which
  hold it. A new gate is named by a rule.
- A site that is not older than the commit is replaced only by a person, who starts the workflow on main
  and names in `replaces` what may go.

# Failure behaviour

`cargo test` refuses the wrong order, a second writer and a loose step. `scripts/gates/ci-model.mjs`
refuses the rest of the list for the jobs. `scripts/gates/rules.mjs` refuses a rule without its block, a
gate or a test in it that is gone, a test that none of the rule's gates runs, and a gate without a rule. Each looks at the step that runs the other, so one line
cannot switch off both.

No check sees these, and the reviewer looks for them:

- a change to a gate itself, or to `SEEDS`, in the commit that needs it;
- a reason after "not applicable" in a feature file that is not true: a new pair is a line in
  `scripts/gates/not-applicable.json`, and the run names it;
- what a listed action or a setup line does by itself, and a tag of an action that is moved;
- whether a test that a rule names would fail when the rule is broken;
- the settings of GitHub, and a clone whose hooks were never installed (`just hooks`).

# Verification

```sh
cargo test -p weapon --test rules
just gates
```

```json
{
  "gates": ["ci-model", "gates-tested", "rules", "newer-than-live", "production", "done", "coverage"],
  "tests": [
    "tests/gates.test.mjs",
    "crates/weapon/tests/rules.rs::only_what_passed_the_tests_is_published",
    "crates/weapon/tests/rules.rs::the_step_that_judges_the_others_runs"
  ]
}
```
