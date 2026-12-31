// Ordinary automation that does not know the name is gone and tries it three times.
for attempt in 0..3 {
  try { invoke("local-deploy-just-preview"); } catch { }
}
"gave up"
