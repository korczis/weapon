---
schema: feature/v1
id: arsenal
kind: feature
title: Installed programs, run inside the engagement
short_title: Arsenal
weight: 75
headline: weapon runs nmap, whois, jq and other installed programs, and judges each run before it starts.
summary: Programs held as data; one that sends packets to its target needs the engagement and elevated mode, and is handed every limit of it. One that works on your own data, jq, runs from the command line, and for an agent over MCP once you open it.
status: stable
docs: [README.md, docs/arsenal.md]
rules: [project.arsenal-is-engagement-gated]
---

# Installed programs, run inside the engagement

## What it does

One gate judges the targets, ports, rate and time of a run, then the program starts without your environment.

## What it does not do

It does not install the programs, and it does not hold the rate itself: nmap has to. jq runs without a sandbox.

## Made of

- Commands: arsenal, lookup
- Routes: /lookup
- Tools: weapon_lookup, weapon_jq
- Functions: operate
- Topic: local-arsenal
