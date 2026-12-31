// detection: parent-name
// reads: process-starts
// techniques: T1059
// blind: a start typed at a terminal, whoever types it
// blind: a caller that has another name than the listed ones
// blind: the purpose of the call, so work done through a listed program raises an alarm too
//
// The rule of weapon-lotl.bt, for a recorded run: a start whose parent has one of the listed names.
// The names are an input. The demo reads them from the probe, so the two cannot differ.
//
// A rule gets the events in their order and its input, and answers with the places of the events it
// reports. It does not see which step an event belongs to, nor who was meant to do it.
fn parent_name(events, input) {
  let reported = [];
  for (event, at) in events {
    if event.parent in input.names { reported.push(at); }
  }
  reported
}
