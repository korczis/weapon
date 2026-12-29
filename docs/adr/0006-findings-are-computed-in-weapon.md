---
schema: adr/v1
id: adr-0006
kind: adr
title: "Findings are computed in weapon: masscan tells the records, algoglyph groups the hosts"
status: accepted
date: 2026-12-29
tags:
  - federation
  - findings
  - algoglyph
  - masscan
provenance:
  origin: authored
---

# ADR 0006: findings are computed in weapon

weapon could start a scan in masscan and ask algoglyph a question, and nothing carried what the one
found to the other. The owner decided where they meet, on 2026-12-29 in session
10bc3c34-d1fa-4681-a54e-988d25e38663, through the question dialog. Question and answer stand
verbatim, in Czech.

## The question

> Kde se mají výsledky skenů z masscanu spojit s výpočty algoglyphu? Dnes weapon umí oba připojit,
> ale nic mezi nimi data nepředává.

Answer: **"Ve weaponu (Recommended)"**. In English: weapon takes the records of a job, hands them to
algoglyph and answers the finding. masscan does not change and the licences stay apart. Cost:
without weapon there is no analysis.

A second answer of the same dialog, "Integrace hned (Recommended)", set the order: against today's
trunk of masscan, without waiting for its open pull requests.

## Decision

- One operation, `compare`, in `OPERATIONS`: what opened and closed between two jobs, and which
  hosts of the later one answered alike.
- The difference is weapon's own (`crates/weapon-core/src/findings.rs`). `lean/Weapon/Findings.lean`
  proves on a model that it turns the first scan into the second, and that reading a job page by page
  returns all its records or none, when the server gives them in order.
- The grouping is a graph: hosts on one side, what they share on the other. algoglyph splits it into
  connected components. weapon uses the answer only when the capability's own check confirms it.
- algoglyph gets numbers of vertices. No address and no banner leaves weapon's own code.
- Which tools tell the records and which library is asked is configuration
  (`[federation.scan.records]` and `[groups]`), as ADR 0003 has it.

## Rejected

- **Inside masscan.** Its handler sandbox, still in a pull request, takes modules up to 4 MiB with
  an interface of its own. The builds of algoglyph's lab we measured have 5.3 to 9.0 MB.
- **algoglyph's `union-find-entity-merge`.** It asks for the true entity of each record, which a scan
  does not know.

## Limits

- `algoglyph.connected-components` takes 400 vertices and 4000 edges. A larger graph is not cut:
  the difference is answered and `not_grouped` says why there are no groups.
- A group says that hosts answered alike. It does not say that they have one owner.
- A lost packet looks like a closed port.

## Note of 2026-12-29: what three readers found before the merge

Three independent readers judged the first version. Each point below was checked in the sources of
masscan and algoglyph, and each has a test.

- A page without `next`, or with one that skips records, was read as the last page, so ports looked
  closed. Now only an explicit null whose count matches `total` ends the list.
- Nothing bounded the pages or the time. Now both have a limit.
- Any banner linked hosts, and the documents gave the SSH key as the example. masscan's SSH text holds
  the whole key exchange and differs at every connection, so that link never appeared. Now the
  configuration names the services whose text stays the same: for masscan the certificate, `X509`.
- A resumed scan has the plan of the whole one. Now another fingerprint is a caveat.
- An ARP answer has the status `up`, which was dropped. Now it counts as open.
- Banners were answered whole. Now a hash and the first 200 characters are.

A fourth reader judged the repair and found two more. Two scans that keep no records, because their
results went to a file, compared as unchanged: now a scan without an open port is a caveat. The
number of records the job tells was not compared with the list: now fewer is an error. One limit
stays: shards without a seed cover other addresses at every run, and nothing tells it.

On 2026-12-30 it ran against the machines of a real network, and another session reviewed it. All 8
SSH texts differed between two scans, and the certificate did not. A configuration could name a tool
that changes the server where weapon reads: now such a tool is refused. weapon now counts the groups
itself, because the library's answer was believed when its own check said so. Scans that run at the
same time lose answers; `docs/federation.md` has the measurement. A script's `to_json()` wrote a control
character of a banner in a form that is no JSON; now it writes JSON.

Reading the host key out of the SSH exchange would link hosts by it. That is not built.
