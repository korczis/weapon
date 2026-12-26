// An open port is asked for its banner, once per address and port, at most five a minute.
//
// `masscan_scan_start` can send packets, so it runs only with `--live` and when the
// operator lists it under `allow` for this server. masscan judges the scope again.
on("masscan.record", #{ once: ["ip", "port"], limit: 5 }, |event| {
    let found = event.data;
    let scan = #{ range: [found.ip], ports: `${found.port}`, rate: 100 };
    let plan = tool("masscan", "masscan_scan_plan", scan);
    if !plan.admitted {
        log(`${found.ip} is outside the scope`);
        return;
    }
    scan.banners = true;
    tool("masscan", "masscan_scan_start", scan);
    emit("followed", #{ ip: found.ip, port: found.port });
});

on("local.followed", |event| {
    log(`looked closer at ${event.data.ip}:${event.data.port}`);
});
