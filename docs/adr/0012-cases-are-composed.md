---
schema: adr/v1
id: adr-0012
kind: adr
title: "Cases from our own work are composed, never told"
status: accepted
date: 2026-12-30
tags:
  - site
  - owner-decision
provenance:
  origin: authored
---

# ADR 0012: cases from our own work are composed, never told

## Context

The owner asked for use cases from what we have really solved, "anonymized [...] page per use case,
connected" (session `f238f2f6-c858-4102-81e6-82bae63a6d05`, 2026-12-30). The home page promises that we do
not talk about it, and a single case can be recognised without a name.

## Decision

Two questions were put to the owner through the question dialog on the same day:

| Question | Answer |
|---|---|
| "Jak mám skutečné případy na stránkách anonymizovat?" | "Složené případy (Recommended)" |
| Which kinds of case may become pages | "Prověrka firmy, Softwarový projekt v průšvihu, Dědictví s nejasným majetkem" |

A page therefore describes a kind of trouble and a procedure. It has no name, place, date or exact amount
from a real case, and its example is invented and calculated by a script in `docs/experiments/`. Its
`[evidence]` says so.

The page on estates goes further. It is written from statutes, official registers and literature alone and
claims no practice of ours.

## Consequences

- A use case names the services it belongs to in `services`, and the build derives the link back.
- A writer of such a page gets the pattern and never the files of a case. A figure that a writer took over
  from working material is replaced before the page is published.
- Private words are searched for on the owner's machine before each push. No check in this repository can
  tell that a composed case resembles a real one, so a person compares them.
- A kind of case the owner did not choose gets no page.
