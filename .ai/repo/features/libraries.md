---
schema: feature/v1
id: libraries
kind: feature
title: Libraries run inside weapon
short_title: Libraries
weight: 90
headline: A neighbour's algorithm answers inside weapon and can reach nothing.
summary: Loads a WebAssembly library pinned by its hash, without imports and limited in memory and instructions.
status: stable
docs: [README.md, docs/federation.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# Libraries run inside weapon

## What it does

Questions are asked in turn and share the library's memory for one call.

## What it does not do

It does not load a library whose hash differs from the configured one.

## Made of

- Commands: library
- Routes: /library
- Tools: weapon_library
- Functions: operate
- Topic: libraries
