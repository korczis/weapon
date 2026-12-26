---
id: fleet.generated-document-enforces-its-ia
version: 1
kind: rule
title: A generated document enforces its information architecture at build time
description: A page or document built from data (a decision document, a report, a single-page artifact, a landing that routes readers) gives every entity one anchor, links every mention through one derived linker, derives every count and relation from the data, and refuses to build when an id does not resolve, an entity is an orphan or nothing cites it, a count is typed by hand, or an empty value leaks into the output.
statement: Build the document from one model (entities, relations, parties) plus narrative Markdown; derive the linkable tokens, the counts, the inverse relations and the backlinks from that model; link each token at its first mention per block, never inside headings, badges or code and never to the block it sits in; route each reader (party) to the slice of the model at their own granularity; and gate the build so that it refuses an unknown or duplicate id, an id family shared by two kinds, an entity no flow or scenario reaches, an entity nothing mentions, a count or id range typed into the template, a link without a target, a link to a state the data does not hold, a block element inside a paragraph, and an undefined or null in the output. Every refusal is proven by a unit test against a fixture that breaks exactly that one thing.
status: active
class: blocking
depends_on: [fleet.every-entity-has-a-page@1]
tags: [information-architecture, derived, links, typography, documents, gates]
---

# Rationale

The owner, 2026-12-15, verbatim: "landing musi byt rozcestnik pro ruzne parties, pro jejich
granularitu vnimani sveta, vse propojeno, derived, inferred" and "prolinkovany, information arch
at its finest and enforced".

`fleet.every-entity-has-a-page` gives each entity of a multi-page site its own route. Many
deliverables are one generated document instead: a decision document, a report, an artifact. In
the case behind this rule, an independent review of such a document found its linker matching a
hand-typed pattern (ids past the pattern never linked), 47 links pointing at the block they sat
in, 7.4 links per 100 words in its busiest section, 11 of 19 evidence claims cited by nothing,
relations kept as free text that contradicted each other ("blocks phase 1" written two ways, a
blocker missing from the phase it blocked), a typed count contradicting the data, and an
`undefined` printed into its machine-readable export. Every one of them had passed a link-target
check. A gate on the model and the mentions catches them; a link-target check alone does not.

# Required behaviour

1. **One model, derived tokens.** Entities (requirements, questions, decisions, claims, phases,
   components, flows, scenarios, risks, parties) live in data. The set of linkable tokens, each
   with its anchor, title and kind, is derived from the data and from tables in the narrative;
   the linker's pattern is built from that set, never typed.
2. **One anchor per entity, one id family per kind.** Every entity renders with a stable anchor;
   two kinds never share a prefix letter (phases `F0` and claims `F01` side by side is refused).
3. **Links that read well.** A token links at its first mention per block (the nearest ancestor
   with an id, or the section a heading opens); never inside a heading, badge, code, link or
   button; never to the block it sits in. Component and party names link through declared
   aliases; an alias claimed twice, or equal to a party's name, is refused.
4. **Relations as ids, inverses derived.** "Blocks", "fulfils", "touches" are id lists. What a
   phase waits for, where an entity is mentioned (backlinks, folded past a cap) and what a party
   sees are computed, transitively where it applies. A role (who answers, who owns, who pushes)
   names a party id, never a free-text name; a party's view splits what it answers, what it
   pushes and what it only follows; the gate refuses a role held by a party that does not see
   the item. Timelines, people and sources are data too, never hand-written sections.
   Each party's section in every export is derived the same way (its decisions, the questions
   it answers and pushes, each with its date and the reply channel); a hand-typed list of ids
   in a party's brief went stale the moment a decision was added. An open question whose answer
   a public source of the answering party holds (its published statement, a register entry)
   carries that answer as a proposal with its source and date, to be confirmed, not asked
   blank. A prerequisite (who answers
   for a question) is due before what needs it, and each decision says what does not start
   without an answer, so silence is never read as consent.
5. **The model is whole.** Every flow is walked by a scenario or says why not; every component
   fulfils a requirement or says why not; no orphan component; every scenario step exists in the
   scenario's phase; every party sees something; every claim, question, decision, requirement and
   phase is mentioned outside its own row.
6. **Nothing typed that data can give.** Counts, id ranges and number words in the template are
   refused; briefs use tokens filled from the data.
7. **An audience boundary.** What may not leave the author (people, incidents, credentials,
   working sources) is tagged in the data and marked in the template; every export and the
   page meant for forwarding are built without it, and the gate refuses an internal text in
   any output that leaves, and a token left unfilled in an export. A narrative document can be
   internal as a whole. Found when a reader audit opened the export meant for a client's AI.
   The boundary covers every field, not only the obviously private ones: a to-do item in a
   party's brief, a citation carrying a private channel id or an internal path, and the page's
   own status ("internal, unsent draft") leaked past the first fix. An item that crosses in
   another form carries its shared form in the data (a public citation, a shared status), and
   the gate also refuses private identifier patterns in what leaves. The template's own words
   are in scope: a footer or meta description that calls the forwarded page internal, a header
   naming reviewer tools as authorities. Reader audits repeat after the fixes and
   stop at a round with no blocker (nothing that changes a party's decision or ability to act)
   or at six rounds; each remaining minor finding is fixed or logged with an owner, because a
   reader can always find noise. A fact no source holds becomes a numbered question with an
   owner.
8. **The output is sound.** No link without a target, no link to a state (query value) the data
   does not hold, no duplicate id, no block element inside a paragraph, no `undefined`, `null`,
   `NaN` or `[object Object]` in the page or the export.
9. **Readable.** Typography for the document's language runs on every text node (Czech: no break
   after a one-letter preposition, inside a date, between a number and its unit; thousands with a
   narrow non-breaking space; correct plural forms).
10. **Proven.** Each refusal has a unit test with a fixture that breaks exactly one thing; the
   builder has 100 % line and function coverage; the page's own script has 100 % coverage from a
   real browser, collected per page load (V8 drops a document's counts when it navigates).

# Template

No public template yet: the first implementation is client work and is never named. The pattern:
a builder exporting `refsFrom`, `linkAll`, `blockLabels`, `fillBacklinks`, `blockers`, `iaGate`,
`typedCounts` and `build({...fixtures})`, a unit suite proving each refusal, and a browser suite
with per-load coverage. The next public document the owner builds becomes the template.
