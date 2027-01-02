//! The code answers the cases that `lean/Check.lean` puts to the models: the exec gate, the scope of
//! a scan, the scanner's plan, the difference of two scans and what it does not know, the reading of their records and the
//! follow of a job. The unit tests of correlation.rs, guard.rs and door.rs hold the others.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::rc::Rc;
use std::time::Instant;

use chrono::DateTime;
use serde_json::{json, Value};
use weapon_cases::who::{Kind, Who};
use weapon_core::audit::Audit;
use weapon_core::capability::{Capability, CapabilityKind, Danger};
use weapon_core::catalogue::{fitting, Decision};
use weapon_core::config::{JobEvents, Modes, NewTools, RemoteMcp, ScanTools};
use weapon_core::definition::{hash, Definition};
use weapon_core::egress::{authorize, Ipv4Range, Request, ScopeToken};
use weapon_core::engagement::{Action, Engagement, Planned};
use weapon_core::findings::{changes, read, unanswered, Port, Seen, MOST_TIME};
use weapon_core::guard::Verdict;
use weapon_core::jobs::{self, follow_from, Heard, Page};
use weapon_core::operations::{Desk, Needs};
use weapon_core::reactor::{Event, Limits, Reactor};
use weapon_core::registry::Registry;
use weapon_core::remote::{asks, effect_of, runs, Caller, Effect};
use weapon_core::request::Invoke;
use weapon_core::risk::{settle, Dangers, Rule};
use weapon_core::Config;

/// Put every case of one question to `answer`.
fn asked(question: &str, answer: impl Fn(&Value) -> Value) {
    let all = include_str!("../../../tests/proof-cases.json");
    let all: Value = serde_json::from_str(all).unwrap();
    for case in all[question].as_array().unwrap() {
        assert_eq!(case["out"], answer(&case["in"]), "{question}: {case}");
    }
}

fn number(case: &Value, name: &str) -> u64 {
    case[name].as_u64().unwrap()
}

fn ranges(case: &Value, name: &str) -> Vec<Ipv4Range> {
    let all: Vec<(u32, u32)> = serde_json::from_value(case[name].clone()).unwrap();
    let range = |&(start, end): &(u32, u32)| Ipv4Range { start, end };
    all.iter().map(range).collect()
}

fn texts(case: &Value, name: &str) -> Vec<String> {
    let text = |r: &Ipv4Range| format!("{}-{}", Ipv4Addr::from(r.start), Ipv4Addr::from(r.end));
    ranges(case, name).iter().map(text).collect()
}

#[test]
fn the_default_modes_are_those_of_the_model() {
    let modes = serde_json::to_value(Config::default().modes).unwrap();
    asked("modes", |case| {
        modes[case["mode"].as_str().unwrap()].clone()
    });
}

#[test]
fn the_exec_gate_answers_as_its_model() {
    asked("exec", |case| {
        let mut cfg = Config::default();
        cfg.modes.exec = case["on"].as_bool().unwrap();
        cfg.exec_token = case["token"].as_str().unwrap().into();
        cfg.exec_allowed().into()
    });
}

#[test]
fn a_tool_of_a_joined_server_waits_as_its_model_says() {
    asked("decision", |case| {
        let is = |name: &str| case[name] == true;
        let approved = number(case, "approved");
        let entry = RemoteMcp {
            url: if is("own") { "local:nmap" } else { "http://x" }.into(),
            approved: (approved > 0)
                .then(|| ("t".to_string(), approved.to_string()))
                .into_iter()
                .collect(),
            contract: if is("pinned") { "c" } else { "" }.into(),
            new_tools: if is("run") {
                NewTools::Run
            } else {
                NewTools::Wait
            },
            ..RemoteMcp::default()
        };
        let decision = Decision::of(&entry, "t", "1");
        json!({ "decision": decision, "open": decision.open() })
    });
}

#[test]
fn an_answer_holds_as_many_tools_as_its_model_says() {
    asked("fitting", |case| {
        let sizes: Vec<usize> = serde_json::from_value(case["sizes"].clone()).unwrap();
        fitting(sizes.into_iter(), number(case, "room") as usize).into()
    });
}

