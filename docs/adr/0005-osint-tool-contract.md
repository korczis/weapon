---
schema: adr/v1
id: adr-0005
kind: adr
title: "The OSINT tool contract: declared effect and disclosure, and a record of where a finding came from"
status: proposed
date: 2026-12-27
tags:
  - osint
  - contract
  - provenance
  - safety
  - disclosure
provenance:
  origin: authored
---

# ADR 0005: the OSINT tool contract

**Proposed, not decided, and nothing of it is built.** It was drafted on 2026-12-27 and checked
against the code on 2026-12-29. Asked on 2026-12-30 whether to accept it, the owner chose to keep it as
a proposal and to decide when lookups in open sources are really built.

## Context

Lookups in open sources would sit well beside the scans weapon already drives: company registers,
sanctions lists, ownership graphs. They bring two dangers a port scan does not have. A query tells a
third party who is being investigated, and an answer can hold personal data.

Today an entry of `OPERATIONS` (`crates/weapon-core/src/operations.rs`) holds a name, one English
sentence, an effect, an input schema and a function that answers once. The HTTP route, the OpenAPI
document and the MCP tool are derived from it. The command line, a form and a page are not.

## Proposal

1. **One contract, by extending `OPERATIONS`.** An entry gains a category, texts in both languages, an
   optional stream of events and a way to stop. The form, the command line and the page are then
   derived from it too. An adapter without logic of its own needs no hand-written page or proof.
2. **Disclosure is declared beside the effect.** The effect says what happens to the target. The
   disclosure says what a third party learns, and one gate judges both on every surface:

   | Disclosure | Meaning | Runs |
   | --- | --- | --- |
   | `none` | nobody learns anything | always |
   | `subject` | a public source, asked without an account or key, sees the query | always; the form says so |
   | `subject+account` | the source also learns who asks; any query with a key | only inside an engagement that names the account |

   A commercial site read without a login is not a public source. An adapter that declares nothing
   counts as `subject+account`. A flow is judged by its strongest step before it starts.
3. **A natural person needs more.** Such a query carries a legal basis and a time after which its data
   is deleted, also for a public source. The declared kind of input decides, never a guess from text.
4. **A finding says where it came from:** the source, the request, the adapter's version and the time. Keys
   are removed before it is stored, and so is the subject. A hash does not hide a short identifier,
   because all of them can be tried. A score names the findings it was made from.
5. **Data never enters the repository.** Fixtures are synthetic. Because they cannot show that a register
   has changed, a scheduled probe checks the shape of each live source.
6. **weapon collects, algoglyph computes.** General methods over graphs and probabilities belong there;
   weights and thresholds stay here as data. A judgement about a person states its measured error rate.

## Consequences

- A new source is a declaration, and a new method is not weapon's code.
- Each point needs a rule, a gate and a fixture the gate refuses before it may be called enforced. None
  exists today, the probe included.
- The first register should land together with the contract, so the contract holds only what is used.

## Open

- Whether to accept this at all, and which register comes first.
- Whether an engagement, which today describes a network scan, should also carry accounts and purposes.
