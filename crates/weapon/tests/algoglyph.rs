//! weapon against the real algoglyph: its lab compiled to a no-imports WebAssembly module and
//! loaded as a `[[library]]` with the `input`/`run`/`output` convention, then asked in JSON. Pure
//! compute; nothing leaves the machine and the module reaches no file, network or clock.
//!
//! `scripts/neighbours.sh` builds the module from the pinned submodule and names it in
//! `WEAPON_ALGOGLYPH_LAB`; a missing one is an error, never a skip. The test is marked ignored so
//! a plain `cargo test` leaves it out.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::config::{Config, Groups, NewTools, RemoteMcp};
use weapon_core::engagement::Engagement;
use weapon_core::library::{hash, Library, LibraryEntry};
use weapon_core::operations::Desk;
use weapon_core::remote::{Caller, Hub};

mod common;
use common::{start, Neighbour};

/// The real algoglyph lab as a library with the input/run/output convention.
fn entry_of_the_lab() -> LibraryEntry {
    let path = PathBuf::from(
        std::env::var("WEAPON_ALGOGLYPH_LAB")
            .expect("WEAPON_ALGOGLYPH_LAB names algoglyph_lab.wasm; run scripts/neighbours.sh"),
    );
    let bytes = std::fs::read(&path).expect("the lab module is readable");
    toml::from_str(&format!(
        // The lab builds a large registry (every kernel and Rhai package), so it is given more
        // than the default instruction and memory bounds; it still reaches no file, net or clock.
        "name = 'algoglyph'\npath = '{}'\nsha256 = '{}'\n\
         input = 'ag_lab_input'\nrun = 'ag_lab_run'\noutput = 'ag_lab_output'\n\
         fuel = 200000000000\nmemory_mib = 512",
        path.display(),
        hash(&bytes),
    ))
    .unwrap()
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn algoglyph_lab_answers_through_the_input_run_output_convention() {
    let mut lab = Library::open(&entry_of_the_lab()).unwrap();
    // A real capability, invoked by id with its input, proves weapon drives the module end to end
    // through input/run/output. The answer is the envelope algoglyph returns: the output and the
    // capability's own invariant on it.
    let answer = lab
        .call(&json!({
            "op": "invoke",
            "id": "algoglyph.euclid-gcd",
            "input": { "a": 1071, "b": 462 }
        }))
        .unwrap();
    // gcd(1071, 462) = 21, and the capability runs its own check on the answer.
    assert_eq!(
        answer["output"]["gcd"],
        json!(21),
        "the output carries the gcd: {answer}"
    );
    assert_eq!(
        answer["check"],
        json!(true),
        "the capability's own check held: {answer}"
    );
}

fn grouping() -> Groups {
    toml::from_str(include_str!("../../../federation/algoglyph.toml")).unwrap()
}

/// The limits weapon states are algoglyph's own: it takes a graph of that size and refuses one
/// vertex or one edge more. When it takes more one day, this fails too, and the file follows.
#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn the_limits_of_the_grouping_are_the_ones_algoglyph_keeps() {
    let by = grouping();
    let mut lab = Library::open(&entry_of_the_lab()).unwrap();
    let mut takes = |vertices: usize, edges: usize| {
        let edges = vec![[0, 1]; edges];
        let input = json!({ "vertices": vertices, "edges": edges });
        let told = lab.call(&json!({ "op": "invoke", "id": by.capability, "input": input }));
        told.is_ok_and(|told| told["check"] == true)
    };
    assert!(takes(by.most_vertices, 1));
    assert!(
        !takes(by.most_vertices + 1, 1),
        "algoglyph takes more vertices"
    );
    assert!(takes(2, by.most_edges));
    assert!(!takes(2, by.most_edges + 1), "algoglyph takes more edges");
}

