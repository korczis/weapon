---
schema: feature/v1
id: correlation
kind: feature
title: A radio sighting joined to a network one
short_title: Correlation
weight: 140
headline: Two weak hints about one device stay weak when they are joined.
summary: Joins two observations of different layers by identity and time, with a capped score.
status: stable
docs: [README.md, docs/ARCHITECTURE.md, docs/federation.md]
rules: [project.weak-evidence-stays-weak]
---

# A radio sighting joined to a network one

## What it does

It takes a radio sighting and a network one, and answers whether the maker and the time join them, with a score that has a proven ceiling. A simulated sighting beside a real one, an unknown time and a clock error wider than the window are refused.

## What it does not do

It receives no radio, does not check what a sighting says, and starts nothing. No neighbour passes a sighting in by itself.

## Made of

- Commands: correlate
- Routes: /correlate
- Tools: weapon_correlate
- Functions: operate
- Source: crates/weapon-core/src/correlation.rs
- Topic: weak-evidence