#[test]
fn the_danger_of_a_capability_is_settled_as_its_model_says() {
    asked("danger", |case| {
        let is = |name: &str| case[name] == true;
        let cap = |name: &str, signs: bool| Capability {
            id: name.into(),
            kind: match is("plugin") {
                true => CapabilityKind::Plugin,
                false => CapabilityKind::JustRecipe,
            },
            name: name.into(),
            description: String::new(),
            says: None,
            source: "justfile".into(),
            module: None,
            tags: vec![],
            danger: if signs { Danger::High } else { Danger::Medium },
            why: vec![],
            definition: Some(Definition {
                leads: vec!["other".into()],
                unread: if is("read") {
                    vec![]
                } else {
                    vec!["a part".into()]
                },
                ..Definition::file(b"1")
            }),
            unread_code: vec![],
            ruled: None,
            invocation: None,
        };
        let mut rules = BTreeMap::new();
        let rule = |level, sha256| Rule {
            level,
            why: "why".into(),
            sha256,
        };
        if is("raised") {
            rules.insert("other".to_string(), rule(Danger::High, None));
        }
        if let Ok(level) = serde_json::from_value(case["rule"].clone()) {
            let bound = case["bound"].as_u64().filter(|n| *n > 0);
            rules.insert(
                "own".into(),
                rule(level, bound.map(|n| hash(n.to_string()))),
            );
        }
        let mut caps = [cap("own", is("signs")), cap("other", false)];
        if is("code") {
            caps[0].unread_code = vec!["cargo test".into()];
        }
        let unread_code = is("strict").then_some(Danger::High);
        settle(&mut caps, &Dangers { unread_code, rules });
        let level = caps[0].danger;
        let permits = |elevated| {
            let modes = Modes {
                elevated,
                ..Modes::default()
            };
            modes.permit("own", level).is_ok()
        };
        json!({ "level": level, "closed": !permits(false), "elevated": permits(true) })
    });
}

