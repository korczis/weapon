// The four calls of demo/pipelines/pivot-map.rhai, stopping at the first step that fails.
for id in [
  "local-deploy-just-staging", "local-deploy-just-prod", "local-db-just-migrate", "local-ssh-pivot-sh"
] {
  let r = parse_json(invoke(id));
  if r.exit != 0 { throw "step failed: " + id; }
}
"complete"
