---
schema: adr/v1
id: adr-0008
kind: adr
title: "CI runs on the machines of GitHub, and one job on a machine of the owner"
status: accepted
date: 2026-12-30
tags:
  - ci
  - owner-decision
provenance:
  origin: authored
---

# ADR 0008: CI runs on GitHub's machines, and one job on a machine of the owner

## Context

Since 2026-12-25 every job ran on one machine of the owner, because GitHub's machines did not keep up
then. The machine takes one job at a time. On 2026-12-30 seven runs waited there and a finished pull
request stood for an hour and a half, while jobs on GitHub's machines began within 15 seconds.

## Decision

Every job runs on GitHub's machines but the experiments of the papers (#62). Those need macOS, and GitHub's
own macOS machines were not to be had: on 2026-12-29 nine jobs waited 15 to 43 minutes and never began.

The owner decided on 2026-12-30 (session `10bc3c34-d1fa-4681-a54e-988d25e38663`):

> 02:12 UTC: "Kde má běžet CI weaponu? Od 25. 12. běží s tvým souhlasem na iMacu, protože stroje GitHubu
> tehdy nestíhaly. Teď na iMacu čeká 7 běhů po jedné úloze a PR #53 stojí přes hodinu a půl. Na GitHubu
> dnes ve 3:10 začaly úlohy za 7 až 15 sekund. Změna je připravená v PR #62."
> Answer: "Na GitHubu (Recommended)"

> 02:42 UTC: "Mám sloučit weapon #62 (CI na GitHubu, celé zelené) hned, i když tím zruším čekající běh main?
> Tvoje pravidlo říká frontu nerušit. Tomu běhu chybí 4 úlohy a před sebou má na iMacu až 15 dalších,
> odhadem 2 hodiny. Nový běh by otestoval totéž i s #62 a skoro celý na GitHubu."
> Answer: "Sloučit hned (Recommended)"

## Consequences

- The second answer holds for #62 alone. Until #61 a merge into `main` cancelled the run before it. Now each
  run on `main` stands in a group of its own and ends by itself, and a deploy refuses to replace a newer site.
- A pull request still needs the owner's machine once, for the experiments. When it is
  off, no pull request gets all its checks.
- The job on the owner's machine takes the version of Rust from `rust-toolchain.toml` (note of 2026-12-30): it
  was typed there, and a new pin would have measured with the old compiler.
- GitHub's machines can be scarce too: on the same day jobs waited there for more than twenty minutes.
