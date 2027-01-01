---
schema: adr/v1
id: adr-0021
kind: adr
title: "A document is read by a program that gets no path"
status: accepted
date: 2026-12-31
tags:
  - cases
  - safety
provenance:
  origin: authored
---

# ADR 0021: a document is read by a program that gets no path

A case holds what a client handed over, and that is mostly PDF, Word, pictures of letters and web pages. weapon
could read a mail, a table and the audit exports. Everything else had to be read outside the case, so its
text had no origin there. The owner's order of 2026-12-31 asks for these readers.

Good programs for this exist: ExifTool, pdftotext, Tesseract and Pandoc. The document comes from
somebody else, though, and may be made to attack the program that reads it.

## Decision

- The programs are readers of the operation `read_evidence`, beside those of weapon's own. There is no new operation.
- One table, [`documents.toml`](../../crates/weapon-cases/documents.toml), holds the program, its arguments, the first bytes
  it may get and the limits of its answer. A caller chooses a reader and can add no argument.
- The bytes go in on stdin and the text comes out on stdout. The program never gets a path, and the folder
  it runs in is `/`.
- Where the table names first bytes, they are checked before the program starts; `metadata` and `html` take any. Tesseract needs this: what it does not know as a
  picture it takes for a list of files, and opens each. A document with the line `/etc/passwd` made it try.
- The program can write no content into a file and keeps no core. After 60 seconds or 16 MiB weapon ends it, with its
  process group. It
  gets `PATH`, the language and `TMPDIR` of weapon's environment and nothing else. Pandoc runs in
  its sandbox and with at most 512 MiB.
- The run in the case holds the whole command line, the version that the program told, its exit code and the
  outcome. The exit code is never the outcome.
- What a program made is a derived artifact. A page without text makes the answer partial, because the page
  may be a scan. A recognised text says that it can be wrong.
- `lookups` in the configuration bounds these programs too, and 0 closes them. The audit log names the program, the
  case and the artifact, and nothing of the text. `weapon providers` shows whether each program is installed and how it last ended.

## Rejected

- **Apache Tika.** One program for many formats, but a Java server with a large surface. The four are separate
  programs without a server, and each can be left out.
- **OCRmyPDF.** It writes a new PDF and starts several programs with files of their own. Whoever has a scanned PDF
  exports its pages as pictures first. This is a gap, and the answer for such a PDF names it.
- **A sandbox of the operating system.** macOS and Linux have none in common that needs no more rights. What the
  limits above leave open stands in the next part.

## What it costs

- A program that is taken over by a document can still read what your account can read, reach the network, and delete or
  empty your files, the cases among them. The limits bound its time and its answer and stop it from writing content
  into a file, and no more. A process that it moves out of its group can outlive it. Keep a copy of the originals and keep
  the four programs up to date.
- The programs have to be installed. Where one is missing, the outcome is `dependency_missing`.
- Two versions of a program can give two texts. Therefore the version stands in the run. The
  language data of Tesseract are not named there.

## Held by

`crates/weapon-cases/src/document.rs`, `crates/weapon-core/src/document.rs`, `crates/weapon-flow/src/document.rs` and
`crates/weapon/tests/documents.rs`. The last runs the real programs in `scripts/neighbours.sh`.