/// A script in a folder, listed with another text than it has when it is called. One that is not read whole
/// goes on into a file outside the tree.
#[test]
fn a_call_begins_as_its_model_says() {
    let base = std::env::temp_dir().join(format!("weapon-begins-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("tree");
    std::fs::create_dir_all(root.join("scripts")).unwrap();
    std::fs::write(base.join("far.sh"), "echo far\n").unwrap();
    std::os::unix::fs::symlink(base.join("far.sh"), root.join("scripts/far.sh")).unwrap();
    let (file, id) = (root.join("scripts/a.sh"), "local-a-sh");
    asked("begins", |case| {
        let is = |name: &str| case[name] == true;
        let mut text = String::from(if is("signs") {
            "sudo true\n"
        } else {
            "echo one\n"
        });
        if !is("read") {
            text += "bash ./far.sh\n";
        }
        let mut cfg = Config {
            root: root.clone(),
            ..Config::default()
        };
        std::fs::write(&file, &text).unwrap();
        let listed = Registry::discover(&cfg);
        let made = listed.get(id).unwrap().definition.clone().unwrap();
        assert_eq!(made.unread.is_empty(), is("read"), "{made:?}");
        let sha = |name: &str| match number(case, name) {
            0 => None,
            1 => Some(made.sha256.clone()),
            _ => Some(hash("another")),
        };
        if let Ok(level) = serde_json::from_value(case["rule"].clone()) {
            let (why, sha256) = ("why".into(), sha("bound"));
            cfg.danger
                .rules
                .insert(id.into(), Rule { level, why, sha256 });
        }
        std::fs::write(&file, "echo before\n").unwrap();
        let listed = Registry::discover(&cfg);
        std::fs::write(&file, &text).unwrap();
        cfg.modes.elevated = is("elevated");
        let call = Invoke {
            id: id.into(),
            args: vec![],
            expect: sha("wanted"),
        };
        listed.judge(&cfg.modes, &call, None).is_ok().into()
    });
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_right_is_in_force_as_long_as_its_model_says() {
    let all = [
        ("1", "person", None, Some(1000)),
        ("2", "agent", Some("1"), None),
        ("3", "agent", Some("4"), Some(999)),
        ("4", "person", None, None),
    ];
    let time = |s: i64| DateTime::from_timestamp(s, 0).unwrap();
    let principals = all.map(|(id, kind, acts, until)| {
        json!({ "id": id, "kind": kind, "for": acts, "until": until.map(time) })
    });
    let cfg = Config {
        principals: serde_json::from_value(json!(principals)).unwrap(),
        ..Config::default()
    };
    asked("in_force", |case| {
        let who = case["id"].as_u64().map(|id| {
            let acts_for = Some(number(case, "acts_for")).filter(|n| *n > 0);
            let kind = match acts_for {
                Some(_) => Kind::Agent,
                None => Kind::Person,
            };
            Who {
                id: id.to_string(),
                kind,
                acts_for: acts_for.map(|n| n.to_string()),
            }
        });
        let now = time(number(case, "now") as i64);
        cfg.in_force_at(who.as_ref(), now).is_ok().into()
    });
}

#[test]
fn the_effect_of_a_tool_is_judged_as_its_model_says() {
    asked("effect", |case| {
        // An empty text is no hint, so it stands for an absent one.
        let hint = |name: &str| case[name].as_str().unwrap().parse::<bool>().ok();
        let tool = json!({ "annotations": {
            "readOnlyHint": hint("read_only"), "openWorldHint": hint("open_world") } });
        let effect = effect_of(&tool, serde_json::from_value(case["operator"].clone()).ok());
        json!({ "effect": effect, "runs": runs(effect, case["allowed"] == true) })
    });
}

#[test]
fn a_log_tells_of_a_provider_what_its_model_says() {
    let dir = std::env::temp_dir().join(format!("weapon-seen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let server = |n: u64| json!({ "name": n.to_string(), "url": "http://127.0.0.1:9/mcp" });
    let cfg: Config = serde_json::from_value(json!({ "root": dir,
        "audit_log": dir.join("audit.jsonl"), "federation": [server(1), server(2)] }))
    .unwrap();
    asked("seen", |case| {
        let lines: Vec<(u64, u64, u64)> = serde_json::from_value(case["log"].clone()).unwrap();
        let begun = |run: u64, whom: u64| {
            json!({ "action": "remote.call",
                "detail": { "remote": whom.to_string(), "run": run } })
            .to_string()
        };
        let whom = |run: u64| {
            lines
                .iter()
                .find(|l| l.0 == 0 && l.1 == run)
                .map_or(1, |l| l.2)
        };
        let text = |&(kind, run, asks): &(u64, u64, u64)| {
            let detail = match kind {
                0 => return begun(run, asks),
                1 => json!({}),
                2 => json!({ "error": "no answer" }),
                _ => return json!({ "action": "other", "detail": {} }).to_string(),
            };
            // The hash of a line takes in its end.
            let of = hash((begun(run, whom(run)) + "\n").as_bytes());
            json!({ "action": "end", "detail": detail, "of": of }).to_string()
        };
        let log: String = lines.iter().map(|l| text(l) + "\n").collect();
        std::fs::write(&cfg.audit_log, log).unwrap();
        let desk = Desk {
            cfg: &cfg,
            audit: Audit::new(&cfg.audit_log),
            caller: "test",
            gone: Default::default(),
            until: None,
        };
        let told = desk.run("providers", json!({})).unwrap();
        let all = told["providers"].as_array().unwrap();
        let one = all.iter().find(|p| p["name"] == "1").unwrap();
        json!({ "answered": one["answered"]["line"], "failed": one["failed"]["line"] })
    });
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_lookup_is_judged_as_its_model_says() {
    asked("asks", |case| {
        let hint = |name: &str| case[name].as_str().unwrap().parse::<bool>().ok();
        let tool = json!({ "annotations": {
            "readOnlyHint": hint("read_only"), "destructiveHint": hint("destructive") } });
        let operator = serde_json::from_value(case["operator"].clone()).ok();
        json!(asks(&tool, operator, case["named"] == true))
    });
}

#[test]
fn an_operation_begins_with_the_modes_its_model_says() {
    asked("needs", |case| {
        let mut cfg = Config::default();
        cfg.modes.introspect = case["introspect"] == true;
        cfg.modes.orchestrate = case["orchestrate"] == true;
        let needs = match case["shows"] == true {
            true => Needs::Introspect,
            false => Needs::Orchestrate,
        };
        needs.met(&cfg).is_ok().into()
    });
}

#[test]
fn the_scope_gate_answers_as_its_model() {
    asked("permits", |case| {
        let token = ScopeToken {
            ranges: ranges(case, "granted"),
            rate_pps: 100,
            deadline_s: 60,
            expires_at_s: 1000,
            nonce: "7".into(),
        };
        let request = Request {
            ranges: ranges(case, "asked"),
            rate_pps: number(case, "rate"),
            deadline_s: number(case, "deadline"),
            nonce: if case["same"] == true { "7" } else { "8" }.into(),
        };
        authorize(&token, &request, number(case, "now"))
            .is_ok()
            .into()
    });
}

#[test]
fn a_plan_is_compared_as_in_the_model() {
    asked("covers", |case| {
        let engagement: Engagement = serde_json::from_value(json!({
            "reference": "r", "targets": texts(case, "scope"), "ports": "80", "rate": 1,
            "seconds": 1, "expires": "2030-01-02T00:00:00Z",
        }))
        .unwrap();
        let action = Action {
            targets: texts(case, "scope"),
            exclude: texts(case, "excluded"),
            ports: "80".into(),
            rate: 1,
            seconds: 1,
            offline: false,
        };
        let now = "2030-01-01T00:00:00Z".parse().unwrap();
        let plan = Planned {
            steps: Vec::new(),
            ranges: texts(case, "planned"),
            ports: "80".into(),
            rate: 1.0,
            transmits: true,
            fingerprint: "f".into(),
        };
        let permit = engagement.permit(action, now).unwrap();
        permit.covers(&plan).is_ok().into()
    });
}

#[test]
fn two_scans_differ_as_in_the_model() {
    asked("changes", |case| {
        let seen = |name: &str| {
            let ports: Vec<u16> = serde_json::from_value(case[name].clone()).unwrap();
            let open = |port| Port {
                ip: Ipv4Addr::LOCALHOST.into(),
                port,
                proto: "tcp".into(),
            };
            Seen {
                open: ports.into_iter().map(open).collect(),
                ..Seen::default()
            }
        };
        let (opened, closed) = changes(&seen("before"), &seen("after"));
        let ports = |all: Vec<Port>| all.iter().map(|p| p.port).collect::<Vec<_>>();
        json!({ "opened": ports(opened), "closed": ports(closed) })
    });
}

#[test]
fn a_port_that_gave_no_answer_is_told_apart_as_in_the_model() {
    asked("unanswered", |case| {
        let list = |name: &str| -> Vec<u16> { serde_json::from_value(case[name].clone()).unwrap() };
        let seen = |open: &str, silent: &str| {
            let port = |port| Port {
                ip: Ipv4Addr::LOCALHOST.into(),
                port,
                proto: "tcp".into(),
            };
            let silent = list(silent).into_iter().map(|p| (p, p)).collect();
            Seen {
                open: list(open).into_iter().map(port).collect(),
                silent: [((Ipv4Addr::LOCALHOST.into(), "tcp".into()), silent)].into(),
                ..Seen::default()
            }
        };
        let before = seen("before", "silent_before");
        let after = seen("after", "silent_after");
        let (mut opened, mut closed) = changes(&before, &after);
        let unknown = unanswered(&before, &after, &mut opened, &mut closed);
        let ports = |all: Vec<Port>| all.iter().map(|p| p.port).collect::<Vec<_>>();
        json!({ "opened": ports(opened), "closed": ports(closed), "unanswered": ports(unknown) })
    });
}

/// The scanner of a case, with the names of federation/masscan.toml.
struct Scanner<'a>(&'a Value);

impl Caller for Scanner<'_> {
    fn check(&mut self, _: &str, _: &str) -> Result<(Effect, Danger), String> {
        Ok((Effect::Read, Danger::Low))
    }

    fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
        self.check(remote, tool)?;
        let of = |name: &str| number(self.0, name);
        let Some(from) = args["offset"].as_u64() else {
            return Ok(
                json!({ "state": "succeeded", "created": 5, "records": of("count"),
                "plan": { "ranges": [], "ports": "80", "transmits": true, "fingerprint": "f" } }),
            );
        };
        let behind = of("job").min(from + of("page"));
        let record = |n| json!({ "ip": Ipv4Addr::from(n as u32).to_string(), "port": 80, "proto": "tcp", "status": "open" });
        let next = (behind < of("job")).then(|| behind + of("skew"));
        let records: Vec<_> = (from..behind).map(record).collect();
        Ok(json!({ "records": records, "next": next, "total": of("total") }))
    }
}

#[test]
fn records_are_read_as_in_the_model() {
    let table = include_str!("../../../federation/masscan.toml");
    let scan: ScanTools = toml::from_str(table).unwrap();
    let at = scan.records.clone().unwrap();
    asked("read", |case| {
        let until = Instant::now() + MOST_TIME;
        let seen = read(&mut Scanner(case), "masscan", &scan, &at, "j", until);
        seen.ok().map(|seen| seen.open.len()).into()
    });
}

/// A handler that causes `each` more for every event that is not too deep, with no other bound in reach.
#[test]
fn one_event_leads_to_as_many_firings_as_in_the_model() {
    let dir = std::env::temp_dir().join(format!("weapon-cascade-{}", std::process::id()));
    asked("cascade", |case| {
        let (deep, each) = (number(case, "deep"), number(case, "each"));
        let script = format!(
            r#"on("*", |event| {{
                if event.depth < {deep} {{ for i in 0..{each} {{ emit("again", i); }} }}
            }});"#
        );
        let limits = Limits {
            depth: u32::MAX,
            per_minute: usize::MAX,
            cascade: number(case, "most") as usize,
            ..Limits::default()
        };
        let caller = Rc::new(RefCell::new(Scanner(&Value::Null)));
        let caller: Rc<RefCell<dyn Caller>> = caller;
        let audit = Audit::new(dir.join("audit.jsonl"));
        let mut reactor = Reactor::load(&script, caller, limits, false, audit).unwrap();
        let firings = reactor.dispatch(Event::new("scan", "record", Value::Null), 0);
        let (refused, made): (Vec<_>, Vec<_>) =
            firings.iter().partition(|f| f.verdict == Verdict::TooMany);
        let left: usize = refused.iter().map(|f| f.dropped).sum();
        json!({ "firings": made.len(), "left": left })
    });
    std::fs::remove_dir_all(dir).unwrap();
}

