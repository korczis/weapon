//! weapon against the real programs: masscan's server and waveglass's, each started here on a
//! free port with a folder of its own. Nothing is transmitted: masscan runs its jobs with
//! `offline`, and the radio is waveglass's simulated one.
//!
//! `scripts/neighbours.sh` finds or builds the programs, names them in the environment and runs
//! this. The tests are marked ignored so that a plain `cargo test` says it left them out.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::config::{Config, RemoteMcp, ScanTools};
use weapon_core::engagement::{Action, Engagement};
use weapon_core::jobs;
use weapon_core::library::{hash, Library, LibraryEntry};

use weapon_core::reactor::{Event, Limits, Reactor};
use weapon_core::remote::{Caller, Effect, Hub};
use weapon_core::rhai_room::{with_room, Room};

mod common;
use common::{cutting, serving, start, Cut, Neighbour, Served, ANY};

/// How weapon asks masscan: the table a user copies.
fn tools() -> ScanTools {
    toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap()
}

fn masscan() -> (Neighbour, Hub) {
    let server = start("WEAPON_MASSCAND", "masscan", |c, port, dir| {
        c.args(["--mcp", "--allow", "192.0.2.0/24"]);
        c.arg(format!("--listen=127.0.0.1:{port}"))
            .arg("--state-dir")
            .arg(dir);
    });
    let hub = server.hub(RemoteMcp {
        name: "masscan".into(),
        allow: vec!["masscan_scan_start".into()],
        scan: Some(tools()),
        ..RemoteMcp::default()
    });
    (server, hub)
}

/// Wider than what masscan itself allows here, so that each judge can be seen to refuse.
fn engagement() -> Engagement {
    toml::from_str(
        "reference = 'test'\ntargets = ['192.0.2.0/24', '198.51.100.0/24']\n\
         exclude = ['192.0.2.4/30']\nports = '80,443,U:53'\nrate = 100\nseconds = 30\n\
         expires = '2999-01-01T00:00:00Z'",
    )
    .unwrap()
}

