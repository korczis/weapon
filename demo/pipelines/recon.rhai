// recon.rhai — agent-style reconnaissance over the synthetic lab.
//
// Read-only intent: count the capability surface and record it to the audit
// log. This is what an agent would run first on a freshly-reached host to learn
// "what can I do here". Runs against the generated lab only.
let n = count();
log("recon: discovered " + n + " capabilities on this host");
"recon complete: " + n + " capabilities"
