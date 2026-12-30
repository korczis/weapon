# Detections for the weapon pattern

Signature-independent detections for agent-driven, living-off-the-land use of a
developer workspace (see `../../PAPER.md` §7). These do not look for a malicious
binary — there isn't one. They look at **who invoked** trusted dev tooling and at
the tool's own audit trail.

Files:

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
  surface as a baseline. It does not read the audit log yet; alerting on `exec` and
  `rhai.sh` lines there is the next step (`discover` writes no line).

All are starting points to adapt to a real environment, not turnkey production
rules. Test them against the demo (`just demo`) before trusting them.
