---
schema: feature/v1
id: flows
kind: feature
title: Flows, one scanner after the other
short_title: Flows
weight: 74
headline: masscan finds the machines, and nmap starts on them, in a wide range while masscan still runs.
summary: A flow joins scanners in a line and hands on only addresses that were asked for and permitted.
status: stable
docs: [docs/flows.md]
rules: [project.a-finding-permits-nothing]
---

# Flows, one scanner after the other

## What it does

It starts the first scanner, gives the hosts it finds to the next one, and reads the engagement anew before every job. It ends every scanner on a stop, a changed engagement, the end of the time, a failed first step, a job it could not start or lost sight of, and an address nobody permitted.

## What it does not do

It has no conditions, branches or scripts, and it does not find a host with none of the asked ports open.

## Made of

- Commands: scan, events, records, stop
- Routes: /scan, /events, /records, /stop
- Tools: weapon_scan, weapon_events, weapon_records, weapon_stop
- Functions: operate
- Source: crates/weapon-flow/src/flow.rs
- Topic: scan-flows
