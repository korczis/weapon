---
schema: adr/v1
id: adr-0009
kind: adr
title: "A flow is a scanner made of scanners, and a finding only narrows what a person started"
status: accepted
date: 2026-12-30
tags:
  - flows
  - federation
  - safety
  - owner-decision
provenance:
  origin: authored
---

# ADR 0009: flows

Builds on ADR 0002, 0003 and 0004.

## The question

The owner asked on 2026-12-30 for flows that stream: masscan only discovers machines, and nmap starts for
the machines it discovered while masscan still runs. The design was to be found in a quorum.

## Who answered

Five answers were given to one brief, each before its author had read another. Two of the authors voted on
the result, both yes, with changes that are taken in below.

| Voice | What it brought |
| --- | --- |
| A planner that read the code | A flow stands behind the interface of a scanner, so no operation is new |
| An adversary that read the code | Ten ways to fail; a flow could start what nobody may stop; a changed engagement |
| The session that owns the gate | No timer; at most once after a crash; the ports of all steps are judged |
| The session that owns the live view | A killed flow must not leave a scanner sending unseen; events carry whole counts |
| Codex, another model | It declined to design the automatic start; it judged authority: a finding gives none |

They agreed, where they dealt with it, on a table and no script, on one address as the only thing that
crosses a step, on records and not events as the truth, and on writing a batch down before it starts. They
disagreed on whether the steps may overlap at first. They may, since that is what was asked for, and the
rate is divided for it.

## What the owner answered

On 2026-12-30, between 19:22 and 19:30 UTC, through the question dialog (session
`d8d597a7-4f21-4830-ab7e-17154ee00b59`). The first question said "3 hlasy z 3" (3 votes of 3), which was
wrong. It was accepted, then asked again with the right numbers, and the second answer is the one that counts:

> Oprava k předchozí otázce: u quora k flows jsem uvedl „3 hlasy z 3“, to nebyla pravda. Správně: vzniklo 5
> nezávislých posudků a o výsledku hlasovali 2 jejich autoři, oba pro, s úpravami, které jsou zapracované.
> Codex (jiný model) odmítl navrhnout automatické spouštění skenu a posoudil jen oprávnění: nález žádné
> nedává. To návrh dodržuje. Samotný návrh jsem popsal správně. Platí vaše přijetí ADR 0009 i s tímhle?

"Platí, přijmout (Recommended)".

The same dialog asked about the jobs that stay on the disk:

> Každý sken nmapu a každý flow zůstává na disku jako složka s adresami a nálezy a nic ho nemaže. Má weapon
> staré skončené úlohy mazat sám?

"Jen podle nastavení (Recommended)": without a setting nothing is deleted. Who wants it names a number of
days; weapon then deletes older jobs that have ended and writes that into the audit log.

## Decision

1. **A flow is a scanner.** `local:flow` answers plan, start, jobs, events, records and cancel. Its steps
   are a list of scanners in the configuration, two or more, in a line. There are no conditions, loops,
   joins, scripts, ports from findings, and no flow in a flow.
2. **A person permits, a finding narrows.** What crosses a step is an IPv4 address with an open port. It
   has to lie in the targets that were asked for and in no exclusion, and the port has to be one the step
   was asked for. Anything else is counted and told, and the flow has failed;
   an address outside the permit ends it at once. For every batch the engagement is
   read anew and a permit is spent. When the file differs from the one at the start, nothing more starts.
   A handler of `weapon react` may not start a flow.
3. **No timer.** An idle step takes the hosts that wait, up to 256 and no more than its rate can probe in
   the time that is left. A host is taken once. A time that gets too short stops nothing that runs, and one
   that is too short from the start is refused at the plan.
4. **The rate is divided.** Each step gets an even share, rounded down, and has one job at a time. A rate
   below the number of steps is refused. One flow runs at a time in an engagement.
   Changed on 2027-01-01, see [below](#changed-on-2027-01-01-a-step-without-work-lends-its-share).
5. **Records are the truth, events the wake-up.** A lost event delays a host and loses none. The records
   are read to the number that the finished job tells.
6. **At most once.** A batch is written down before it starts, and nothing is repeated by itself. While a
   job of an earlier flow may still run, the next flow in that engagement is refused. A start without an
   answer counts as such a job until half a minute after the time of its flow. A second process, the guard, ends what is
   open when the one that keeps the flow is killed or leaves a job behind. No flow goes on without a guard.
7. **A stop comes first.** It is looked at before every start; then every open job is cancelled and its end
   waited for. A flow with a step that may not be cancelled, or whose jobs carry no label to find them by,
   is refused at the plan.
8. **The end counts every host.** It is a success only when the first step ended well and every host it
   found is in a job that ended well. Ports without an answer are counted in every step that can tell them.

[`Flow.lean`](../../lean/Weapon/Flow.lean) proves for every history of findings: a batch stays in the targets
and the engagement and out of the exclusions, no host is taken twice, none is forgotten once nothing waits,
and the shares add up to at most the rate. Since the change below it proves the last point of the rates of
the open jobs, after every history of starts and ends.

## Changed on 2027-01-01: a step without work lends its share

Point 4 gave each step an even share from the beginning to the end. The paper on flows did the sum: where one
step does nearly all of the work, the share of the other lay idle and the flow took nearly twice as long as two
scans in succession ([issue 114](https://github.com/korczis/weaponized/issues/114)). What holds now:

- **The rate is decided at each start**, since the rate of a running job cannot change. With the rate *R* and
  the share *s*, which is *R* divided by the number of steps and rounded down, a job gets *R* without the rates of
  all open jobs and without *s* for each other step that has work and no open job, and at least *s*. When less
  than *s* is free, it waits. A job is open until its end was read, so one that was lost sight of still counts.
- **A job takes a slice**, at least a minute of work at its rate and less than two. Otherwise the first step would hold the
  whole rate until its range is done, and the early first result, the reason for a flow, would be gone.
  The later steps take slices too while another step may still need the rate: a job of 256 hosts at a share
  would leave the rest of the rate idle long after the first step is done.
- **The plan** tells for each step the most and the least that a job of it gets, and is judged with *R*.

What it costs: masscan waits some ten seconds at the end of each job, so every slice wastes that much. The next
step no longer begins while the first job runs, but after its first slice, and a range of less than two minutes is
one job. Longer slices, or some that grow with the time a flow has taken, would waste less and make the
first result later. Nobody has measured that yet.

## What it does not do yet

- A scan that is started beside a flow is not counted in its rate. The flow's own tool
  `flow_scan_plan` says so, and `weapon scan --plan` does not show it. A ledger over all
  scanners of an engagement is the next step.
- A flow whose process was killed is not resumed.
- masscan finds open ports, not machines: a host with none of the asked ports open is not discovered.
- Two programs of the arsenal cannot be steps of one flow, since one of them runs at a time.
