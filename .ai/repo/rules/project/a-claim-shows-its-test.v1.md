---
id: project.a-claim-shows-its-test
version: 1
kind: rule
title: A claim of the site leads to the test it rests on, with the result of this build
description: A sentence that a test, a theorem or an experiment holds links to it; the pages of the tests are built from the sources and from the logs of the same CI run; a named test that is gone or failed, and a log that is not whole, stop the build.
statement: Link a sentence of the site that rests on a test, a theorem or an experiment to it, by the address `test:<suite>/<name>`, in both languages; give a sentence without one no link, and correct it when it promises more than anything holds; say of each result how it was won and never sum them up as "verified"; and publish no build without the results of the CI run that built it.
status: active
class: blocking
depends_on: [project.site-is-zola-and-bilingual@1, project.a-stand-in-answers-to-the-real-one@1, project.a-proof-says-what-it-covers@1, fleet.every-entity-has-a-page@1]
tags: [site, testing, evidence]
---

# Rationale

The owner's order of 2026-12-30 asks for links to test results everywhere. A reader of a claim about
safety could not see what it rests on, and a claim could outlive its test: nothing noticed when a test
was renamed or removed.

# Required behaviour

- **One source.** `crates/weapon-site/src/suites.rs` reads every test, theorem and experiment from the
  sources: its name, what its comment says it proves, its line. Nobody types a list.
- **The result comes from the log.** `scripts/evidence.sh` keeps what the jobs `rust` (with the demo),
  `neighbours`, `lean` and `experiments` said, and the job `site` of the same run reads it. No result is
  committed.
- **Scripts are tests like the others.** `crates/weapon-site/src/scripts.rs` reads the parts of the browser
  suite, the tests of `tests/*.test.mjs`, the scripts `scripts/neighbours.sh` asks, and the demo's test. A
  part of the browser suite needs a comment that says what it shows.
- **A claim names the test, not its file.** A `src:` link to a file of tests is refused.
- **A state says how the result was won:** tested on the real code; with the real neighbour, nothing
  sent; with a stand-in; proven for a model; measured; passed before publication; not run, with its reason. A build on a
  workstation without logs says that it has no results.
- **"Passed before publication", never "works in production".** The browser suite and the tests of the gates
  judge the built site itself. Their rows say that the page is published only if they pass. After they ran,
  `weapon-site passed` compares their logs with the rows (ADR 0008).
- **The marks are in the sentence.** The list "What this rests on" at the end of a section and the list
  of claims at a test are derived from them.
- **A test is a row, not a page.** `fleet.every-entity-has-a-page` wants an address, links in both
  directions and the data. A row on the page of its suite has them: its `id` is its stable address,
  and claims, source, search and `data/tests.json` lead to and from it. A page for each of some
  hundreds of tests would hold one sentence. The suite is the entity with a page.

# Failure behaviour

`weapon-site data`, which `scripts/site-build.sh` runs, exits 1 when a text names a test that no suite
holds, when the languages name different tests, and when a rule
names a Rust test that is not there. When logs are there, or in CI, it also exits 1 on
a log that is missing, cut short or of another commit, on a count that differs from the lines above it,
on a failed test, on a test that no log mentions and on one that no source holds.
`weapon-site passed`, the gate `site-results`, exits 1 when a test the built site shows as passed is in no log
of that build, ran in one language of two, or when a log holds one the site does not show.
`crates/weapon/tests/rules.rs` refuses a workflow in which one of the four jobs keeps no log or the
site is built without them. `scripts/verify-production.mjs` refuses a live site without results.

The gate proves that the named test exists and passed. It cannot judge

- whether the test supports the sentence, or only a part of it;
- whether a sentence without a link should have one, or promises too much;
- whether a stand-in is recognised as one: it knows a type that answers calls, a function that listens
  and answers, and a comment that says "stand-in".

A reviewer reads the body of the test beside the sentence, in both languages.

# Verification

```sh
cargo test -p weapon-site
cargo test -p weapon --test rules
just site
just site-e2e
```

```json
{
  "gates": ["site", "site-results", "coverage", "production"],
  "tests": [
    "crates/weapon-site/tests/evidence.rs::a_log_that_does_not_hold_is_refused",
    "crates/weapon-site/tests/evidence.rs::a_text_leads_to_the_tests_it_names",
    "crates/weapon-site/tests/evidence.rs::what_the_site_says_of_its_own_tests_has_to_come_true",
    "crates/weapon/tests/rules.rs::only_what_passed_the_tests_is_published"
  ]
}
```
