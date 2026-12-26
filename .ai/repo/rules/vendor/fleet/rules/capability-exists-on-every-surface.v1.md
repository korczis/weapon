---
id: fleet.capability-exists-on-every-surface
version: 1
kind: rule
title: A capability exists only when it is tested, documented, deployed, explained, wired into the UI, served by an API and an MCP tool, and shown on the landing
description: Every capability the repository's feature registry declares is judged per surface by a derived existence matrix whose gate refuses any new gap; a surface that does not apply carries a written reason, and the matrix is shown on the product's own pages.
statement: For every capability in the repository's feature registry, derive from the code, the build and the tests whether it is (1) tested (every line run, browser code by real Playwright), (2) documented in every relevant Markdown, (3) enforced by a `.ai` rule or gate, (4) shown on the landing, app or home page, (5) deployed and checked on production, (6) explained where it is used, (7) wired into the UI as an interactive view where it has state, and (8) reachable through an API and an MCP tool where the product holds data or computation; keep that matrix derived (never hand-typed), gate it so that any new gap or regression fails CI while a recorded baseline may only shrink, give every not-applicable cell a written reason, and render the matrix on the product's project page with every cell linking to its evidence.
status: active
class: blocking
depends_on: [fleet.done-means-deployed-and-verified@1]
tags: [completion, existence, api, mcp, ui, documentation, evidence]
---

# Rationale

The owner, 2026-12-05: "co neni pokryto testy, zmineno ve vsech relevantnich markdowns, enforced
via .ai, visible on landing / app page / home page tak neexistuje". And 2026-12-10: "nezapomen
na zapojeni do ui, visualizaci, ui/ux/dx interaktivity ... je to tested? je to documented? je to
na github pages? je to covered with tests? je to vysvetleno v ui / gh pages? ma to mcp ? api ?
je to v landing? pokud ne, tak pokracuj" (don't forget the UI, visualisation and interactivity;
is it tested, documented, on GitHub Pages, covered, explained in the UI or on Pages, does it have
MCP, an API, is it on the landing; if not, keep going).

The same night showed what an unmeasured checklist costs. A read-only audit of one product found
the English landing served in Czech under an English head (with a test asserting it), a landing
naming 3 exercises while the app recognised 7, a hand-typed news list missing three releases, a
dozen landing sections with no browser assertion, eleven app routes never checked in production,
and no API or MCP surface at all. Every pull request had been green. A list of questions that no
tool answers is answered differently by every session.

# Required behaviour

- **One registry, derived evidence.** The capabilities are the repository's feature registry
  (for example `.ai/repo/features/*.md`). Each cell's evidence is read from the code, the build
  (`dist/` in every language), the specs, the docs, the API document and the MCP tool list: a
  spec that exercises it, a doc that names it, a route or test id the build serves, an in-page
  explanation, a landing section or link, an endpoint, a tool, a production check. A cell is
  never typed by hand.
- **API and MCP where they apply.** A product that holds data or computation serves it to
  programs too. A static product generates a versioned JSON API with an OpenAPI document onto its
  own Pages at build time from the same registries the UI uses, and ships a stdio MCP server
  over the same data and its compute, with tests that start it and call every tool. Neither may
  break a local-only or privacy rule: the API is files the site serves.
- **Not applicable is a reason, not a blank.** A cell that does not apply names why in the
  feature's own record (for example `existence: { mcp: "n/a: a visual decoration with no data" }`),
  and every run lists the reasons.
- **Gated as a ratchet.** The gate fails on any gap without a reason that is not in a recorded
  baseline, and on any baseline that grows; paying a gap removes its baseline entry in the same
  change. The gate is proven both ways with fixtures (a planted gap fails it).
- **Visible.** The matrix is rendered on the product's project page (or equivalent), filterable,
  with its state in the URL, every cell linking to its evidence, in every language the product
  serves. The remaining gaps are recorded as plan issues so the backlog converges.

# Failure behaviour

CI fails while a capability has a new unexplained gap; `majordomus finish --outcome completed`
for a task that adds a capability is refused by the repository's existence gate until the new
row holds. A report that calls a capability done while its row has a gap is a defect of the
report, corrected in the next message.

# Verification

The repository's existence gate (for example `scripts/gates/existence.mjs`) with a `--self-test`
step in CI, its committed baseline, and the project page's matrix covered by Playwright. The
first template is prismatic-boxer (`feature/existence-matrix` for the matrix and gate,
`feature/api-mcp` for the static API and MCP server), both in progress on 2026-12-10.
