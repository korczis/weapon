---
schema: feature/v1
id: audit-log
kind: feature
title: An append-only record of calls and refusals
short_title: Audit log
weight: 120
headline: Afterwards both sides can read what was run and what was turned down.
summary: Writes a line for each invocation and each refusal; where the line cannot be written, nothing starts.
status: stable
docs: [docs/ARCHITECTURE.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# An append-only record of calls and refusals

## What it does

A script adds its own lines with `log`. What is turned down is logged as `refused`, never as a call, and
an input that cannot be read leaves nothing of itself. The file belongs to its owner alone, and a link
planted on its way is not followed.

## What it does not do

It does not record a successful read of weapon's own registry, a malformed request or an unknown name (a call to a joined server or library is recorded, also one that only reads), and it does not prove that nobody edited the file.

## Made of

- Functions: log
- Topic: audit-log
- command: not applicable, the log is a file of the operator, read with their own tools
- http: not applicable, the log names every call and refusal, so no server hands it out
- mcp: not applicable, the log names every call and refusal, so no server hands it out
- webmcp: not applicable, nothing in it is called; it records the calls that come over WebMCP under the caller `webmcp`
