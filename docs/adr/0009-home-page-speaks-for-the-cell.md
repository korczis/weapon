---
schema: adr/v1
id: adr-0009
kind: adr
title: "The home page speaks for the cell, not for the tools"
status: accepted
date: 2026-12-30
tags:
  - site
  - owner-decision
provenance:
  origin: authored
---

# ADR 0009: the home page speaks for the cell, not for the tools

## Context

On 2026-12-27 the home page began with the problems nobody else takes and with discretion. On 2026-12-30
commit `da4b1df` replaced the title with "Your scanner, your radio and your scripts, run as one."

## Decision

The owner asked for the earlier voice the same day (session `f238f2f6-c858-4102-81e6-82bae63a6d05`):

> "me se vic libil predchozi landing, kde jsme deklarovali, ze resime veci ktere jini nechdou resit, ze
> jsme diskretni, to je nase / ne zadny radio, ale ze delame veci, kdyz je pruser, umime, neptame se,
> nemluvime o tom"

The rule `project.home-page-speaks-for-the-cell` holds it.

## The merge of #70

Asked at 17:05 UTC whether to merge #70 at once, without its CI and without the run of `main` after #68,
because about 120 jobs waited for GitHub's machines, the owner chose "Sloučit hned (Recommended)". That
answer holds for #70 alone. The deploy still waited for every test on `main`.
