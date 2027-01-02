---
id: project.every-operation-is-held
version: 1
kind: rule
title: Every operation has its tests, its benchmark and its proof, or a written reason why not
description: One derived table shows for each operation the tests at its four doors, its benchmark and its theorems; a gate refuses an operation with an empty cell that gives no reason.
statement: Give every operation a test that asks for it by command, HTTP, MCP and Rhai, a benchmark on data of a stated size and a theorem for what it decides; where one makes no sense, write the reason in `scripts/gates/operations.json` in English and Czech, and never for something that main already has.
status: active
class: blocking
depends_on: [project.a-proof-says-what-it-covers@1, project.a-stand-in-answers-to-the-real-one@1]
tags: [testing, benchmarks, lean, quality]
---

# Rationale

Issue #105 measured on 2026-12-31 that every line was tested, while of 31 operations only a few had a
benchmark, and nothing said which had a theorem. A new operation could come without either and no gate
noticed.

# Required behaviour

- **The table is derived.** `scripts/gates/operations.mjs` takes the operations from the list that the program
  writes into `docs/federation.md`, finds the tests in the bodies of the test functions, and the benchmark by
  its name `operation_<name>_<what it works on>`. Only the theorems and the reasons are written by hand.
- **A benchmark goes through the operation** and names its size. For an operation that waits for another program
  a stand-in answers at once, so the number is weapon's own share, and the text beside the benchmark says so.
- **A theorem belongs to a rule that decides.** An operation that only shows or stores gets a reason. A theorem
  that repeats its definition is no proof of anything and is not written to fill a cell.
- **A reason is about the operation**, not about the work it would take, and stands in both languages.
- **What holds for all operations** is listed once, under `every`.
- **A service rests only on operations held this way.** Its pack names those that it cannot do without (`needs`) and
  those that only help (`helps`). The page What was tested and the table in `docs/cases.md` are derived from the packs, the
  constructed cases and this list, and the site is not built when a door of such an operation has neither test nor reason.

# Failure behaviour

`node scripts/gates/operations.mjs` exits 1 on an empty cell without a reason, a reason in one language, a reason
beside something that is there, a reason for a cell that main had filled, a theorem that is gone, an operation
that the program does not have, and a stale table. The pre-commit hook writes the table again when a source
of it is staged, and stops on the same refusals.

It does not judge whether a test asserts the right thing, whether a benchmark measures what matters, whether a
theorem speaks of this operation, or whether a reason is a good one. Each run names the reasons that main does
not have, for the reviewer. A test that asks through a function of its file without naming the operation is not
counted.

# Verification

```sh
node scripts/gates/operations.mjs
cargo bench -p weapon-core --bench discovery -- operation_
```

```json
{
  "gates": ["operations", "gates-tested", "bench", "lean"],
  "tests": [
    "tests/gates.test.mjs",
    "crates/weapon-core/tests/proof_cases.rs",
    "crates/weapon-cases/tests/proof_cases.rs",
    "crates/weapon-site/tests/held.rs",
    "crates/weapon-core/tests/scenarios.rs"
  ]
}
```
