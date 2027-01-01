# Detections for the weapon pattern

*[Česky](README.cs.md)*

Signature-independent detections for agent-driven, living-off-the-land use of a
developer workspace (see `../../PAPER.md` §7). These do not look for a malicious
binary — there isn't one. They look at **who invoked** trusted dev tooling and at
the tool's own audit trail.

Two of them are rules in Rhai that the [demo](../README.md) evaluates over a recorded run:

- `parent-name.rhai` — reports a start whose parent has one of the names in `weapon-lotl.bt`.
- `refused-calls.rhai` — reports a refused request when several of the last requests of its caller
  were refused. The threshold is an input.

The others need a kernel or Windows, or read no recording, and the demo lists them as not evaluated:

- `weapon-lotl.bt` — a `bpftrace` probe (Linux) that prints every exec called by a
  process named `weapon`, `node`, `python3` or `sh`. It does not look at what is
  started, so expect false alarms: in
  [our measurement](../../docs/experiments/parent-process/README.md) these names
  matched all 5 starts through weapon and also 5 of the 10 others. The measurement compared the names; the
  probe itself has not been run, and on Linux it may miss what weapon's servers start.
- `auditd.rules` — Linux `auditd` rules: watch execution of the dev tool-chain
  and reads of credential/canary paths.
- `sysmon-weapon.xml` — a Windows Sysmon config fragment for the same
  parent rule and for network connections of `weapon.exe`. It does not see a port
  being opened. weapon itself needs a Unix system today, so this is a pattern for a similar broker.
- `audit-alert.rhai` — a weapon Rhai pipeline that logs the size of the capability
  surface as a baseline. It does not read the audit log; `refused-calls.rhai` does. No rule
  here reports `exec` and `rhai.sh` lines yet, and `discover` writes no line.

Every file here but this one begins with a header in its comments, and
`demo/tests/rules.test.mjs` refuses one without it:

```text
detection: refused-calls            the name of the file
reads: audit-log                    audit-log, capabilities, file-reads, network or process-starts
techniques: T1059                   from ../rules/techniques.json, or none
blind: what it cannot see           one line for each thing
```

A technique in a header says what the rule is meant for. It does not say that the rule finds it: the
demo shows a step of T1059 that both rules for it leave unreported.

All are starting points to adapt to a real environment, not turnkey production
rules.
