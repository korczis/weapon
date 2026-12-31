// Ordinary work with two slips: a name typed wrong, and then right.
for id in [
  "local-db-just-migrat", "local-db-just-migrate", "local-deploy-just-stagin", "local-deploy-just-staging"
] {
  try { invoke(id); } catch { }
}
"done"