/// A scanner that is started again between two pages: the old list, then the new one behind the same cursor.
#[test]
fn a_loss_is_told_as_in_the_model() {
    struct Again(Vec<bool>, Vec<bool>, bool);
    impl Caller for Again {
        fn check(&mut self, _: &str, _: &str) -> Result<(Effect, Danger), String> {
            Ok((Effect::Read, Danger::Low))
        }
        fn call(&mut self, _: &str, _: &str, args: &Value) -> Result<Value, String> {
            let all = self.0.iter().chain(&self.1).filter(|record| **record);
            let Some(after) = args["after"].as_u64() else {
                return Ok(json!({ "state": "succeeded", "records": all.count() }));
            };
            let log = if self.2 { &self.1 } else { &self.0 };
            let of = |record: &bool| json!({ "type": if *record { "record" } else { "state" } });
            let told: Vec<_> = log.iter().skip(after as usize).map(of).collect();
            let finished = std::mem::replace(&mut self.2, true);
            let cursor = after + told.len() as u64;
            Ok(json!({ "cursor": cursor, "missed": 0, "finished": finished, "events": told }))
        }
    }
    let cfg: Config = toml::from_str(include_str!("../../../weapon.example.toml")).unwrap();
    // A page that is called full is followed by the next one at once.
    let page = 0;
    let table = cfg.job_events("masscan").unwrap().clone();
    let table = JobEvents { page, ..table };
    asked("loss", |case| {
        let list =
            |name: &str| -> Vec<bool> { serde_json::from_value(case[name].clone()).unwrap() };
        let mut scanner = Again(list("old"), list("new"), false);
        let mut heard = Heard::holding(number(case, "start"), Some(number(case, "held")));
        let mut read = |from| jobs::page(&mut scanner, "masscan", &table, "j", from);
        follow_from(&mut heard, &mut read, &mut |_, _| true).unwrap();
        let end = jobs::end(&mut scanner, &cfg, "masscan", "j", &heard).unwrap();
        end.lost.into()
    });
}

