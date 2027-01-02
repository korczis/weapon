---
schema: adr/v1
id: adr-0028
kind: adr
title: "A measure on a device is sent once, by another person than the one who authorized it"
status: accepted
date: 2027-01-02
tags:
  - cases
  - safety
  - measures
provenance:
  origin: authored
---

# ADR 0028: a measure is sent once, and by a second person

Builds on ADR 0018, 0023 and 0026. Issue #94 asks that a case can cut a managed device off from the network, connect it again and end one
process on it, always after an authorization and with a check of what came of it.

The owner was asked on 2027-01-01 at about 23:00 CET: "Úkol #94 má umět odpojit spravované zařízení od sítě, zase ho připojit a ukončit
na něm jeden proces, vždy až po schválení a s následným ověřením. Který správcovský systém má weapon podpořit jako první? Testovat
se bude jen proti simulaci." The answer was "Microsoft Defender (Recommended)", with the limit that stood in that option: a process is
ended only through a script that the administrator uploads beforehand, and weapon runs only that one.

## The question

A request to a management system can arrive although its answer does not. Sent again, it may hit a device that somebody connected again in between, or a
process that is another one by now. And a program that may do this for a script or a model is a remote shell with a polite name.

## Decision

- **Three measures, and no command.** `isolate`, `release` and `end_process` are all there is. No text of a caller reaches the system as a command.
- **All that is sent stands in the action of the case**: the system, the id and the name of the device, what stays connected, the process, whether
  evidence was collected before, and what the measure may destroy. Nobody can change an action after it was authorized; a correction is another one.
- **Two persons.** One authorizes, another one starts. Both show a token of their own, and an agent is neither of them.
- **A permission ends.** It holds 24 hours, and no longer than the `due` of the action or than its person stands in the configuration.
- **A person authorizes, starts and closes it**, by hand on the command line or over HTTP and with a token of their own. A Rhai script, a flow, a reaction
  and an MCP client are refused, whoever's token they hold. They may propose and review an action. That is judged while the journal of the case is
  held, so nothing that is busy lets one through. A program outside weapon that holds a person's token counts as that person, so the token must stay with them.
- **The device is compared first.** It has to carry the id and the name of the action, and the system must not be working on another measure for it.
- **The order is written before anything is sent.** It holds a mark that goes along in the comment. An order whose answer got lost is `not_known`, and the same
  measure is not sent again, under another action or in another case either, until the system says that it failed or does not list it. A person can end that too, for the system may never say it: they close the action and cite a
  place that shows how the device stands. Then a new action has to be authorized. `absent` is said only ten minutes later, when the whole list of the system lacks the mark.
- **One at a time.** From the comparison to the sending, no second measure of the same folder of cases is sent, and every order has a mark of its own. A
  computer that slept for 30 seconds or more between the order and the sending sends nothing.
- **Accepted is not done.** Only the word of the system makes an order `confirmed`, and its whole answer is kept as an artifact. That the action was
  performed is then stated by a person who cites it, or another place that shows it.
- **A process is its number, the time of its start and the hash of its program.** `scripts/defender/weapon-end-process.ps1` compares all three on the
  device and ends nothing else. What it does not say in its own words is `not_known`.
- **The configuration opens each measure by itself.** `allow` is empty by default. The secret comes from a variable, goes to the addresses that Microsoft
  names and to no other, and no program that weapon starts gets it.

`lean/Weapon/Measures.lean` is the model: of all orders of an action at most the newest may have done anything, if `failed` and `absent` mean that nothing happened.

## Rejected

- **Trying again after a lost answer.** Defender documents no key that would make a second request harmless.
- **Any script of the library.** It would be the remote shell that the order of the owner excludes.
- **A release that comes by itself after a time.** Nobody would have decided it on the day it happens.
- **The state of isolation read from the device.** The interface has no field for it, so weapon tells what the system says of the measure and no more.

## What it costs

- It was tested against a simulated system that answers as Microsoft documents, and never against a real one. The first use belongs on a device set aside for it.
- The one script was run in PowerShell 7 on Linux. Devices run it in Windows PowerShell.
- weapon cannot see whether the script in the library is the one of this repository. Whoever may write there decides what runs.
- While any case of the folder cannot be read, no measure is sent, because that one may hold the same. A second folder of cases knows nothing of the first.
- A case cannot be deleted while nobody knows what came of one of its orders, and an action that was sent cannot be replaced.
- An address on 127.0.0.1 counts as simulated, and there `absent` is said after one second. A relay to a real system does not belong there.
- A computer that falls asleep in the instant of sending, and wakes after more than ten minutes, can still send what was meanwhile said to be absent.
- A measure needs two persons with tokens. Someone who is alone at night has to use the console of the system itself.
- The system keeps a mark with the id of the case in its comment, where its administrators read it.

## Held by

Rule `project.a-case-says-what-it-rests-on`, `crates/weapon-cases/tests/measures.rs` and `crates/weapon/tests/measures.rs`.
