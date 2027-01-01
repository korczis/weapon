# Flows: scanners in a line

*[Česky](flows.cs.md)*

A flow hands the hosts one scanner finds to the next one, in a wide range before the first is through with it. masscan
looks for open ports in a wide range, and nmap looks closer at each host that has one.

```toml
[[federation]]
name = "look-closer"
url = "local:flow"
allow = ["flow_scan_start", "flow_jobs_cancel"]
steps = [{ scanner = "masscan", ports = "22,80,443" }, { scanner = "nmap" }]

# Below come the lines of federation/flow.toml as [federation.scan].
```

`scanner` is the name of another `[[federation]]` entry, whose own `allow` has to name its tools that start
and cancel. `ports` are those the step looks at, among the ones that are asked for; left out, it looks at
all of them. The table is [`federation/flow.toml`](../federation/flow.toml).

A flow is a scanner, so it takes the same commands, and the same operations over HTTP, MCP and Rhai:

```sh
weapon scan look-closer '{"targets":["192.0.2.0/24"],"ports":"1-1000","rate":100,"seconds":600}' --plan
weapon scan look-closer '{"targets":["192.0.2.0/24"],"ports":"1-1000","rate":100,"seconds":600}'
weapon events look-closer JOB --follow
weapon records look-closer JOB
weapon stop look-closer JOB
```

The answer to `--plan`, or to `"plan": true`, names the `steps`: for each its `scanner`, its `ports`, the `rate`
that a job of it gets at most and the `share` that it gets at least. Its `note` says what holds for all of them.

## What it may do

- **A person permits, a finding narrows.** What a scanner answers is untrusted. Only an IPv4 address
  crosses a step, and only one that lies in the targets that were asked for and in no exclusion.
- **Every job is judged.** For each one the engagement is read anew and a permit is spent. When the file
  is not the one the flow began with, nothing more is started and what runs is stopped.
- **The steps share the rate.** The jobs that run at the same time never have more than the rate of the flow
  together. The rate of a job is decided when it starts: it is what the open jobs leave free, without an even
  share for each other step that has work and no open job, and never less than a share. So a step without work
  lends its share, and a step that is alone has the whole rate. When less than a share is free, the step
  waits. A job counts until its end was read, also one that is slow to stop or was lost sight of.
- **Each step has one job at a time**, and a job takes a slice: at least 60 seconds of work at its rate, and what would
  leave less than that is taken whole. So no job keeps the rate for long, and a host that was found gets its
  turn between two slices of the range. A range that needs less than two slices is one job, and the next step
  begins after it. One host is never divided, however many ports it has. The last step takes all that waits once
  the steps before it are through. A scanner gets at most 256 ranges at once. masscan waits some
  ten seconds at the end of each job for late answers, so a flow with many slices takes longer than one scan of
  the range. An [example](experiments/topic-scan-flows/README.md) does the sum.
- **One flow runs at a time** in an engagement. A scan that somebody starts beside a flow is not counted in its
  rate. A step that uses a program of the [arsenal](arsenal.md) waits until another run of one is over.
- **`seconds` is the time of the whole flow.** A step after the first takes at most 256 hosts at once, and no more than its
  rate can probe in the time that is left. A flow whose later step could not look at even one host in that
  time with its share of the rate is refused at the plan. When the time gets too short for one more host, what runs goes on to its end,
  and the flow says how many hosts were left over. The plan counts each step for itself: with little time a
  flow can still end before its last step had its turn.
- **What a step was not asked for is told.** A record of another address, of an excluded host or of a port
  outside the step's own may mean that its scanner sent there. Such records are counted as `outside`, the
  first one of each step is written into the audit log as `flow.outside`, and none crosses a step or stands among the
  records of the flow. An address or a port that cannot be read counts as one of them. The
  flow has failed. An address that nobody permitted ends the flow at once. After a record of a
  permitted address or of another port it goes on, also with new jobs, and has failed at its end.

[`Flow.lean`](../lean/Weapon/Flow.lean) proves the first point for every history of findings, and also that
no host is taken twice and that none is forgotten once nothing waits. For every history of starts and ends it proves that
the open jobs together never have more than the rate and that none starts with a rate of 0, and that the
slices of the first step hold every address that was asked for once and no excluded one.

