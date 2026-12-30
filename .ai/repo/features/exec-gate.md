---
schema: feature/v1
id: exec-gate
kind: feature
title: Arbitrary commands stay behind a gate
short_title: Exec gate
weight: 50
headline: No free shell command runs until the operator opened it twice.
summary: Refuses an arbitrary command unless the mode is on and a token is set, and logs the refusal.
status: stable
docs: [README.md, docs/ARCHITECTURE.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# Arbitrary commands stay behind a gate

## What it does

The rule is proven on a model in Lean and tested on every surface that carries it.

## What it does not do

It does not contain a command that was let through. That command runs as your user.

## Made of

- Routes: /exec
- Tools: weapon_exec
- Functions: sh
- Topic: exec-gate
- command: not applicable, whoever starts weapon in a shell can already run any command there
- webmcp: not applicable, an agent that reads what scanned hosts wrote is never offered a command line
