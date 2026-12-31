---
id: project.nothing-is-partial
version: 1
kind: rule
title: Nothing on the site is called partial
description: The state of a page is derived from what the page links to; no page and no text carries the state "partial", and a gap is closed by work or handed to a named person, never by another word.
statement: Never type the state of a page and never call a use case, an application or a service partial; finish the work the word stands for, or say who does that step, and mark a page whose method weapon does not carry out itself with `modelled = true`, so that it stays research.
status: active
class: blocking
depends_on: [project.a-claim-shows-its-test@1]
tags: [site, quality]
---

# Rationale

The owner's order of 2026-12-30, verbatim: "ve weapon, zadny zcasti - cse dotahni" (in weapon, nothing
partial, finish everything). Six applications carried the word. It told a reader that
something was missing and not what, and nothing reminded us to finish it.

To finish it sooner the owner was asked on the same day which work goes first on the build machine, and
chose "Weapon první (Recommended)": other sessions let what they have running end and start no new build
until this work is done.

# Required behaviour

- A page of a service says that people do the work. A page with `modelled = true` is research. Every other
  page is backed by tests, and `project.a-claim-shows-its-test` holds its links to them.
- `modelled = true` stands on a page whose method weapon does not carry out itself, also when a link of the
  page leads to a test. A link shows one sentence, not the whole method.
- A gap that weapon should close is an issue and work. A step that a person does is described as that
  person's step.

# Failure behaviour

The site generator refuses a page that types its `status`, a `modelled` that is not `true`, and a text
that calls itself *partial* or *zčásti*. It does not see a gap that a text describes in other words, and
it cannot tell whether `modelled` is missing: the reader before a release judges both
(`project.texts-are-read-before-a-release`).

# Verification

```sh
cargo test -p weapon-site cases
```

```json
{
  "gates": ["coverage"],
  "tests": ["crates/weapon-site/src/cases.rs::the_state_is_derived_and_what_no_test_backs_is_refused"]
}
```
