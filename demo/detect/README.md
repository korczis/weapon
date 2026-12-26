# Detections for the weapon pattern

Signature-independent detections for agent-driven, living-off-the-land use of a
developer workspace (see `../../PAPER.md` §7). These do not look for a malicious
binary — there isn't one. They look at **who invoked** trusted dev tooling and at
the tool's own audit trail.

Files:

- `weapon-lotl.bt` — a `bpftrace` probe (Linux) flagging `just`/`cargo`/workspace
  scripts whose parent is a network listener or MCP/stdio broker rather than a
  shell/terminal/IDE. This is the highest-value signal.
- `auditd.rules` — Linux `auditd` rules: watch execution of the dev tool-chain
  and reads of credential/canary paths.
- `sysmon-weapon.xml` — a Windows Sysmon config fragment for the same
  parent-process anomaly and for a loopback listener appearing on a dev host.
- `audit-alert.rhai` — a weapon Rhai pipeline that reads weapon's own JSONL audit
  log and flags `exec`, `rhai.sh`, and `discover` bursts (audit-as-telemetry).

All are starting points to adapt to a real environment, not turnkey production
rules. Test them against the demo (`just demo`) before trusting them.
