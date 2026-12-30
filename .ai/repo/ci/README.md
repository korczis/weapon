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
`node scripts/gates/ci-model.mjs` compares the file with `.github/workflows/`, `.githooks/`,
`enforcement` in `.ai/repo/policy.yaml` and the recipe `verify` of the `justfile`, and CI refuses a difference
in either direction. A line it does not know is refused, wherever it stands.

## From a change to the live site

One workflow, `ci`. The jobs `rust`, `neighbours`, `lean` and `experiments` have to pass before `site`
builds and audits the site; `bench` holds nothing up. On main `deploy` publishes that build and
*Verify production* reads the live site as a reader does. A pull request stops after `site`. A new push
replaces the older run of a pull request, never a run on main. The rule
[`only-a-tested-commit-is-published`](../rules/project/only-a-tested-commit-is-published.v1.md) says
what holds this and what no check sees.

The four jobs before `site` keep what they said as the artifacts `evidence-<job>`, and `site` builds the
pages of the test results from them ([the rule](../rules/project/a-claim-shows-its-test.v1.md)). A
missing or incomplete log stops the build. `scripts/evidence.sh` is the shell of those steps, so the
command itself stays the one `gates.yaml` names.

The tests that judge the built site are shown on it too. Its pages say of them that nothing is published
unless they pass; after they ran, the gate `site-results` compares their logs with the pages
([ADR 0008](../../../docs/adr/0008-ci-runs-on-github-machines.md)).

- **`site`** has the whole history, because its baselines are compared with main as it was before the
  change. In a shallow clone they refuse to judge.
- **`deploy`** asks `scripts/gates/served.mjs` what is live and what is being deployed. It refuses to go
  over a newer commit, one beside this history or one nobody can name, and waits up to 10 minutes for an
  older deploy that is still going on. After a rewritten history a person starts the workflow on main
  and gives `replaces` the names the refusal printed.
- ***Verify production*** runs `scripts/gates/production.mjs`: the browser suite and the site audit, from
  the tree that is live. When the next deploy lands while they run, a failure does not count and they
  start again on the new tree.

## When a task is done

`majordomus finish --outcome completed` runs the gate `done`, `node scripts/gates/done.mjs`. It
answers

| Exit | Means |
| --- | --- |
| 0 | the commit, or the one its pull request was squashed into, is on main, production serves a build that contains it, and *Verify production* passed on that build |
| 10 | one of the three does not hold yet |
| 12 | one of them could not be read |

`finish` accepts only 0. Work that is not live yet ends as `partial` or `blocked`, with a note.
Another commit is asked about with `just done <commit>`.

## The site audit

`scripts/gates/site-audit.mjs` runs the owner's audit, vendored in `scripts/vendor/site-audit/`, on
the built site before the deploy and on production after it. The existence matrix
([features](../features/README.md)) is judged between the build and the browser tests. Each has a
baseline in `scripts/gates/`: an entry needs a reason and an issue, an entry that no longer fails has
to go, and none may be added. `scripts/gates/proofs.mjs` keeps the third,
the models in Lean that share no case with the code. A baseline is one of the files that
`scripts/gates/baseline.mjs` names. What a feature file calls "not applicable" also stands in `scripts/gates/not-applicable.json`.

`just gates` runs what is judged without a browser, `just site-audit` the audit of a built site.
