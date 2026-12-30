---
schema: feature/v1
id: discovery
kind: feature
title: Discovery reads a workspace and runs nothing of it
short_title: Discovery
weight: 10
headline: Your recipes, programs and scripts become a list of tools before anything runs.
summary: Reads the justfile, Cargo.toml, scripts and Rhai modules of a folder and lists what it finds, with a danger level.
status: stable
docs: [README.md, docs/ARCHITECTURE.md]
rules: [project.discovery-runs-nothing]
---

# Discovery reads a workspace and runs nothing of it

## What it does

Discovery parses files and lists capabilities under stable ids, for a person, a program and an agent alike.

## What it does not do

It does not judge what a recipe does. Every recipe and script is marked `medium`.

## Made of

- Commands: discover, list, describe, summary
- Routes: /discover, /capabilities, /capabilities/{id}, /summary
- Tools: weapon_discover, weapon_list, weapon_describe, weapon_summary
- Functions: list, count
- Topic: read-only-discovery
- webmcp: not applicable, the page has no form for it, and an agent there gets no more than the forms give
