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