/// Every tool, argument and place that `federation/masscan.toml` names for records is in the real
/// masscan, and a page of ours is one it gives.
fn masscan_tells_records_as_configured(hub: &mut Hub, entry: &RemoteMcp, job: &str) {
    let scan = entry.scan.as_ref().unwrap();
    let at = scan.records.as_ref().unwrap();
    let tools = hub.tools("masscan").unwrap();
    let schema = |name: &str| {
        let tool = tools.iter().find(|t| t.name == name);
        tool.unwrap_or_else(|| panic!("masscan has no {name}"))
            .input_schema["properties"]
            .clone()
    };
    assert!(schema(&at.job_tool)[&at.job].is_object());
    let args = schema(&at.tool);
    assert!(args[&at.job].is_object() && args[&at.offset].is_object());
    assert!(at.page <= args[&at.limit]["maximum"].as_u64().unwrap());
    // The records of these tests are written by hand, so masscan's own contract judges their names.
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let answer = ureq::post(&entry.url).set("accept", "application/json, text/event-stream");
    let answer = answer.send_json(list).unwrap().into_string().unwrap();
    let answer = &answer[answer.find('{').unwrap()..=answer.rfind('}').unwrap()];
    let answer: Value = serde_json::from_str(answer).unwrap();
    let all = answer["result"]["tools"].as_array().unwrap();
    let results = all.iter().find(|t| t["name"] == at.tool.as_str()).unwrap();
    let record = &results["outputSchema"]["properties"]["records"]["items"]["properties"];
    for place in [
        &at.ip,
        &at.port,
        &at.proto,
        &at.status,
        &at.service,
        &at.banner,
    ] {
        assert!(
            record.pointer(place).is_some(),
            "masscan's records have no {place}"
        );
    }
    let words = record.pointer(&at.status).unwrap()["description"].to_string();
    let words: Vec<_> = words.split(|c: char| !c.is_alphanumeric()).collect();
    for word in at.open.iter().chain(&at.closed) {
        assert!(
            words.contains(&word.as_str()),
            "masscan has no status {word}"
        );
    }
    let told = hub
        .call("masscan", &at.job_tool, &json!({ &at.job: job }))
        .unwrap();
    assert_eq!(told.pointer(&at.state).unwrap(), at.done.as_str());
    assert!(told.pointer(&at.count).unwrap().as_u64().unwrap() > 1);
    assert!(told.pointer(&at.created).unwrap().as_u64().unwrap() > 0);
    let asked = json!({ &at.job: job, &at.offset: 0, &at.limit: 1 });
    let page = hub.call("masscan", &at.tool, &asked).unwrap();
    // More than one page: the next offset is the number of records told so far.
    assert_eq!(page.pointer(&at.next).unwrap(), 1);
    assert!(page.pointer(&at.total).unwrap().as_u64().unwrap() > 1);
}

/// Offline scans of the real masscan, whose records are written beside them as masscan keeps them:
/// nothing is transmitted, and everything after the scan is the real way.
fn scanned(server: &mut Neighbour, hub: &mut Hub, records: [Value; 2]) -> Vec<String> {
    let engagement: Engagement = toml::from_str(
        "reference = 'test'\ntargets = ['192.0.2.0/24']\nports = '22,80,443'\nrate = 100\n\
         seconds = 30\nexpires = '2999-01-01T00:00:00Z'",
    )
    .unwrap();
    let action = json!({ "targets": ["192.0.2.0/29"], "ports": "22,80,443", "rate": 100,
        "seconds": 20, "offline": true });
    let mut ids = Vec::new();
    for _ in &records {
        let action = serde_json::from_value(action.clone()).unwrap();
        let permit = engagement.permit(action, Utc::now()).unwrap();
        let job = hub.scan("masscan", permit).unwrap();
        let id = job["id"].as_str().unwrap().to_string();
        let end = Instant::now() + Duration::from_secs(60);
        let state = |hub: &mut Hub| {
            let asked = json!({ "job": id });
            hub.call("masscan", "masscan_jobs_get", &asked).unwrap()["state"].take()
        };
        while state(hub) != "succeeded" {
            assert!(Instant::now() < end, "the scan does not end");
            std::thread::sleep(Duration::from_millis(100));
        }
        ids.push(id);
    }
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    for (id, records) in ids.iter().zip(&records) {
        let lines = records.as_array().unwrap().iter();
        let lines: String = lines.map(|r| format!("{r}\n")).collect();
        let file = server.dir.join("jobs").join(id).join("records.ndjson");
        assert!(
            file.parent().unwrap().is_dir(),
            "masscan keeps its jobs elsewhere"
        );
        std::fs::write(file, lines).unwrap();
    }
    ids
}

