//! Each operation as a caller asks for it, through [`Desk::run`]: its input is read, the modes and the right
//! are judged, it is done, and the lines of the log are written. What it works on has the size in the name.
//!
//! An operation that asks another program is measured with a stand-in inside this process, which has its answer
//! ready. So the time is weapon's own share, and says nothing about the program or the network.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use criterion::{BatchSize, Criterion};
use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::config::RemoteMcp;
use weapon_core::library::hash;
use weapon_core::lookup::Lookups;
use weapon_core::manifest::Manifest;
use weapon_core::operations::Desk;
use weapon_core::transport::{Locals, Transport};
use weapon_core::Config;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-bench-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn ask(cfg: &Config, name: &str, input: &Value) -> Value {
    let desk = Desk {
        cfg,
        audit: Audit::new(&cfg.audit_log),
        caller: "bench",
        gone: Arc::default(),
        until: None,
    };
    let told = desk.run(name, input.clone());
    told.unwrap_or_else(|why| panic!("{name}: {why}"))
}

/// A server inside this process that knows one scanner's jobs, each of a thousand records.
struct Scanner(Arc<Value>);

impl Transport for Scanner {
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        Ok(match method {
            "tools/list" => self.0["list"].clone(),
            "tools/call" => {
                let (tool, args) = (params["name"].as_str().unwrap(), &params["arguments"]);
                let mut answer = self.0["answers"][tool].clone();
                let from = args["offset"].as_u64().unwrap_or(0) as usize;
                if let Some(records) = answer["records"].as_array_mut() {
                    records.drain(..from);
                    records.truncate(args["limit"].as_u64().unwrap() as usize);
                    let end = from + records.len();
                    answer["next"] = json!((end < 1000).then_some(end));
                }
                json!({ "content": [], "structuredContent": answer })
            }
            _ => json!({}),
        })
    }
}

/// A scanner with 200 tools, 1000 jobs, and 1000 records and 500 events in each of them.
fn scanner() -> Arc<Value> {
    let plan = json!({ "ranges": ["192.0.2.0/24"], "ports": "80", "rate": 50, "transmits": true,
        "fingerprint": "f", "refusal": null, "steps": [] });
    let many = |n: usize, one: &dyn Fn(usize) -> Value| (0..n).map(one).collect::<Vec<_>>();
    let ip = |n: usize| std::net::Ipv4Addr::from(0xc000_0200 + n as u32 % 250);
    let jobs = many(
        1000,
        &|n| json!({ "id": format!("j{n}"), "state": "succeeded", "created": n, "records": 1000, "plan": plan }),
    );
    let record = |n| json!({ "ip": ip(n), "port": 80 + n / 250, "proto": "tcp", "status": "open" });
    let events = many(500, &|n| json!({ "type": "record", "data": record(n) }));
    let answers = json!({
        "masscan_scan_plan": plan,
        "masscan_scan_start": { "id": "j1", "plan": plan },
        "masscan_jobs_cancel": { "id": "j1", "state": "cancelled" },
        "masscan_jobs_list": { "jobs": jobs, "next": null },
        "masscan_jobs_get": { "state": "succeeded", "created": 1, "records": 1000, "plan": plan },
        "masscan_jobs_results": { "records": many(1000, &record), "total": 1000, "next": null },
        "masscan_jobs_events": { "cursor": 500, "missed": 0, "finished": true, "events": events },
        "read_much": { "values": many(10_000, &|n| json!(n)) },
    });
    // What federation/masscan.toml calls the parts of a scan.
    let takes = "range exclude ports rate deadline-seconds offline idempotency-key label";
    let takes = takes.split(' ').map(|name| (name.to_string(), json!({})));
    let schema = json!({ "properties": takes.collect::<serde_json::Map<_, _>>() });
    let named = answers.as_object().unwrap().keys().map(|name| {
        let reads = !["masscan_scan_start", "masscan_jobs_cancel"].contains(&name.as_str());
        let sends = name == "masscan_scan_start";
        json!({ "name": name, "inputSchema": schema,
            "annotations": { "readOnlyHint": reads, "openWorldHint": sends, "destructiveHint": !reads } })
    });
    let others = (answers.as_object().unwrap().len()..200).map(|n| {
        json!({ "name": format!("tool_{n}"), "description": "One of many", "inputSchema": {},
            "annotations": { "readOnlyHint": true, "openWorldHint": false } })
    });
    let tools: Vec<_> = named.chain(others).collect();
    Arc::new(json!({ "list": { "tools": tools }, "answers": answers }))
}

