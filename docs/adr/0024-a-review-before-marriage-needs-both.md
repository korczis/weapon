---
schema: adr/v1
id: adr-0024
kind: adr
title: "A review before marriage needs both people, and a service names the registers it asks"
status: accepted
date: 2027-01-01
tags:
  - cases
  - services
  - privacy
provenance:
  origin: authored
---

# ADR 0024: the review before marriage

Builds on ADR 0018. The owner ordered on 2027-01-01 that the app, the services and the site get a review before marriage, with its
dependencies on all the registers it asks, and that the page says what is looked through.

## The owner's answer

The site promised that no private person is reviewed for somebody else, a partner included. The owner was asked with
AskUserQuestion on 2027-01-01, 11:33 CET, session fcb23993-6694-4c4e-9589-c5968cde73c2.

- Question: "Web dnes slibuje: „Neprověřujeme pro vás jinou soukromou osobu, a to ani partnera.“ Předmanželský průzkum tenhle
  slib mění. Jak má služba zacházet s prověřovaným partnerem?"
- Answer: "Ví o tom a souhlasí (Recommended)".

In English: the partner knows and agrees. Both sign the mandate and each hands over their own extracts. The price is that somebody who does not want to
tell the partner is no client. The promise stays and is only more exact.

## Decision

- **A service can list its registers.** `[[register]]` in a file of `crates/weapon-cases/packs` names the register, its address,
  who gets an answer, what it shows, what it leaves out and which answers it follows from.
- **A case counts the people asked.** A register with `least = 2` is done when it was asked about two different ones. One that is not
  optional and was not asked keeps the case open. A silence is an answer about the source and never an empty one.
- **Convictions are kept nowhere.** Article 10 of the General Data Protection Regulation leaves them to few. The register of `access = "shown"`
  is listed, and `source` refuses its answer in a case of this service. The two show the extract to each other.
- **One list for all.** The console, the report, the tables of `docs/cases.md` and the page of the service read the same file.
- **weapon asks none of the registers.** A person does and writes down the answer.

## What this does not give

- weapon cannot tell whether a signature on the mandate is real or given under pressure. The two separate talks are the work of people.
- The refusal goes by the name of the register. Whoever puts an extract with convictions in as a plain file is not stopped.
- Terms, fees and addresses of the registers were read on 2027-01-01. Nothing notices by itself when one changes.

## Rejected

- **A review of a partner who does not know.** It breaks the promise, and the public registers say little without the person
  (`docs/experiments/service-premarital-review`).
- **weapon asks the registers by program.** Most answer only the person, and some forbid automated questions.
- **A list written on the page.** It would differ from the program after the first change.

## Held by

Rule `project.a-case-says-what-it-rests-on`, `crates/weapon-cases/tests/cases.rs`, the constructed case
`crates/weapon-cases/scenarios/before-marriage.toml`, `tests/desk-suite.mjs` and `tests/site-suite.mjs`.
