---
id: project.texts-are-read-before-a-release
version: 1
kind: rule
title: The texts are read before a release
description: Before each new version, and at least every 30 days, an independent reader compares the published texts with the program, and a dated record says what was wrong.
statement: Never set a new version whose texts nobody has read against the program, and never record a reading that did not take place.
status: active
class: blocking
depends_on: [project.documents-follow-the-code@1]
tags: [docs, site, quality]
---

# Rationale

A program can compare a list, a name or a number. It cannot tell whether a sentence is true: readers
found an install command that cargo refuses and a scope that was promised for programs it does not cover, after
every check had passed. On 2026-12-30 the owner was asked how strict "always synced" is, and chose
"Čtení před vydáním" (a reading before a release): what is derived from the code blocks always, and prose
is read by an independent reader before each release, with a dated record.

# Required behaviour

- A release is a new `version` in `Cargo.toml`. The site is published with every merge, so the texts are
  also read when the last reading is 30 days old.
- The reader has not written what it reads, and gets the texts and the program, not the author's opinion. It
  may be an agent. It reads both languages, and runs what a text tells the reader to run.
- What is wrong is corrected before the reading is recorded. What stays open names its issue.
- `node scripts/gates/read.mjs --record "who read" WRONG [ISSUE …]` adds the reading of today to
  `docs/readings.json`, with a hash of every text. A reading is never changed afterwards.
- The texts are `README.md`, `PAPER.md`, `TALK.md`, `docs/`, `demo/`, the two `*.example.toml`
  with their comments, and the texts of the site. `node scripts/gates/read.mjs --list` names those that
  changed since the last reading. Decision records keep their history and are left out.

# Failure behaviour

`scripts/gates/read.mjs` refuses a version without a reading, a new version with a text that is not
as it was read, a last reading of more than 30 days, and a record that was changed or taken out. Between
two versions it counts the texts that have changed and refuses none.

It does not see whether the reader was independent, or whether the reading took place at all. The
reviewer of a new version asks for the reader's report. A list that a program writes into a text is left
out of the hash, because its own check holds it.

# Verification

```sh
node scripts/gates/read.mjs
```

```json
{
  "gates": ["read", "gates-tested"],
  "tests": ["tests/gates.test.mjs"]
}
```
