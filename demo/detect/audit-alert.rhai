// audit-alert.rhai — audit-as-telemetry (PAPER.md §7.2, signal 2).
//
// A weapon Rhai pipeline is itself a capability, so the defender can use the
// same engine to watch the tool. This logs an alert line summarizing the
// capability surface; extend it to parse the JSONL audit log and flag `exec`,
// `rhai.sh`, or `discover` bursts. Demonstrates that the tool's exhaust (the
// audit log) is the defender's telemetry.
let n = count();
log("audit-alert: capability surface = " + n + " — baseline this value; alert on exec / rhai.sh / discover bursts");
"audit-alert armed over " + n + " capabilities"
