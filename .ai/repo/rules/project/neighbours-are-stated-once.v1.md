---
id: project.neighbours-are-stated-once
version: 1
kind: rule
title: What weapon states about a neighbour stands in one file and is asked of the real one
description: Tool names, arguments, places and limits of masscan, algoglyph and other neighbours stand in federation/, and a test asks the real program whether they are still true.
statement: Never write a neighbour's tool name, argument, limit or meaning into weapon from memory; put it in federation/, prove it against the real program in the neighbours job, and read an answer that lacks something as an error.
status: active
class: blocking
depends_on: [project.documents-follow-the-code@1]
tags: [federation, docs, quality]
---

# Rationale

The first version of `weapon compare` passed every gate and was wrong in six ways on 2026-12-29. It
took a missing `next` for the last page, so ports looked closed. It linked hosts by an SSH banner that
is never the same twice. Its limits for algoglyph stood in six places that nothing compared. Its tests
had invented the records, so they agreed with the mistakes. ADR 0006 lists them.

# Required behaviour

- What weapon needs to know of a neighbour stands in `federation/<neighbour>.toml`. The code holds none
  of it, and tests read that file.
- What a program can answer is asked of the real one by a test in `scripts/neighbours.sh`: a tool and
  its arguments, a place in an answer, the largest page, the largest graph.
- What it cannot, such as which status means open or which text stays the same, is read in the
  neighbour's source or contract, never guessed from its name.
- An answer that lacks something the file names is an error. It is never read as "nothing there".
- A document that repeats a limit is compared with the file by `crates/weapon/tests/docs.rs`, which names
  each such document. A new one is added there.
- Moving the pin of a submodule in `external/` runs the neighbours job on the new version, and the change
  corrects `federation/` and the documents with it.

# Failure behaviour

`crates/weapon/tests/algoglyph.rs` fails when masscan no longer takes or tells what
`federation/masscan.toml` names for records, or when algoglyph takes a smaller or a larger graph than
`federation/algoglyph.toml` says. `docs.rs` fails when the paper leaves out an operation or a text states
another limit.

These tests see the pinned versions. A neighbour that changes on its own trunk fails nothing here until
the pin moves. No test sees a real banner: these scans run `offline` or ask for no texts, so such records are written by hand and a
reviewer compares them with the neighbour's source.

# Verification

```sh
just neighbours
just docs-check
```

```json
{
  "gates": ["neighbours", "documents", "coverage"],
  "tests": [
    "crates/weapon/tests/algoglyph.rs::the_limits_of_the_grouping_are_the_ones_algoglyph_keeps",
    "crates/weapon/tests/docs.rs::the_documents_follow_the_code",
    "crates/weapon/tests/docs.rs::a_changed_limit_and_a_list_without_its_marks_are_refused"
  ]
}
```
