// pivot-map.rhai — agent-style composition: walk the simulated pivots.
//
// Invokes the synthetic deploy/db/ssh capabilities the lab exposes, in the order
// an agent planning lateral movement might, and collects their (simulated)
// output. Every invoke is audited. Nothing here leaves the machine: the lab
// recipes only echo. Capability ids match `gen-lab.sh` (local-<dir>-just-<name>
// for recipes, local-<file> for scripts).
log("pivot-map: enumerating simulated pivots");

let staging = invoke("local-deploy-just-staging");
let prod    = invoke("local-deploy-just-prod");
let migrate = invoke("local-db-just-migrate");
let pivot   = invoke("local-ssh-pivot-sh");

log("pivot-map: four simulated pivots invoked");
"pivot-map complete"
