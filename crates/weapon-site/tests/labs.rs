//! The labs of the site model this repository's code. Each case of `tests/lab-vectors.json` is
//! put to the real functions here and to the browser's models in `tests/site.e2e.mjs`.

use serde_json::{json, Value};
use std::cell::RefCell;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use weapon_core::audit::Audit;
use weapon_core::capability::Danger;
use weapon_core::egress::{authorize, Denied, Ipv4Range, Request, ScopeToken};
use weapon_core::guard::{Guard, Verdict};
use weapon_core::operations::Desk;
use weapon_core::reactor::{Event, Limits, Reactor};
use weapon_core::remote::{Caller, Effect};
use weapon_core::rhai_room::{with_room, Room};
use weapon_core::{plugin, Config, Registry};
use weapon_flow::steps::Line;

const VECTORS: &str = include_str!("../../../tests/lab-vectors.json");

fn cases(model: &str) -> Vec<(Value, Value)> {
    let all: Value = serde_json::from_str(VECTORS).unwrap();
    let cases = all[model].as_array().unwrap();
    assert!(!cases.is_empty());
    cases
        .iter()
        .map(|c| (c["in"].clone(), c["out"].clone()))
        .collect()
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-labs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("repo")).unwrap();
    dir
}

#[test]
fn recipes_are_what_discovery_reads() {
    let dir = temp("recipes");
    for (text, wanted) in cases("recipes") {
        std::fs::write(dir.join("repo/justfile"), text.as_str().unwrap()).unwrap();
        let cfg = Config {
            root: dir.clone(),
            ..Config::default()
        };
        let found = Registry::discover(&cfg);
        let ids: Vec<&str> = found.all().iter().map(|c| c.id.as_str()).collect();
        let wanted = wanted.as_array().unwrap().iter();
        let wanted: Vec<String> = wanted
            .map(|n| format!("local-repo-just-{}", n.as_str().unwrap()))
            .collect();
        assert_eq!(ids, wanted, "{text}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

fn scope(asked: &Value) -> &'static str {
    let number = |key: &str, or: u64| asked.get(key).map_or(Some(or), Value::as_u64);
    let range = |key: &str| Ipv4Range::parse(asked[key].as_str().unwrap());
    let (Ok(granted), Ok(target)) = (range("granted"), range("target")) else {
        return "invalid";
    };
    let (Some(rate_max), Some(rate), Some(time_max), Some(time)) = (
        number("rate_max", 1000),
        number("rate", 100),
        number("time_max", 600),
        number("time", 60),
    ) else {
        return "invalid";
    };
    let token = ScopeToken {
        ranges: vec![granted],
        rate_pps: rate_max,
        deadline_s: time_max,
        expires_at_s: if asked["expired"] == true { 0 } else { 1 },
        nonce: "this".into(),
    };
    let request = Request {
        ranges: vec![target],
        rate_pps: rate,
        deadline_s: time,
        nonce: if asked["other"] == true {
            "other"
        } else {
            "this"
        }
        .into(),
    };
    match authorize(&token, &request, 0) {
        Ok(_) => "permit",
        Err(Denied::Expired) => "is_expired",
        Err(Denied::NonceMismatch) => "nonce_mismatch",
        Err(Denied::RateExceeded { .. }) => "rate_exceeded",
        Err(Denied::DeadlineExceeded { .. }) => "deadline_exceeded",
        Err(Denied::OutOfScope { .. }) => "out_of_scope",
        Err(Denied::NoTargets) => unreachable!("a lab always has a target"),
    }
}

#[test]
fn a_scope_is_judged_as_the_egress_gate_judges_it() {
    for (asked, wanted) in cases("scope") {
        assert_eq!(scope(&asked), wanted, "{asked}");
    }
}

/// The score of a pair, or why it has none, as the operation answers.
fn correlated(asked: &Value) -> Value {
    let dir = temp("correlate");
    let cfg = Config {
        audit_log: dir.join("audit.jsonl"),
        ..Config::default()
    };
    let number = |key: &str| asked[key].as_u64().unwrap();
    let side = |who: &str, at: Value, simulated: Value, clock_error: u64| {
        json!({ "source": who, "at": at, "simulated": simulated, "clock_error": clock_error,
            "vendor": asked[format!("{who}_vendor")], "model": asked[format!("{who}_model")] })
    };
    let at = match asked["replay"] == true {
        true => Value::Null,
        false => json!(1000),
    };
    let input = json!({
        "radio": side("radio", at, json!(true), number("error")),
        "network": side("network", json!(1000 + number("gap")), json!(asked["mixed"] == false), 0),
        "window": number("window"),
    });
    let (audit, caller) = (Audit::new(&cfg.audit_log), "test");
    let told = Desk {
        cfg: &cfg,
        audit,
        caller,
        gone: Default::default(),
    }
    .run("correlate", input);
    std::fs::remove_dir_all(dir).unwrap();
    match told {
        Ok(told) if told["joined"] == true => told["confidence"].clone(),
        Ok(_) => json!("none"),
        Err(why) if why.contains("simulated") => json!("mixed"),
        Err(why) if why.contains("no observed time") => json!("replay"),
        Err(why) => {
            assert!(why.contains("clock error"), "{why}");
            json!("clock")
        }
    }
}

#[test]
fn a_pair_of_sightings_is_scored_as_the_operation_scores_it() {
    for (asked, wanted) in cases("correlate") {
        assert_eq!(correlated(&asked), wanted, "{asked}");
    }
}

/// What becomes of each line of a history: a host that waits, is known or was not asked for, or the
/// hosts of a job.
fn flow(asked: &Value) -> Vec<String> {
    let text = |key: &str| asked[key].as_str().unwrap().trim();
    let part = |key: &str| match text(key) {
        "" => Ok(Vec::new()),
        range => Ipv4Range::parse(range).map(|r| vec![r]),
    };
    let (Ok(targets), Ok(excluded)) = (part("targets"), part("excluded")) else {
        return Vec::new();
    };
    let host = |line: &str| {
        let range = Ipv4Range::parse(line).ok()?;
        (!line.contains(['/', '-'])).then_some(range.start.into())
    };
    let fresh = || Line::new(targets.clone(), excluded.clone());
    let mut line = fresh();
    let told = |line: &mut Line, one: &str| {
        if one == "idle" {
            let job = line.next(asked["most"].as_u64().unwrap() as usize);
            let named = |r: &Ipv4Range| match (Ipv4Addr::from(r.start), Ipv4Addr::from(r.end)) {
                (first, last) if first == last => first.to_string(),
                (first, last) => format!("{first}-{last}"),
            };
            let job: Vec<String> = job.iter().map(named).collect();
            return if job.is_empty() {
                "nothing".into()
            } else {
                job.join(", ")
            };
        }
        match host(one) {
            None => "invalid",
            Some(host) if line.found(host) => "waits",
            Some(host) if fresh().found(host) => "known",
            Some(_) => "outside",
        }
        .into()
    };
    let lines = text("found").lines().map(str::trim);
    let mut all: Vec<String> = lines
        .filter(|l| !l.is_empty())
        .map(|l| told(&mut line, l))
        .collect();
    // A host that nobody permitted ends the flow, so nothing after it counts.
    if let Some(end) = all.iter().position(|one| one == "outside") {
        all[end + 1..].fill("ended".into());
    }
    all
}

#[test]
fn a_history_of_findings_is_handed_on_as_a_flow_does() {
    for (asked, wanted) in cases("flow") {
        assert_eq!(json!(flow(&asked)), wanted, "{asked}");
    }
}

#[test]
fn a_burst_meets_the_guard() {
    for (burst, wanted) in cases("guard") {
        let number = |key: &str| burst[key].as_u64().unwrap();
        let mut guard = Guard::new(4, number("limit") as usize, number("window") * 1000);
        let ran: Vec<bool> = (0..number("count"))
            .map(|i| guard.admit(0, None, i * number("every") * 1000) == Verdict::Run)
            .collect();
        assert_eq!(json!(ran), wanted, "{burst}");
    }
}

struct Nobody;
impl Caller for Nobody {
    fn check(&mut self, _: &str, _: &str) -> Result<(Effect, Danger), String> {
        Err("no server".into())
    }
    fn call(&mut self, _: &str, _: &str, _: &Value) -> Result<Value, String> {
        Err("no server".into())
    }
}

#[test]
fn events_reach_a_handler_as_the_reactor_gives_them() {
    with_room(1000, events_in).unwrap();
}

fn events_in(room: &Room) {
    let dir = temp("reactions");
    for (lab, wanted) in cases("reactions") {
        let text = |key: &str| lab[key].as_str().unwrap();
        let once: Vec<&str> = text("once")
            .split(',')
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .collect();
        let script = format!(
            "on({}, #{{ once: {}, limit: {} }}, |event| {{}});",
            lab["pattern"],
            json!(once),
            lab["limit"]
        );
        let audit = Audit::new(dir.join("audit.jsonl"));
        let caller = Rc::new(RefCell::new(Nobody));
        let mut reactor =
            Reactor::load(room, &script, caller, Limits::default(), false, audit).unwrap();
        let verdicts: Vec<Value> = text("events")
            .lines()
            .map(|line| {
                let (name, data) = line.split_once(' ').unwrap_or((line, "{}"));
                let (source, kind) = name.split_once('.').unwrap();
                let event = Event::new(source, kind, serde_json::from_str(data).unwrap());
                let fired = reactor.dispatch(event, 0);
                fired.first().map_or(json!("ignored"), |f| json!(f.verdict))
            })
            .collect();
        assert_eq!(json!(verdicts), wanted, "{lab}");
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert!(Nobody.check("", "").is_err() && Nobody.call("", "", &Value::Null).is_err());
}

#[test]
fn a_manifest_adds_what_the_loader_would_add() {
    for (lab, wanted) in cases("plugin") {
        let said = if !plugin::abi_ok(lab["abi"].as_u64().unwrap() as u32) {
            json!({ "error": "abi" })
        } else {
            match plugin::parse_manifest(lab["json"].as_str().unwrap(), Path::new("/p/a.so")) {
                Ok(caps) => json!({ "ids": caps.iter().map(|c| &c.id).collect::<Vec<_>>() }),
                Err(_) => json!({ "error": "manifest" }),
            }
        };
        assert_eq!(said, wanted, "{lab}");
    }
}

#[test]
fn the_probe_reports_the_callers_the_lab_names() {
    let probe = include_str!("../../../demo/detect/weapon-lotl.bt");
    let named: Vec<&str> = probe
        .split("$p == \"")
        .skip(1)
        .map(|part| part.split('"').next().unwrap())
        .collect();
    let all: Value = serde_json::from_str(VECTORS).unwrap();
    assert_eq!(json!(named), all["detect"]);
}
