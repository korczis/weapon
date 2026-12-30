---
schema: feature/v1
id: correlation
kind: feature
title: A radio sighting joined to a network one
short_title: Correlation
weight: 140
headline: Two weak hints about one device stay weak when they are joined.
summary: Joins two observations of different layers by identity and time, with a capped score.
status: draft
docs: [README.md, docs/ARCHITECTURE.md]
rules: [project.documents-follow-the-code]
---

# A radio sighting joined to a network one

## What it does

The function and its proof exist in the core library. A pair of one layer, or a clock error wider than the window, is refused.

## What it does not do

No command, server or script calls it yet, so nobody can use it without writing Rust.

## Made of

- Source: crates/weapon-core/src/correlation.rs
- webmcp: not applicable, only operations are offered to a page, and this is not one
