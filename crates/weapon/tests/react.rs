//! `weapon react` as an operator runs it: the real program follows one job of a scanner to its end
//! and prints a line for each firing. The scanner is a recording; the real one is asked in
//! `neighbours.rs`.

use std::path::Path;
use std::process::{Command, Output};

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
            let tools = ["masscan_jobs_events", "masscan_jobs_get"].map(tool);
            json!({ "tools": tools })
        }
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

fn react(dir: &Path, words: &[&str]) -> Output {
    let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
    weapon.arg("--config").arg(dir.join("weapon.toml"));
    weapon.arg("--root").arg(dir).arg("react");
    weapon.args(words).current_dir(dir).output().unwrap()
}

#[test]
fn the_command_follows_a_job_and_says_what_it_did() {
    let dir = std::env::temp_dir().join(format!("weapon-react-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let table = include_str!("../../../federation/masscan.toml");
    let table: toml::Value = toml::from_str(table).unwrap();
    let remote = json!({ "name": "masscan", "url": scanner(), "new_tools": "run", "scan": table });
    let log = dir.join("audit.jsonl");
    let config = toml::to_string(&json!({ "audit_log": log, "federation": [remote] })).unwrap();
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    let script = r#"print("loaded"); on("masscan.record", |e| {
        log(`port ${e.data.port}`); print(e.data.banner); debug(1); });"#;
    std::fs::write(dir.join("handlers.rhai"), script).unwrap();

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
    let log = std::fs::read_to_string(log).unwrap();
    assert!(log.contains("port 443"), "{log}");

    // Without a scanner to follow, the command says so and does not wait.
    std::fs::write(dir.join("weapon.toml"), "").unwrap();
    let out = react(&dir, &["handlers.rhai"]);
    assert!(!out.status.success());
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("name the scanner"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}
