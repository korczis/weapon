---
id: project.home-page-speaks-for-the-cell
version: 1
kind: rule
title: The home page speaks for the people who take the trouble on, not for the tools
description: The top of the home page says which problems we take, that we do not ask and do not talk, and that we work under a signed mandate; it names no tool, and the operations come right after it.
statement: Keep the top of the home page in the voice of the cell, in Czech and English - the problems others will not take, named as identity theft, ransomware and extortion, no questions, no talk, a signed mandate - name no tool, scanner, radio or script in it, and put the operations first below it; only the owner changes this.
status: active
class: blocking
depends_on: [project.site-is-zola-and-bilingual@1]
tags: [site, content, positioning, owner-decision]
---

# Rationale

The owner set the positioning in three orders:

- 2026-12-26: the reader is in trouble, needs it solved "rychle a v tichu", and looks for "nekoho co vi
  co dela a neboji se nazyvat veci pravymi jmeny".
- 2026-12-27: "Delame serious biz, pro lidi, kteri maji fakt problem [...] (kradedz identity, ransom ware,
  vydirani na netu) [...] bez ptani, ciste a diskretne", and "to neni appka, to je nas framework".
- 2026-12-30: "delame veci, kdyz je pruser, umime, neptame se, nemluvime o tom", and that it is to be
  deployed and enforced.

No rule said so. On 2026-12-30 a change about scripts turned the title into a list of tools, and every
gate was green.

# Required behaviour

- **The title and the lead** say that we take the problems others will not, that we do not ask and that we
  do not talk. The lead names identity theft, ransomware and extortion.
- **No tool** is named in the title, the lead, the note, the description or the share cards.
- **Not asking is discretion.** The signed mandate and the law stand in the same block, and no outcome is
  promised (`docs/register.md`).
- **The order** is the top, the operations (white, grey, dark), the services, and then the framework.
- **Another positioning needs the owner's own words**, quoted here in a new version of this rule. A
  correction of a fact changes the sentence that is wrong, not the voice.

# Failure behaviour

The Rust tests refuse a tool named at the top and a missing part of the message, in either language. The
browser suite refuses another order of the first three sections, on the build and on production. No test
judges the tone; a reviewer does.

# Verification

```sh
cargo test -p weapon-site --test site
just site-e2e
```

```json
{
  "gates": ["coverage", "site-browser", "production"],
  "tests": [
    "crates/weapon-site/tests/site.rs::the_top_of_the_home_page_names_no_tool",
    "crates/weapon-site/tests/site.rs::the_top_of_the_home_page_names_the_trouble_and_the_mandate",
    "tests/site-suite.mjs"
  ]
}
```
