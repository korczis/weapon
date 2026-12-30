// What changed between the last two scans that ended? Reads only.
let remote = "masscan"; // the scanner's name in your configuration
let ended = [];
try {
    ended = operate("jobs", #{ remote: remote }).jobs.filter(|job| !job.open);
} catch (why) {
    print(`no scanner to ask: ${why}`);
}
if ended.len() < 2 {
    print("two scans that ended are needed; run them one after the other");
    return "nothing to compare";
}
ended.sort(|a, b| b.created - a.created);
let after = ended[0].id;
let before = ended[1].id;
let change = operate("compare", #{ remote: remote, before: before, after: after });

print(`${before} compared with ${after}`);
for port in change.opened { print(`opened ${port.ip} ${port.port}/${port.proto}`); }
for port in change.closed { print(`closed ${port.ip} ${port.port}/${port.proto}`); }
for port in change.unanswered { print(`no answer in the other scan: ${port.ip} ${port.port}/${port.proto}, open in ${port.open_in}`); }
for group in change.groups { print(`answered alike: ${group.hosts}`); }
if change.not_grouped != () { print(`not grouped: ${change.not_grouped}`); }
for caveat in change.caveats { print(`mind: ${caveat.says}`); }
change.to_json()
