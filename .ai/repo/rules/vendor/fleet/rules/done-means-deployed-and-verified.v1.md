---
id: fleet.done-means-deployed-and-verified
version: 1
kind: rule
title: Work exists only once it is on the trunk, deployed and verified in production
description: Nothing is reported done until its commit is on main or master, the repository's web target serves that commit, and the production checks (Playwright against the deployed page plus the tests) passed on it; finish asks this live through an at-finish gate, and a surface that no route, CI job or deploy serves is deleted.
statement: Report work as done only when (1) its head is an ancestor of the trunk, (2) the deployment serves a build that contains that head, and (3) the production Playwright suite and the tests passed on that build; turn on `publication_current` in `verification.finish_requires` and declare an `at-finish` gate in the CI model that answers exit 0 when all three hold, 10 when one does not and 12 when it cannot tell, so that `majordomus finish --outcome completed` refuses anything less; delete a surface that no route, CI job or deploy serves instead of maintaining it.
status: active
class: blocking
depends_on: []
tags: [completion, deployment, production, playwright, evidence]
---

# Rationale

The owner, 2026-12-03: "co není integrated na main/master, deployed na web, verified using
playwright a testy, tak neexistuje" (what is not integrated on main/master, deployed to the web
and verified with Playwright and tests does not exist).

The same day showed why. A site's trunk sat 18 commits ahead of a production build from March:
its end-to-end gate had been refused on every push for three days by a runner image the pinned
browser did not support, and the old build kept serving a stylesheet the trunk had replaced
months earlier. Every pull request was green and every task said completed. In the same week a
scheduled monitor was cancelled by its own timeout every day and nobody was told.

A branch, a green pull request and a green CI run are claims about a tree. The reader meets a
deployment. Until the deployment serves the commit and a browser has checked it there, the work
has not reached anyone, so it is not done.

The tool already holds the mechanism: `majordomus.publication-currency` runs every gate the CI
model marks `at-finish` live when a task finishes, and refuses the outcome `completed` while one
reports that the publication is not current. Of the fifteen repositories that carried this pack
when the rule was written, one had turned it on.

# Required behaviour

- **Done is three facts, read, not assumed.**
  1. On the trunk: `git merge-base --is-ancestor <head> origin/<trunk>` after a fetch.
  2. Served: the deployment's build contains that head. Read it from production, never from
     the forge's "deployed" badge alone: `majordomus served observe --commit <head>` where the
     build publishes `build.json`, the served `revision.txt`, or the latest Pages deployment's
     sha; containment, not equality, because a later landing serves the earlier one too.
  3. Verified: the production Playwright suite passed against that build (the deploy's Verify
     production job, or the repository's production suite run against the live URL), and the
     test suite passed on the same commit.
- **Wired into finish.** The policy lists `publication_current` in
  `verification.finish_requires`, and `.ai/repo/ci/gates.yaml` declares a gate with
  `at-finish: true` whose command checks all three facts for the task's head and exits 0
  (done), 10 (not yet: not merged, not served, or not verified) or 12 (could not tell). A
  `partial` or `blocked` finish is never refused; it is the honest report of unfinished work.
- **A red or cancelled deploy is the task's own work** until production moves: every job of the
  run is read, and a scheduled or cancelled run that notified nobody is treated as red.
- **A repository with no web target** declares it in the policy with the reason (a library, a
  command-line tool, a private data store), and its gate checks the trunk and the tests only.
  An undeclared absence is a missing gate, not an exemption.
- **A dead surface is deleted.** A page, route, job, workflow or script that no route, CI job or
  deploy serves is removed in the change that finds it, or listed with a dated reason to keep it.
  It is not fixed, restyled or tested while it stays unreachable.

# Failure behaviour

`majordomus finish --outcome completed` exits 10 and records nothing while the at-finish gate
says the head is not on the trunk, not served or not verified; an answer the gate cannot reach
is reported by name and refuses `completed` too. A report, handover or message that calls work
done without these three readings is a defect of the report, corrected in the next message.

# Verification

`majordomus doctor` lists this rule among the fleet pack's files and warns while a repository
lags the pack. `majordomus finish --check` names `publication_current` as a line of the finish
contract once the policy turns it on. The gate's own refusal is proven by running its command
against a head that production does not serve (exit 10) and against the served head (exit 0).
