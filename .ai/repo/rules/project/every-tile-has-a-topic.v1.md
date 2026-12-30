---
id: project.every-tile-has-a-topic
version: 1
kind: rule
title: Every tile of the site leads to a topic with sources, references and, where one applies, a lab
description: A tile names its topic in site/i18n/site.toml; the topic is one file with an abstract, sections, repository sources and cited works, in both languages; a lab models the Rust code and answers the shared cases of tests/lab-vectors.json as the code does.
statement: Give every tile of the landing a `topic`, and every topic in site/i18n/topics an abstract, sections, the repository files it describes and the works it cites, in Czech and in English; state only what the code does today, its gaps included; add a lab where the reader can change an input and see the answer; and put every new lab model to the same cases as the Rust code in tests/lab-vectors.json.
status: active
class: blocking
depends_on: [project.site-is-zola-and-bilingual@1]
tags: [site, topics, labs, evidence]
---

# Rationale

The owner's order of 2026-12-26: "kazda dlazidce musi vest na seo friendly routable detailed
pages with academic quality like explanation, interactive demos/labs where aplicable".

# Required behaviour

- **One link.** A tile's `topic` is the only place that says where it leads. The order of topics,
  their numbers, the previous and next page and the list of pages that cite each one are derived.
- **Marks.** `[@key]` cites a work of `site/i18n/references.toml`, `(topic:id)` links a topic and
  `(src:path)` a file of the repository at the served commit.
- **Labs.** A model lives in `site/static/assets/labs.js` and keeps its settings in the address.

# Failure behaviour

`weapon-site data` exits 1 on a tile without a topic, a topic without a tile, an unknown or
uncited work, two languages that cite different things, and a topic that is not whole.
`cargo test --workspace` fails when a named source is missing or the Rust code answers a shared
case otherwise. `tests/site.e2e.mjs` fails when a lab does, when a lab has no test, or when a
line of `labs.js` did not run.

The gate cannot judge whether a text is true. A reviewer reads it beside its sources.

# Verification

```sh
just site
just site-e2e
cargo test --workspace
```

```json
{
  "gates": ["site", "site-browser", "coverage"],
  "tests": [
    "crates/weapon-site/tests/topics.rs::a_tile_without_a_topic_and_a_topic_without_a_tile_are_refused",
    "crates/weapon-site/tests/topics.rs::every_file_the_site_names_is_in_the_repository",
    "crates/weapon-site/tests/labs.rs",
    "tests/site-suite.mjs"
  ]
}
```
