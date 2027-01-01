//! Benchmarks for the hot paths: slug generation, discovery over a synthetic
//! tree, registry filtering, and the Rhai editor: parsing a script and running one that talks.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use criterion::{criterion_group, criterion_main, Criterion};
use weapon_core::audit::Audit;
use weapon_core::capability::{slug, Danger};
use weapon_core::config::{ScanTools, ScriptLimits};
use weapon_core::engagement::{Action, Engagement, Planned};
use weapon_core::findings::{changes, groups, read, Port, Seen, MOST_TIME};
use weapon_core::library::{hash, Library};
use weapon_core::operations::Desk;
use weapon_core::registry::Filter;
use weapon_core::remote::{Caller, Effect};
use weapon_core::rhai_engine::{check, run, By};
use weapon_core::transport::Transport;
use weapon_core::{Config, Registry, RemoteMcp};

fn synthetic_tree(crates: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-bench-{}-{crates}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for i in 0..crates {
        let c = dir.join(format!("crate{i}/src"));
        fs::create_dir_all(&c).unwrap();
        fs::write(
            c.parent().unwrap().join("justfile"),
            "build:\n\techo b\ntest:\n\techo t\n",
        )
        .unwrap();
        fs::write(
            c.parent().unwrap().join("Cargo.toml"),
            format!("[package]\nname = \"crate{i}\"\nversion = \"0.1.0\"\n"),
        )
        .unwrap();
        fs::write(c.join("main.rs"), "fn main() {}\n").unwrap();
    }
    dir
}

fn bench_slug(c: &mut Criterion) {
    c.bench_function("slug", |b| {
        b.iter(|| slug(&["module", "Some Label", "just", "a-recipe-Name"]))
    });
}

fn bench_discover(c: &mut Criterion) {
    let root = synthetic_tree(50);
    let cfg = Config {
        root: root.clone(),
        max_depth: 4,
        ..Config::default()
    };
    c.bench_function("discover_50_crates", |b| {
        b.iter(|| Registry::discover(&cfg).len())
    });
    let _ = fs::remove_dir_all(&root);
}

fn bench_filter(c: &mut Criterion) {
    let root = synthetic_tree(50);
    let cfg = Config {
        root: root.clone(),
        max_depth: 4,
        ..Config::default()
    };
    let reg = Registry::discover(&cfg);
    c.bench_function("filter_query", |b| {
        b.iter(|| {
            reg.list(&Filter {
                query: Some("build".into()),
                ..Default::default()
            })
            .len()
        })
    });
    let _ = fs::remove_dir_all(&root);
}

/// The editor parses the whole script after a pause in typing: 200 lines here.
fn bench_check(c: &mut Criterion) {
    let script = "let x = invoke(\"a\", [`b${1 + 2}`]);\n".repeat(200);
    c.bench_function("rhai_check_200_lines", |b| {
        b.iter(|| check(&ScriptLimits::default(), &script, Default::default()))
    });
}

/// What telling every event costs a run: 1000 printed lines.
fn bench_run(c: &mut Criterion) {
    let cfg = Config::default();
    let reg = std::sync::Arc::new(Registry::new(vec![]));
    let audit = Audit::new(std::env::temp_dir().join("weapon-bench-audit.jsonl"));
    let script = "for i in 0..1000 { print(i) }";
    c.bench_function("rhai_run_1000_events", |b| {
        b.iter(|| {
            let (reg, audit) = (reg.clone(), audit.clone());
            run(&cfg, reg, audit, script, By::new("bench"), |e| {
                std::hint::black_box(e);
            })
        })
    });
}

/// A line of the audit log, as every call writes one before its start: by one writer, and 800 lines by
/// eight at once.
fn bench_audit(c: &mut Criterion) {
    let path = std::env::temp_dir().join(format!("weapon-bench-log-{}", std::process::id()));
    let _ = fs::remove_file(&path);
    let audit = Audit::new(&path);
    let detail = || serde_json::json!({ "id": "local-root-just-test", "args": [] });
    c.bench_function("audit_line", |b| {
        b.iter(|| audit.write("invoke", "bench", detail()).unwrap())
    });
    c.bench_function("audit_800_lines_by_8", |b| {
        b.iter(|| {
            std::thread::scope(|all| {
                for _ in 0..8 {
                    all.spawn(|| (0..100).for_each(|_| audit.record("invoke", "bench", detail())));
                }
            })
        })
    });
    // Not there when only another benchmark was asked for.
    let _ = fs::remove_file(&path);
}