## What it tells

The records of a flow are those of its last step, and from every step the ports without an answer. Beside them its events have four types of their own;
`scan` is the job of a step's scanner.

| Type | When | Its fields |
| --- | --- | --- |
| `batch` | before a job is started | `place`, `scanner`, `key`, `targets` |
| `began` | when the scanner named the job | `place`, `scanner`, `key`, `scan` |
| `ended` | when a job is over | `place`, `scanner`, `key`, `scan`, `state`, `why` |
| `step` | when a number is new | `place`, `scanner`, `scan`, `state`, `found`, `hosts`, `waiting`, `done`, `failed`, `not_scanned`, `unanswered`, `outside`, `why` |

`place` counts the steps from 1. The numbers of a `step` are whole counts, never differences: of hosts, but for
`unanswered`, which counts ports, and `outside`, which counts records.
`hosts` is null for the first step, which has the targets instead; its `waiting` and `not_scanned` count the addresses
that no job was given yet. `not_scanned` is 0 while the flow goes
on. `why` is null while nothing went wrong in that step. `state` is
`waiting` before the first job, `running` while one is open, and then the scanner's own word for how the last one
ended; it is `failed` when a job could not be started, and `unknown` when the
scanner no longer tells what became of it. [`tests/flow-events.json`](../tests/flow-events.json) holds all
events of a flow with a failed step, of one that was stopped and of one that succeeded.

A flow has succeeded only when its first step ended well and every host it found is in a job that ended
well. Otherwise, and when a scanner told of what it was not asked for, it has failed, and says how many hosts
are in a job that did not end well and how many were given to no job. When a part of the range was given to no
job, it says of how many addresses.

A port without an answer does not make its host a found one. Each step counts such ports as `unanswered`
and passes them on as records with the status `filtered`. The count is null when the scanner does not tell
of such ports, which does not mean that there were none. The flow tells the sum, and null as soon as one
of its steps has null. A record that says only that a host is up crosses no step.

## When something ends early

- **A stop**, the end of the time and a changed engagement end every open job and start no other. A
  scanner that does not answer does not hold up the word to the others. One that ignores it is told again.
- **A first step that did not end well** ends the flow: what was not found is not known.
- **A scanner that cannot be asked** for 10 seconds ends the flow. The job may go on, and the flow says so.
- **A flow whose process was killed** ends its open jobs itself: its guard, a second process, hears that the
  first is gone, tells every scanner at once, and writes the end down. It tries for as long as a job of the
  flow could run. When both were killed, the flow is `lost` and `weapon stop` ends its jobs. A flow whose
  guard is gone stops.
- **A start that got no answer** may still begin a job, unless no connection was made for it. The flow ends with `left` above 0, which
  stands in the entry `flow.end` of the audit log, and its guard goes on
  looking for the job by its label and ends it. Until then, or until half a minute after the time of the
  flow, no other flow begins, and `weapon stop` cannot shorten that: it only ends a job that has begun.

While a job of an earlier flow may still run, the next one in the same engagement is refused, whichever
configuration asks, and so it is while nmap runs in that engagement. `weapon stop` ends a job that runs. If its
scanner cannot be asked at all, the refusal ends half a minute after the time of that flow. If the
scanner says that the job runs, the refusal stays until the scanner says otherwise. Nothing is resumed or
repeated by itself.

## Limits

- Another scan with a program of the arsenal that begins at the same moment as a step can take its turn. The
  flow then ends, and nothing runs that was not permitted.
- A scanner whose start takes no label, or whose list does not show it, cannot be a step: a job whose start
  got no answer could not be found.
- masscan finds open ports, not machines. A host that has none of the asked ports open is not found.
- Two programs of the [arsenal](arsenal.md) cannot be steps of one flow, since one of them runs at a time.
- A flow has no `offline` rehearsal, since nmap has none. `--plan` starts nothing.

Why it is built this way: [ADR 0009](adr/0009-a-flow-is-a-scanner.md).