#[test]
fn a_job_is_followed_as_in_the_model() {
    asked("follow", |case| {
        let pages = case["pages"].as_array().unwrap();
        let (mut taken, mut kept) = (0, Vec::new());
        let mut heard = Heard::after(number(case, "cursor"));
        // One page more than the reader takes: the last one is lost with the socket.
        let mut sizes = pages.iter().map(|n| n.as_u64().unwrap()).chain([1]);
        let mut read = |from: u64| {
            let end = number(case, "log").min(from + sizes.next().unwrap());
            let told = from..end.max(from);
            Ok(Page {
                cursor: told.end,
                events: told
                    .map(|n| Event::new("scan", "record", json!(n)))
                    .collect(),
                finished: false,
                full: true,
                records: 0,
                missed: 0,
            })
        };
        let mut tell = |events: Vec<Event>, _: &Heard| {
            taken += 1;
            let whole = taken <= pages.len();
            kept.extend(events.into_iter().filter(|_| whole).map(|e| e.data));
            whole
        };
        let ended = follow_from(&mut heard, &mut read, &mut tell);
        assert_eq!((ended, heard.whole), (Ok(()), false));
        json!({ "kept": kept, "cursor": heard.cursor })
    });
}

/// The logs are written by weapon and edited as files, so the lock, the reading back and the hash take
/// part too.
#[test]
fn a_changed_log_is_found_as_its_model_says() {
    use weapon_core::audit::Audit;
    let path = std::env::temp_dir().join(format!("weapon-sealed-{}", std::process::id()));
    let audit = Audit::new(&path);
    // Another value in one line, where there is that line.
    let set = |log: &mut [String], at: usize, name: &str, to: Value| {
        for line in log.iter_mut().skip(at).take(1) {
            let mut told: Value = line.parse().unwrap();
            told[name] = to.clone();
            *line = format!("{told}\n");
        }
    };
    let write = |before: &[String], texts: &[u64]| -> Vec<String> {
        std::fs::write(&path, before.concat()).unwrap();
        texts
            .iter()
            .for_each(|text| audit.record("log", "test", json!(text)));
        let log = std::fs::read_to_string(&path).unwrap();
        log.split_inclusive('\n').map(String::from).collect()
    };
    asked("sealed", |case| {
        let (old, count) = (number(case, "old"), number(case, "count"));
        let before = |text| json!({ "action": "log", "detail": text }).to_string() + "\n";
        let before: Vec<String> = (0..old).map(before).collect();
        let texts: Vec<u64> = (old..old + count).collect();
        let mut log = write(&before, &texts);
        let noted = log[number(case, "noted") as usize].clone();
        let at = number(case, "at") as usize;
        match case["edit"].as_str().unwrap() {
            "none" => {}
            "change" => set(&mut log, at, "detail", 99.into()),
            "number" => set(&mut log, at, "n", 99.into()),
            "prev" => set(&mut log, at, "prev", "0".repeat(64).into()),
            "twice" => {
                set(&mut log, at, "detail", 99.into());
                set(&mut log, at + 2, "n", 99.into());
            }
            "remove" => drop(log.remove(at)),
            "repeat" => log.insert(at, log[at].clone()),
            "insert" => log.insert(at, "{\"action\":\"log\"}\n".into()),
            "begin" => log.insert(at, "{\"action\":\"log\",\"n\":1,\"prev\":null}\n".into()),
            "swap" if at + 1 < log.len() => log.swap(at, at + 1),
            "swap" => {}
            "cut" => log.truncate(at),
            "rewrite" => {
                let rest: Vec<u64> = (at as u64 + 1..old + count).collect();
                log = write(&log[..at], &rest);
            }
            other => panic!("no edit {other}"),
        }
        std::fs::write(&path, log.concat()).unwrap();
        let hash = weapon_core::library::hash(noted.as_bytes());
        let told = json!(audit.check(Some(&hash), &|| true).unwrap());
        let first = told["breaks"]["first"].as_array().unwrap();
        let breaks: Vec<&Value> = first.iter().map(|b| &b["line"]).collect();
        let whole = breaks.is_empty();
        let chained = told["lines"].as_u64().unwrap() - told["before"].as_u64().unwrap();
        let noted = &told["noted"];
        assert_eq!(noted["held"], !noted["line"].is_null());
        json!({ "breaks": breaks, "whole": whole, "chained": if whole { chained } else { 0 },
            "line": noted["line"], "from": noted["from"] })
    });
    std::fs::remove_file(&path).unwrap();
}
