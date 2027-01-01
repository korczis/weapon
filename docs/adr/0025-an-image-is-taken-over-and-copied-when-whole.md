---
schema: adr/v1
id: adr-0025
kind: adr
title: "An image is taken over from one folder, and copied only when it was found whole"
status: accepted
date: 2027-01-01
tags:
  - cases
  - evidence
  - safety
provenance:
  origin: authored
---

# ADR 0025: images and recordings

Builds on ADR 0018, 0021 and 0023. Issue #93 asks that a case can hold images of disks and packet recordings, and that
a proven program does the work on them.

## The question

An image is larger than a request and larger than memory. The programs for it need a file with a name, which ADR 0021 gives to none.
What an image says of itself is what its maker typed: a stream of bytes that was wrapped by `ewfacquirestream` calls itself physical.
How does such a file get into a case and out of it, so that nobody takes a part for the whole, or a claim for a fact?

## Decision

- **Two operations more in the one table**: `take_over` and `working_copy`. Verification and the look at a recording are readers of `read_evidence`, named
  `image` and `recording`.
- **Five kinds of results**: an image of a whole medium, an export, a snapshot, a live collection, and a file handed over. A person says which. Each kind
  has facts that have to be told, and a sentence on what it cannot show. What nobody told is kept as untold.
- **One folder.** `intake` names it, and it is empty by default. A caller gives a plain name. The file is opened below the folder without following a link,
  and has to be the same after the copy as before. So no caller over HTTP, MCP or Rhai can make weapon read any file of the machine.
- **The bytes are hashed while they are copied**, and get their name only after the last one. The record of the acquisition is written after all its segments.
- **The program gets a copy, never the original.** The hash of the copy is compared first. The folder belongs to this one run and is removed after it.
- **The outcome comes from what the program printed.** `ewfverify` ends with the same code for a damaged image, one that was cut short and a file that
  is no image, and `ewfexport` ends with 0 for a damaged one.
- **Whole means that an image agrees with itself.** Only a hash that came another way says more, and it is asked for and told apart.
- **A working copy gets a name only when its hash is the one that was verified.** Until then it lies in a folder that goes with the run. weapon enters that
  it was made, and no handling stands for one that was not.

The model of this is `lean/Weapon/Images.lean`: an image is whole only when it was read, holds a hash, has it, and no sector failed, and nothing else is copied.

## Rejected

- **An imaging program of weapon's own.** Errors of media and formats are years of work that others did and had tested.
- **Any path as an argument.** It would be one line less to configure, and every caller with the local token could take any file of the account.
- **The kind from the header of the image.** It is right most of the time, and nobody would notice when it is not.
- **A link instead of a copy for the program.** It would save the space, and a program with an error could change the original.

## What it costs

- Room for the image twice and for its content, and the time to copy it.
- ADR 0021 said that a program gets no path. These do, to a copy. They run in a folder of their own, with the same limits on everything but time, and the
  same words apply to a program that is taken over by a file: it can do what your account can.
- Working copies outlive the case until somebody deletes them, because weapon does not know who still works on them.
- Only the format of EnCase is verified. A raw image has no hash in it, so there it is the reference or nothing.
- weapon starts no acquisition and opens no encrypted medium. Both are left to issue #93.

## Held by

Rule `project.a-case-says-what-it-rests-on`, `crates/weapon-cases/tests/images.rs` and `crates/weapon/tests/images.rs`. The last one runs the real programs
in `scripts/neighbours.sh`.
