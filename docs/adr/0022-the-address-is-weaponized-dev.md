---
schema: adr/v1
id: adr-0022
kind: adr
title: "The site is weaponized.dev and the repository korczis/weaponized; the program stays weapon"
status: accepted
date: 2026-12-31
tags:
  - site
provenance:
  origin: authored
---

# ADR 0022: the address is weaponized.dev

The site was served at `korczis.github.io/weapon`, from the repository `korczis/weapon`. The owner registered
`weaponized.dev` and decided on 2026-12-31 in session 38d05894-d093-47a5-9d43-5cee1bf4e3f2, through the
question dialog. Questions and answers stand verbatim, in Czech.

## The questions

> Poslal jsi snímek domény weaponized.dev v Cloudflare. K čemu ji mám použít?

Answer: **"Hlavní adresa webu (Recommended)"**: the site runs at the domain and the old address leads there.

> Kdo zapíše DNS záznamy domény weaponized.dev v Cloudflare (4× A, 4× AAAA na GitHub Pages a CNAME pro www, bez proxy)?

Answer: **"Ty v mém Chromu (Recommended)"**. Chrome did not answer that evening, and the owner pointed to the stored key instead
("klice ke cloudfale jsou nekde v ~/dev/**/**nev** nebo keychain"), so the records are written through the API of
Cloudflare, for this zone only.

> Jak se má repozitář korczis/weapon jmenovat po přejmenování přes gh api?

Answer: **"weaponized (Recommended)"**. Its text named the price: the program and the command keep the name `weapon`.

> Po přejmenování přestane fungovat stará adresa https://korczis.github.io/weapon/. Co s odkazy, které na ni už vedou?

Answer: **"Přesměrovat (Recommended)"**: pages in the repository `korczis.github.io` send a reader on to the same page.

Then, in the owner's own words: "zmen to i vsue v code, a enforce vi .ai/", that is, change it everywhere in the
code too and enforce it by `.ai/`.

## Decision

- `base_url` in `site/config.toml` is the one source of the site's address, and `repository` in `Cargo.toml` that of the
  repository. The site has no folder before its paths any more.
- The program, the command, the crates, the MCP tools and the settings keep the name `weapon`.
- No file names an old address, except this record.
- The names in DNS lead to GitHub Pages directly. Cloudflare does not stand between, because GitHub has to
  see the domain to renew its certificate.

## What it costs

- Every canonical address changes, so a search engine has to learn the site again.
- An old address leads on only as long as the pages for it stand in the other repository. GitHub leads from the
  old name of the repository only until somebody makes a new one of that name.

## Held by

The rule `project.the-address-is-weaponized-dev` and `crates/weapon/tests/rules.rs`.
