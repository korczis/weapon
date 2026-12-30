//! What weapon does with its neighbours, once: HTTP, MCP and Rhai are derived from [`OPERATIONS`], and
//! the commands, written by hand, call the same entries. All four pass the same gates, because there
//! is one way in: [`Desk::run`].

use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::audit::Audit;
use crate::config::Config;
use crate::engagement::{Action, Engagement};
use crate::findings;
use crate::jobs;
use crate::library::Library;
use crate::remote::{Caller, Effect, Hub};

/// One operation: how it is called, what it takes and what it does.
#[derive(Serialize)]
pub struct Operation {
    pub name: &'static str,
    pub about: &'static str,
    pub effect: Effect,
    /// The JSON Schema of its input, with an example.
    #[serde(serialize_with = "called")]
    pub input: fn() -> Value,
    #[serde(skip)]
    run: fn(&Desk, Value) -> Result<Value, String>,
}

fn called<S: serde::Serializer>(input: &fn() -> Value, to: S) -> Result<S::Ok, S::Error> {
    input().serialize(to)
}

pub const OPERATIONS: [Operation; 6] = [
    Operation {
        name: "tools",
        about: "The tools a joined server publishes, what each does, and the hash of that contract",
        effect: Effect::Read,
        input: || {
            object(
                &["remote"],
                json!({ "remote": text("The server's name in the configuration") }),
                json!({ "remote": "waveglass" }),
            )
        },
        run: |desk, input| desk.tools(read(input)?),
    },
    Operation {
        name: "call",
        about: "Call a tool of a joined server; one that may reach the network is refused",
        effect: Effect::Change,
        input: || {
            object(
                &["remote", "tool"],
                json!({
                    "remote": text("The server's name in the configuration"),
                    "tool": text("The tool's name"),
                    "args": { "type": "object", "description": "The tool's own arguments" },
                }),
                json!({ "remote": "waveglass", "tool": "spectrum", "args": { "points": 128 } }),
            )
        },
        run: |desk, input| desk.call(read(input)?),
    },
    Operation {
        name: "scan",
        about: "Run one scan inside the engagement of the configuration, or only plan it",
        effect: Effect::Emit,
        input: || {
            let list = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "description": about });
            let action = json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["targets", "ports", "rate", "seconds"],
                "properties": {
                    "targets": list("IPv4 networks, ranges or addresses"),
                    "exclude": list("Addresses inside them to leave out"),
                    "ports": text("Such as 80,443,8000-8099,U:53"),
                    "rate": { "type": "integer", "description": "Packets per second" },
                    "seconds": { "type": "integer", "description": "The longest it may take" },
                    "offline": { "type": "boolean", "description": "Do everything except transmit" },
                },
            });
            object(
                &["remote", "action"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "action": action,
                    "plan": { "type": "boolean", "description": "Only say what it would do" },
                }),
                json!({ "remote": "masscan", "plan": true, "action": {
                    "targets": ["192.0.2.0/28"], "ports": "80,443", "rate": 100, "seconds": 60 } }),
            )
        },
        run: |desk, input| desk.scan(read(input)?),
    },
    Operation {
        name: "events",
        about: "One page of what a scan found, after a cursor",
        effect: Effect::Read,
        input: || {
            object(
                &["remote", "job"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "job": text("The job's id, from the answer of scan"),
                    "after": { "type": "integer", "description": "The cursor of the page before" },
                }),
                json!({ "remote": "masscan", "job": "j-1", "after": 0 }),
            )
        },
        run: |desk, input| desk.events(read(input)?),
    },
    Operation {
        name: "compare",
        about:
            "What opened and closed between two scans, and which hosts of the later answered alike (their texts are untrusted)",
        effect: Effect::Read,
        input: || {
            object(
                &["remote", "before", "after"],
                json!({
                    "remote": text("The scanner's name in the configuration"),
                    "before": text("The id of the earlier job"),
                    "after": text("The id of the later job"),
                }),
                json!({ "remote": "masscan", "before": "j-1", "after": "j-2" }),
            )
        },
        run: |desk, input| desk.compare(read(input)?),
    },
    Operation {
        name: "library",
        about: "Ask a library that runs inside weapon; the questions share its memory",
        effect: Effect::Read,
        input: || {
            object(
                &["name", "questions"],
                json!({
                    "name": text("The library's name in the configuration"),
                    "questions": { "type": "array", "items": {}, "description": "Asked in turn" },
                }),
                json!({ "name": "survey", "questions": [{ "op": "ask", "question": "emissions",
                    "args": {}, "here": 0 }] }),
            )
        },
        run: |desk, input| desk.library(read(input)?),
    },
];

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn object(required: &[&str], properties: Value, example: Value) -> Value {
    json!({ "type": "object", "additionalProperties": false, "required": required,
        "properties": properties, "examples": [example] })
}

