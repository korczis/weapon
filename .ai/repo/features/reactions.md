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

The server follows no scan. Over HTTP, MCP, WebMCP and Rhai handlers are only rehearsed on one job; to follow scans, or to make a changing call, a person starts the command.

## Made of

- Commands: react
- Routes: /react
- Tools: weapon_react
- Functions: operate
- Source: crates/weapon-core/src/reactor.rs
- Topic: event-reactions
