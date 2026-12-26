---
id: fleet.landed-work-names-its-issue
version: 1
kind: rule
title: Landed work names its plan issue, and DONE is proven by a merge Majordomus reads back
description: Work that delivers a plan issue is merged from a branch and pull request Majordomus reads as delivering it, and an issue is DONE only when `majordomus plan delivery --at HEAD` reads it as merged, released or deployed, or a shrink-only list names it.
statement: A change that delivers a plan issue lands from a branch with a path component equal to the issue's slug (and, once the id grammar reads it, a pull request title and commit subjects that end with the id in parentheses); an issue's status is DONE only when `majordomus plan delivery --at HEAD --format json` reads its stage as merged, released or deployed, unless the repository's delivery baseline lists it; that list may only shrink, and a gate in CI refuses any other DONE.
status: active
class: blocking
depends_on: []
tags: [plan, traceability, delivery, ci]
---

# Rationale

A plan whose DONE issues read as never delivered cannot say what landed: `plan next`, the
roadmap, the delivery page and the traceability of each commit say nothing true. /evolve
principles 26, 38 and 46 met it by hand in one repository after another ("unstamped landings
make the plan lie"). On 2026-12-15 sig measured it and gated it; the fleet reading the same day
(`majordomus plan delivery --at origin/HEAD --format json`, history only, in every clone that
carries the pack and a plan) gave:

| repository | DONE | DONE read `none` | id shape |
|---|---|---|---|
| oscilla | 504 | 500 | letter + 3 digits |
| prismatic-majordomus | 473 | 231 | I + 4 digits |
| v6 | 40 | 31 | I + 3 digits |
| prismatic-boxer | 29 | 29 | I + 3 digits |
| algoglyph | 16 | 16 | I + 3 digits |
| sig | 16 | 16 | I + 3 digits |
| korczis.github.io | 6 | 3 | I + 4 digits |
| sonic-playground | 3 | 3 | I + 4 digits |

829 of 1087 DONE issues (76 %) read as never merged. Two causes, both measured in sig:

- Branches and pull-request titles name no issue. That is the whole story where ids have four
  digits (prismatic-majordomus, korczis.github.io, sonic-playground).
- Majordomus 1.5.0 reads an id from a title or a commit subject only as `I` and four digits
  (record I2901: one grammar for record ids). Three-digit ids (`I016`) and prefixed ids (`K229`)
  read only from a branch path component equal to the issue's slug. The branch that
  `majordomus worktree create --issue I016` makes, `feature/I016-<slug>`, reads `none` too.

# Required behaviour

- The branch of work that delivers an issue has a path component equal to the issue's `slug`:
  `majordomus worktree create feature/<slug> --base origin/<trunk>`. One issue per branch.
- Its pull request title and commit subjects end with `(<id>)`. A reader of the history reads it
  today, and Majordomus will once I2901 lands; until then the slug branch is the proof.
- A delivery gate in CI (template: sig `scripts/gates/delivery.sh`, with its self-test) refuses an
  issue whose status is DONE and whose stage at HEAD is below `merged`, unless the repository's
  baseline lists it. It also refuses a listed issue that is proven (remove the entry), an entry
  for an id the plan does not hold, and a list that grew against the base. In a pull request it
  passes the merge to come (`--merge-branch`, `--merge-title`, `--merge-number`), so a change
  that stamps its own issue DONE is judged as it will land.
- The first baseline is the reading on the day the gate lands, seeded by the adoption change
  itself from `majordomus plan delivery --at HEAD` (every DONE issue whose stage is below
  `merged`), so an adopter starts green and the gate refuses only new ones. It is never grown to
  admit a new DONE, and an issue landed from an unnamed branch is stamped DONE only after a merge
  names it.
- Only a realising commit proves delivery. A merge counts when its stage is `merged`,
  `released` or `deployed` through a commit that changes the issue's scope; a filing pull
  request (one that only adds or edits the issue's record under `.ai/repo/project/`) is not a
  delivery. Majordomus 1.5.0 counts filing pull requests as deliveries in `plan delivery` and
  `plan drift` (record I5048): until I5048 lands, the gate, or the reviewer when the gate cannot
  tell, treats such a reading as `none`, and the adoption change documents this known
  false-positive class beside its baseline.

# Declared wiring

What `majordomus doctor` can check in an adopter:

- `.ai/repo/ci/gates.yaml` declares a gate with id `delivery` in the job that runs on every pull
  request, plus its self-test (`delivery-self-test`), and both are listed in the CI model's
  gate list.
- The delivery baseline is a file named in that gate's command (template:
  `scripts/gates/delivery-baseline.json`), JSON with one entry per id.
- A repository without a plan declares `plan.delivery: not_applicable` with its reason in
  `.ai/repo/policy.yaml`, and is not judged.

# Failure behaviour

The gate fails and the change does not merge. A DONE stamp without a proven merge is taken
back to its previous status, never added to the baseline.

# Verification

The gate passes on the repository's trunk with its baseline, a removed baseline entry makes it
refuse that issue, and its self-test plants each refusal against a stub reading. Fleet-wide, the
reading above is re-run with `delivery-reads.sh <workspace>`: the column "DONE read `none`" may only
fall.

# Adoption

Each repository adopts the rule through its own pull request: copy and adapt the template gate,
record the first baseline from `majordomus plan delivery --at HEAD`, wire it into CI and the CI
model, and name the rule in the repository's README and agent bootstrap. A repository without a
plan (no `.ai/repo/project/issues/`) states that in its policy (`plan.delivery:
not_applicable`) and is not judged. Reviewed by the fleet on 2026-12-15 (the prismatic-majordomus
orchestrator and an independent advisor): seeded baseline, the I5048 false-positive class and the
declared wiring were added the same day, before any adopter merged the rule.
