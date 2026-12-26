---
id: fleet.ci-runs-once-per-change
version: 1
kind: rule
title: A change runs its CI once
description: No GitHub workflow of the fleet triggers on pull_request and also on push to branches other than the trunk, so a pull request's head starts one run, not two.
statement: A workflow that runs on `pull_request` runs on `push` only for the trunk (and long-lived branches the repository names), or for tags; work on a branch is judged by its pull request's run, or by `workflow_dispatch` when it has none. A duplicate is not started and then cancelled, because a cancelled run reads as a failed required check. `ci-runs-once.py <repo>` passes on the trunk, and a file that must keep both triggers says why in `# ci-runs-once: exempt <reason>`.
status: active
class: blocking
depends_on: [fleet.a-missing-or-cancelled-check-is-not-a-verdict@1]
tags: [ci, github, runners, cost]
---

# Rationale

The hosted runners are one pool for the whole account, not one per repository (/evolve
principle 12). On 2026-12-15 about 36 runs of the owner's repositories sat queued at once, and
each pull request in four of them consumed two full runs: their CI ran on `pull_request` and on
`push` to every branch but the trunk (`branches-ignore: [main]`), so every push to a branch with
an open pull request started the same jobs twice.

Measured on 2026-12-15 (`ci-runs-once.py --fleet <workspace>`, then the runs API):

- 15 GitHub repositories carry the pack and have workflows (16 clones). 4 offend: sig,
  sonic-playground, kompendium-epistemicke-anihilace and catharsis-as-a-service. 11 run once,
  with `push` limited to the trunk or with no `push` trigger beside `pull_request`.
- In the last 100 runs of each offender, every pull-request head also ran as a push: sig 29 of
  29 (2026-12-11 to 12-15), sonic-playground 16 of 16, kompendium 9 of 9, catharsis 11 of 11.
- sig's concurrency group includes `github.event_name`, so the push and the pull-request run sit
  in different groups and neither cancels the other. Where one group does cancel the twin,
  branch protection reads the cancelled run as a failed required check (algoglyph, 2026-12-10,
  /evolve principle 72), so cancelling is not the remedy either.

# Required behaviour

- In every workflow that triggers on `pull_request`, `push` names only the trunk (and any
  long-lived branch the repository declares, passed as `--allow-branch`), or only tags.
  `branches-ignore`, a `push` with no branch filter, `'**'` and feature-branch patterns are
  refused, whatever the concurrency group says.
- Work on a branch without a pull request is run with `workflow_dispatch`, or by opening the
  pull request (as a draft if it is not ready).
- A workflow that must keep both triggers (a fork that syncs its upstream, for example) carries
  the line `# ci-runs-once: exempt <reason>`; the check lists it with its reason on every run.
- The check is wired where the repository judges its CI model: a step of the gates job, or a
  gate in `.ai/repo/ci/gates.yaml`, running `ci-runs-once.py --worktree .` (or a port of it in
  the repository's own language, with the same self-test cases).

# Failure behaviour

The repository's gate fails and the change does not merge. Fleet-wide, `ci-runs-once.py --fleet
<workspace> --baseline <list>` fails on an offender the list does not name, and on a listed one that
now runs once (remove it: the list only shrinks). It started on 2026-12-15 with the four
offenders above.

# Verification

`ci-runs-once.py --self-test` runs nine trigger shapes, the exemption, the fleet walk and the
shrink-only list against scratch repositories; a planted defect that admits `branches-ignore`
fails 7 of its 18 checks, and one that never asks to remove a paid entry fails 1. On the
workspace of 2026-12-15 it reads 16 clones, refuses the four workflows above, and passes the
other twelve.

# Adoption

Each repository adopts the rule through its own pull request: change `push` to the trunk (keep
`pull_request` and `workflow_dispatch`), wire the check, and read the next pull request's runs
(`gh run list --branch <b> --json event,headSha`): one run per head. The four offenders leave the
fleet list in the same change.
