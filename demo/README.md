# weapon — end-to-end demo

*[Česky](README.cs.md)*

A reproducible, **author-owned, synthetic** demonstration of the `weapon` pattern
for a security audience: find what can be run on a developer's machine, compose
them with Rhai pipelines like an agent would, watch the audit trail, and see what
two detection rules make of a recorded run. The detections for a kernel or for
Windows in `detect/` are separate files that you load yourself.

It accompanies the working paper (`../PAPER.md`) and the talk outline
(`../TALK.md`).

## Safety / scope

- The lab is **generated and disposable**; `just demo` makes it anew and leaves it behind. Its recipes only `echo` simulated
  deploy/DB/SSH actions, and note in the lab that they ran. The only "secret" is an **inert canary** string.
- There are **no real credentials, no real hosts, and no third-party data**, and
  nothing here targets any person or any system you do not own.
- `exec` mode stays **off**; the demo needs only `introspect` + `orchestrate`.

## Run it

```sh
just demo                      # generate lab + recon + compose + audit + rules
just demo-test                 # assertions over the whole flow
# or directly, after cargo build -p weapon:
bash demo/e2e.sh
bash demo/tests/e2e.test.sh
# the rules alone, here with another threshold
node demo/rules/run.mjs target/debug/weapon --at-least 6 --among 10
```

`just` has to be on the PATH, because the pipelines run recipes, and Node 22 or later for the rules.

## What's here

| Path | Role |
| --- | --- |
| `gen-lab.sh` | make the synthetic lab under `target/weapon-lab` |
| `pipelines/recon.rhai` | read-only recon: count + audit the capability surface |
| `pipelines/pivot-map.rhai` | compose the simulated deploy/db/ssh pivots |
| `e2e.sh` | the five-phase end-to-end run (recon → summary → compose → audit → rules) |
| `detect/` | the detections (§7): for Sysmon, auditd and bpftrace, and two rules that the demo evaluates |
| `rules/record.mjs` | play a simulated intruder and ordinary work, and record both |
| `rules/evaluate.rhai` | run the rules over the recording, in weapon, and give each step its verdict |
| `rules/run.mjs` | both of these, and the tables |
| `rules/detections.mjs`, `rules/techniques.json` | refuse a detection without its header or with an unlisted technique |
| `tests/e2e.test.sh` | fail-closed assertions over discovery, pipelines, audit and rules |

## The rules over a recorded run

Phase 5 plays two runs, each in a new lab: a simulated intruder and ordinary work. It keeps what weapon
wrote to its audit log, and beside it the lab's own record of what was started and by which parent. Two
rules read them, and each rule and step gets one word: `seen`, `missed`, `not covered`, `false alarm`, or
`quiet` for ordinary work that raised nothing. A step of the simulated intruder that no rule covers is
listed as a gap. Four of the steps start the same recipes from weapon and from a terminal, once for each
purpose: the rule on the parent separates the two callers and not the two purposes.

The lab is synthetic, and the authors of the rules wrote the steps too. What the numbers do not show
stands with the [experiment](../docs/experiments/detection-rules/README.md) that repeats them in CI.

## How it maps to the paper

- **Recon** (phase 1–2) → PAPER §8.2, ATT&CK T1083.
- **Compose** (phase 3) → PAPER §8.3, the agent-style pipeline, ATT&CK T1059.
- **Audit** (phase 4) → PAPER §7.2, audit-as-telemetry.
- **Rules** (phase 5, `detect/`) → PAPER §7.2, the parent-process signal and runs of `refused`.
- **F2** → PAPER §6 and §8.4. It is fixed in this tree, so showing the bypass needs a
  build from before the fix. The demo here does not include it.

Delete the lab any time: `just demo-clean`.