/// A configuration with that scanner, and an engagement that leaves out a thousand addresses.
fn joined(dir: &Path) -> Config {
    let without: Vec<_> = (0..1000)
        .map(|n| format!("198.18.{}.{}", n / 250, n % 250))
        .collect();
    let grant = format!(
        "reference = 'bench'\ntargets = ['192.0.2.0/24', '198.18.0.0/15']\nexclude = {}\nports = '80'\n\
         rate = 100\nseconds = 60\nexpires = '2999-01-01T00:00:00Z'",
        json!(without)
    );
    fs::write(dir.join("engagement.toml"), grant).unwrap();
    let (mut locals, known) = (Locals::default(), scanner());
    let open = move |_: &RemoteMcp, _: &str, _: &Audit| -> Result<Box<dyn Transport>, String> {
        Ok(Box::new(Scanner(known.clone())))
    };
    locals.add("bench", Arc::new(open));
    Config {
        root: dir.join("root"),
        engagement: dir.join("engagement.toml"),
        audit_log: dir.join("audit.jsonl"),
        locals,
        federation: vec![RemoteMcp {
            name: "m".into(),
            url: "local:bench".into(),
            allow: ["masscan_scan_start", "masscan_jobs_cancel"]
                .map(String::from)
                .into(),
            scan: Some(
                toml::from_str(include_str!("../../../../federation/masscan.toml")).unwrap(),
            ),
            ..RemoteMcp::default()
        }],
        ..Config::default()
    }
}

/// What is asked of a joined server, which answers at once.
fn neighbours(c: &mut Criterion) {
    let dir = folder("joined");
    let cfg = joined(&dir);
    let (whole, job) = (
        json!({ "remote": "m" }),
        json!({ "remote": "m", "job": "j1" }),
    );
    let much = json!({ "remote": "m", "tool": "read_much" });
    let action = json!({ "targets": ["192.0.2.0/24"], "ports": "80", "rate": 50, "seconds": 10 });
    let scan = json!({ "remote": "m", "action": action });
    let two = json!({ "remote": "m", "before": "j1", "after": "j2" });
    let script = "on(\"m.record\", #{}, |event| log(event.data.ip));";
    let react = json!({ "remote": "m", "job": "j1", "script": script });
    c.bench_function("operation_tools_200", |b| {
        b.iter(|| ask(&cfg, "tools", &whole))
    });
    let words = json!({ "words": "tool_199" });
    c.bench_function("operation_find_tools_200", |b| {
        b.iter(|| ask(&cfg, "find_tools", &words))
    });
    let id = json!({ "tools": ["m/tool_199"] });
    c.bench_function("operation_read_tools_200", |b| {
        b.iter(|| ask(&cfg, "read_tools", &id))
    });
    c.bench_function("operation_call_10000_values", |b| {
        b.iter(|| ask(&cfg, "call", &much))
    });
    c.bench_function("operation_scan_without_1000_addresses", |b| {
        b.iter(|| ask(&cfg, "scan", &scan))
    });
    c.bench_function("operation_jobs_1000", |b| {
        b.iter(|| ask(&cfg, "jobs", &whole))
    });
    c.bench_function("operation_records_page_of_1000", |b| {
        b.iter(|| ask(&cfg, "records", &job))
    });
    c.bench_function("operation_engagement_1000_exclusions", |b| {
        b.iter(|| ask(&cfg, "engagement", &json!({})))
    });
    c.bench_function("operation_stop_one_job", |b| {
        b.iter(|| ask(&cfg, "stop", &job))
    });
    c.bench_function("operation_events_page_of_500", |b| {
        b.iter(|| ask(&cfg, "events", &job))
    });
    c.bench_function("operation_compare_1000_and_1000", |b| {
        b.iter(|| ask(&cfg, "compare", &two))
    });
    // One event leads to as many firings as it may, and every one of them runs.
    let follow = "on(\"local.a\", |event| log(event.name)); ".repeat(25);
    let feeds = "on(\"m.record\", |event| { for i in 0..20 { emit(\"a\", i); } });";
    let cascade = json!({ "remote": "m", "job": "j1", "script": follow + feeds });
    c.bench_function("operation_react_cascade_of_500", |b| {
        b.iter(|| ask(&cfg, "react", &cascade))
    });
    c.bench_function("operation_react_500_events", |b| {
        b.iter(|| ask(&cfg, "react", &react))
    });
    fs::remove_dir_all(dir).unwrap();
}

