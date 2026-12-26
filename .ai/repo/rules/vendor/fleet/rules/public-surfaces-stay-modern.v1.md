---
id: fleet.public-surfaces-stay-modern
version: 1
kind: rule
title: Every public surface is modernized with every change, and a gate keeps it at the owner's bar
description: Pages, Markdown, GitHub Pages sites and landings are brought to the owner's current bar whenever a change touches the repository, and a CI gate (site-audit on the build, again on production) plus a Markdown gate refuse any regression, with a baseline that only shrinks.
statement: A repository with a public surface (a GitHub Pages site, a landing, published Markdown) runs the owner's site-audit on the build it deploys and on production after each deploy, and a Markdown gate over its published docs; a failing check not in the repository's shrink-only baseline refuses the change, a listed check that now passes must leave the list, and every change that touches the repository modernizes the surfaces it touches, so the baseline converges to empty.
status: active
class: blocking
depends_on: [fleet.done-means-deployed-and-verified@1, fleet.every-entity-has-a-page@1]
tags: [site, markdown, ui, seo, mobile, gates, doctrine]
---

# Rationale

The owner's order, verbatim (2026-12-15): "vzdy modernizuj veskere pages / markdowns / gh pages
/ landing - toto musi byt enforced doctrine" (always modernize all pages, Markdown, GitHub
Pages and landings; this must be an enforced doctrine). It follows the complaint that made the
bar (2026-12-15: "proc je to tak hnusne? ... proc to nema alpine.js, proc to neni seo friendly?
proc to neni mobile first?") and /evolve principle 82: the `site-audit` skill (39 checks,
self-tested) passed none of the account's 30 public Pages sites; the most common failures were
Flowbite v4 tokens (29), the Pro footer (27), llms.txt (25), tap targets (24) and Alpine (22).
A bar that is measured once and then left to good intentions decays: the global CLAUDE.md
already states it, and nothing refused a change that ignored it.

# Required behaviour

1. **The site gate.** A repository that publishes a site runs `site-audit.cjs` (the owner's
   `site-audit` skill) in CI on the exact build it deploys, served under the
   production base path, before the deploy job (a `needs` of it). In CI the audit runs from a
   copy the repository vendors at a recorded version (`scripts/vendor/site-audit/`, with the
   skill's version and checksum in a comment); a /evolve run refreshes the copy fleet-wide.
2. **Production, again.** After each deploy the production check (the Verify production job)
   runs the same audit against the live URL from another host, and a failure there is the
   deploy's failure (`fleet.done-means-deployed-and-verified`).
3. **The Markdown gate.** Published Markdown (README, docs, a Pages site's Markdown) passes a
   gate that refuses a broken relative link or anchor, a figure stale against its data
   (`just readme --check`, global CLAUDE.md: public Markdown is derived), and a heading
   hierarchy that skips a level.
4. **A baseline that only shrinks.** Each gate reads a baseline listing the checks that fail
   today, by check id and page pattern, each with the issue that will fix it. The gate refuses
   a failing check the baseline does not list, a listed check that now passes (remove it), and
   a baseline that grew against the base branch. A new check in the audit is added to every
   adopter's baseline by the /evolve run that ships it, never by the change it would refuse.
5. **Modernize what you touch.** A change that edits a page, a template, a stylesheet or a
   published Markdown file also removes from the baseline every entry for what it touched, or
   records in its pull request why it cannot. A repository's baseline is empty within the
   milestone its adoption issue names.
6. **On every commit and push, by hook** (owner order 2026-12-15, verbatim: "toto musi byt
   enforced rule/policy for all majordomus repos and done automagically with each commit/push as
   hook"). The repository's Majordomus hooks run the surface gates without being asked:
   - **pre-commit** regenerates what is derived and mechanical (the site's SEO files through
     `site-kit`, a README's figures through `just readme`) and refuses a commit whose derived
     output is stale, a staged Markdown file with a broken relative link or anchor, or a
     skipped heading level;
   - **pre-push** runs `site-audit` on the built site and the Markdown gate whenever the pushed
     commits change a public surface's sources (the gates' path classes in
     `.ai/repo/ci/gates.yaml`), and refuses the push on a failing check outside the baseline.
   The gates are declared once in the CI model with `stage: [pre-commit, pre-push]` (or the
   repository's hook calls them by id until Majordomus runs staged gates itself), so CI, the
   hooks and `majordomus finish` judge with the same command. `--no-verify` is never the way
   past a refusal.
7. **Visible to the owner.** Done means the owner saw the live surface (global CLAUDE.md, "the
   owner sees it live"): the report of a change to a public surface carries phone and desktop
   screenshots of production.

# Failure behaviour

The gate fails and the change does not merge, or the deploy does not happen; a production
audit failure fails the deploy's verification and is the author's task until production
passes. A repository with a public surface and no gate fails `majordomus doctor` under this
rule.

# Declared wiring

- `.ai/repo/ci/gates.yaml` declares `site-audit` (and `site-audit-production` in the
  verification job) and `markdown`, each listed in the CI model, each with the path classes of
  the sources it judges and the hook stages that run it.
- The repository's hooks (`core.hooksPath`) run those stages; `majordomus doctor` reports a
  repository whose hooks do not.
- The baselines are files named in the gates' commands (template:
  `scripts/gates/site-audit-baseline.json`, `scripts/gates/markdown-baseline.json`).
- A repository with no public surface declares `surfaces.public: none` with its reason in
  `.ai/repo/policy.yaml` and is not judged.

# Verification

The gate passes on the trunk with its baseline; removing a baseline entry makes it fail on that
check; a planted regression (a page without a canonical, a tap target under 44 px, a broken
relative link) fails it. Fleet-wide, `fleet-audit.cjs` over the account's Pages sites writes the
scoreboard; /evolve compares it with the last one, and the number of failing checks may only
fall.

# Adoption

Each repository adopts the rule through its own pull request: vendor the audit, seed both
baselines from today's run, wire the gates before the deploy and into the production check, and
open one issue per baseline entry group under a named milestone. Repositories whose site is
being rebuilt adopt it in the rebuild's pull request, which must exit 0 without a baseline.
