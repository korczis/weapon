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

And: "vse propoj, spravne nastav https, htst, github pagges, ci.cdd, enforce, validae … coer with test … be strict",
that is, connect everything, set HTTPS, HSTS, GitHub Pages and the pipeline right, enforce it, and cover it with tests.

### Until the certificate holds both names

On 2027-01-01 GitHub had not issued the certificate for `www.weaponized.dev` for some hours, so the check of
production refused every deploy. Asked by AskUserQuestion on 2027-01-01, 03:40 CET, whether what is ready may go
out meanwhile:

> Certifikát pro www.weaponized.dev může GitHub vystavovat až den a do té doby bude produkční kontrola červená. Podle
> tvého pravidla se další změna smí mergnout až po zelené kontrole. Mohou se zatím hotové změny vydávat dál, když
> bude certifikát a vynucení HTTPS to jediné, co kontrola odmítne?

Answer: **"Ano, jen s touto výjimkou (Recommended)"**: yes, with this one exception. The gate stays as strict as it
is and stays red. The log is read whole after each deploy, and anything else it refuses stops the next one. The
exception ends with the certificate.

A day later GitHub still said that the request would begin shortly. Asked by AskUserQuestion on 2027-01-01, 23:44 CET:

> GitHub ani po 24 hodinách nezačal vystavovat certifikát, který má platit i pro www.weaponized.dev. Hlavní adresa
> https://weaponized.dev funguje, ale www hlásí chybu a přesměrování z http na https nejde zapnout. Co s tím?

Answer: **"Nastavit doménu znovu (Recommended)"**: take the domain out of the settings of Pages and put it back. Done on
2027-01-02 at 01:06 CET, when no deploy ran. `https://weaponized.dev/` answered 200 all the while, with its certificate.

## Decision

- `base_url` in `site/config.toml` is the one source of the site's address, and `repository` in `Cargo.toml` that of the
  repository. The site has no folder before its paths any more.
- The program, the command, the crates, the MCP tools and the settings keep the name `weapon`.
- No file names an old address, except this record.
- The names in DNS lead to GitHub Pages directly. Cloudflare does not stand between, because GitHub has to
  see the domain to renew its certificate.
- HSTS rests on the browsers. GitHub Pages lets nobody set a header, and a header would need the proxy that the line
  above excludes. The list that browsers carry holds the whole of `.dev`, so none of them asks over `http://`, not
  even the first time. A program that carries no such list is redirected.
- After every deploy `scripts/gates/domain.mjs` asks from outside whether all of this holds, and a deploy whose
  domain does not is red.

## What it costs

- Every canonical address changes, so a search engine has to learn the site again.
- An old address leads on only as long as the pages for it stand in the other repository. GitHub leads from the
  old name of the repository only until somebody makes a new one of that name.

## Held by

The rule `project.the-address-is-weaponized-dev` and `crates/weapon/tests/rules.rs`.
