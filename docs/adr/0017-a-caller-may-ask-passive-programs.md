---
schema: adr/v1
id: adr-0017
kind: adr
title: "A caller may ask the passive programs; nmap stays a scanner"
status: accepted
date: 2026-12-31
tags:
  - arsenal
  - safety
provenance:
  origin: authored
---

# ADR 0017: a caller may ask the passive programs

The arsenal was on the command line only. Issue #59 asked for HTTP, MCP and Rhai too. The owner
decided on 2026-12-31 in session 0b82106f-5cbc-4be8-b15b-fb4fdbdf703a, through the question dialog.
Question and answer stand verbatim, in Czech.

## The question

> Issue #59 žádá, aby se arzenál (whois, dig, subfinder, gau, dnstwist a nmap spuštěné na tomto
> stroji) dal volat i přes HTTP, MCP a Rhai; dnes ho jako celek umí jen příkaz `weapon arsenal`. nmap
> už jde přes server volat jako skener. Co z toho mám otevřít?

Answer: **"Jen pasivní (Recommended)"**. Its text was:

> Přes HTTP, MCP a Rhai půjde 5 pasivních programů, se stejným režimem, tokenem a auditem jako jinde.
> nmap zůstane jen jako skener. Cena: kdo má token, může se jménem tohoto stroje ptát veřejných
> registrů; je potřeba ADR a nová bezpečnostní revize.

In English: only the passive ones, with the mode, the token and the log that hold elsewhere. The price is
that whoever has the token can ask public registries in the name of this machine.

## Decision

- One operation, `lookup`, takes a program and a target. Its command, route, tool and call in a script are
  derived like those of every operation.
- It refuses an active program before anything starts. nmap runs through `scan`, inside the engagement.
- It starts no program itself. weapon is started again as `weapon arsenal run`, so the gate, the guard, the
  empty home and the lines in the log are the same, and the log names the caller.
- Its effect is `emit`, because third parties learn the target. An agent's client can therefore ask before the call.
- After 60 seconds or 1 MiB of events the program is stopped, which may take 5 seconds more. An answer that
  is not whole says so in `cut`.
- The program also ends when the one that asked is killed: the second weapon holds a pipe to the first, and
  has a time limit of its own.
- A target is a host name or an address. A URL is refused and not repeated, since it can hold a password
  and the target stands on a command line and in the log.
- `lookups` in the configuration says how many programs each process of weapon may run at once: 4 without the setting, and 0
  closes the operation. It is not off by default, because the owner chose to open it.

## Rejected

- **The command line only.** Nothing new is opened, but no agent and no pipeline can ask a registry.
- **Every program, nmap too.** It would be a second way to an active scan beside the scanner.
- **Off until a setting opens it.** A reader of the plan proposed it. The owner's answer names the mode, the
  token and the log as the conditions, so the setting closes the operation and is not needed to open it.

## Read by another

An independent reader tried to break it on 2026-12-31, before it landed, and found no way to an active
program, another option or another configuration. Two findings changed the code: a program that says
nothing outlived a killed server, and a password in a URL stood on the command line.

A second reader, on the same day, found no way to nmap, past the mode, the token or the log, and five things
that were changed. A configuration broken under a running server was quoted to the caller, a token with it. dig took
a target such as `ns` for a type of record. A program that died by a signal was called cut. A long
target filled the log. And the log did not say why a program was stopped. A program that starts a session of its
own still gets away, as with every run of the arsenal.

## Held by

`crates/weapon/tests/lookup.rs`, and `lookup.rs::no_more_programs_run_at_once_than_the_configuration_says`
in weapon-core.
