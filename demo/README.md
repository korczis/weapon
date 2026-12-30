# weapon — end-to-end demo

A reproducible, **author-owned, synthetic** demonstration of the `weapon` pattern
for a security audience: find what can be run on a developer's machine, compose
them with Rhai pipelines like an agent would, and watch the audit trail. The
detections in `detect/` are separate files that you load yourself.

It accompanies the working paper (`../PAPER.md`) and the talk outline
(`../TALK.md`).

## Safety / scope

- The lab is **generated and disposable**; `just demo` makes it anew and leaves it behind. Its recipes only `echo` simulated
  deploy/DB/SSH actions. The only "secret" is an **inert canary** string.
- There are **no real credentials, no real hosts, and no third-party data**, and
  nothing here targets any person or any system you do not own.
- `exec` mode stays **off**; the demo needs only `introspect` + `orchestrate`.

## Run it

```sh
just demo                      # generate lab + recon + compose + audit
just demo-test                 # assertions over the whole flow
# or directly, after cargo build -p weapon:
bash demo/e2e.sh
bash demo/tests/e2e.test.sh
```

`just` has to be on the PATH: the pipelines run recipes.

## What's here

| Path | Role |
| --- | --- |
| `gen-lab.sh` | make the synthetic lab under `target/weapon-lab` |
| `pipelines/recon.rhai` | read-only recon: count + audit the capability surface |
| `pipelines/pivot-map.rhai` | compose the simulated deploy/db/ssh pivots |
| `e2e.sh` | the four-phase end-to-end run (recon → summary → compose → audit) |
| `tests/e2e.test.sh` | fail-closed assertions over discovery, pipelines, audit |
| `detect/` | Sysmon / auditd / bpftrace / audit-pipeline detections (§7) |

## How it maps to the paper

- **Recon** (phase 1–2) → PAPER §8.2, ATT&CK T1083.
- **Compose** (phase 3) → PAPER §8.3, the agent-style pipeline, ATT&CK T1059.
- **Audit** (phase 4) → PAPER §7.2, audit-as-telemetry.
- **Detections** (`detect/`) → PAPER §7.2, the parent-process anomaly signal.
- **F2** → PAPER §6 and §8.4. It is fixed in this tree, so showing the bypass needs a
  build from before the fix. The demo here does not include it.

Delete the lab any time: `just demo-clean`.
