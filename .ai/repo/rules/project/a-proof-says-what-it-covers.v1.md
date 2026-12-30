---
id: project.a-proof-says-what-it-covers
version: 1
kind: rule
title: A proof, a measurement and a number say what they cover, and a gate compares them with their source
description: A text calls proven only what a theorem states, every theorem rests on Lean's own axioms, the models and the code answer the same cases, and a published number is compared with the place that knows it.
statement: Never call proven what no theorem states, never leave a proof unbuilt or resting on an axiom of ours, and never write a measured or configured number into a text without a line in docs/claims.toml.
status: active
class: blocking
depends_on: [project.documents-follow-the-code@1]
tags: [lean, docs, quality]
---

# Rationale

On 2026-12-30 a reader compared the proofs with the texts around them. CI would have accepted a theorem
proved by `sorry`. "A handler fires at most 60 times a minute" was called proven, and the theorem spoke
only of the length of a list: the code took the time of an event and not of the firing, so about 80 in one
minute were possible. The README put the proof of the address check on the choice of tools. The
experiments compared their result with a number in their own script, and nothing with the paper.

# Required behaviour

- A text that says "proven" says it of a model, names or links the theorem's file, and says what only
  tests hold. What the model leaves out stands at the top of the Lean file.
- Every file in `lean/Weapon/` is imported by `lean/Weapon.lean`. `lean/theorems.txt` lists every theorem with
  its axioms; `bash scripts/lean.sh --write` renews it.
- A constant or a comparison that both a model and the code hold has cases in `tests/proof-cases.json`,
  which `lean/Check.lean` puts to the model and a Rust test to the code.
- An experiment compares what it measures with the `published.json` in its folder. A paper that states a
  figure of it has the sentence in `docs/claims.toml`, in both languages.
- A limit, a count or a version in a text has its sentence in `docs/claims.toml` too, with the
  constant as its source.
- A picture made from a source carries the hash of it, and its description says what it shows.

# Failure behaviour

`scripts/lean.sh` fails on a warning, a file that is not imported, an axiom that is not Lean's own, a list
that is stale and a model that answers a case otherwise; `scripts/lean-refusals.sh` plants each of these.
`crates/weapon/tests/claims.rs` fails when a sentence of `docs/claims.toml` no longer stands in its file,
when no text is compared with a published result, and when a text names a theorem that is gone or its
axioms wrongly. `scripts/cards.mjs --check` fails on a stale or wrongly described share card.

No check finds a number that has no line in `docs/claims.toml`, a second copy of one in the same file, or
a sentence that claims more than its theorem. The models of `Egress` and `Findings` share no cases with
the code. The reviewer reads the statement of the theorem beside the sentence.

# Verification

```sh
just lean
cargo test -p weapon --test claims
just experiments
```