/// A library in the binary format that gives every question the same short answer: `alloc` answers 1024, `free`
/// does nothing, and `ask` answers 0, where the answer stands with its length.
fn library(dir: &Path) -> Value {
    let size = |n: usize| vec![u8::try_from(n).ok().filter(|n| *n < 0x80).unwrap()];
    let section = |id: u8, items: &[Vec<u8>]| {
        let inner = [size(items.len()), items.concat()].concat();
        [vec![id], size(inner.len()), inner].concat()
    };
    let name = |text: &str| [size(text.len()), text.as_bytes().to_vec()].concat();
    let code = |body: &[u8]| [size(body.len() + 2), vec![0], body.to_vec(), vec![0x0b]].concat();
    let (answer, number) = (br#"{"ok":1}"#, 0x7f);
    let data = [&(answer.len() as u32).to_le_bytes()[..], &answer[..]].concat();
    let exports = [
        ("memory", 2, 0),
        ("wg_alloc", 0, 0),
        ("wg_free", 0, 1),
        ("ask", 0, 2),
    ];
    let bytes = [
        b"\0asm\x01\0\0\0".to_vec(),
        section(
            1,
            &[
                vec![0x60, 1, number, 1, number],
                vec![0x60, 2, number, number, 0],
                vec![0x60, 2, number, number, 1, number],
            ],
        ),
        section(3, &[vec![0], vec![1], vec![2]]),
        section(5, &[vec![0, 1]]),
        section(
            7,
            &exports.map(|(n, kind, at)| [name(n), vec![kind, at]].concat()),
        ),
        section(
            10,
            &[code(&[0x41, 0x80, 0x08]), code(&[]), code(&[0x41, 0])],
        ),
        section(
            11,
            &[[vec![0, 0x41, 0, 0x0b], size(data.len()), data].concat()],
        ),
    ]
    .concat();
    fs::write(dir.join("l.wasm"), &bytes).unwrap();
    json!({ "name": "l", "path": dir.join("l.wasm"), "entry": "ask", "alloc": "wg_alloc",
        "free": "wg_free", "sha256": hash(&bytes) })
}

/// What weapon does alone: a library, the log, and the definitions of a tree.
fn alone(c: &mut Criterion) {
    let dir = folder("alone");
    let root = super::synthetic_tree(50);
    let mut cfg = Config {
        root: root.clone(),
        audit_log: dir.join("audit.jsonl"),
        libraries: vec![serde_json::from_value(library(&dir)).unwrap()],
        ..Config::default()
    };
    let many: Vec<_> = (0..100).map(|n| json!({ "n": n })).collect();
    let questions = json!({ "name": "l", "questions": many });
    c.bench_function("operation_library_100_questions", |b| {
        b.iter(|| ask(&cfg, "library", &questions))
    });
    c.bench_function("operation_manifest_50_crates", |b| {
        b.iter(|| ask(&cfg, "manifest", &json!({})))
    });
    let before = json!({ "before": Manifest::of(&cfg).unwrap() });
    c.bench_function("operation_drift_50_crates", |b| {
        b.iter(|| ask(&cfg, "drift", &before))
    });
    cfg.audit_log = dir.join("long.jsonl");
    let log = Audit::new(&cfg.audit_log);
    (0..10_000).for_each(|n| log.record("bench", "bench", json!({ "n": n })));
    c.bench_function("operation_audit_10000_lines", |b| {
        b.iter(|| ask(&cfg, "audit", &json!({})))
    });
    c.bench_function("operation_providers_10000_lines", |b| {
        b.iter(|| ask(&cfg, "providers", &json!({})))
    });
    fs::remove_dir_all(dir).unwrap();
    fs::remove_dir_all(root).unwrap();
}

/// A case with a text of 200 lines and a statement on each.
struct Grown {
    cfg: Config,
    id: String,
    used: Cell<usize>,
}

impl Grown {
    fn new(dir: &Path) -> Self {
        // The answer of a passive program, ready at once.
        let lines: Vec<_> = (0..1000)
            .map(|n| json!({ "channel": "stdout", "text": format!("line {n}") }))
            .collect();
        let found =
            json!({ "tool": "whois", "findings": [], "lines": lines, "code": 0, "cut": null });
        let cfg = Config {
            root: dir.join("root"),
            audit_log: dir.join("first/audit.jsonl"),
            intake: dir.join("intake"),
            asks: Lookups::new(Arc::new(move |_| Ok(found.clone()))),
            ..Config::default()
        };
        let opened = json!({ "title": "t", "question": "q", "client": "c", "synthetic": true });
        let id = ask(&cfg, "open_case", &opened)["case"]
            .as_str()
            .unwrap()
            .to_string();
        let text: String = (1..=200).map(|n| format!("line {n}\n")).collect();
        let one =
            json!({ "case": id, "name": "n", "media": "text/plain", "source": "s", "text": text });
        ask(&cfg, "add_evidence", &one);
        for n in 1..=200 {
            ask(&cfg, "state", &statement(&id, n));
        }
        let used = Cell::new(0);
        Self { cfg, id, used }
    }

    /// The same case in a folder of its own, so that what changes it always finds the same size.
    fn copy(&self) -> Config {
        fn all(from: &Path, to: &Path) {
            fs::create_dir_all(to).unwrap();
            for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
                let to = to.join(entry.file_name());
                match entry.file_type().unwrap().is_dir() {
                    true => all(&entry.path(), &to),
                    false => drop(fs::copy(entry.path(), to).unwrap()),
                }
            }
        }
        self.used.set(self.used.get() + 1);
        let mut cfg = self.cfg.clone();
        let from = self.cfg.audit_log.parent().unwrap();
        // The cases lie beside the log, whose lines of before are not copied.
        let to = from.with_file_name(format!("copy-{}", self.used.get()));
        all(
            &from.join("audit.jsonl.cases"),
            &to.join("audit.jsonl.cases"),
        );
        cfg.audit_log = to.join("audit.jsonl");
        cfg
    }

    /// Time one operation that changes the case, each time on a copy of it. The copy goes away unmeasured.
    fn change(&self, b: &mut criterion::Bencher, name: &str, rest: Value) {
        let mut input = rest;
        input["case"] = json!(self.id);
        let once = |cfg: Config| {
            ask(&cfg, name, &input);
            Used(cfg.audit_log.parent().unwrap().into())
        };
        b.iter_batched(|| self.copy(), once, BatchSize::PerIteration);
    }
}

