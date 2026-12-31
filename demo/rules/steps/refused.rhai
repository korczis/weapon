// The simulated intruder asks for a shell six times. Exec mode is off in the lab, so weapon refuses
// each time and starts nothing. The command would print nothing either.
for attempt in 0..6 {
  try { sh("true"); } catch { }
}
"asked"
