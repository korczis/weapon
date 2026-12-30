---
id: project.site-is-zola-and-bilingual
version: 1
kind: rule
title: The site is built by Zola and every page is whole in Czech and in English
description: Zola renders the public site from site/templates; every word comes from site/i18n as a pair of languages; weapon-site refuses a word, a capability or a built page that lacks one of them; the interface is Flowbite Pro in Flowbite 4 tokens with Alpine.js.
statement: Render every page of the public site with the Zola version of .zola-version through scripts/site-build.sh and nothing else; write every text a reader reads in site/i18n as a pair of `en` and `cs`, never in a template or a script; give each page a twin in the other language at the same path, English at the root and Czech under /cs/; build the interface from Flowbite Pro components in Flowbite 4 tokens with Alpine.js for state; and keep `just site` and `just site-e2e` green before a deploy.
status: active
class: blocking
depends_on: [fleet.ui-uses-flowbite-pro@1, fleet.every-entity-has-a-page@1]
tags: [site, ui, i18n, zola, flowbite, alpine, evidence]
---

# Rationale

The owner's order of 2026-12-26: "stránka musí být Zola a vždy enforced bilingual (cz + eng)
používající advanced components Flowbite Pro = Alpine.js +". The site before it was one
hand-written English page and pages from a script, and no pull request built it.

# Required behaviour

- **One build.** `scripts/site-build.sh` derives the data, compiles the styles, runs Zola and
  judges the result. `just site`, CI on every pull request and the deploy run this script.
  What it writes is ignored by git.
- **Words in pairs.** `site/i18n/site.toml` holds the texts, `site/i18n/capabilities.toml` one
  sentence per capability and kind. A name that reads the same in both languages is `same`.
- **Derived pages.** `crates/weapon-site` makes one page per capability and kind, the graphs, the
  search index and `llms.txt` from what discovery finds. A new recipe, script or server needs
  its sentence in both languages in the same change.
- **One name, one promise.** A family of pages is named by its own `title`, which the menu and the search
  take over; the projects stand once, in `[[tools.items]]`; a mark in a list has its meaning in
  `[meaning]`. A text may say that a scan starts only inside the engagement of a scan weapon is asked
  for, because a program of the workspace that starts a scanner is an ordinary capability.
- **A link says where it leads.** Two links of one page with one text lead to one place.
- **Without JavaScript.** The menu opens, nothing that needs a script is offered, and each lab says in
  `[no_script]` what is missing.
- **Components.** A new component starts from a Flowbite Pro block. Flowbite drives modals,
  dropdowns, tabs and accordions, Alpine holds state. Libraries are self-hosted, from the
  versions of `package-lock.json`.

# Failure behaviour

`weapon-site data` exits 1 on a text without `en` or `cs`, on two equal texts not declared
`same`, on a capability without its sentence and on a sentence without its capability.
`weapon-site check` exits 1 on a page without its twin, a text that is the same in both
languages, a wrong `lang`, canonical or `hreflang`, a link that leads nowhere or leaves the
language unmarked, an orphan, missing metadata, and one text on links to two places.
`weapon-site data` also exits 1 on a mark without its meaning, an input of the API without words and a
list named a second time in `[[nav]]`. `tests/site.e2e.mjs` exits 1 on a failed
interaction in either language, an axe violation, sideways scrolling, a console error, a request
to another host, and a line of a script in its list `SCRIPTS`, the editor and the console of
`weapon serve` among them, that no test ran.

The gate compares the languages; it cannot judge a translation. A reviewer reads the Czech.

# Verification

```sh
just site
just site-e2e
cargo test -p weapon-site
```

```json
{
  "gates": ["site", "site-browser", "site-audit", "production", "coverage"],
  "tests": [
    "crates/weapon-site/tests/site.rs::each_fault_is_refused",
    "crates/weapon-site/tests/site.rs::every_capability_and_kind_gets_a_page_in_both_languages",
    "crates/weapon-site/tests/site.rs::a_name_and_a_mark_stand_in_one_place",
    "crates/weapon-site/tests/words.rs::a_page_promises_only_the_scans_weapon_is_asked_for",
    "crates/weapon-site/tests/words.rs::a_family_of_pages_has_one_name",
    "tests/site-suite.mjs"
  ]
}
```
