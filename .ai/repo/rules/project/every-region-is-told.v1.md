---
id: project.every-region-is-told
version: 1
kind: rule
title: A piece of code that no test ran is tested, or listed with its reason
description: Every line runs in a test, and a line can still hold a part that never did; a gate lists those parts by file and line, and the list only shrinks.
statement: Test every region of a changed line, the other side of a condition above all; where that cannot be done, change the code so that the region goes, or give the reason in `scripts/gates/regions.json` while the list does not grow.
status: active
class: blocking
depends_on: [project.every-operation-is-held@1]
tags: [testing, coverage, quality]
---

# Rationale

Issue #105 measured on 2027-01-01 that every line of the product ran in a test and that 685 of its 61 317
regions did not. 565 of them were arms of `?`. Of the rest, most stood in the code that judges the danger of a
script. Writing the cases for them found a real fault: a script for Node with one byte that is not UTF-8 was not
searched for commands at all, although Node runs it, so it was listed as medium instead of high.

# Required behaviour

- **The expected answer comes from what the code is for**, never from what it answered. A case for the danger of a
  script says what the script does.
- **An arm of `?`** hands an error on as it came. Such arms are counted by file, under one reason.
- **Any other region** is named by its file and its line, with a reason that speaks of that line.
- **The list only shrinks**: neither the number of the arms nor the number of the lines may pass that of the base
  commit. New code that needs a place gets it by testing something that is listed.

# Failure behaviour

`scripts/coverage.sh` ends with `scripts/gates/regions.mjs`, which exits 1 on a region that is not listed, on
more arms in a file than are listed, on a list that grew, on an entry without a reason, and on one whose line is
gone. An entry whose region ran is told and not refused, since some run only on one kind of machine.

It does not see the two files that the coverage leaves out, nor the code of the tests, and a region that ran is
not a region whose answer was checked.

# Verification

```sh
bash scripts/coverage.sh
```

```json
{
  "gates": ["coverage", "gates-tested"],
  "tests": ["tests/gates.test.mjs", "crates/weapon-core/src/danger_cases.rs"]
}
```
