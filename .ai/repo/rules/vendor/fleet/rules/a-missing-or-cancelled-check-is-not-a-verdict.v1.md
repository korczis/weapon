---
id: fleet.a-missing-or-cancelled-check-is-not-a-verdict
version: 1
kind: rule
title: A missing or cancelled check is not a verdict
description: On GitHub, a pull request is called green, red or stuck only after its run has been read by its steps for one named attempt. A pull request the forge calls CONFLICTING gets no pull_request run at all, and in a stack of pull requests the trunk enters at the bottom link only.
statement: Before calling a pull request green, red or stuck, read what GitHub actually ran. A pull request the forge calls CONFLICTING (DIRTY) starts no pull_request workflow, so missing checks on it mean the trunk has not been merged in yet. They are neither a pass nor a stuck queue. A cancelled job or run is read by its steps, for one named attempt (`gh run view <id> --attempt <n> --json jobs`), because a workflow that cancels itself at its first red marks the failed job cancelled too, the REST jobs list returns 30 jobs a page, and a read with no attempt sees only the newest attempt. In a stack of pull requests, the trunk is merged into the bottom link only, and each link above takes the new head of the link below it, because the forge judges each link's mergeable state against that link's own base branch.
status: active
class: advisory
depends_on: []
tags: [ci, github, pull-requests, evidence, integration]
---

# Rationale

On 2026-12-06 one repository of the fleet showed three states in which GitHub's summary of a
pull request does not say what was judged:

- A pull request the forge called CONFLICTING showed no validate run. Its head had three runs,
  all of them a `pull_request_target` workflow that runs on the base. GitHub documents this:
  a workflow does not run on pull_request activity while the pull request has a merge conflict.
  Where derived files are merged by a per-clone driver the forge cannot run, nearly every
  landing makes the other open pull requests CONFLICTING. That is the normal state there, not
  a rare one.
- A run that cancelled itself at its first red read as 31 cancelled jobs and one failed fan-in.
  The red was two failed steps of a job whose own conclusion said `cancelled`. Once a rerun had
  been queued, the usual "jobs with a failed step" query answered nothing, because it read the
  newest attempt, which had no steps yet. The same week another worker described a run as
  having "no failed step", although one job held one.
- In a stack of four pull requests, 63 commits behind the trunk, only the bottom read DIRTY.
  The three links above read MERGEABLE, because each was judged against its own base branch.

The rule is advisory because the remedy is a way of reading, which each repository's own
tooling can turn into a gate. A run that names the step that ended it, or a pre-push check that
refuses the trunk merged into an upper link, enforces it where it exists.

# Required behaviour

- **No checks on a CONFLICTING head means the trunk is not merged in.** Bring the trunk in
  first, then read the run of the new head. Never wait for a run that cannot start, and never
  call the head green.
- **A cancelled job or run is read by its steps, for one named attempt.**
  `gh run view <id> --attempt <n> --json jobs --jq '.jobs[] | . as $j | .steps[] | select(.conclusion == "failure") | "\($j.name) [\($j.conclusion)] :: \(.name)"'`
  lists every job of that attempt with its failed steps, cancelled jobs included. Prefer it to
  the REST list `actions/runs/<id>/jobs`, which returns 30 jobs a page unless `per_page` is
  raised. An empty answer means no step failed only once every job of that attempt has
  completed. Read the failed job's log with `gh api --allow-escape-sequences
  repos/<owner>/<repo>/actions/jobs/<job>/logs`, with the escape codes stripped, before the
  run is called red for a reason or rerun.
- **A rerun follows a reading.** A run is rerun when no step of it failed (a lost runner, a
  cancel from outside), or when the failed step is a flake whose cause is named with its
  evidence and recorded. Any other failed step is fixed. Where a run cancels itself at its
  first red, one attempt shows one red, so a rerun after a flake can still meet a real one.
- **The trunk enters a stack at its bottom link.** Merge the trunk into the lowest open link.
  Then each link above merges the new head of the link below it, one at a time going up. An
  upper link never takes the trunk directly: that stands it on two bases and leaves the bottom
  conflicting. Judge each link's relation to the trunk with git (`git rev-list --count
  <head>..origin/<trunk>`, `git merge-tree --write-tree`), never by the forge's mergeable
  state of an upper link.

# Failure behaviour

A report, handover or board message that calls a pull request green, red, cancelled from
outside or stuck without the step-level reading above is a defect of that report, and the next
message corrects it. A rerun that was started without the reading is named as such.

# Verification

`majordomus doctor` lists this rule among the fleet pack's files and warns while a repository
lags the pack. The reading itself is checked against any self-cancelled run of the
repository: the step-level query of that run's named attempt must name the failed step that
the job's conclusion hides.