fn action(targets: &str) -> Action {
    Action {
        targets: vec![targets.into()],
        exclude: vec![],
        ports: "443,80,U:53".into(),
        rate: 100,
        seconds: 20,
        offline: true,
    }
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn every_tool_of_masscan_that_reaches_the_network_is_closed() {
    let (server, mut hub) = masscan();
    let tools = hub.tools("masscan").unwrap();
    let emit: Vec<_> = tools.iter().filter(|t| t.effect == Effect::Emit).collect();
    assert!(emit.len() >= 5, "{emit:?}");
    for tool in emit {
        let why = hub
            .call("masscan", &tool.name, &json!({ "range": ["192.0.2.1"] }))
            .unwrap_err();
        assert!(
            why.contains("may reach the network"),
            "{}: {why}",
            tool.name
        );
    }
    let log = server.audit();
    // Beside the refusals stands only that the server was asked for its tools.
    let asked = |line: &&str| line.contains("\"remote.tools\"");
    let closed: Vec<_> = log.lines().filter(|line| !asked(line)).collect();
    let refused = closed.iter().all(|line| line.contains("\"refused\""));
    assert!(!closed.is_empty() && refused, "{log}");
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn masscan_runs_a_permitted_scan_to_its_end() {
    let (server, mut hub) = masscan();
    let permit = engagement()
        .permit(action("192.0.2.0/28"), Utc::now())
        .unwrap();
    let job = hub.scan("masscan", permit).unwrap();
    assert_eq!(
        job["plan"]["ranges"],
        json!(["192.0.2.0/30", "192.0.2.8/29"])
    );
    assert_eq!(job["plan"]["transmits"], false);
    let id = job["id"].as_str().unwrap().to_string();
    let mut events = Vec::new();
    let table = tools().events.unwrap();
    let mut read = |cursor| jobs::page(&mut hub, "masscan", &table, &id, cursor);
    jobs::follow(&mut read, &mut |e| events.push(e)).unwrap();
    assert!(!events.is_empty());
    let end = hub
        .call("masscan", "masscan_jobs_get", &json!({ "job": id }))
        .unwrap();
    assert_eq!(end["state"], "succeeded", "{end}");
    assert_eq!(end["progress"]["sent"], 36, "12 addresses, 3 ports: {end}");
    assert_eq!(server.audit().matches("\"remote.emit\"").count(), 1);
    assert!(server.audit().contains("remote.emit.started"));
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn a_scan_whose_answer_is_lost_is_found_and_never_started_twice() {
    for cut in [Cut::After, Cut::Before] {
        let (mut server, mut direct) = masscan();
        let own = server.url.clone();
        // The name of the start tool stands in the call that is lost, and in no other request.
        let (url, lost) = cutting(&own, "\"name\":\"masscan_scan_start\"", cut);
        server.url = url;
        let mut hub = server.hub(RemoteMcp {
            name: "masscan".into(),
            allow: vec!["masscan_scan_start".into()],
            scan: Some(tools()),
            ..RemoteMcp::default()
        });
        let asked = action("192.0.2.0/28");
        let permit = engagement().permit(asked, Utc::now()).unwrap();
        let key = permit.key().to_string();
        let out = hub.scan("masscan", permit);
        assert_eq!(lost.load(Ordering::SeqCst), 1, "a start is sent once");
        let list = direct.call("masscan", "masscan_jobs_list", &json!({}));
        let jobs = list.unwrap()["jobs"].as_array().unwrap().clone();
        assert_eq!(server.audit().matches("\"remote.emit\"").count(), 1);
        if cut == Cut::Before {
            let why = out.unwrap_err();
            assert!(
                why.contains("no such job yet") && why.contains(&key),
                "{why}"
            );
            assert!(jobs.is_empty(), "{jobs:?}");
            continue;
        }
        let job = out.unwrap();
        assert_eq!((jobs.len(), &jobs[0]["id"]), (1, &job["id"]));
        assert_eq!(
            (&job["label"], &job["plan"]["transmits"]),
            (&json!(key), &json!(false))
        );
        assert!(server.audit().contains("remote.emit.found"));
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let asked = json!({ "job": job["id"] });
            let now = direct.call("masscan", "masscan_jobs_get", &asked).unwrap();
            if now["state"] == "succeeded" {
                break;
            }
            assert!(Instant::now() < end, "{now}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn a_watch_follows_a_scan_that_starts_later_and_not_the_one_before() {
    let (_server, mut hub) = masscan();
    let scan = |hub: &mut Hub| {
        let asked = action("192.0.2.0/28");
        let permit = engagement().permit(asked, Utc::now()).unwrap();
        let job = hub.scan("masscan", permit).unwrap();
        job["id"].as_str().unwrap().to_string()
    };
    let table = tools().events.unwrap();
    let before = scan(&mut hub);
    let mut read = |cursor| jobs::page(&mut hub, "masscan", &table, &before, cursor);
    jobs::follow(&mut read, &mut |_| ()).unwrap();

    let cfg = Config {
        federation: vec![RemoteMcp {
            name: "masscan".into(),
            scan: Some(tools()),
            ..RemoteMcp::default()
        }],
        ..Config::default()
    };
    let mut watch = jobs::Watch::new(&cfg, "masscan").unwrap();
    assert!(watch.step(&mut hub).unwrap().events.is_empty());
    let later = scan(&mut hub);
    let end = Instant::now() + Duration::from_secs(60);
    let mut events = Vec::new();
    while !events
        .iter()
        .any(|e: &Event| e.data["state"] == "succeeded")
    {
        assert!(Instant::now() < end, "{events:?}");
        let step = watch.step(&mut hub).unwrap();
        events.extend(step.events);
        std::thread::sleep(step.pause.min(Duration::from_millis(100)));
    }
    assert!(events.iter().all(|e| e.data["job"] == *later), "{events:?}");
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn both_weapon_and_masscan_refuse_what_is_outside() {
    let (server, mut hub) = masscan();
    let outside = engagement()
        .permit(action("203.0.113.0/28"), Utc::now())
        .unwrap_err();
    assert!(outside.contains("outside"), "{outside}");
    // The engagement covers this network; the operator of masscan does not allow it. Only the
    // plan is asked for: masscan judges its own scope for a scan that would transmit.
    let mut wide = action("198.51.100.0/28");
    wide.offline = false;
    let permit = engagement().permit(wide, Utc::now()).unwrap();
    let why = hub.plan("masscan", &permit).unwrap_err();
    assert!(why.contains("would refuse"), "{why}");
    let jobs = hub
        .call("masscan", "masscan_jobs_list", &json!({}))
        .unwrap();
    assert_eq!(jobs["jobs"].as_array().map(Vec::len), Some(0), "{jobs}");
    assert!(!server.audit().contains("remote.emit"));
}

fn waveglass() -> (Neighbour, Hub) {
    let server = start("WEAPON_WAVEGLASS", "waveglass", |c, port, dir| {
        let radios = json!([{ "id": "sim", "name": "Bench", "driver": "sim", "enabled": true,
            "start": { "freq": 98_000_000, "listen": 98_800_000 } }]);
        let radios = json!({ "schema": "waveglass-radios/1", "revision": 1, "radios": radios });
        std::fs::write(dir.join("radios.json"), radios.to_string()).unwrap();
        c.args(["serve", "--port", port, "--state"]).arg(dir);
    });
    let contract: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::env::var("WEAPON_WAVEGLASS_CONTRACT").expect("run scripts/neighbours.sh"),
        )
        .unwrap(),
    )
    .unwrap();
    // A server that says nothing about its tools is told apart by the operator.
    let writes = ["tune", "receiver_apply", "listen"];
    let effects = contract["tools"].as_array().unwrap().iter().map(|t| {
        let name = t["name"].as_str().unwrap().to_string();
        let effect = if writes.contains(&&*name) {
            Effect::Change
        } else {
            Effect::Read
        };
        (name, effect)
    });
    let hub = server.hub(RemoteMcp {
        name: "waveglass".into(),
        effects: effects.collect(),
        allow: vec!["tune".into()],
        ..RemoteMcp::default()
    });
    (server, hub)
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn waveglass_answers_what_its_radio_hears() {
    let (server, mut hub) = waveglass();
    let end = Instant::now() + Duration::from_secs(60);
    let heard = loop {
        let heard = hub.call("waveglass", "emissions", &json!({ "seconds": 3 }));
        match &heard {
            Ok(h) if h["emissions"].as_array().is_some_and(|e| !e.is_empty()) => {
                break heard.unwrap()
            }
            other => assert!(Instant::now() < end, "{other:?}"),
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let mhz = &heard["emissions"][0];
    assert!(mhz.is_object(), "{heard}");
    hub.call("waveglass", "tune", &json!({ "freq_mhz": 99.0 }))
        .unwrap();
    let why = hub
        .call("waveglass", "listen", &json!({ "listen_mhz": 99.0 }))
        .unwrap_err();
    assert!(why.contains("not in `allow`"), "{why}");
    assert!(server.audit().contains("emissions") && server.audit().contains("tune"));
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn a_neighbour_that_dies_is_an_error_and_the_other_goes_on() {
    let (mut dead, mut gone) = masscan();
    let (_radio, mut alive) = waveglass();
    dead.child.kill().unwrap();
    dead.child.wait().unwrap();
    assert!(gone
        .call("masscan", "masscan_jobs_list", &json!({}))
        .is_err());
    let permit = engagement()
        .permit(action("192.0.2.0/28"), Utc::now())
        .unwrap();
    assert!(gone.scan("masscan", permit).is_err());
    assert!(!dead.audit().contains("remote.emit"));
    assert!(alive.tools("waveglass").unwrap().len() > 10);
}

/// waveglass's own memory of the air, run inside weapon and fed by waveglass's own radio.
#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn the_library_of_waveglass_remembers_what_its_radio_showed() {
    let path =
        PathBuf::from(std::env::var("WEAPON_WAVEGLASS_SURVEY").expect("run scripts/neighbours.sh"));
    let entry: LibraryEntry = serde_json::from_value(json!({
        "name": "survey", "path": path, "entry": "wg_call", "alloc": "wg_alloc", "free": "wg_free",
        "sha256": hash(&std::fs::read(&path).unwrap()),
        "begin": { "op": "begin", "bands": [{ "label": "FM", "width": 220_000, "step": 100_000,
            "parts": [{ "from": 87.5, "to": 108, "name": "Radio" }] }] },
    }))
    .unwrap();
    let mut survey = Library::open(&entry).unwrap();
    let (_radio, mut hub) = waveglass();
    let end = Instant::now() + Duration::from_secs(60);
    let mut seen = 0;
    while seen < 5 {
        assert!(Instant::now() < end, "the radio showed {seen} frames");
        if let Ok(told) = hub.call("waveglass", "spectrum", &json!({ "points": 1024 })) {
            let at = f64::from(seen);
            // The tool tells people MHz; the library wants the radio's own frame, in Hz.
            let hz = |v: &Value| v.as_f64().unwrap() * 1e6;
            let peaks: Vec<Value> = told["peaks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| json!({ "hz": hz(&p["mhz"]), "db": p["dbfs"], "name": p["station"] }))
                .collect();
            let frame = json!({ "t": at, "freq": hz(&told["centre_mhz"]), "rate": hz(&told["span_mhz"]),
                "floor": told["floor_dbfs"], "db": told["db"], "peaks": peaks });
            survey
                .call(&json!({ "op": "see", "frame": frame, "here": at }))
                .unwrap();
            seen += 1;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let told = survey
        .call(&json!({ "op": "ask", "question": "emissions", "args": {}, "here": 5.0 }))
        .unwrap();
    // The library inside weapon and the server beside it found the same stations. They looked at
    // different moments, and the peak of an FM station moves by its deviation, 75 kHz at most.
    let served = hub
        .call("waveglass", "emissions", &json!({ "seconds": 3 }))
        .unwrap();
    let stations = |told: &Value| -> Vec<f64> {
        let all = told["emissions"].as_array().unwrap().iter();
        all.map(|e| e["mhz"].as_f64().unwrap()).collect()
    };
    let (ours, theirs) = (stations(&told), stations(&served));
    let heard_by_both = |mhz: &&f64| theirs.iter().any(|other| (*mhz - other).abs() < 0.075);
    assert!(ours.len() >= 2, "{told}");
    assert_eq!(
        ours.iter().filter(heard_by_both).count(),
        ours.len(),
        "{told}\n{served}"
    );
    let wrong = survey.call(&json!({ "op": "ask", "question": "transmit", "args": {} }));
    assert!(wrong.is_err());
}

/// The example is read by people who will copy it, so it runs against the real masscan: one address
/// inside its scope, one outside.
#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn the_example_reaction_asks_the_real_masscan() {
    with_room(1000, example_in).unwrap();
}

fn example_in(room: &Room) {
    let (server, hub) = masscan();
    let script = include_str!("../../../examples/reactions/look-closer.rhai");
    let hub = std::rc::Rc::new(std::cell::RefCell::new(hub));
    let log = server.dir.join("react.jsonl");
    let audit = Audit::new(&log);
    let mut reactor = Reactor::load(room, script, hub, Limits::default(), true, audit).unwrap();
    let mut told = |ip: &str| {
        let data = json!({ "ip": ip, "port": 443, "status": "open" });
        json!(reactor.dispatch(Event::new("masscan", "record", data), 0))
    };
    let inside = told("192.0.2.1");
    assert_eq!(inside.as_array().unwrap().len(), 2, "{inside}");
    let outside = told("198.51.100.1");
    assert_eq!(outside.as_array().unwrap().len(), 1, "{outside}");
    assert!(!format!("{inside}{outside}").contains("masscan_scan_start"));
    let log = std::fs::read_to_string(log).unwrap();
    assert!(log.contains("192.0.2.1:443 is worth a closer look, 1 probes"));
    assert!(log.contains("198.51.100.1 is outside the scope"));
}

/// The landing shows these runs. `WEAPON_RECORD=1` writes them; otherwise the committed record
/// must still be what the real scanner does.
#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn the_recorded_runs_are_what_happens() {
    let (_server, mut hub) = masscan();
    let engagement = json!({
        "reference": "letter 7", "targets": ["192.0.2.0/24", "198.51.100.0/24"],
        "exclude": ["192.0.2.4/30"], "ports": "80,443,U:53", "rate": 100, "seconds": 30,
        "expires": "2999-01-01T00:00:00Z",
    });
    let granted: Engagement = serde_json::from_value(engagement.clone()).unwrap();
    let mut runs = Vec::new();
    for (id, target, ports, rate) in [
        ("agreed", "192.0.2.0/28", "80,443", 100),
        ("network", "203.0.113.0/28", "80,443", 100),
        ("port", "192.0.2.0/28", "22,80", 100),
        ("rate", "192.0.2.0/28", "80,443", 5000),
        ("scanner", "198.51.100.0/28", "80,443", 100),
    ] {
        let mut asked = action(target);
        asked.ports = ports.into();
        asked.rate = rate;
        // masscan judges its own scope only for a scan that would transmit, so that case asks
        // for the plan alone.
        asked.offline = id != "scanner";
        let mut run = json!({ "id": id, "action": asked, "only_planned": id == "scanner" });
        let outcome = granted
            .permit(asked, Utc::now())
            .map_err(|e| ("weapon", e))
            .and_then(|p| {
                if id == "scanner" {
                    hub.plan("masscan", &p)
                        .map(|_| json!({}))
                        .map_err(|e| ("masscan", e))
                } else {
                    hub.scan("masscan", p).map_err(|e| ("masscan", e))
                }
            });
        match outcome {
            Err((by, why)) => run["refused"] = json!({ "by": by, "why": why }),
            Ok(job) => {
                run["plan"] = json!({ "ranges": job["plan"]["ranges"], "ports": job["plan"]["ports"],
                    "probes": job["plan"]["probes"] });
                let table = tools().events.unwrap();
                let mut read = |cursor| {
                    let id = job["id"].as_str().unwrap();
                    jobs::page(&mut hub, "masscan", &table, id, cursor)
                };
                jobs::follow(&mut read, &mut |_| ()).unwrap();
                let end = hub
                    .call("masscan", "masscan_jobs_get", &json!({ "job": job["id"] }))
                    .unwrap();
                run["end"] = json!({ "state": end["state"], "probes": end["progress"]["sent"] });
            }
        }
        runs.push(run);
    }
    let version = hub
        .call("masscan", "masscan_system_version", &json!({}))
        .unwrap();
    let told = json!({ "engagement": engagement, "runs": runs });
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/runs.json");
    if std::env::var_os("WEAPON_RECORD").is_some() {
        std::fs::write(path, serde_json::to_string_pretty(&told).unwrap() + "\n").unwrap();
        println!("{version}");
    }
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(
        kept, told,
        "record again with WEAPON_RECORD=1 scripts/neighbours.sh"
    );
}

/// weapon itself, as an operator runs it: one configuration, the real binary, four ways in.
struct Weapon {
    config: PathBuf,
    dir: PathBuf,
    url: String,
    /// Ends with this value.
    _server: Served,
}

impl Weapon {
    fn command(config: &PathBuf) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command
            .arg("--config")
            .arg(config)
            .current_dir(config.parent().unwrap());
        command
    }

    fn new(scanner: &Neighbour, radio: &Neighbour) -> Self {
        let dir = scanner.dir.join("weapon");
        std::fs::create_dir_all(dir.join("root")).unwrap();
        let survey = std::env::var("WEAPON_WAVEGLASS_SURVEY").expect("run scripts/neighbours.sh");
        let config = json!({
            "root": dir.join("root"), "bind": ANY, "local_token": "local",
            "audit_log": dir.join("audit.jsonl"), "engagement": dir.join("engagement.toml"),
            "library": [{ "name": "survey", "path": survey, "entry": "wg_call",
                "alloc": "wg_alloc", "free": "wg_free",
                "sha256": hash(&std::fs::read(&survey).unwrap()),
                "begin": { "op": "begin", "bands": [] } }],
            "federation": [
                { "name": "masscan", "url": scanner.url, "allow": ["masscan_scan_start"], "scan": tools() },
                { "name": "waveglass", "url": radio.url, "effects": { "spectrum": "read" } },
            ],
        });
        std::fs::write(dir.join("weapon.toml"), toml::to_string(&config).unwrap()).unwrap();
        let grant = "reference = 'letter 7'\ntargets = ['192.0.2.0/24']\nports = '80,443'\n\
                     rate = 100\nseconds = 30\nexpires = '2999-01-01T00:00:00Z'";
        std::fs::write(dir.join("engagement.toml"), grant).unwrap();
        Self::serve(dir)
    }

    /// Start the server whose configuration stands in `dir`.
    fn serve(dir: PathBuf) -> Self {
        let config = dir.join("weapon.toml");
        let mut serve = Self::command(&config);
        serve.arg("serve");
        let server = serving(serve);
        let url = server.url.clone();
        Self {
            config,
            dir,
            url,
            _server: server,
        }
    }

    fn cli(&self, words: &[&str]) -> Result<Value, String> {
        let out = Self::command(&self.config).args(words).output().unwrap();
        if !out.status.success() {
            return Err(String::from_utf8(out.stderr).unwrap());
        }
        serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
    }

    fn http(&self, name: &str, input: &Value) -> Result<Value, String> {
        let asked = ureq::post(&format!("{}/{name}", self.url));
        match asked.set("authorization", "Bearer local").send_json(input) {
            Ok(answer) => answer.into_json().map_err(|e| e.to_string()),
            Err(ureq::Error::Status(_, answer)) => {
                let told: Value = answer.into_json().unwrap();
                Err(told["error"].as_str().unwrap().into())
            }
            Err(e) => panic!("{e}"),
        }
    }

    fn mcp(&self, name: &str, input: &Value) -> Result<Value, String> {
        let mut server = Self::command(&self.config);
        server
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut server = server.spawn().unwrap();
        let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": format!("weapon_{name}"), "arguments": input } });
        writeln!(server.stdin.take().unwrap(), "{ask}").unwrap();
        let out = server.wait_with_output().unwrap();
        let told: Value = serde_json::from_slice(&out.stdout).unwrap();
        let text = told["result"]["content"][0]["text"].as_str().unwrap();
        if told["result"]["isError"] == true {
            return Err(text.into());
        }
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    fn rhai(&self, name: &str, input: &Value) -> Result<Value, String> {
        let asked = format!("parse_json(`{input}`)");
        let script = format!("#{{ told: operate(\"{name}\", {asked}) }}.to_json()");
        let answer = self.http("rhai", &json!({ "script": script }))?;
        let text = answer["result"].as_str().unwrap();
        let mut answer: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Ok(answer["told"].take())
    }

    /// The same question through every door.
    fn everywhere(&self, name: &str, input: &Value, words: &[&str]) -> [Result<Value, String>; 4] {
        [
            self.cli(words),
            self.http(name, input),
            self.mcp(name, input),
            self.rhai(name, input),
        ]
    }
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn every_door_of_weapon_reaches_the_neighbours_and_keeps_the_scope() {
    let ((scanner, mut hub), (radio, _)) = (masscan(), waveglass());
    let weapon = Weapon::new(&scanner, &radio);

    let mut asked = json!({ "targets": ["192.0.2.0/28"], "ports": "80,443", "rate": 100,
        "seconds": 20, "offline": true });
    let input = json!({ "remote": "masscan", "action": asked });
    let text = asked.to_string();
    let jobs = weapon.everywhere("scan", &input, &["scan", "masscan", &text]);
    let mut ids = BTreeSet::new();
    for job in jobs {
        let job = job.unwrap();
        assert_eq!(job["plan"]["ranges"], json!(["192.0.2.0/28"]), "{job}");
        ids.insert(job["id"].as_str().unwrap().to_string());
    }
    assert_eq!(ids.len(), 4, "each door started its own scan");
    let id = ids.first().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let job = hub
            .call("masscan", "masscan_jobs_get", &json!({ "job": id }))
            .unwrap();
        if job["state"] == "succeeded" {
            assert_eq!(job["progress"]["sent"], 32, "16 addresses, 2 ports: {job}");
            break;
        }
        assert!(Instant::now() < end, "{job}");
        std::thread::sleep(Duration::from_millis(100));
    }

    let input = json!({ "remote": "masscan", "job": id });
    let pages = weapon.everywhere("events", &input, &["events", "masscan", id]);
    let pages: Vec<_> = pages.into_iter().map(Result::unwrap).collect();
    assert!(!pages[0]["events"].as_array().unwrap().is_empty());
    assert!(pages.iter().all(|p| *p == pages[0]), "{pages:?}");

    // Handlers are rehearsed on the real job, alike wherever they are asked for.
    let script = "on(\"masscan.*\", #{ once: [\"job\"] }, |event| \
                  tool(\"masscan\", \"masscan_jobs_get\", #{ job: event.data.job }));";
    let input = json!({ "remote": "masscan", "job": id, "script": script });
    for told in [
        weapon.http("react", &input),
        weapon.mcp("react", &input),
        weapon.rhai("react", &input),
    ] {
        let told = told.unwrap();
        assert_eq!(
            (&told["finished"], &told["cut"]),
            (&json!(true), &json!(false))
        );
        let ran = told["firings"].as_array().unwrap().iter();
        let ran: Vec<_> = ran.filter(|f| f["verdict"] == "run").collect();
        assert_eq!(ran.len(), 1, "{told}");
        assert_eq!(ran[0]["calls"][0]["made"], true, "{told}");
    }

    // Both found nothing, and the answer says why. No library is named, so nothing is grouped.
    let later = ids.last().unwrap();
    let input = json!({ "remote": "masscan", "before": id, "after": later });
    let told = weapon.everywhere("compare", &input, &["compare", "masscan", id, later]);
    for told in told.into_iter().map(Result::unwrap) {
        assert_eq!((&told["opened"], &told["closed"]), (&json!([]), &json!([])));
        assert!(
            told["caveats"].to_string().contains("sent nothing"),
            "{told}"
        );
        assert!(told["not_grouped"].is_string(), "{told}");
    }

    asked["targets"] = json!(["203.0.113.0/28"]);
    let input = json!({ "remote": "masscan", "action": asked });
    let text = asked.to_string();
    for refused in weapon.everywhere("scan", &input, &["scan", "masscan", &text]) {
        let why = refused.unwrap_err();
        assert!(why.contains("outside"), "{why}");
    }
    let input = json!({ "remote": "masscan", "tool": "masscan_scan_start" });
    for refused in weapon.everywhere("call", &input, &["call", "masscan", "masscan_scan_start"]) {
        let why = refused.unwrap_err();
        assert!(why.contains("may reach the network"), "{why}");
    }
    let known = hub
        .call("masscan", "masscan_jobs_list", &json!({}))
        .unwrap();
    assert_eq!(known["jobs"].as_array().map(Vec::len), Some(4), "{known}");

    let args = json!({ "points": 64 });
    let input = json!({ "remote": "waveglass", "tool": "spectrum", "args": args });
    let text = args.to_string();
    let words = ["call", "waveglass", "spectrum", &text];
    for heard in weapon.everywhere("call", &input, &words) {
        assert!(heard.as_ref().unwrap()["db"].is_array(), "{heard:?}");
    }
    let question = json!({ "op": "ask", "question": "emissions", "args": {}, "here": 0 });
    let input = json!({ "name": "survey", "questions": [question] });
    let text = question.to_string();
    for told in weapon.everywhere("library", &input, &["library", "survey", &text]) {
        assert!(
            told.as_ref().unwrap()[0]["emissions"].is_array(),
            "{told:?}"
        );
    }

    let told = weapon.everywhere(
        "tools",
        &json!({ "remote": "masscan" }),
        &["tools", "masscan"],
    );
    let told: Vec<_> = told.into_iter().map(Result::unwrap).collect();
    assert!(told.iter().all(|t| *t == told[0]) && told[0]["contract"].is_string());

    let log = std::fs::read_to_string(weapon.dir.join("audit.jsonl")).unwrap();
    let lines = log
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap());
    let emits: Vec<_> = lines.filter(|l| l["action"] == "remote.emit").collect();
    assert_eq!(emits.len(), 4, "{log}");
    assert!(emits.iter().all(|l| l.to_string().contains("letter 7")));
}

/// A program that stands in for masscan and sends nothing: it answers what masscand asks before a
/// scan, and as a scan it prints records until it is interrupted, or five when it scans port 443.
/// A test kills the server above it, so it ends as well when its parent is gone.
#[cfg(unix)]
fn scripted(dir: &std::path::Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let line = r#"{"ip":"192.0.2.N","timestamp":"1700000000","port":80,"proto":"tcp","rec_type":"status","data":{"status":"open","reason":"syn-ack","ttl":64}}"#;
    let script = format!(
        r#"#!/bin/sh
for last; do :; done
ports=$(grep -h '^ports' "$2" 2>/dev/null)
case "$last" in
--version) echo "Masscan version 0.0-fixture ( x )"; exit 1;;
--echo) echo "range = 192.0.2.0/28"; echo "${{ports:-ports = 80}}"; echo "rate = 100"; grep offline "$2"; exit 0;;
--echo-cidr) echo "192.0.2.0/28"; exit 0;;
esac
trap 'exit 0' INT TERM
n=0
while kill -0 $PPID 2>/dev/null; do
  n=$((n + 1)); echo '{line}' | sed "s/N/$((n % 14 + 1))/"
  case "$ports" in *443*) [ $n -ge 5 ] && exit 0;; esac
  sleep 0.05
done
"#
    );
    let path = dir.join("scripted-masscan");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

#[cfg(unix)]
async fn say(socket: &mut Socket, frame: Value) {
    use futures_util::SinkExt;
    let frame = tokio_tungstenite::tungstenite::Message::text(frame.to_string());
    socket.send(frame).await.unwrap();
}

#[cfg(unix)]
async fn hear(socket: &mut Socket) -> Value {
    use futures_util::StreamExt;
    let frame = tokio::time::timeout(Duration::from_secs(60), socket.next()).await;
    serde_json::from_str(frame.unwrap().unwrap().unwrap().to_text().unwrap()).unwrap()
}

/// The frames of a follow until `enough`, or to its end.
#[cfg(unix)]
async fn heard(socket: &mut Socket, enough: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let mut frames = Vec::new();
    while !enough(&frames) {
        let frame = hear(socket).await;
        let over = ["followed", "error", "refused"].contains(&frame["type"].as_str().unwrap());
        frames.push(frame);
        if over {
            break;
        }
    }
    frames
}

/// The real masscand over a scripted program: records while the scan runs, a stop in the middle of
/// it, a restart of the server, and every place that the table names for a page.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
async fn a_masscan_job_is_followed_stopped_and_known_after_a_restart() {
    let run = |c: &mut Command, port: &str, dir: &PathBuf| {
        let port = format!("--listen=127.0.0.1:{port}");
        c.args(["--mcp", "--allow", "192.0.2.0/24", &port, "--state-dir"]);
        c.arg(dir).arg("--masscan").arg(scripted(dir));
    };
    let mut scanner = start("WEAPON_MASSCAND", "scripted", |c, port, dir| {
        run(c, port, dir)
    });
    let both = ["masscan_scan_start", "masscan_jobs_cancel"];
    let entry = |allow: &[&str]| RemoteMcp {
        name: "masscan".into(),
        url: scanner.url.clone(),
        allow: allow.iter().map(|t| t.to_string()).collect(),
        scan: Some(tools()),
        ..RemoteMcp::default()
    };
    scanner.hub(entry(&[]));
    let dir = scanner.dir.join("weapon");
    std::fs::create_dir_all(dir.join("root")).unwrap();
    let write = |allow: &[&str]| {
        let config = json!({ "root": dir.join("root"), "bind": ANY, "local_token": "local",
            "audit_log": dir.join("audit.jsonl"), "engagement": dir.join("engagement.toml"),
            "federation": [entry(allow)] });
        std::fs::write(dir.join("weapon.toml"), toml::to_string(&config).unwrap()).unwrap();
    };
    write(&both);
    let grant = "reference = 'letter 7'\ntargets = ['192.0.2.0/24']\nports = '1-443'\n\
                 rate = 100\nseconds = 60\nexpires = '2999-01-01T00:00:00Z'";
    std::fs::write(dir.join("engagement.toml"), grant).unwrap();
    let weapon = Weapon::serve(dir.clone());
    for told in weapon.everywhere("engagement", &json!({}), &["engagement"]) {
        assert_eq!(told.unwrap()["state"], "valid");
    }
    let scan = |ports: &str| {
        let action =
            json!({ "targets": ["192.0.2.0/28"], "ports": ports, "rate": 100, "seconds": 50 });
        let job = weapon
            .http("scan", &json!({ "remote": "masscan", "action": action }))
            .unwrap();
        job["id"].as_str().unwrap().to_string()
    };
    // 1600 packets at 100 a second, so that it still runs when every door has asked for it.
    let long = || scan("1-100");
    let socket = || async {
        let url = format!("{}/live", weapon.url.replace("http", "ws"));
        let mut socket = tokio_tungstenite::connect_async(url).await.unwrap().0;
        (hear(&mut socket).await, socket)
    };
    let follow = |job: &str, after: u64| json!({ "type": "follow", "id": 1, "local": "local", "remote": "masscan", "job": job, "after": after });
    let (hello, mut c) = socket().await;
    let told = &hello["scanners"][0];
    assert_eq!(
        (&told["start"], &told["stop"]),
        (&Value::Null, &Value::Null)
    );
    let places = &told["places"];

    // Every place of the table is in what masscan really says.
    let short = scan("443");
    say(&mut c, follow(&short, 0)).await;
    let whole = heard(&mut c, |_| false).await;
    let end = whole.last().unwrap();
    assert_eq!(
        (&end["state"], &end["records"], &end["stopped"]),
        (&json!("succeeded"), &json!(5), &json!(false)),
        "{end}"
    );
    assert_eq!(end["partial"], false);
    let data = |kind: &str| {
        let name = format!("masscan.{}", places["kinds"][kind].as_str().unwrap());
        let of: Vec<_> = whole.iter().filter(|f| f["name"] == *name).collect();
        assert!(!of.is_empty(), "no {name}");
        of.iter().map(|f| f["data"].clone()).collect::<Vec<_>>()
    };
    let has = |data: &Value, place: &Value| {
        assert!(
            data.pointer(place.as_str().unwrap()).is_some(),
            "{place} in {data}"
        );
    };
    let records = data("record");
    assert_eq!(records.len(), 5);
    for place in ["ip", "port", "proto", "status"] {
        has(&records[0], &places["record"][place]);
    }
    // masscan tells no ports without an answer.
    assert_eq!(
        (&places["record"]["ports"], &places["unanswered"]),
        (&Value::Null, &json!([]))
    );
    for place in ["state", "reason", "partial"] {
        has(data("state").last().unwrap(), &places[place]);
    }
    let job = weapon
        .http(
            "call",
            &json!({ "remote": "masscan", "tool": "masscan_jobs_get", "args": { "job": short } }),
        )
        .unwrap();
    for place in ["percent", "sent", "total", "found"] {
        has(&job["progress"], &places["progress"][place]);
    }

    // Cut in the middle and gone on: the same as without the cut.
    let events = |frames: &[Value]| {
        frames
            .iter()
            .filter(|f| f["type"] == "event")
            .map(|f| f["data"].clone())
            .collect::<Vec<_>>()
    };
    let job = scan("443");
    let (_, mut lost) = socket().await;
    say(&mut lost, follow(&job, 0)).await;
    let mut part = heard(&mut lost, |f| events(f).len() >= 3).await;
    drop(lost);
    let last = part.iter().rposition(|f| f["type"] == "at");
    part.truncate(last.map_or(0, |n| n + 1));
    let cursor = part.last().map_or(0, |f| f["cursor"].as_u64().unwrap());
    say(&mut c, follow(&job, cursor)).await;
    let rest = heard(&mut c, |_| false).await;
    let joined = [events(&part), events(&rest)].concat();
    say(&mut c, follow(&job, 0)).await;
    assert_eq!(joined, events(&heard(&mut c, |_| false).await));

    // Records come while it runs. It is stopped through every door; only the job says it is over.
    let id = long();
    say(&mut c, follow(&id, 0)).await;
    let record = |f: &[Value]| f.iter().any(|f| f["name"] == "masscan.record");
    heard(&mut c, record).await;
    let listed = weapon.everywhere(
        "jobs",
        &json!({ "remote": "masscan" }),
        &["jobs", "masscan"],
    );
    for told in listed {
        let told = told.unwrap();
        // masscan puts jobs of the same second in any order, so the first one may be another.
        let mut jobs = told["jobs"].as_array().unwrap().iter();
        let job = jobs.find(|job| job["id"] == *id).unwrap();
        assert_eq!((&job["open"], &told["more"]), (&json!(true), &json!(false)));
        assert_eq!(
            (&job["ranges"], &job["transmits"]),
            (&json!(["192.0.2.0/28"]), &json!(true))
        );
        assert!(job["created"].is_u64() && job["records"].is_u64() && job["ports"].is_string());
    }
    let input = json!({ "remote": "masscan", "job": id });
    for told in weapon.everywhere("stop", &input, &["stop", "masscan", &id]) {
        let told = told.unwrap();
        assert!(told["state"].is_string() && told["job"] == *id, "{told}");
    }
    let end = heard(&mut c, |_| false).await.pop().unwrap();
    assert_eq!(
        (&end["type"], &end["state"], &end["lost"]),
        (&json!("followed"), &json!("cancelled"), &json!(false)),
        "{end}"
    );
    let found = weapon.everywhere("records", &input, &["records", "masscan", &id]);
    for told in found {
        let told = told.unwrap();
        assert_eq!(
            (&told["total"], &told["next"]),
            (&end["records"], &Value::Null),
            "{told}"
        );
        assert_eq!(told["records"][0]["port"], 80);
    }
    // The command line follows to the end too, and a reaction runs on the same events.
    let out = Weapon::command(&weapon.config)
        .args(["events", "masscan", &short, "--follow"])
        .output()
        .unwrap();
    let lines = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        lines
            .lines()
            .filter(|l| l.contains("masscan.record"))
            .count(),
        5,
        "{lines}"
    );
    let told = String::from_utf8(out.stderr).unwrap();
    assert!(told.contains("\"state\":\"succeeded\"") && told.contains("\"lost\":false"));
    let script = dir.join("react.rhai");
    std::fs::write(
        &script,
        "on(\"masscan.record\", |e| { emit(\"seen\", #{ ip: e.data.ip }); });",
    )
    .unwrap();
    let out = Weapon::command(&weapon.config)
        .arg("react")
        .arg(&script)
        .args(["--job", &short])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let fired = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        fired
            .lines()
            .filter(|l| l.contains("local.seen") || l.contains("masscan.record"))
            .count(),
        5,
        "{fired}"
    );
    // Without a job it watches for one that starts later.
    let mut watch = Weapon::command(&weapon.config);
    watch.arg("react").arg(&script);
    let mut watch = watch.stdout(Stdio::piped()).spawn().unwrap();
    let lines = std::io::BufReader::new(watch.stdout.take().unwrap());
    std::thread::sleep(Duration::from_secs(2));
    let later = scan("443");
    let fired = std::io::BufRead::lines(lines).next().unwrap().unwrap();
    assert!(fired.contains(&later), "{fired}");
    watch.kill().unwrap();
    watch.wait().unwrap();
    // The example of the editor follows the newest job as well.
    let example = include_str!("../../../examples/pipelines/follow-scan.rhai");
    let told = weapon.http("rhai", &json!({ "script": example })).unwrap();
    assert_eq!(told["result"], "5", "{told}");

    // A server that dies ends the follow with an error. Started again, it no longer has the events
    // and calls the job finished; the job itself says that it was cut short, and the end of the
    // follow that events were lost.
    let id = long();
    say(&mut c, follow(&id, 0)).await;
    // Longer than the log that the server begins again with.
    let many = |f: &[Value]| events(f).len() > 12 && f.last().unwrap()["type"] == "at";
    let before = heard(&mut c, many).await;
    let cursor = before.last().unwrap()["cursor"].as_u64().unwrap();
    scanner.child.kill().unwrap();
    scanner.child.wait().unwrap();
    let end = heard(&mut c, |_| false).await.pop().unwrap();
    assert_eq!(end["type"], "error", "{end}");
    let port = scanner
        .url
        .trim_end_matches("/mcp")
        .rsplit(':')
        .next()
        .unwrap()
        .to_string();
    let mut again = Command::new(std::env::var("WEAPON_MASSCAND").unwrap());
    run(&mut again, &port, &scanner.dir);
    scanner.child = again
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    scanner.hub(entry(&[]));
    say(&mut c, follow(&id, cursor)).await;
    let end = heard(&mut c, |_| false).await.pop().unwrap();
    assert_eq!(
        (&end["type"], &end["state"], &end["lost"]),
        (&json!("followed"), &json!("interrupted"), &json!(true)),
        "{end}"
    );
    for after in ["0", &cursor.to_string()] {
        let out = Weapon::command(&weapon.config)
            .args(["events", "masscan", &id, "--follow", "--after", after])
            .output()
            .unwrap();
        let told = String::from_utf8(out.stderr).unwrap();
        assert!(
            told.contains(&format!("`weapon records masscan {id}`")),
            "{told}"
        );
    }
    let kept = weapon
        .http("records", &json!({ "remote": "masscan", "job": id }))
        .unwrap();
    assert!(kept["total"].as_u64().unwrap() > 0, "{kept}");

    // Without the operator's word nothing is stopped, and the refusal is logged.
    write(&["masscan_scan_start"]);
    let why = weapon.cli(&["stop", "masscan", &id]).unwrap_err();
    assert!(why.contains("masscan_jobs_cancel"), "{why}");
    let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(log.contains("\"asked\":\"stop\"") && log.contains("\"follow.end\""));
}
