---
id: project.one-look
version: 1
kind: rule
title: The site has one look, kept in styles/theme.css and checked on the built pages
description: Colour, type, corners and focus are decided once in styles/theme.css; pages compose its parts; code stands in one component with one grammar; a gate refuses any class, style or colour outside it and any pair of ink and ground too faint for WCAG 2.2 AA, in light and in dark.
statement: Take every colour, font, corner and focus mark of a page, script or drawing from styles/theme.css and its parts (panel, well, mark, display, btn, control, pickable); show a chosen item by a filled ground and heavier type, never by a frame; claim no client, quote, clearance or certificate that does not exist; show every piece of code through the component Code, with its language named and its Rhai taken from examples/; and change the look only by changing that file, so that every page changes with it.
status: active
class: blocking
depends_on: [project.site-is-zola-and-bilingual@1]
tags: [site, design, accessibility]
---

# Rationale

The owner's order of 2026-12-26: "je potreba aby to bylo konsistentne profi, enforced, vzdy
konsistentni, profesionalni look firmy, ktera se venuje ops". A look that each page may adjust
drifts with each page. The owner also judged a frame around the chosen item worse than what it
replaced.

# Required behaviour

- **Restraint.** Hairlines, corners of 2 px, no shadows, one signal colour. A card is a real object
  (code, a graph, a form); prose is a row of text.
- **Tokens.** A script that draws reads the colour from the page (`--color-*`), so a drawing follows
  the theme.
- **The mark** and the share cards take their red from the dark half of the theme. The owner chose it on
  2026-12-30 in session 730cd223-8743-41b1-8f6d-3d73c69ada43, through the question dialog: "Jakou barvu má mít logo weaponu? Teď je W v logu
  jantarové, ale zvýrazňovací barva celého webu je červená, takže logo do ní nezapadá." Answer:
  **"Červená jako web (Recommended)"**. `scripts/cards.mjs --check` refuses a drawing with a
  strong colour that the theme does not have.
- **Not by colour alone.** A risk has a shape and a word, a chosen item a heavier type.

- **Code.** `Code` in `site/templates/partials/components.html` draws every block: fences, the tabs of the
  landing, calls, citations. It names the language, or the file with a link to its source at the built
  commit. Rhai is a file of `examples/`, named by its path. Only Rhai is highlighted, by the grammar the
  editor uses (`site/editor/rhai.mjs`), at build time; the other languages stay plain.
- **Code for every reader.** It reads without scripts and in print. A cut line shows a shade at the edge and
  the button that wraps it; a block that fits is no stop for the keyboard. A pipeline opens in the
  editor by its name, never by its text, and nothing connects or runs by itself.
- **What may not part.** `weapon-site set`, a step of the build, holds a number with its unit and an address
  together and draws a backtick of any text as code. It cuts a page with the one reader of HTML
  (`html.rs`), and `check` refuses a page that this reader did not read to its end. What is wider than its place, a table or an equation,
  carries the class `wide`: it scrolls there and is shaded where it is cut.
- **A line without its colour.** The kinds of edges of a graph differ by pattern and width.

# Failure behaviour

`weapon-site data` exits 1 and names the file and line of a fence without a language, in a language
`[code.langs]` does not name, with Rhai that is no file of `examples/`, or without an end.
`weapon-site look` exits 1 on a `<pre>` outside the component, one without a language, and Rhai that
`scripts/site-highlight.mjs` did not mark. `weapon-site check` exits 1 on a page that is not set, a
backtick that is shown and a table outside `wide`. `tests/site.e2e.mjs` exits 1 when a page marks a file of
`examples/` otherwise than the editor does.

`weapon-site look site`, run by `scripts/site-build.sh`, exits 1 and names each page and class: a
palette colour, white or black, a shadow, another corner, a focus style, a `style` attribute, a `#hex` colour written in a style sheet or script outside the theme, a token pair under 4.5 (text) or 3 (shapes).

The gate cannot judge whether a page is good. A reviewer looks at it at 390 and 1280 px, in both
themes, before the push.

# Verification

```sh
just site
cargo test -p weapon-site
node --test tests/highlight.test.mjs
just site-e2e
```

```json
{
  "gates": ["site", "site-browser", "site-audit", "coverage"],
  "tests": [
    "crates/weapon-site/tests/look.rs::a_colour_outside_the_theme_is_refused",
    "crates/weapon-site/tests/look.rs::code_stands_only_in_its_component",
    "crates/weapon-site/src/typeset.rs::a_page_that_is_not_set_is_refused",
    "crates/weapon-site/src/typeset.rs::a_script_does_not_end_the_setting_of_a_page",
    "crates/weapon-site/src/typeset.rs::a_reader_that_stops_early_is_told",
    "tests/highlight.test.mjs",
    "tests/site-suite.mjs"
  ]
}
```
