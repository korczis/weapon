---
id: project.every-article-is-a-paper
version: 1
kind: rule
title: Every article is a paper that leads to what it can be checked by
description: A service, a use case, an application and a topic meet one bar in both languages, are drawn by one template and lead to a document, a test, a theorem, a benchmark, an experiment and an operation of the API; a gate refuses an article below the bar.
statement: Write every article of the site - services, use cases, applications and topics - in Czech and English to the bar of `crates/weapon-site/src/paper.rs`, let the one template of papers draw it, and lead from the sentences to the documents, tests, theorems, benchmarks, experiments and API operations that carry them; where one of these cannot exist, say why in `[without]`.
status: active
class: blocking
depends_on: [project.use-case-is-a-paper@1, project.a-claim-shows-its-test@1]
tags: [site, content, services, applications, topics, papers, evidence]
---

# Rationale

The owner's order of 2026-12-31 on the service pages: "kazde z toho to musi mit academi rewach paper like
quality, be comemcted pt docs, tests, benchamrks, lean, swagger io, api, mcp ... enforced from now on via
.ai ... samozrejme musi mit template, at je to DRY", and then for every article that is not of that
quality. The service pages held about 450 words in each language, cited nothing and had no figure.

# Required behaviour

- **One bar.** `paper.rs` holds the parts, the roles and the least number of words, works, figures and
  tables for every family. What a paper is, says
  [`use-case-is-a-paper`](use-case-is-a-paper.v1.md); that holds here too.
- **One template.** `site/templates/paper.html` draws a paper from the components in
  `partials/components.html`. The numbers of its parts come from `parts.rs`. A family adds its own parts
  there, such as what a client supplies, and gets no second template.
- **Six kinds of connection.** An article leads to a document (`src:docs/…`), a test of the program
  (`test:weapon/…`), a theorem (`test:proofs/…`), a benchmark (`test:benchmarks/…`), an
  experiment (`test:experiments/…`) and an operation (`op:…`). The last leads to the API
  page with its HTTP call, its place in the OpenAPI document that Swagger reads, and its MCP tool. The
  part *Where to check it* is derived from these links.
- **A link stands in the sentence it supports.** One that is forced is worse than none: then `[without]`
  names the kind and gives the reason in both languages, and the page shows it.
- **A benchmark is shown with the time of this build** and with the words that it is of one hosted machine.
  No text states such a time.
- **A service is done by people.** Its page says which steps weapon does not do.

# Failure behaviour

`node scripts/gates/papers.mjs` exits 1 on an article below the bar in either language and on a missing
kind of connection without a reason, unless `scripts/gates/papers-baseline.json` lists it. That list only
shrinks (issue #83), and an article that has come up to the bar must leave it. `weapon-site data`
stops the build at a service or a use case below the bar, a name of a test or an operation that does
not exist, and languages that link different things.

The gate counts and follows links. Whether a sentence is supported by its link, a person reads.

# Verification

```sh
cargo test -p weapon-site
node scripts/gates/papers.mjs
just site
just site-e2e
```

```json
{
  "gates": ["papers", "site", "site-browser", "bench", "gates-tested", "coverage"],
  "tests": [
    "crates/weapon-site/src/paper.rs::an_article_says_what_it_leads_to_or_why_not",
    "crates/weapon-site/tests/evidence.rs::a_paper_shows_everything_it_can_be_checked_by",
    "tests/site-suite.mjs",
    "tests/gates.test.mjs"
  ]
}
```
