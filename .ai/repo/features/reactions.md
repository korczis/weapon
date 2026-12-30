---
schema: feature/v1
id: reactions
kind: feature
title: Handlers react to what a scan finds
short_title: Reactions
weight: 80
headline: A finding starts the next step, and a rehearsal shows the step before it is allowed.
summary: Follows the events of scans and runs Rhai handlers on them, within bounds that keep them finite.
status: stable
docs: [docs/reactions.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# Handlers react to what a scan finds

## What it does

Without `--live` a handler only rehearses its changing calls. Depth, rate and a budget bound the chain.

## What it does not do

It does not run inside the server. The command follows the scans until it is interrupted.

## Made of

- Commands: react
- Topic: event-reactions
- rhai: not applicable, the handlers are Rhai scripts already; the command loads them
- webmcp: not applicable, only operations are offered to a page, and `react` is a command of its own
