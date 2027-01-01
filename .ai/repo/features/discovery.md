---
schema: feature/v1
id: discovery
kind: feature
title: Discovery reads a workspace and runs nothing of it
short_title: Discovery
weight: 10
headline: Your recipes, programs and scripts become a list of tools before anything runs.
summary: Reads the justfile, Cargo.toml, scripts and Rhai modules of a folder, lists what it finds with a danger level and a hash, and compares two such lists.
status: stable
docs: [README.md, docs/ARCHITECTURE.md]
rules: [project.discovery-runs-nothing]
---

# Discovery reads a workspace and runs nothing of it

## What it does

Discovery parses files and lists capabilities under stable ids, for a person, a program and an agent alike.
A recipe or a script whose text shows a sign of a consequence, or holds what weapon does not understand, is
marked `high`, with the line. What a script says of itself in its first
comment is told as the text of a stranger. A manifest
holds the hash of what defines each capability, and a drift names what changed since one.

## What it does not do

It follows a text into the files of the workspace that it runs, not into the programs of the system, and it
calls nothing safe. The danger is help for the operator, read from the text, and no boundary: the
boundaries are the exec token, elevated mode and the engagement. `medium` means: no listed sign in a text
that weapon could follow. That is no proof that it does no harm. A program that weapon does not know, and
code in a language that it does not read, stand in `unread_code` and are `medium`, so whoever can write a
program into the workspace is not stopped by this; the operator can raise all of it with
`unread_code = "high"` under `[danger]`.

## Made of

- Commands: discover, list, describe, summary, manifest, drift
- Routes: /discover, /capabilities, /capabilities/{id}, /summary, /manifest, /drift
- Tools: weapon_discover, weapon_list, weapon_describe, weapon_summary, weapon_manifest, weapon_drift
- Functions: list, count, operate
- Topic: read-only-discovery
