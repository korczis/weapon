---
id: fleet.every-entity-has-a-page
version: 1
kind: rule
title: Every entity of a product's data has its own derived, linked, indexed, explained and interactive page
description: Every machine, hub node, fleet member, service, record and action a product's data holds gets exactly one route and page, derived from the data and composed from data-driven components, linked from every place that names it, indexed for search engines and the product's own search, served for programs (API, MCP), and as fresh as its source.
statement: Derive from the product's data one route per entity (never a hand-typed page list), compose each page from data-driven component specs rendered statically and mounted interactively, link every mention of an entity through one link function, give every page canonical, OpenGraph and schema.org JSON-LD and put it in sitemap.xml and the product's search index, serve the same data as an API and an MCP tool, show measured facts with their date and source, and gate it all: a test that one page exists per entity and every internal link on every page resolves, and a browser suite that loads every route and mounts every component (100 % coverage of the served modules). A product without entity data declares that with its reason.
status: active
class: blocking
depends_on: [fleet.capability-exists-on-every-surface@1, fleet.done-means-deployed-and-verified@1]
tags: [information-architecture, derived, seo, api, mcp, ui, evidence]
---

# Rationale

The owner, 2026-12-14, verbatim: "každý stroj, každý machine, každý hub node, každý member
fleetu, každá akce by měla mít data driven or derived indexed dynamic SEO friendly routable
detailed interconnected linked explained interactive visual friendly, realtime page and this must
be the LAW in .ai", and earlier the same day: "parallelně každá jedna stránka -> vlastní route ->
každá route -> vlastní stránka -> detailní, poskládaná z data driven component, derived".

`fleet.capability-exists-on-every-surface` judges capabilities; this rule judges the things a
product's data holds. Before it, homenet's public site had nine story pages and named its ten
machines, fifteen links and thirty alert rules only in tables and graphs: nothing could be linked
to, searched for or found by a search engine, and a reader could not open one machine.

# Required behaviour

1. **Derived routes.** One module reads the data and yields every entity, its file name, its
   breadcrumbs, its previous and next, its catalogue row and its search entry. A new kind of
   thing is one new entry there; nothing else lists pages.
2. **Data-driven components.** A page is a list of component specs (facts, stats, graphs, charts,
   tables with search and sort, badges, actions). The static markup carries every fact, so a
   crawler or a reader without JavaScript sees it; the interactive components are mounted from
   the same props through the product's one visualisation layer.
3. **Interconnected.** Every mention of an entity on any page goes through one link function; a
   test walks every rendered page and fails on an internal link to a page that does not exist.
4. **Indexed.** Canonical address, OpenGraph and JSON-LD per page; `sitemap.xml`, `robots.txt`
   and the search index are derived from the same routes.
5. **For programs.** The same data is served as an API described by OpenAPI (a static product
   generates JSON files), an `llms.txt`, and an MCP tool where the product holds data.
6. **As fresh as the data.** Measured facts carry their date, source and tools; an open page
   announces a newer build when the served revision changes.
7. **Gated.** The unit gate (one page per entity, every link resolves) and the browser gate (every
   route loads and mounts its components, 100 % line coverage of served modules) run at finish
   (an `at-finish: true` gate) or in the deploy's `needs`.

# Template

homenet (`site/src/lib/routes.mjs`, `components.mjs`, `client/components.mjs`,
`tests/unit/routes.test.mjs`, `tests/e2e/routes.spec.mjs`, project rule
`project.every-entity-has-a-page`, gate `site`), 2026-12-14.
