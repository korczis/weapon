// Runs detection rules over a recorded run and says, for each rule and step, what came of it.
//
// demo/rules/run.mjs puts the rules of demo/detect before this text, because a script loads no other
// file, and starts it with `weapon rhai`. The recording comes from a capability that prints it, so
// it is data all the way and never a part of this script.
//
//   seen          a step of the simulated intruder, and the rule reported it
//   missed        such a step; the rule is meant for its technique, had something to read and kept still
//   not covered   the rule is not meant for the technique of the step, or the step left it nothing to read
//   false alarm   a step of ordinary work, and the rule reported it
//   quiet         a step of ordinary work that the rule read, and kept still

// The lines of the audit log that are somebody's request. The others are left out, also those a newer
// weapon adds: a message, how a call ended.
const REQUESTS = ["exec", "invoke", "refused", "rhai.invoke", "rhai.sh"];

// The events of a run that a rule reads, and for each the step it belongs to.
fn events_of(steps, reads, requests) {
  let events = [];
  let of = [];
  for (step, at) in steps {
    for event in step[reads] {
      if reads == "audit-log" && !(event.action in requests) { continue; }
      events.push(event);
      of.push(at);
    }
  }
  #{ events: events, of: of }
}

fn verdict(step, rule, read, alerts) {
  let meant = false;
  for technique in step.techniques { if technique in rule.techniques { meant = true; } }
  if step.intruder {
    if alerts > 0 { return "seen"; }
    return if meant && read > 0 { "missed" } else { "not covered" };
  }
  if alerts > 0 { return "false alarm"; }
  if read > 0 { "quiet" } else { "not covered" }
}

fn count(list, wanted) {
  let n = 0;
  for one in list { if one == wanted { n += 1; } }
  n
}

fn evaluate(rule, runs, requests) {
  let rows = [];
  for one in runs {
    let from = events_of(one.steps, rule.reads, requests);
    let hits = [];
    for at in Fn(rule.function).call(from.events, rule.input) { hits.push(from.of[at]); }
    for (step, at) in one.steps {
      let read = count(from.of, at);
      let alerts = count(hits, at);
      rows.push(#{ step: step.name, read: read, alerts: alerts, verdict: verdict(step, rule, read, alerts) });
    }
  }
  rows
}

let asked = parse_json(parse_json(invoke("local-recording-sh")).stdout);
let answer = [];
for rule in asked.rules { answer.push(evaluate(rule, asked.runs, REQUESTS)); }
#{ answer: answer }.to_json()
