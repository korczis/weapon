// detection: refused-calls
// reads: audit-log
// techniques: T1059
// blind: fewer refused requests than the threshold, or refused ones spread among many that are not
// blind: requests that weapon runs, and everything started without weapon
// blind: who asks, because every script started from a shell has the same caller in the log
// blind: a log that the watched account has changed, since it can write to it
//
// Reports a refused request when at least `at_least` of the last `among` requests of its caller were
// refused, this one included. Both are inputs. It counts requests and reads no clock, so the same
// requests over a week look like those of one minute.
fn refused_calls(events, input) {
  let reported = [];
  let recent = #{};
  for (event, at) in events {
    let caller = event.caller.to_string();
    let last = recent[caller];
    if last == () { last = []; }
    last.push(event.action == "refused");
    if last.len > input.among { last.shift(); }
    recent[caller] = last;
    let refused = 0;
    for one in last { if one { refused += 1; } }
    if event.action == "refused" && refused >= input.at_least { reported.push(at); }
  }
  reported
}