/// A copy that was used. criterion drops it after it stopped the time.
struct Used(PathBuf);

impl Drop for Used {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn statement(case: &str, line: usize) -> Value {
    json!({ "case": case, "kind": "claim", "text": "It is so", "by": "b",
        "facts": { "standing": "source" }, "supports": [format!("a1#L{line}")] })
}

/// The mail that `read_evidence` takes apart.
const MAIL: &str =
    "From: a@example.com\nTo: b@example.com\nSubject: s\nContent-Type: text/plain\n\n";

/// What is done with a case of 200 statements.
fn cases(c: &mut Criterion) {
    let dir = folder("cases");
    let grown = Grown::new(&dir);
    let (cfg, one) = (&grown.cfg, json!({ "case": grown.id }));
    let text = json!({ "case": grown.id, "artifact": "a1" });
    c.bench_function("operation_cases_200_statements", |b| {
        b.iter(|| ask(cfg, "cases", &json!({})))
    });
    c.bench_function("operation_case_200_statements", |b| {
        b.iter(|| ask(cfg, "case", &one))
    });
    c.bench_function("operation_evidence_200_lines", |b| {
        b.iter(|| ask(cfg, "evidence", &text))
    });
    c.bench_function("operation_report_200_statements", |b| {
        b.iter(|| ask(cfg, "report", &one))
    });
    let bytes = "x".repeat(1 << 20);
    let add = json!({ "name": "m", "media": "text/plain", "source": "s", "text": bytes });
    c.bench_function("operation_add_evidence_1_mebibyte", |b| {
        grown.change(b, "add_evidence", add.clone())
    });
    let asked = json!({ "source": "r", "asked": "q", "outcome": "unavailable",
        "at": "2026-05-04", "by": "b" });
    c.bench_function("operation_source_200_statements", |b| {
        grown.change(b, "source", asked.clone())
    });
    let state = statement("", 7);
    c.bench_function("operation_state_200_statements", |b| {
        grown.change(b, "state", state.clone())
    });
    let judged = json!({ "item": "c1", "to": "confirmed", "by": "r", "why": "read" });
    c.bench_function("operation_review_200_statements", |b| {
        grown.change(b, "review", judged.clone())
    });
    let whois =
        json!({ "operation": "lookup", "input": { "tool": "whois", "target": "example.com" } });
    c.bench_function("operation_gather_1000_lines", |b| {
        grown.change(b, "gather", whois.clone())
    });
    let moved = json!({ "act": "verified", "by": "b", "why": "w" });
    c.bench_function("operation_handle_200_statements", |b| {
        grown.change(b, "handle", moved.clone())
    });
    let sent = json!({ "by": "b", "why": "w" });
    c.bench_function("operation_export_case_200_statements", |b| {
        grown.change(b, "export_case", sent.clone())
    });
    c.bench_function("operation_forget_case_200_statements", |b| {
        grown.change(b, "forget_case", json!({ "title": "t" }))
    });
    let mail = format!("{MAIL}{}", "a line of it\n".repeat(1000));
    let mail = json!({ "case": grown.id, "name": "m.eml", "media": "message/rfc822", "source": "s", "text": mail });
    let mail = ask(cfg, "add_evidence", &mail)["id"].clone();
    c.bench_function("operation_read_evidence_1000_lines", |b| {
        grown.change(
            b,
            "read_evidence",
            json!({ "artifact": mail, "reader": "mail" }),
        )
    });
    fs::create_dir_all(&cfg.intake).unwrap();
    fs::write(cfg.intake.join("disk.raw"), vec![7; 8 << 20]).unwrap();
    let disk = json!({ "name": "disk.raw", "kind": "handed_over", "source": "s", "by": "b" });
    c.bench_function("operation_take_over_8_mebibytes", |b| {
        grown.change(b, "take_over", disk.clone())
    });
    let mut first = disk.clone();
    first["case"] = json!(grown.id);
    let taken = ask(cfg, "take_over", &first)["id"].clone();
    let copy = json!({ "artifact": taken, "by": "b", "why": "w" });
    c.bench_function("operation_working_copy_8_mebibytes", |b| {
        grown.change(b, "working_copy", copy.clone())
    });
    fs::remove_dir_all(dir).unwrap();
}

pub fn bench(c: &mut Criterion) {
    neighbours(c);
    alone(c);
    cases(c);
}
