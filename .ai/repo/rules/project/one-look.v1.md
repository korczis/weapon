---
id: project.one-look
version: 1
kind: rule
title: The site has one look, kept in styles/theme.css and checked on the built pages
description: Colour, type, corners and focus are decided once in styles/theme.css; pages compose its parts; a gate refuses any class, style or colour outside it and any pair of ink and ground too faint for WCAG 2.2 AA, in light and in dark.
statement: Take every colour, font, corner and focus mark of a page, script or drawing from styles/theme.css and its parts (panel, well, mark, display, btn, control, pickable); show a chosen item by a filled ground and heavier type, never by a frame; claim no client, quote, clearance or certificate that does not exist; and change the look only by changing that file, so that every page changes with it.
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
- **Not by colour alone.** A risk has a shape and a word, a chosen item a heavier type.

# Failure behaviour

`weapon-site look site`, run by `scripts/site-build.sh`, exits 1 and names each page and class: a
palette colour, white or black, a shadow, another corner, a focus style, a `style` attribute, a `#hex` colour written in a style sheet or script outside the theme, a token pair under 4.5 (text) or 3 (shapes).

The gate cannot judge whether a page is good. A reviewer looks at it at 390 and 1280 px, in both
themes, before the push.

# Verification

```sh
just site
cargo test -p weapon-site --test look
just site-e2e
```
