// Follow the newest scan of a scanner to its end. Reads only: it starts and stops nothing.
let remote = "masscan"; // the scanner's name in your configuration
let jobs = [];
try {
    jobs = operate("jobs", #{ remote: remote }).jobs;
} catch (why) {
    print(`no scanner to follow: ${why}`);
}
if jobs.is_empty() {
    print("no job to follow; start a scan and run this again");
    return 0;
}
let job = jobs[0].id;
let after = 0;
let found = 0;
loop {
    let page = operate("events", #{ remote: remote, job: job, after: after });
    for event in page.events {
        let data = event.data;
        if event.name == `${remote}.record` {
            found += 1;
            print(`${data.ip} ${data.port}/${data.proto} ${data.status}`);
        } else if event.name == `${remote}.missed` {
            print(`${data.count} events came before this and are gone; ask for the records`);
        }
    }
    after = page.cursor;
    if page.finished { break; }
}
for told in operate("jobs", #{ remote: remote }).jobs {
    if told.id == job { print(`${job}: ${told.state}, ${found} records heard`); }
}
found
