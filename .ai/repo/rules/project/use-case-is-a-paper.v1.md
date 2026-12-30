---
id: project.use-case-is-a-paper
version: 1
kind: rule
title: Every use case is a paper a reviewer could judge
description: A use-case page states a question, its contributions and its evidence, and carries related work, a model, a method, an evaluation, limits and verified references; weapon-site refuses one that does not.
statement: Write every file of site/i18n/use-cases as a paper in Czech and English - a question, contributions, the basis of evidence, sections with the roles related, model, method, evaluation and discussion in that order, numbered figures, tables and equations the text refers to, and works that exist and say what they are cited for - and never report an engagement, a measurement or a result that did not happen.
status: active
class: blocking
depends_on: [project.site-is-zola-and-bilingual@1]
tags: [site, content, use-cases, papers, evidence]
---

# Rationale

The owner's order of 2026-12-27 on the use-case pages: "to musi byt academic research paper like
quality, ready to present". The pages held about 400 words each, no figure and no table, and six
of them told engagements in the past tense without a single source.

# Required behaviour

- **The bar is code.** `crates/weapon-site/src/paper.rs` holds the roles and the least number of
  words, contributions, works, figures and tables. A number changes there, not here.
- **Numbers are derived.** A text refers to a float as `[fig:<section>]`, `[tab:<section>]` or
  `[eq:<section>]`. The build numbers it in both languages.
- **Evidence is named.** A constructed example is called constructed and its arithmetic is
  computed. A claim about weapon links the source, the test or the theorem that carries it.
- **A measurement can be repeated.** Its script lives in `docs/experiments/<name>/`, compares its
  result with the published one and runs in CI (`scripts/experiments.sh`). Every script there runs but one
  named `*.shared.mjs`, a module that another experiment takes.
- **A calculated example holds its numbers.** Its script lists them in `numbers.json`, and
  `scripts/gates/numbers.mjs` accepts them in that paper alone. A number that is neither calculated,
  measured nor cited is refused.
- **A case from our own work is composed** (ADR 0012): a kind of trouble and a procedure, with no name,
  place, date or exact amount from a real case. A person compares the page with its source.
- **A case leads to its services.** `services` names them and the build derives the link back.
- **A work is checked before it is cited**: its DOI at Crossref, or its official page.
- **Threat papers serve the defender.** They model stages, dependencies and costs, and give no
  operational instructions.

# Failure behaviour

`weapon-site data` exits 1 on a use case below the bar in either language, a float the text never
refers to, a reference to a float that does not exist, an edge to an unknown node, and a work
nothing cites. The `papers` part of `tests/site-suite.mjs` exits 1 on a gap in the numbering, a
dead anchor, an accessibility violation and a print without its figures.

`scripts/experiments.sh` exits 1 when a measurement no longer gives the published result.

The gate counts; it cannot judge an argument or a source. A reviewer reads both.

# Verification

```sh
cargo test -p weapon-site
just site
just site-e2e
just experiments
```

```json
{
  "gates": ["site", "site-browser", "experiments", "gates-tested", "coverage"],
  "tests": [
    "crates/weapon-site/tests/site.rs",
    "tests/site-suite.mjs",
    "tests/gates.test.mjs",
    "scripts/experiments.sh"
  ]
}
```
