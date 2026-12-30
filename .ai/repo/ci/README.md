---
schema: context/v1
id: ai.repo.ci
kind: context
title: CI model
description: The gates that CI, the hooks and majordomus finish run, declared once in gates.yaml and compared with the workflows by a gate of its own.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# CI model

[`gates.yaml`](gates.yaml) names every check, the job or the hook that runs it, and the command. A
job or a check that is added, renamed or dropped is changed there in the same commit:
`node scripts/gates/ci-model.mjs` compares the file with `.github/workflows/`, `.githooks/` and
`.ai/repo/policy.yaml`, and CI refuses a difference in either direction.

## From a change to the live site

One workflow, `ci`. The jobs `rust`, `neighbours`, `lean` and `experiments` have to pass before `site`
builds and audits the site; `bench` holds nothing up. On main `deploy` publishes that build and
*Verify production* reads the live site as a reader does. A pull request stops after `site`. A new push
replaces the older run of a pull request, never a run on main.
`crates/weapon/tests/rules.rs` holds this order.

The four jobs before `site` keep what they said as the artifacts `evidence-<job>`, and `site` builds the
pages of the test results from them ([the rule](../rules/project/a-claim-shows-its-test.v1.md)). A
missing or incomplete log stops the build. `scripts/evidence.sh` is the shell of those steps, so the
command itself stays the one `gates.yaml` names.

`deploy` refuses a commit that does not descend from the live one, so an old run started again cannot
replace a newer site. A live commit that this history does not know, or that cannot be read, is refused
too: after a rewritten history a person starts the workflow on main and names the live commit in
`replaces`.

## When a task is done

`majordomus finish --outcome completed` runs the gate `done`, `node scripts/gates/done.mjs`. It
answers

| Exit | Means |
| --- | --- |
| 0 | the commit is on main, production serves a build that contains it, and *Verify production* passed on that build |
| 10 | one of the three does not hold yet |
| 12 | one of them could not be read |

`finish` accepts only 0. Work that is not live yet ends as `partial` or `blocked`, with a note.
Another commit is asked about with `just done <commit>`.

## The site audit

`scripts/gates/site-audit.mjs` runs the owner's audit, vendored in `scripts/vendor/site-audit/`, on
the built site before the deploy and on production after it. The existence matrix
([features](../features/README.md)) is judged between the build and the browser tests. Each has a
baseline in `scripts/gates/`: an entry needs a reason and an issue, an entry that no longer fails has
to go, and none may be added.

`just gates` runs what is judged without a browser, `just site-audit` the audit of a built site.
