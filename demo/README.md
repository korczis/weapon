# weapon — end-to-end demo

A reproducible, **author-owned, synthetic** demonstration of the `weapon` pattern
for a security audience: discover a developer workspace's capabilities, compose
them with Rhai pipelines like an agent would, watch the audit trail, and run the
signature-independent detections against it.

It accompanies the working paper (`../PAPER.md`) and the talk outline
(`../TALK.md`).

## Safety / scope

- The lab is **generated and disposable**. Its recipes only `echo` simulated
  deploy/DB/SSH actions. The only "secret" is an **inert canary** string.
- There are **no real credentials, no real hosts, and no third-party data**, and
  nothing here targets any person or any system you do not own.
- `exec` mode stays **off**; the demo needs only `introspect` + `orchestrate`.

## Run it

```sh
cargo build -p weapon          # once
just demo                      # generate lab + recon + compose + audit
just demo-test                 # assertions over the whole flow
# or directly:
bash demo/e2e.sh
bash demo/tests/e2e.test.sh
```

## What's here

| Path | Role |
| --- | --- |
| `gen-lab.sh` | materialize the synthetic workspace under `target/weapon-lab` |
| `pipelines/recon.rhai` | read-only recon: count + audit the capability surface |
| `pipelines/pivot-map.rhai` | compose the simulated deploy/db/ssh pivots |
| `e2e.sh` | the four-phase end-to-end run (recon → summary → compose → audit) |
| `tests/e2e.test.sh` | fail-closed assertions over discovery, pipelines, audit |
| `detect/` | Sysmon / auditd / bpftrace / audit-pipeline detections (§7) |

## How it maps to the paper

- **Recon** (phase 1–2) → PAPER §8.2, ATT&CK T1083/T1057.
- **Compose** (phase 3) → PAPER §8.3, the agent-style pipeline.
- **Audit** (phase 4) → PAPER §7.2, audit-as-telemetry.
- **Detections** (`detect/`) → PAPER §7.2, the parent-process anomaly signal.
- **F2 bypass / live fix** → PAPER §6 and §8.4–8.5 (shown on stage with the
  disclosure PR).

Delete the lab any time: `rm -rf target/weapon-lab`.
