//! Every script under `examples/` runs here as a reader runs it: the built weapon, on the command
//! line. An example that no test names is refused, so a new one arrives with what it says.
//!
//! The ones that ask a scanner say so without one. With the real masscan they are asked by the
//! ignored test, which `scripts/neighbours.sh` runs.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use weapon_core::config::{RemoteMcp, ScanTools};
use weapon_core::remote::Caller;
use weapon_core::rhai_engine::FUNCTIONS;

mod common;
use common::start;

/// A pipeline, its value and one line it prints, on a workspace with a script and no scanner.
const PIPELINES: [(&str, &str, &str); 7] = [
    (
        "careful",
        "refused: unknown capability: no-such-capability; `weapon list` shows those there are",
        "refused: ",
    ),
    ("compare-scans", "nothing to compare", "no scanner to ask: "),
    ("count", "2", "weapon sees 2 capabilities"),
    ("first-script", "", "local-build-sh"),
    ("follow-scan", "0", "no job to follow"),
    ("plan-scan", "not planned", "no engagement to scan in: "),
    ("surface-map", "#{\"build\": 1}", "build: 1"),
];

fn examples(folder: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(folder)
}

fn names(folder: &str) -> BTreeSet<String> {
    let files = std::fs::read_dir(examples(folder)).unwrap();
    let stem = |f: PathBuf| f.file_stem().unwrap().to_string_lossy().into_owned();
    files.map(|f| stem(f.unwrap().path())).collect()
}

fn weapon(dir: &Path, words: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
    command
        .args(["--config", "weapon.toml"])
        .args(words)
        .current_dir(dir);
    command.output().unwrap()
}

/// The value of an example and what it printed.
fn run(dir: &Path, name: &str) -> (String, String) {
    let file = examples("pipelines").join(format!("{name}.rhai"));
    let out = weapon(dir, &["rhai", file.to_str().unwrap()]);
    let text = |bytes| String::from_utf8(bytes).unwrap();
    let (value, printed) = (text(out.stdout), text(out.stderr));
    assert!(out.status.success(), "{name}: {printed}");
    (value.trim_end().to_string(), printed)
}

fn workspace(name: &str, config: &Value) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("root/scripts")).unwrap();
    std::fs::write(dir.join("root/scripts/build.sh"), "echo built\n").unwrap();
    std::fs::write(dir.join("weapon.toml"), toml::to_string(config).unwrap()).unwrap();
    dir
}