/// What the gate costs one scan: judge the action, then compare the scanner's plan with it. Both
/// pass, so every limit is read.
fn bench_permit(c: &mut Criterion) {
    let engagement: Engagement =
        toml::from_str(include_str!("../../../engagement.example.toml")).unwrap();
    let now = engagement.expires - chrono::TimeDelta::days(1);
    let action = Action {
        targets: vec![engagement.targets[0].clone()],
        exclude: vec![],
        ports: engagement.ports.clone(),
        rate: engagement.rate,
        seconds: engagement.seconds,
        offline: false,
    };
    let plan = Planned {
        transmits: true,
        // The network without the one address that the example excludes.
        ranges: vec!["192.0.2.0".into(), "192.0.2.2-192.0.2.255".into()],
        ports: action.ports.clone(),
        rate: action.rate as f64,
        fingerprint: "f".into(),
        steps: vec![],
    };
    let permit = engagement.permit(action.clone(), now).unwrap();
    permit.covers(&plan).unwrap();
    c.bench_function("engagement_permit_and_cover", |b| {
        b.iter(|| {
            engagement
                .permit(action.clone(), now)
                .map(|p| p.covers(&plan))
        })
    });
}

/// The difference of two scans of 10,000 open ports each, half of them the same.
fn bench_changes(c: &mut Criterion) {
    let scan = |from: u32| Seen {
        open: (from..from + 10_000)
            .map(|n| Port {
                ip: std::net::Ipv4Addr::from(0xc000_0200 + n / 4).into(),
                port: 80 + (n % 4) as u16,
                proto: "tcp".into(),
            })
            .collect(),
        ..Seen::default()
    };
    let (before, after) = (scan(0), scan(5_000));
    c.bench_function("findings_changes_10000", |b| {
        b.iter(|| changes(&before, &after))
    });
}

/// A scanner that answers one job of 10,000 records, page by page, without a network.
struct Job(Vec<serde_json::Value>);

impl Caller for Job {
    fn check(&mut self, _: &str, _: &str) -> Result<(Effect, Danger), String> {
        Ok((Effect::Read, Danger::Low))
    }
    fn call(
        &mut self,
        _: &str,
        _: &str,
        args: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let Some(from) = args["offset"].as_u64() else {
            return Ok(
                serde_json::json!({ "state": "succeeded", "created": 1, "records": self.0.len(),
                "plan": { "ranges": [], "ports": "", "fingerprint": "", "transmits": true } }),
            );
        };
        let end = self
            .0
            .len()
            .min((from + args["limit"].as_u64().unwrap()) as usize);
        let next = (end < self.0.len()).then_some(end);
        Ok(
            serde_json::json!({ "records": self.0[from as usize..end], "next": next,
            "total": self.0.len() }),
        )
    }
}

/// Reading a scan of 10,000 records, a quarter of them certificates, and grouping 300 hosts with a
/// stand-in for the library: what weapon itself costs around its neighbours.
fn bench_read_and_group(c: &mut Criterion) {
    let scan: ScanTools = toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap();
    let by = toml::from_str(include_str!("../../../federation/algoglyph.toml")).unwrap();
    let at = scan.records.clone().unwrap();
    let job = |hosts: u32, count: u32| {
        Job((0..count)
            .map(|n| {
                let ip = std::net::Ipv4Addr::from(0xc000_0200 + n % hosts);
                match n % 4 {
                    0 => serde_json::json!({ "ip": ip, "port": 443, "proto": "tcp",
                        "service": "X509", "banner": format!("{:0>1500}", n % 50) }),
                    kind => serde_json::json!({ "ip": ip, "port": 80 + kind, "proto": "tcp",
                        "status": "open" }),
                }
            })
            .collect())
    };
    let see = |job: &mut Job| {
        let until = std::time::Instant::now() + MOST_TIME;
        read(job, "masscan", &scan, &at, "j", until).unwrap()
    };
    let mut many = job(2_500, 10_000);
    c.bench_function("findings_read_10000", |b| b.iter(|| see(&mut many)));
    let few = see(&mut job(300, 300));
    // The right answer is found once, so the measurement is weapon's own work.
    let mut told = None;
    let mut answer = |question: serde_json::Value| {
        let comp = told.get_or_insert_with(|| {
            let input = &question["input"];
            let mut comp: Vec<u64> = (0..input["vertices"].as_u64().unwrap()).collect();
            let edges: Vec<(usize, usize)> =
                serde_json::from_value(input["edges"].clone()).unwrap();
            for _ in 0..comp.len() {
                for (a, b) in &edges {
                    let least = comp[*a].min(comp[*b]);
                    (comp[*a], comp[*b]) = (least, least);
                }
            }
            comp
        });
        Ok(serde_json::json!({ "check": true, "output": { "comp": comp } }))
    };
    c.bench_function("findings_groups_300", |b| {
        b.iter(|| groups(&few, &by, &mut answer).unwrap())
    });
}

