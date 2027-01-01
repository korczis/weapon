---
schema: feature/v1
id: audit-log
kind: feature
title: An append-only record of calls and refusals
short_title: Audit log
weight: 120
headline: Afterwards both sides can read what was run and what was turned down.
summary: Writes a line for each invocation and each refusal and a second one for how it ended, chained by hashes; where the first line cannot be written, nothing starts.
status: stable
docs: [docs/ARCHITECTURE.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# An append-only record of calls and refusals

## What it does

A script adds its own lines with `log`. What is turned down is logged as `refused`, never as a call, and
an input that cannot be read leaves nothing of itself. The file belongs to its owner alone, and a link
planted on its way is not followed.

What was started gets a second line with its exit code or error and its duration, after a panic too. Each line holds a
number, a random salt and the hash of the line before it. `weapon audit` says whether that chain is whole, each place where
it breaks, what has no end, which end has no beginning, and whether the log still holds a line that was noted elsewhere.
With `--witness`, a witness outside signs how far the log stands. Every surface then tells the last confirmed line, and a log that contradicts a signature is refused by name.

## What it does not do

It does not record a successful read of weapon's own registry, a malformed request or the name of an operation that weapon does not know (a call to a joined server or library is recorded, also one that only reads or that names a server nobody configured), and never the output of a call. Without a hash that was noted elsewhere, a cut end, a deleted file, a rewritten file and a changed last line do not show. The last lines can be lost with the power, and the chain is whole without them.

## Made of

- Commands: audit
- Routes: /audit
- Tools: weapon_audit
- Functions: log
- Topic: audit-log
