---
schema: adr/v1
id: adr-0023
kind: adr
title: "An export is verified without weapon, against a reference that came another way"
status: accepted
date: 2026-12-31
tags:
  - cases
  - evidence
  - identity
provenance:
  origin: authored
---

# ADR 0023: linked evidence

Builds on ADR 0004, 0008, 0017 and 0018. The owner ordered on 2026-12-31 that one authorised operation leave a stored
artifact, tied to a verified identity and a case, with its handover recorded, and an export that an independent
recipient can verify. It comes before the federation of more sources and before any acquisition (issue #91).

## The question

A case had a chain of hashes, and whoever can write its folder can write another chain. The names in it were typed. What a
program answered was printed and had to be handed over by hand. What has to be added so that somebody who trusts neither
weapon nor its operator can judge the result, without a second registry and a second store?

## Decision

- **Four operations more in the one table**: `gather`, `handle`, `witness` and `export_case`. Command, route, tool, function and form
  come from there, as for every other one.
- **`gather` asks through `call` and `lookup`.** It opens no door that these keep shut. The whole answer becomes an artifact, with
  the run, the input and the contract in force. The run is `partial`, because weapon cannot know what a program left out. A failure is a run too.
- **Whoever shows a token of their own is named.** `[[principal]]` gives an id, a kind and the variable that holds the token. The id
  stands beside the typed name in the log and in the journal, and replaces neither. A token gives no right that the local one lacks.
- **A right has an end.** `until` is asked again before each thing that runs, because a session outlives the moment in which
  its token was shown. An agent's right ends with that of its person.
- **An agent is no second person.** It names the person it acts for, and the two together are one pair of eyes.
- **The journal gets a second form**, in which a line may carry who entered it. Lines of the first form stay as they are and are read.
- **A witness signs four things**: the case, how many lines it has, the hash of the last, and the time on its own clock. It
  signs with a key that weapon does not have and learns nothing of the content. Its program must not lie in the tree that weapon examines.
- **A recipient's receipt has the same form**, so one check serves both.
- **The audit log is signed in the same form** (issue #102). Its name is the hash of the first line of its chain, so a log that
  was moved away and its successor are two logs. One that a signature contradicts is `broken`, also with a whole chain, and nobody is asked
  to sign it again. Whoever rewrites it from the first line has made another log, which shows only as one without a confirmation.
- **Three results are told apart**: the export was written, a witness confirmed it, and a look at the folder found it whole. One
  that fails does not undo another.
- **`weapon-verify` takes no code from the crates that write an export.** A mistake of the writer must not hide itself in the reader.
  Without a reference from outside it says that it cannot tell. What was left out is named with a reason, and then it cannot tell either.
- **SSH signatures.** `ssh-keygen` is on the machine of nearly every recipient, so the folder can be verified without a program of ours.

## What this does not give

- A token or a key says who holds it. Whoever steals one speaks for its owner.
- A witness knows how far a case stood, not whether it is true, and nothing from before its first signature.
- A witness under the control of the operator proves nothing against that operator. weapon cannot see who controls it.
- The clock of a witness is its own. It is no time stamp of a qualified service, and whether a court takes it is for a lawyer.
- `invoke` keeps its answer in no case yet. It has effects, and what a lost answer means there belongs to the
  controlled measures (issue #94).
- What a person writes into a form at a handover is a claim. Only the signed receipt shows that the recipient held the export.

## Rejected

- **A time stamp service as the only way.** It would send a hash of each case to a third party and need the network. A witness may be one.
- **A key of weapon that signs the export.** Whoever controls weapon controls that key, so it says nothing the chain does not say.
- **Accounts with rights.** One machine, one operator and a few tokens need names. Rights per person would be a second gate beside the modes.
- **Verification by the crate that keeps cases.** It would be shorter, and the same mistake would stand on both sides.

## Held by

Rule `project.a-case-says-what-it-rests-on`, `crates/weapon/tests/evidence.rs`, `crates/weapon/tests/who.rs`,
`crates/weapon-verify/tests/verify.rs` and the models in `lean/Weapon/Evidence.lean`.
