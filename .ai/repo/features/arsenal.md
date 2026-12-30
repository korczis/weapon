---
schema: feature/v1
id: arsenal
kind: feature
title: Installed programs, run inside the engagement
short_title: Arsenal
weight: 75
headline: weapon runs nmap, whois and other installed programs, and judges each run before it starts.
summary: Programs held as data; one that sends packets to its target needs the engagement and elevated mode, and is handed every limit of it.
status: stable
docs: [README.md, docs/arsenal.md]
rules: [project.arsenal-is-engagement-gated]
---

# Installed programs, run inside the engagement

## What it does

One gate judges the targets, ports, rate and time of a run, then the program starts without your environment.

## What it does not do

It does not install the programs, and it does not hold the rate itself: nmap has to.

## Made of

- Commands: arsenal
- Topic: local-arsenal
- webmcp: not applicable, only operations are offered to a page, and its command is none
