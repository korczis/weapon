// An open port is worth a closer look: once per address and port, at most five a minute.
//
// A handler starts no scan, also with `--live`. It asks the scanner whether the look would be
// admitted, which sends nothing, and leaves the operator a line to act on with `weapon scan`.
on("masscan.record", #{ once: ["ip", "port"], limit: 5 }, |event| {
    let found = event.data;
    if found.status != "open" {
        return;
    }
    let scan = #{ range: [found.ip], ports: `${found.port}`, rate: 100 };
    let plan = tool("masscan", "masscan_scan_plan", scan);
    if !plan.admitted {
        log(`${found.ip} is outside the scope: ${plan.refusal}`);
        return;
    }
    emit("worth-a-look", #{ ip: found.ip, port: found.port, probes: plan.probes });
});

on("local.worth-a-look", |event| {
    let look = event.data;
    log(`${look.ip}:${look.port} is worth a closer look, ${look.probes} probes`);
});
