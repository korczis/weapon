//! Benchmarks for the hot paths: slug generation, discovery over a synthetic
//! tree, registry filtering, and the Rhai editor: parsing a script and running one that talks.

use std::fs;
use std::path::PathBuf;

use criterion::{criterion_group, criterion_main, Criterion};
use weapon_core::audit::Audit;
use weapon_core::capability::slug;
use weapon_core::engagement::{Action, Engagement, Planned};
use weapon_core::findings::{changes, Port, Seen};
use weapon_core::library::{hash, Library};
use weapon_core::registry::Filter;
use weapon_core::rhai_engine::{check, run};
use weapon_core::{Config, Registry};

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
    c.bench_function("rhai_check_200_lines", |b| b.iter(|| check(&script)));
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
            run(&cfg, reg, audit, script, "bench", Default::default(), |e| {
                std::hint::black_box(e);
            })
        })
    });
}

/// What the gate costs one scan: judge the action, then compare the scanner's plan with it.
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
        offline: true,
    };
    let plan = Planned {
        transmits: true,
        ranges: action.targets.clone(),
        ports: action.ports.clone(),
        rate: action.rate as f64,
        fingerprint: "f".into(),
    };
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

/// One frame into waveglass's survey library, when scripts/neighbours.sh has built it.
fn bench_library(c: &mut Criterion) {
    let Ok(path) = std::env::var("WEAPON_WAVEGLASS_SURVEY") else {
        return;
    };
    let entry = serde_json::json!({ "name": "survey", "entry": "wg_call",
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

criterion_group!(
    benches,
    bench_slug,
    bench_discover,
    bench_filter,
    bench_check,
    bench_run,
    bench_permit,
    bench_changes,
    bench_library
);
criterion_main!(benches);
