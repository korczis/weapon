// audit-alert.rhai — audit-as-telemetry (PAPER.md §7.2, signal 2).
//
// detection: audit-alert
// reads: capabilities
// techniques: none
// blind: the audit log, which it does not read; refused-calls.rhai does
// blind: everything but the number of capabilities, so one added for one removed is not seen
//
// A weapon Rhai pipeline is itself a capability, so the defender can use the
// same engine to watch the tool. This logs an alert line summarizing the
// capability surface. The rule that reads the audit log is refused-calls.rhai, which the demo
// evaluates over a recorded run.
let n = count();
log("audit-alert: capability surface = " + n + " — baseline this value; alert on exec / rhai.sh");
"audit-alert armed over " + n + " capabilities"
