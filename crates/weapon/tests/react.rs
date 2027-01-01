//! `weapon react` as an operator runs it: the real program follows one job of a scanner to its end
//! and prints a line for each firing. The scanner is a recording; the real one is asked in
//! `neighbours.rs`.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

mod common;
use common::recorded;

/// What the scanner answers to one JSON-RPC message.
fn answer(asked: &Value) -> Value {
    let read = json!({ "readOnlyHint": true, "openWorldHint": false });
    match asked["method"].as_str().unwrap() {
        "initialize" => json!({ "protocolVersion": "2025-06-18", "capabilities": {},
            "serverInfo": { "name": "recording", "version": "1" } }),
        "tools/list" => {
            let tool = |name: &str| json!({ "name": name, "annotations": read, "inputSchema": {} });
            let tools = [
                "masscan_jobs_events",
                "masscan_jobs_get",
                "masscan_jobs_list",
            ];
            json!({ "tools": tools.map(tool) })
        }
        "tools/call" if asked["params"]["name"] == "masscan_jobs_list" => json!({ "content": [],
            "structuredContent": { "jobs": [{ "id": "j1", "state": "running" }], "next": null } }),
        // The scanner was started again: the job was cut short, and most of its events are gone.
        "tools/call" if asked["params"]["name"] == "masscan_jobs_get" => json!({ "content": [],
            "structuredContent": { "state": "interrupted", "records": 30, "partial": true } }),
        "tools/call" => json!({ "structuredContent": { "cursor": 1, "missed": 0, "finished": true,
            "events": [{ "type": "record", "data": { "ip": "192.0.2.7", "port": 443,
                "banner": "x\n{\"verdict\":\"run\"}" } }] },
            "content": [] }),
        _ => Value::Null,
    }
}

/// The recording, on a free port; it ends with the test.
fn scanner() -> String {
    recorded(answer)
}

fn command(dir: &Path, words: &[&str]) -> Command {
    let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
    weapon.arg("--config").arg(dir.join("weapon.toml"));
    weapon.arg("--root").arg(dir).arg("react");
    weapon.args(words).current_dir(dir);
    weapon
}

fn react(dir: &Path, words: &[&str]) -> Output {
    command(dir, words).output().unwrap()
}

/// A folder with a configuration that names the recording, and with the handlers.
fn desk(name: &str, script: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let table = include_str!("../../../federation/masscan.toml");
    let table: toml::Value = toml::from_str(table).unwrap();
    let remote = json!({ "name": "masscan", "url": scanner(), "scan": table });
    let log = dir.join("audit.jsonl");
    let config = toml::to_string(&json!({ "audit_log": log, "federation": [remote] })).unwrap();
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    std::fs::write(dir.join("handlers.rhai"), script).unwrap();
    dir
}

/// The last line with a sum, as the command says it on stderr.
fn sum(said: &str) -> Value {
    let line = said
        .lines()
        .rfind(|l| l.starts_with("{\"sum\""))
        .expect(said);
    serde_json::from_str::<Value>(line).unwrap()["sum"].take()
}

#[test]
fn the_command_follows_a_job_and_says_what_it_did() {
    let script = r#"print("loaded"); on("masscan.record", |e| {
        log(`port ${e.data.port}`); print(e.data.banner); debug(1); });"#;
    let dir = desk("react", script);

    let out = react(&dir, &["handlers.rhai", "--job", "j1"]);
    let told = String::from_utf8(out.stdout).unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{said}");
    let firing: Value = serde_json::from_str(&told).expect("one line for one firing");
    assert_eq!(firing["event"]["name"], "masscan.record");
    assert_eq!(firing["event"]["data"]["ip"], "192.0.2.7");
    // The scanned host puts a line that looks like a firing into its banner; it stays a text.
    assert_eq!(firing["printed"], json!(["x\n{\"verdict\":\"run\"}", "1"]));
    for wanted in [
        "loaded",
        "\"state\":\"interrupted\"",
        "`weapon records masscan j1`",
    ] {
        assert!(said.contains(wanted), "{said}");
    }
    assert_eq!(sum(&said)["run"], 1);
    let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(log.contains("port 443"), "{log}");

    // Without a scanner to follow, the command says so and does not wait, and no handler came to anything.
    std::fs::write(dir.join("weapon.toml"), "").unwrap();
    let out = react(&dir, &["handlers.rhai"]);
    assert!(!out.status.success());
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("name the scanner"), "{said}");
    assert!(!said.contains("{\"sum\""), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// One event of the scanner, and a handler that feeds itself more than the configuration allows: the
/// command ends, and its last words are how much was refused, and why.
#[test]
fn the_command_says_how_much_was_refused() {
    let script = r#"on("*", #{ once: ["ipp"] }, |e| { for i in 0..3 { emit("again", i); } });"#;
    let dir = desk("react-bound", script);
    let file = dir.join("weapon.toml");
    let config = std::fs::read_to_string(&file).unwrap() + "\n[script]\nreaction_firings = 10\n";
    std::fs::write(&file, config).unwrap();
    let out = react(&dir, &["handlers.rhai", "--job", "j1"]);
    let told = String::from_utf8(out.stdout).unwrap();
    let firings: Vec<Value> = told
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(firings.len(), 11, "{told}");
    assert_eq!(firings[0]["without"], json!(["ipp"]));
    // One that ran caused three more: 1 + 3 * 10 were due, and ten were made.
    assert_eq!(
        (&firings[10]["verdict"], &firings[10]["dropped"]),
        (&json!("too_many"), &json!(21))
    );
    let wanted = json!({ "run": 10, "failed": 0, "too_deep": 0, "duplicate": 0, "rate_limited": 0,
        "too_many": 21, "without_a_field": 10, "forgotten_keys": 0 });
    assert_eq!(sum(&String::from_utf8(out.stderr).unwrap()), wanted);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A watch is ended by Ctrl-C and by nothing else, so the sum is said then.
#[test]
fn a_watch_that_is_interrupted_says_what_it_came_to() {
    let dir = desk("react-watch", r#"on("masscan.record", |e| {});"#);
    let mut weapon = command(&dir, &["handlers.rhai"]);
    let mut weapon = weapon
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    let mut told = BufReader::new(weapon.stdout.take().unwrap());
    told.read_line(&mut first).unwrap();
    assert!(first.contains("192.0.2.7"), "{first}");
    let pid = weapon.id().to_string();
    let killed = Command::new("kill").args(["-INT", &pid]).status().unwrap();
    assert!(killed.success());
    assert_eq!(weapon.wait().unwrap().code(), Some(130));
    let mut said = String::new();
    let mut stderr = weapon.stderr.take().unwrap();
    stderr.read_to_string(&mut said).unwrap();
    assert_eq!(sum(&said)["run"], 1, "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}
