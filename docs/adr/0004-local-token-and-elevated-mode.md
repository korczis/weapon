---
schema: adr/v1
id: adr-0004
kind: adr
title: "The HTTP server always asks for a local token, and high danger waits for elevated mode"
status: accepted
date: 2026-12-29
tags:
  - security
  - http
  - capabilities
provenance:
  origin: authored
---

# ADR 0004: a local token always, and high danger refused by default

`PAPER.md` §6 listed two findings whose correction changes how weapon is used, so the owner
decided them. Both answers were given on 2026-12-29 in session
730cd223-8743-41b1-8f6d-3d73c69ada43, through the question dialog, and stand here verbatim.

## Question 1, finding F1

> Finding F1 in PAPER.md: weapon's HTTP server accepts calls that change something (/invoke,
> /rhai, /call, /scan, /library...) from any local process without a token. How should it be closed?

Answer: **"Token always (Recommended)"**. weapon serve makes a random token at start, prints it and
stores it in a file only you can read; the built-in editor gets it automatically. Cost: existing
curl scripts and clients must start sending a header.

## Question 2, finding F4

> Finding F4 in PAPER.md: every capability has a danger level, but nothing enforces it. Today native
> plugins are High and discovered recipes and scripts are Medium. How should High be handled?

Answer: **"Refuse High by default (Recommended)"**. A High capability runs only when the operator
turns on a new elevated mode in the configuration. Cost: people who use native plugins must add one
line.

## Consequences

- `crates/weapon/src/door.rs` answers 401 to every request other than GET and HEAD without
  `Authorization: Bearer <token>`; a foreign host or origin is refused before that with 403. On `/live` the frames `run` and `save` carry the field `local`.
  `crates/weapon/src/token.rs` makes the token and writes it with mode 0600 beside the audit log;
  `WEAPON_LOCAL_TOKEN` sets it instead. The start prints the path of that file and, on a terminal
  only, an address of the editor that holds the token after `#`, which a browser does not send to
  a server. A program that weapon starts does not get the tokens in its environment.
- `Registry::judge` refuses a `high` capability on every surface without `modes.elevated`.
- `WEAPON_ELEVATED` decides over the file for one start, in both directions. Until 2027-01-02 it could only open
  the mode, and a `0` was accepted without effect; the experiment
  [topic-command-line](../experiments/topic-command-line/README.md) found that. `WEAPON_EXEC` did the same.
- Limits: a read needs no token, a process of the same user can read the file, and until
  [ADR 0013](0013-danger-follows-the-text.md) recipes and scripts were all `medium`, whatever they did.
- The rule `project.refusals-are-logged-and-doors-closed` keeps both.