/// One frame into waveglass's survey library, when scripts/neighbours.sh has built it.
fn bench_library(c: &mut Criterion) {
    let Ok(path) = std::env::var("WEAPON_WAVEGLASS_SURVEY") else {
        eprintln!(
            "library_survey_frame_1024: SKIPPED, WEAPON_WAVEGLASS_SURVEY names no survey.wasm"
        );
        return;
    };
    let entry = serde_json::json!({ "name": "survey", "entry": "wg_call", "alloc": "wg_alloc", "free": "wg_free",
        "sha256": hash(&fs::read(&path).unwrap()), "path": path,
        "begin": { "op": "begin", "bands": [] } });
    let mut survey = Library::open(&serde_json::from_value(entry).unwrap()).unwrap();
    let mut t = 0.0;
    c.bench_function("library_survey_frame_1024", |b| {
        b.iter(|| {
            t += 1.0;
            let frame = serde_json::json!({ "t": t, "freq": 98e6, "rate": 2e6, "floor": -90.0,
                "db": vec![-90.0; 1024], "peaks": [{ "hz": 98.8e6, "db": -40.0 }] });
            survey.call(&serde_json::json!({ "op": "see", "frame": frame, "here": t }))
        })
    });
}

/// A server inside weapon that publishes this many tools.
struct Published(usize);

impl Transport for Published {
    fn request(&mut self, method: &str, _: serde_json::Value) -> Result<serde_json::Value, String> {
        if method != "tools/list" {
            return Ok(serde_json::json!({ "serverInfo": { "name": "many" } }));
        }
        let tool = |i: usize| {
            serde_json::json!({ "name": format!("tool_{i}"),
                "description": format!("Reads table {i} of the store"),
                "annotations": { "readOnlyHint": true },
                "inputSchema": { "type": "object", "properties": {
                    "id": { "type": "string", "description": "The id of the row" } } } })
        };
        Ok(serde_json::json!({ "tools": (0..self.0).map(tool).collect::<Vec<_>>() }))
    }
}

/// From the question to the answer, with connecting, hashing every tool and the line in the log.
fn bench_remote_tools(c: &mut Criterion) {
    let dir = synthetic_tree(1);
    let mut cfg = Config {
        root: dir.clone(),
        audit_log: dir.join("audit.jsonl"),
        ..Config::default()
    };
    cfg.locals
        .add("many", Arc::new(|_, _, _| Ok(Box::new(Published(500)))));
    cfg.federation = vec![RemoteMcp {
        name: "many".into(),
        url: "local:many".into(),
        ..RemoteMcp::default()
    }];
    let desk = Desk {
        cfg: &cfg,
        audit: Audit::new(&cfg.audit_log),
        caller: "bench",
        gone: Arc::default(),
        until: None,
    };
    let ask = |name, input: &serde_json::Value| {
        let told = desk.run(name, input.clone()).unwrap();
        assert_eq!(told["tools"].as_array().unwrap().len(), 1);
    };
    let words = serde_json::json!({ "words": "table 499" });
    c.bench_function("operation_find_tools_500", |b| {
        b.iter(|| ask("find_tools", &words))
    });
    let id = serde_json::json!({ "tools": ["many/tool_499"] });
    c.bench_function("operation_read_tools_500", |b| {
        b.iter(|| ask("read_tools", &id))
    });
    let _ = fs::remove_dir_all(dir);
}

criterion_group!(
    benches,
    bench_slug,
    bench_discover,
    bench_filter,
    bench_check,
    bench_run,
    bench_audit,
    bench_permit,
    bench_changes,
    bench_read_and_group,
    bench_library,
    bench_remote_tools
);
criterion_main!(benches);
