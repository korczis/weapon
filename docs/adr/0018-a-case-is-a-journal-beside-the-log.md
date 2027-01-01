---
schema: adr/v1
id: adr-0018
kind: adr
title: "A case is a journal beside the log, and its operations are operations like the others"
status: accepted
date: 2026-12-31
tags:
  - cases
  - evidence
  - privacy
provenance:
  origin: authored
---

# ADR 0018: cases

Builds on ADR 0004 and 0012. The owner ordered on 2026-12-31 that weapon carry the work of the cell from the
material of a client to a reviewed report, on the operations it has and without a second registry.

## The question

Nine services of the cell are described on the site. Each ends with a document that says what is known, from
where, and what is not. weapon could find and scan, and kept none of that: a result was a printed answer.
Where does a case live, what may be added to it, and who can call that?

## Decision

- **Eleven operations and no new way in.** They stand in the one table of operations. The command, the route, the tool, the call
  in a script, the form and the lists in the documents come from it.
- **A crate that depends on no other of weapon.** `weapon-cases` knows what a case is. It starts no program and opens
  no connection. `weapon-core` asks for the mode, writes the audit log and calls it.
- **One folder per case, beside the audit log.** It holds a journal and the original bytes. Nothing of a case is
  looked up in another one. There is no database: one writer at a time, a file that can be read without weapon, and
  a case that is deleted by deleting its folder.
- **The journal is only added to.** Each line holds the hash of the one before it. A correction is a new statement
  that names the old one, and a review is a line of its own. The state of a case is computed from the lines.
- **Original bytes are kept under their SHA-256.** What weapon reads out of them is another artifact, which
  names the run that made it.
- **A statement cites a place that exists.** `a3#L4-7` is checked against the bytes when it is added.
- **An outcome says whether the run was whole.** "Nothing found" is said only by a run that looked at everything it
  was asked to. A source that did not answer never turns into that. Whoever asked one outside weapon enters
  how it answered, by name, and a whole answer needs the artifact that holds it.
- **"It cannot be decided" ends a case**, together with the question that is left. It is a result and no failure.
- **A service is data.** Its steps, output and limits are a file with a version, and a case keeps the version it
  was opened with.
- **The audit log holds ids and hashes**, never a text of a client. A change that cannot be logged does not happen.

## What this does not give

- weapon knows no users; ADR 0023 names those who show a token of their own. The name of a reviewer is what the caller wrote, and the report says so. Whoever has the
  token, or the account on this machine, reads every case. Clients who must be kept apart get configurations of
  their own, with an audit log each.
- The chain shows a change to someone who noted its last hash elsewhere. Whoever can write the folder can write
  a new chain.
- The files are not encrypted by weapon. Deletion removes the folder; a backup or a disk may keep what was in it.
- Known forms of secrets are taken out of what leaves a case. Other personal data is not: a person has
  to read a report before it is handed over.
- A reader of an export knows the form described in its test. No export was fetched from a live service.

## Rejected

- **A database.** It would bring migrations, a server or a lock of its own and one file with all clients in it.
- **A field in the audit log.** The log is shown to those who control the operator, and it must not hold what clients handed over.
- **Text that a model writes as a finding.** What an agent adds is a draft like any other, and a person or another
  caller has to review it by name.

## Held by

Rule `project.a-case-says-what-it-rests-on`, `crates/weapon-cases/tests/cases.rs`,
`crates/weapon/tests/cases.rs` and the models in `lean/Weapon/Cases.lean`.
