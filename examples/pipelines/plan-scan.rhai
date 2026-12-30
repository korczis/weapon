// Ask a scanner what a scan of your whole engagement would do. Nothing is started or sent.
let remote = "masscan"; // the scanner's name in your configuration
let agreed = operate("engagement", #{});
if agreed.state != "valid" {
    print(`no engagement to scan in: ${agreed.why}`);
    return "not planned";
}
let action = #{
    targets: agreed.targets,
    exclude: agreed.exclude,
    ports: agreed.ports,
    rate: agreed.rate,
    seconds: agreed.seconds,
};
try {
    let plan = operate("scan", #{ remote: remote, plan: true, action: action });
    print(`would scan ${plan.ranges}`);
    print(`ports ${plan.ports} at ${plan.rate} packets a second`);
    return "planned";
} catch (why) {
    print(`the plan was refused: ${why}`);
    return "refused";
}