#[test]
fn every_example_says_what_it_is_for() {
    let dir = workspace("examples", &json!({ "root": "root" }));
    let saved = dir.join("root/.weapon/scripts");
    std::fs::create_dir_all(&saved).unwrap();
    std::fs::write(saved.join("hello.rhai"), "print(\"hello\"); 7").unwrap();
    for (name, value, line) in PIPELINES {
        let (said, printed) = run(&dir, name);
        println!("{name}: {said:?} {printed}");
        assert!(said.starts_with(value), "{name} answered {said:?}");
        assert!(printed.contains(line), "{name} printed {printed:?}");
    }
    let known = PIPELINES.map(|(name, ..)| name.to_string());
    assert_eq!(
        names("pipelines"),
        BTreeSet::from(known),
        "an example no test runs"
    );

    // A saved script is a capability and answers the same on the command line as over HTTP.
    let out = weapon(&dir, &["invoke", "rhai-hello"]);
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        told,
        json!({ "kind": "rhai_pipeline", "result": "7", "printed": ["hello"] })
    );
    assert!(!weapon(&dir, &["invoke", "rhai-hello", "x"])
        .status
        .success());

    // A tool is named after its folder only when the folder was named: these ids are published.
    std::fs::write(dir.join("justfile"), "build:\n").unwrap();
    let out = weapon(&dir, &["--root", ".", "list"]);
    let listed = String::from_utf8(out.stdout).unwrap();
    assert!(listed.contains("local-root-just-build"), "{listed}");

    let out = weapon(&dir, &["--root", "nowhere", "list"]);
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(why.contains("nowhere is not a folder"), "{why}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The page says that its list is whole, so it is asked in both languages.
#[test]
fn the_page_about_rhai_names_every_function() {
    let page =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/i18n/topics/rhai-pipelines.toml");
    let page: Value = toml::from_str(&std::fs::read_to_string(page).unwrap()).unwrap();
    let sections = page["sections"].as_array().unwrap();
    let api = sections.iter().find(|s| s["id"] == "api").unwrap();
    for (language, f) in ["en", "cs"].iter().flat_map(|l| FUNCTIONS.map(|f| (l, f))) {
        let text = api["table"]["body"][language].as_str().unwrap();
        assert!(
            text.contains(&format!("`{}(", f.name)),
            "{language}: {}",
            f.name
        );
    }
}

/// A reaction needs events, so its test hands them to the reactor; this asks that there is one.
#[test]
fn every_reaction_is_run_by_a_test() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../weapon-core/src/reactor.rs");
    let tests = std::fs::read_to_string(core).unwrap();
    for name in names("reactions") {
        let file = format!("include_str!(\"../../../examples/reactions/{name}.rhai\")");
        assert!(tests.contains(&file), "no test runs {name}");
    }
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn the_examples_ask_the_real_masscan() {
    let server = start("WEAPON_MASSCAND", "masscan", |c, port, dir| {
        c.args(["--mcp", "--allow", "192.0.2.0/24"]);
        c.arg(format!("--listen=127.0.0.1:{port}"))
            .arg("--state-dir")
            .arg(dir);
    });
    let scan = include_str!("../../../federation/masscan.toml");
    let tools: ScanTools = toml::from_str(scan).unwrap();
    let entry = RemoteMcp {
        name: "masscan".into(),
        scan: Some(tools),
        ..RemoteMcp::default()
    };
    let mut hub = server.hub(entry);
    let masscan = json!({ "name": "masscan", "url": server.url, "new_tools": "run", "allow": ["masscan_scan_start"],
        "scan": toml::from_str::<Value>(scan).unwrap() });
    let config =
        json!({ "root": "root", "engagement": "engagement.toml", "federation": [masscan] });
    let dir = workspace("examples-masscan", &config);
    let grant = "reference = 'letter 7'\ntargets = ['192.0.2.0/28']\nexclude = ['192.0.2.4/30']\n\
                 ports = '80,443'\nrate = 100\nseconds = 30\nexpires = '2999-01-01T00:00:00Z'";
    std::fs::write(dir.join("engagement.toml"), grant).unwrap();

    let (said, printed) = run(&dir, "plan-scan");
    assert_eq!(said, "planned", "{printed}");
    assert!(
        printed.contains("would scan [\"192.0.2.0/30\""),
        "{printed}"
    );

    let action = json!({ "targets": ["192.0.2.0/29"], "exclude": ["192.0.2.4/30"], "ports": "80",
        "rate": 100, "seconds": 20, "offline": true });
    for _ in 0..2 {
        let out = weapon(&dir, &["scan", "masscan", &action.to_string()]);
        let job: Value = serde_json::from_slice(&out.stdout).expect("a job");
        let end = Instant::now() + Duration::from_secs(60);
        let asked = json!({ "job": job["id"] });
        while hub.call("masscan", "masscan_jobs_get", &asked).unwrap()["state"] != "succeeded" {
            assert!(Instant::now() < end, "the scan does not end");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let (said, printed) = run(&dir, "compare-scans");
    let change: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(
        (&change["opened"], &change["closed"]),
        (&json!([]), &json!([]))
    );
    assert!(
        printed.contains(" compared with ") && printed.contains("mind: "),
        "{printed}"
    );
    let (said, printed) = run(&dir, "follow-scan");
    assert_eq!(said, "0", "{printed}");
    assert!(printed.contains("succeeded, 0 records heard"), "{printed}");
    std::fs::remove_dir_all(dir).unwrap();
}
