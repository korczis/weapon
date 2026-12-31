---
schema: feature/v1
id: invocation
kind: feature
title: One call starts any capability
short_title: Invocation
weight: 20
headline: A recipe, a binary and a script are started the same way, and each start is logged.
summary: Runs one discovered capability by its id with arguments, after the registry permits it, and answers its output.
status: stable
docs: [README.md, docs/ARCHITECTURE.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# One call starts any capability

## What it does

One registry decides whether a capability may run. The command line, HTTP, MCP and Rhai all ask it.
It reads the files of the capability again before each call, and refuses one whose hash is not the one the
caller expects.
A recipe, whose arguments `just` puts into a shell, gets plain words only; any other word needs exec mode
and its token.

## What it does not do

It does not hold a recipe to the engagement: what a recipe of yours reaches is yours to answer for.
Between the check and the start a program reads its file once more, so a change in that moment still runs. A
saved Rhai script runs as it was checked.

## Made of

- Commands: invoke
- Routes: /invoke
- Tools: weapon_invoke
- Functions: invoke
- Source: crates/weapon-core/src/registry.rs
- Topic: capability-contract
- webmcp: not applicable, it starts a program, and the page has no form for it