fn masscan(state: Option<&Path>) -> (Neighbour, Hub, RemoteMcp) {
    let server = start("WEAPON_MASSCAND", "masscan", |c, port, dir| {
        c.args(["--mcp", "--allow", "192.0.2.0/24"]);
        c.arg(format!("--listen=127.0.0.1:{port}"))
            .arg("--state-dir")
            .arg(state.unwrap_or(dir));
    });
    let entry = RemoteMcp {
        name: "masscan".into(),
        url: server.url.clone(),
        allow: vec!["masscan_scan_start".into()],
        new_tools: NewTools::Run,
        scan: Some(toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap()),
        ..RemoteMcp::default()
    };
    let hub = server.hub(entry.clone());
    (server, hub, entry)
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn two_scans_of_masscan_are_compared_and_algoglyph_groups_the_hosts() {
    let open = |ip: &str, port: u16| {
        json!({ "ip": ip, "port": port, "proto": "tcp", "time": 1, "kind": "status",
            "status": "open", "reason": "syn-ack", "ttl": 64 })
    };
    let said = |ip: &str, port: u16, service: &str, banner: &str| {
        json!({ "ip": ip, "port": port, "proto": "tcp", "time": 1, "kind": "banner",
            "service": service, "banner": banner })
    };
    let before = json!([open("192.0.2.1", 22), open("192.0.2.2", 80)]);
    let after = json!([
        open("192.0.2.1", 22),
        said("192.0.2.1", 22, "X509", "cert A"),
        open("192.0.2.2", 22),
        said("192.0.2.2", 22, "X509", "cert A"),
        open("192.0.2.2", 443),
        said("192.0.2.2", 443, "X509", "cert B"),
        open("192.0.2.3", 443),
        said("192.0.2.3", 443, "X509", "cert B"),
        open("192.0.2.4", 80),
        open("192.0.2.5", 80),
        open("192.0.2.6", 22),
    ]);
    let (mut first, mut hub, _) = masscan(None);
    let ids = scanned(&mut first, &mut hub, [before, after]);
    let (server, mut hub, entry) = masscan(Some(&first.dir));
    masscan_tells_records_as_configured(&mut hub, &entry, &ids[1]);
    let cfg = Config {
        federation: vec![entry],
        libraries: vec![entry_of_the_lab()],
        groups: Some(grouping()),
        ..Config::default()
    };
    let desk = Desk {
        cfg: &cfg,
        audit: Audit::new(server.dir.join("compare.jsonl")),
        caller: "test",
        gone: Default::default(),
        until: None,
    };
    let asked = json!({ "remote": "masscan", "before": ids[0], "after": ids[1] });
    let told = desk.run("compare", asked).unwrap();
    assert_eq!(told["not_grouped"], Value::Null, "{told}");
    assert_eq!(told["opened"].as_array().unwrap().len(), 6, "{told}");
    assert_eq!(
        told["closed"],
        json!([{ "ip": "192.0.2.2", "port": 80, "proto": "tcp" }])
    );
    // masscan itself says that neither scan sent anything, and it tells no silent ports.
    assert_eq!(told["caveats"].as_array().unwrap().len(), 4, "{told}");
    let hosts = told["groups"].as_array().unwrap().iter();
    let hosts: Vec<_> = hosts.map(|g| g["hosts"].clone()).collect();
    assert_eq!(
        hosts,
        [
            json!(["192.0.2.1", "192.0.2.2", "192.0.2.3"]),
            json!(["192.0.2.4", "192.0.2.5"])
        ]
    );
}
