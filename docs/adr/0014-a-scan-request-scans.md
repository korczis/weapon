---
schema: adr/v1
id: adr-0014
kind: adr
title: "A request for a scan scans: the plan is asked for, not assumed"
status: accepted
date: 2026-12-30
tags:
  - scan
  - safety
provenance:
  origin: authored
---

# ADR 0014: a request for a scan scans

`scan` takes a field `plan`. With `true` it answers the plan and sends nothing; without the field it
starts the scan. An independent reading asked whether a caller who forgets the field should be taken
at their word. The owner decided on 2026-12-30 in session 10bc3c34-d1fa-4681-a54e-988d25e38663,
through the question dialog. Question and answer stand verbatim, in Czech.

## The question

> Když programu weapon někdo řekne o sken a neuvede, zda chce jen plán, nebo opravdu skenovat, sken
> se dnes rovnou spustí (v dohodnutém rozsahu a se zápisem). Má být volba povinná?

Answer: **"Nechat jako dnes (Recommended)"**. In English: leave it as it is.

## Decision

- A request without `plan` starts the scan, on every door.
- What protects the target is not that field. A scan starts only inside the engagement, with its
  limits, from an operator's own configuration, and is logged before it starts.
- The console shows the plan first and asks before it starts, because a person looks at it there.

## Rejected

- **`plan` is required.** Nothing starts by an omission, but every caller of today breaks.
- **Without `plan`, only the plan.** The safest default, but a script that scanned until now would
  silently stop scanning and still end without an error.

## Held by

`neighbours.rs::a_masscan_job_is_followed_stopped_and_known_after_a_restart` starts its scans by a
request without `plan`, against the real masscan.
