---
schema: knowledge/v1
id: what-a-masscan-record-means
kind: knowledge
class: lesson
title: "What a masscan record and job mean, where their names mislead"
description: "Before reading or comparing masscan's jobs and records in weapon, or writing test records by hand."
status: verified
epistemics: observed
date: 2026-12-29
tags:
  - masscan
  - federation
  - findings
about: "crates/weapon-core/src/findings.rs"
route: project
provenance:
  origin: authored
---

# What a masscan record and job mean

Read in the source of the pinned masscan (`17361ba`) on 2026-12-29. No live scan was made for it.

- **An `ssh` banner is everything the server sent**, the key exchange with its random part included
  (`ssh_parse` in `src/proto-ssh.c`). Two connections to one host give two texts. The host key is in
  there, but not as a field.
- **An `X509` banner is the certificate**, which stays the same.
- **An ARP answer has the status `up`**, port 0 and the protocol `arp`. It is neither open nor closed.
- **A resumed job is a new job** with the ranges and ports of the whole scan, and it ends as
  `succeeded`. The plan's `fingerprint` and the job's `operation` (`scan.resume`) tell it apart.
- **A shard without a seed is not repeatable.** masscan draws a new seed at each start, so the same
  shard covers other addresses, with the same fingerprint. Nothing in the job says so.
- **A fingerprint can differ for equal scans**: with `includefile`, `excludefile` or `hello-file` it
  holds the path of the job's own folder.
- **A job with another `output-format` than `ndjson` has no records**, although it succeeded.
- **Every result is sent twice**, as `structuredContent` and as text, so a page takes more than double
  its records against weapon's limit of 16 MiB for a reply.

# Evidence

`rust/masscand/src/engine.rs` (`jobs.results`, `resumed`, `filled`), `rust/masscand/src/mcp.rs`,
`src/main.c` (the seed), `src/proto-ssh.c` and the tool contract
`external/masscan/docs/generated/mcp-tools.json`, all in the submodule.
