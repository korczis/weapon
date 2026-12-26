//! weapon against the real programs: masscan's server and waveglass's, each started here on a
//! free port with a folder of its own. Nothing is transmitted: masscan runs its jobs with
//! `offline`, and the radio is waveglass's simulated one.
//!
//! `scripts/neighbours.sh` finds or builds the programs, names them in the environment and runs
//! this. The tests are marked ignored so that a plain `cargo test` says it left them out.

use std::collections::BTreeSet;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::config::{Config, RemoteMcp};
use weapon_core::engagement::{Action, Engagement};
use weapon_core::library::{hash, Library, LibraryEntry};
use weapon_core::remote::{Caller, Effect, Hub};

struct Neighbour {
    child: Child,
    dir: PathBuf,
    url: String,
}

impl Drop for Neighbour {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn start(program: &str, name: &str, set: impl FnOnce(&mut Command, &str, &PathBuf)) -> Neighbour {
    let program = std::env::var(program)
        .unwrap_or_else(|_| panic!("{program} names no program; run scripts/neighbours.sh"));
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let dir = std::env::temp_dir().join(format!("weapon-{name}-{}-{port}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut command = Command::new(program);
    set(&mut command, &port, &dir);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command.spawn().unwrap();
    Neighbour {
        child,
        dir,
        url: format!("http://127.0.0.1:{port}/mcp"),
    }
}

impl Neighbour {
    fn hub(&self, mut entry: RemoteMcp) -> Hub {
        entry.url = self.url.clone();
        let cfg = Config {
            federation: vec![entry.clone()],
            ..Config::default()
        };
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let mut hub = Hub::new(&cfg, Audit::new(self.dir.join("audit.jsonl")), "test");
            match hub.tools(&entry.name) {
                Ok(_) => return hub,
                Err(why) => assert!(Instant::now() < end, "{}: {why}", entry.name),
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn audit(&self) -> String {
        std::fs::read_to_string(self.dir.join("audit.jsonl")).unwrap_or_default()
    }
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
        scan: Some(toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap()),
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
    assert_eq!(server.audit(), "", "nothing was sent");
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
    let read = |cursor| weapon_core::masscan::page(&mut hub, "masscan", &id, cursor);
    weapon_core::masscan::follow("masscan", &id, read, |e| events.push(e)).unwrap();
    assert!(!events.is_empty());
    let end = hub
        .call("masscan", "masscan_jobs_get", &json!({ "job": id }))
        .unwrap();
    assert_eq!(end["state"], "succeeded", "{end}");
    assert_eq!(end["progress"]["sent"], 36, "12 addresses, 3 ports: {end}");
    assert_eq!(server.audit().matches("remote.emit").count(), 1);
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
        "name": "survey", "path": path, "entry": "wg_call",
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
    // The library inside weapon and the server beside it found the same stations, to 10 kHz.
    let served = hub
        .call("waveglass", "emissions", &json!({ "seconds": 3 }))
        .unwrap();
    let stations = |told: &Value| -> BTreeSet<i64> {
        let all = told["emissions"].as_array().unwrap().iter();
        all.map(|e| (e["mhz"].as_f64().unwrap() * 100.0).round() as i64)
            .collect()
    };
    let (ours, theirs) = (stations(&told), stations(&served));
    assert!(ours.intersection(&theirs).count() >= 2, "{told}\n{served}");
    let wrong = survey.call(&json!({ "op": "ask", "question": "transmit", "args": {} }));
    assert!(wrong.is_err());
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
        let mut run = json!({ "id": id, "action": asked });
        // masscan judges its own scope only for a scan that would transmit, so that case asks
        // for the plan alone.
        asked.offline = id != "scanner";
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
                let read = |cursor| {
                    let id = job["id"].as_str().unwrap();
                    weapon_core::masscan::page(&mut hub, "masscan", id, cursor)
                };
                weapon_core::masscan::follow("masscan", job["id"].as_str().unwrap(), read, |_| ())
                    .unwrap();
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