fn read<T: serde::de::DeserializeOwned>(input: Value) -> Result<T, String> {
    serde_json::from_value(input).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tools {
    remote: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    remote: String,
    tool: String,
    #[serde(default)]
    args: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scan {
    remote: String,
    action: Action,
    #[serde(default)]
    plan: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Events {
    remote: String,
    job: String,
    #[serde(default)]
    after: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Compare {
    remote: String,
    before: String,
    after: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask {
    name: String,
    questions: Vec<Value>,
}

/// Runs operations for one caller. Every call connects anew. Blocking.
pub struct Desk<'a> {
    pub cfg: &'a Config,
    pub audit: Audit,
    pub caller: &'a str,
}

impl Desk<'_> {
    pub fn run(&self, name: &str, input: Value) -> Result<Value, String> {
        let known = OPERATIONS.iter().find(|o| o.name == name);
        let operation = known.ok_or_else(|| format!("no operation `{name}`"))?;
        (operation.run)(self, input)
    }

    fn hub(&self) -> Hub {
        Hub::new(self.cfg, self.audit.clone(), self.caller)
    }

    fn tools(&self, asked: Tools) -> Result<Value, String> {
        let mut hub = self.hub();
        let tools = hub.tools(&asked.remote)?;
        let contract = hub.contract(&asked.remote)?;
        Ok(json!({ "remote": asked.remote, "contract": contract, "tools": tools }))
    }

    fn call(&self, asked: Call) -> Result<Value, String> {
        let args = Value::Object(asked.args);
        self.hub().call(&asked.remote, &asked.tool, &args)
    }

    /// Judge the action by the engagement, then ask the scanner.
    fn scan(&self, asked: Scan) -> Result<Value, String> {
        let detail = json!({ "remote": asked.remote, "action": asked.action });
        let permit = Engagement::load(&self.cfg.engagement)
            .and_then(|e| e.permit(asked.action, chrono::Utc::now()))
            .map_err(|why| self.audit.refuse("scan", self.caller, detail, why))?;
        if asked.plan {
            let plan = self.hub().plan(&asked.remote, &permit)?;
            return Ok(json!(plan));
        }
        self.hub().scan(&asked.remote, permit)
    }

    fn events(&self, asked: Events) -> Result<Value, String> {
        let table = self.cfg.job_events(&asked.remote)?;
        let page = jobs::page(
            &mut self.hub(),
            &asked.remote,
            table,
            &asked.job,
            asked.after,
        )?;
        Ok(json!(page))
    }

    /// The difference stands also when the hosts cannot be grouped; `not_grouped` then says why.
    fn compare(&self, asked: Compare) -> Result<Value, String> {
        let (scan, at) = self.cfg.job_records(&asked.remote)?;
        if asked.before == asked.after {
            return Err("before and after name the same job".into());
        }
        let until = Instant::now() + findings::MOST_TIME;
        let mut hub = self.hub();
        let mut read = |job: &str| findings::read(&mut hub, &asked.remote, scan, at, job, until);
        let (before, after) = (read(&asked.before)?, read(&asked.after)?);
        let (opened, closed) = findings::changes(&before, &after);
        let mut caveats = findings::caveats(&before, &after);
        let opened = findings::first("opened", opened, &mut caveats);
        let closed = findings::first("closed", closed, &mut caveats);
        let by = self.cfg.groups.as_ref();
        let by = by.ok_or_else(|| String::from("the configuration names no library for groups"));
        let groups = by.and_then(|by| {
            findings::groups(&after, by, &mut |question| {
                let (name, questions) = (by.library.clone(), vec![question]);
                self.library(Ask { name, questions }).map(|a| a[0].clone())
            })
        });
        let (groups, not_grouped) = match groups {
            Ok(groups) => (groups, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        Ok(json!({
            "opened": opened, "closed": closed, "caveats": caveats,
            "groups": groups, "not_grouped": not_grouped,
        }))
    }

    fn library(&self, asked: Ask) -> Result<Value, String> {
        if !self.cfg.modes.orchestrate {
            let (detail, why) = (
                json!({ "library": asked.name }),
                "orchestrate mode is disabled",
            );
            return Err(self.audit.refuse("library.call", self.caller, detail, why));
        }
        let name = &asked.name;
        let entry = self.cfg.libraries.iter().find(|l| l.name == *name);
        let mut library = Library::open(entry.ok_or_else(|| {
            let names = crate::remote::known(self.cfg.libraries.iter().map(|l| &l.name));
            format!("no library `{name}`; {names} in `[[library]]`")
        })?)?;
        let mut answers = Vec::new();
        for question in &asked.questions {
            let detail = json!({ "library": name, "question": question });
            self.audit
                .write("library.call", self.caller, detail)
                .map_err(|e| format!("not asked, the audit log cannot be written: {e}"))?;
            answers.push(library.call(question)?);
        }
        Ok(answers.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RemoteMcp;
    use crate::library::tests as library;
    use crate::remote::tests::{hello, plan, reply, server, told, tools_of_a_scanner, usual, ALL};
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("weapon-desk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(cfg: &Config, name: &str, input: Value) -> Result<Value, String> {
        let audit = Audit::new(&cfg.audit_log);
        let caller = "test";
        Desk { cfg, audit, caller }.run(name, input)
    }

    /// A configuration with a scanner that lists its tools and then answers in turn.
    fn scanner(dir: &std::path::Path, answers: Vec<Value>) -> Config {
        let mut replies = hello();
        let mut tools = usual(&ALL);
        let events =
            json!({ "name": "masscan_jobs_events", "annotations": { "readOnlyHint": true } });
        let reads = ["masscan_jobs_get", "masscan_jobs_results"];
        let reads = reads.map(|n| json!({ "name": n, "annotations": { "readOnlyHint": true } }));
        let tools_told = tools["tools"].as_array_mut().unwrap();
        tools_told.push(events);
        tools_told.extend(reads);
        replies.push(reply(2, tools));
        for (id, answer) in (3..).zip(answers) {
            replies.push(reply(id, told(answer)));
        }
        let engagement = dir.join("engagement.toml");
        let grant = "reference = 'letter'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
                     seconds = 60\nexpires = '2999-01-01T00:00:00Z'";
        std::fs::write(&engagement, grant).unwrap();
        Config {
            engagement,
            audit_log: dir.join("audit.jsonl"),
            federation: vec![RemoteMcp {
                name: "m".into(),
                url: server(replies).0,
                allow: vec!["masscan_scan_start".into()],
                scan: Some(tools_of_a_scanner()),
                ..RemoteMcp::default()
            }],
            ..Config::default()
        }
    }

    fn asked(only: bool) -> Value {
        json!({ "remote": "m", "plan": only, "action": { "targets": ["192.0.2.0/25"],
            "ports": "80", "rate": 50, "seconds": 10 } })
    }

    #[test]
    fn a_server_is_read_and_called() {
        let dir = dir("read");
        let told = run(&scanner(&dir, vec![]), "tools", json!({ "remote": "m" })).unwrap();
        assert_eq!(told["tools"].as_array().unwrap().len(), 7);
        assert_eq!(told["contract"].as_str().unwrap().len(), 64);
        let input = json!({ "remote": "m", "tool": "masscan_scan_plan" });
        let answer = run(&scanner(&dir, vec![json!({ "n": 1 })]), "call", input).unwrap();
        assert_eq!(answer["n"], 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_scan_is_planned_run_and_told() {
        let dir = dir("scan");
        let planned = plan("192.0.2.0/25", "f");
        let cfg = scanner(&dir, vec![planned.clone()]);
        assert_eq!(run(&cfg, "scan", asked(true)).unwrap()["fingerprint"], "f");
        assert!(!std::fs::read_to_string(&cfg.audit_log)
            .unwrap()
            .contains("remote.emit"));
        let cfg = scanner(
            &dir,
            vec![planned.clone(), json!({ "id": "j", "plan": planned })],
        );
        assert_eq!(run(&cfg, "scan", asked(false)).unwrap()["id"], "j");
        let page = json!({ "cursor": 3, "finished": true, "events": [{ "type": "end" }] });
        let cfg = scanner(&dir, vec![page]);
        let told = run(&cfg, "events", json!({ "remote": "m", "job": "j" })).unwrap();
        assert_eq!(
            (&told["cursor"], &told["finished"]),
            (&json!(3), &json!(true))
        );
        assert_eq!(told["events"][0]["name"], "m.end");
        let cfg = scanner(&dir, vec![json!({})]);
        let lost = run(&cfg, "events", json!({ "remote": "m", "job": "j" }));
        assert!(lost.unwrap_err().contains("no cursor"));
        let mut outside = asked(false);
        outside["action"]["targets"] = json!(["203.0.113.0/24"]);
        assert!(run(&cfg, "scan", outside).unwrap_err().contains("outside"));
        let mut lost = cfg;
        lost.engagement = PathBuf::new();
        assert!(run(&lost, "scan", asked(true)).is_err());
        lost.federation[0].scan = None;
        let why = run(&lost, "events", json!({ "remote": "m", "job": "j" })).unwrap_err();
        assert!(why.contains("how m tells events"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Wherever weapon chooses the tool in order to read, a configuration that names one which
    /// changes the server is refused, also when `allow` lists it. Nothing is sent.
    #[test]
    fn no_reading_calls_a_tool_that_changes_the_server() {
        let dir = dir("reads");
        let wrong = "masscan_jobs_cancel";
        let refused = |set: &dyn Fn(&mut crate::config::ScanTools), name: &str, input: Value| {
            let job = json!({ "state": "succeeded", "created": 1, "records": 0, "plan": { "transmits": true,
                "ranges": ["192.0.2.0/24"], "ports": "80", "fingerprint": "f" } });
            let mut cfg = scanner(&dir, vec![job]);
            cfg.federation[0].allow.push(wrong.into());
            set(cfg.federation[0].scan.as_mut().unwrap());
            let why = if name == "list" {
                let mut watch = crate::jobs::Watch::new(&cfg, "m").unwrap();
                let mut hub = Hub::new(&cfg, Audit::new(&cfg.audit_log), "test");
                watch.step(&mut hub).unwrap_err()
            } else {
                run(&cfg, name, input).unwrap_err()
            };
            assert!(why.contains("does more than read"), "{name}: {why}");
        };
        let two = json!({ "remote": "m", "before": "a", "after": "b" });
        let one = json!({ "remote": "m", "job": "a" });
        let records =
            |s: &mut crate::config::ScanTools| s.records.as_mut().unwrap().tool = wrong.into();
        let job =
            |s: &mut crate::config::ScanTools| s.records.as_mut().unwrap().job_tool = wrong.into();
        let events =
            |s: &mut crate::config::ScanTools| s.events.as_mut().unwrap().tool = wrong.into();
        let list = |s: &mut crate::config::ScanTools| {
            let events = s.events.as_mut().unwrap();
            events.jobs.as_mut().unwrap().tool = wrong.into();
        };
        refused(&records, "compare", two.clone());
        refused(&job, "compare", two);
        refused(&events, "events", one);
        refused(&list, "list", Value::Null);
    }

    #[test]
    fn two_scans_are_compared_and_the_hosts_grouped() {
        let dir = dir("compare");
        let told = |ports: &[u16]| {
            let record =
                |p| json!({ "ip": "192.0.2.1", "port": p, "proto": "tcp", "status": "open" });
            let mut records: Vec<_> = ports.iter().map(record).collect();
            records
                .push(json!({ "ip": "192.0.2.2", "port": 80, "proto": "tcp", "status": "open" }));
            json!({ "records": records, "next": null, "total": records.len() })
        };
        let job = json!({ "state": "succeeded", "created": 1, "records": 2, "plan": { "transmits": true,
            "ranges": ["192.0.2.0/24"], "ports": "22,80", "fingerprint": "f" } });
        let answers = || vec![job.clone(), told(&[22]), job.clone(), told(&[80])];
        let input = json!({ "remote": "m", "before": "a", "after": "b" });
        let mut cfg = scanner(&dir, answers());
        let alone = run(&cfg, "compare", input.clone()).unwrap();
        assert_eq!(alone["opened"][0]["port"], 80);
        assert_eq!(alone["closed"][0]["port"], 22);
        assert_eq!(alone["caveats"], json!([]));
        let same = json!({ "remote": "m", "before": "a", "after": "a" });
        assert!(run(&cfg, "compare", same).unwrap_err().contains("same job"));
        assert!(alone["not_grouped"]
            .as_str()
            .unwrap()
            .contains("no library"));

        let answer = "{\"check\":true,\"output\":{\"comp\":[0,0,0]}}";
        let bytes = library::module(&library::FROM_ZERO, &library::answers(answer), false);
        let mut entry = library::entry(&bytes);
        entry.path = dir.join("l.wasm");
        std::fs::write(&entry.path, &bytes).unwrap();
        cfg = scanner(&dir, answers());
        cfg.groups = Some(crate::config::Groups {
            library: entry.name.clone(),
            capability: "components".into(),
            most_vertices: 9,
            most_edges: 9,
        });
        cfg.libraries = vec![entry];
        let both = run(&cfg, "compare", input.clone()).unwrap();
        assert_eq!(both["not_grouped"], Value::Null, "{both}");
        assert_eq!(
            both["groups"][0]["hosts"],
            json!(["192.0.2.1", "192.0.2.2"])
        );
        cfg.federation[0].scan = None;
        let why = run(&cfg, "compare", input).unwrap_err();
        assert!(why.contains("how m tells records"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_library_is_asked_and_every_question_is_logged() {
        let dir = dir("library");
        let bytes = library::module(&library::FROM_ZERO, &library::answers("{\"ok\":7}"), false);
        let mut entry = library::entry(&bytes);
        entry.path = dir.join("l.wasm");
        std::fs::write(&entry.path, &bytes).unwrap();
        let mut cfg = Config {
            libraries: vec![entry],
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        let twice = json!({ "name": "l", "questions": [{ "q": 1 }, { "q": 2 }] });
        let alone = run(&cfg, "library", twice.clone()).unwrap();
        assert_eq!(alone.as_array().unwrap().len(), 2);
        let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
        assert_eq!(log.matches("library.call").count(), 2);
        let other = json!({ "name": "x", "questions": [] });
        assert!(run(&cfg, "library", other)
            .unwrap_err()
            .contains("no library"));
        cfg.audit_log = dir.clone();
        assert!(run(&cfg, "library", twice.clone())
            .unwrap_err()
            .contains("not asked"));
        cfg.modes.orchestrate = false;
        assert!(run(&cfg, "library", twice)
            .unwrap_err()
            .contains("disabled"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_operation_describes_an_input_it_takes() {
        let cfg = Config::default();
        for operation in &OPERATIONS {
            let told = json!(operation);
            assert_eq!(told["name"], operation.name);
            let input = &told["input"];
            assert_eq!(input, &(operation.input)());
            // The example is understood: what fails is that nothing is configured.
            let why = run(&cfg, operation.name, input["examples"][0].clone()).unwrap_err();
            let taken = !why.contains("field") && !why.contains("invalid type");
            assert!(taken, "{why}");
            // Every property described is one it knows, and no other.
            let mut wrong = input["examples"][0].clone();
            wrong["surprise"] = 1.into();
            let why = run(&cfg, operation.name, wrong).unwrap_err();
            let known = input["properties"].as_object().unwrap();
            assert!(why.contains("surprise"), "{why}");
            let all = known.keys().all(|k| why.contains(&format!("`{k}`")));
            assert!(all, "{why}");
        }
        assert!(run(&cfg, "nope", json!({}))
            .unwrap_err()
            .contains("no operation"));
    }
}
