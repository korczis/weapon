---
schema: feature/v1
id: scoped-scan
kind: feature
title: A scan only inside the engagement
short_title: Scoped scan
weight: 70
headline: A port scan starts only for the addresses, ports, rate and time the client agreed to.
summary: Plans, runs and follows a scan of a joined scanner, and refuses one that leaves the engagement.
status: stable
docs: [README.md, docs/federation.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# A scan only inside the engagement

## What it does

weapon compares the scanner's plan with the engagement before the start, and the job with the plan after it.

## What it does not do

It does not bind a script of yours that starts a scanner by itself.

## Made of

- Commands: scan, jobs, events, records, stop, engagement, compare
- Routes: /scan, /jobs, /events, /records, /stop, /engagement, /compare
- Tools: weapon_scan, weapon_jobs, weapon_events, weapon_records, weapon_stop, weapon_engagement, weapon_compare
- Functions: operate
- Topic: scoped-recon
