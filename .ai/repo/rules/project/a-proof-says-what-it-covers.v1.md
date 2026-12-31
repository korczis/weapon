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
  its axioms and what it states, so that a bound which was weakened stands in the diff;
  `bash scripts/lean.sh --write` renews it.
- Every definition, structure and inductive relation in `lean/Weapon/`, and every default of a structure's
  field, is reached by a question in `lean/Check.lean`, with cases on both sides of each border. A relation
  that a theorem speaks of is reached by building it: the question answers with a value and its proof. `bash scripts/lean.sh --write` writes the answers of the models to
  `tests/proof-cases.json`, and a Rust test puts the same cases to the code. Nobody edits that file.
- A definition that only a theorem speaks of stands with its reason in
  `scripts/gates/proofs-baseline.json`, which only shrinks.
- An experiment compares what it measures with the `published.json` in its folder. A paper that states a
  figure of it has the sentence in `docs/claims.toml`, in both languages.
- A limit, a count or a version in a text has its sentence in `docs/claims.toml` too, with the
  constant as its source.
- A picture made from a source carries the hash of it, and its description says what it shows.

# Failure behaviour

`scripts/lean.sh` fails on a warning, a file that is not imported, an axiom that is not Lean's own, a list
that is stale, cases that are not what the models answer and a question whose cases all get one answer;
`scripts/lean-refusals.sh` plants each of these. `scripts/gates/proofs.mjs` refuses a definition or a
relation that no question reaches and a question that no Rust code takes, and a comment takes none; the test itself fails when the code answers
otherwise.
`crates/weapon/tests/claims.rs` fails when a sentence of `docs/claims.toml` no longer stands in its file,
when no text is compared with a published result, and when a text names a theorem that is gone or its
axioms wrongly. `scripts/cards.mjs --check` fails on a stale or wrongly described share card.

No check finds a number that has no line in `docs/claims.toml`, a second copy of one in the same file, or
a sentence that claims more than its theorem. Between two cases the code may still
answer otherwise than the model, and a Rust test that takes the cases may compare too little. The reviewer reads the statement of the theorem beside the sentence.
That a theorem now says less is no fault to a gate, only a changed line in `lean/theorems.txt`.

`scripts/gates/numbers.mjs` reads `README.md`, `docs/` without the decision records, and the texts of the
site in both languages. It refuses a number with a unit or a counted word that no sentence of
`docs/claims.toml` fills in, no program writes, no calculation of `docs/experiments/` holds for that text and
no citation in its sentence carries. The section or article of a law is an address and is not read.
Two numbers with one noun, such as a range, count as one, and marks around the noun hide nothing.
`scripts/gates/numbers-baseline.json` lists those from before the gate and only shrinks. It does not find a
number in words, one in code marks, one whose noun stands elsewhere, a year, a date, a version, and a wrong number beside a citation or one
that repeats a listed number of the same file.

# Verification

```sh
just lean
cargo test -p weapon --test claims
just experiments
```

```json
{
  "gates": ["lean", "proofs", "numbers", "coverage", "experiments", "bench"],
  "tests": [
    "scripts/lean-refusals.sh",
    "crates/weapon-core/tests/proof_cases.rs",
    "crates/weapon/tests/claims.rs::a_text_states_the_numbers_the_repository_knows",
    "crates/weapon/tests/claims.rs::a_theorem_that_a_text_names_exists_and_rests_on_what_it_says"
  ]
}
```
