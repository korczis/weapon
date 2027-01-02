//! `weapon events --follow` from outside, when it goes on from a cursor. The scanner is a recording that has the
//! seven events before the cursor and nothing behind it, and its job counts three records.

use std::process::Command;

use serde_json::{json, Value};

mod common;
use common::recorded;

fn answer(asked: &Value) -> Value {
    match asked["method"].as_str().unwrap() {
        "initialize" => json!({ "protocolVersion": "2025-06-18", "capabilities": {},
            "serverInfo": { "name": "recording", "version": "1" } }),
        "tools/list" => {
            let read = json!({ "readOnlyHint": true, "openWorldHint": false });
            let tool = |name: &str| json!({ "name": name, "annotations": read, "inputSchema": {} });
            let tools = ["masscan_jobs_events", "masscan_jobs_get"].map(tool);
            json!({ "tools": tools })
        }
        "tools/call" if asked["params"]["name"] == "masscan_jobs_get" => json!({ "content": [],
            "structuredContent": { "state": "succeeded", "records": 3, "partial": false } }),
        "tools/call" => json!({ "content": [], "structuredContent": { "cursor": 7, "missed": 0,
            "finished": true, "events": [] } }),
        _ => Value::Null,
    }
}

#[test]
fn a_follow_from_a_cursor_says_what_was_lost_and_what_it_cannot_know() {
    let dir = std::env::temp_dir().join(format!("weapon-follow-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let table = include_str!("../../../federation/masscan.toml");
    let table: toml::Value = toml::from_str(table).unwrap();
    let remote =
        json!({ "name": "masscan", "url": recorded(answer), "new_tools": "run", "scan": table });
    let log = dir.join("audit.jsonl");
    let config = toml::to_string(&json!({ "audit_log": log, "federation": [remote] })).unwrap();
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    let follow = |from: &[&str]| {
        let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
        weapon.arg("--config").arg(dir.join("weapon.toml"));
        weapon.args(["events", "masscan", "j1"]).args(from);
        let out = weapon.output().unwrap();
        (out.status.success(), String::from_utf8(out.stderr).unwrap())
    };
    let (lost, unknown) = ("events were lost; `weapon", "cannot be known here; `weapon");
    let (well, said) = follow(&["--follow", "--after", "7", "--held", "3"]);
    assert!(
        well && !said.contains(lost) && !said.contains(unknown),
        "{said}"
    );
    let (well, said) = follow(&["--follow", "--after", "7", "--held", "2"]);
    assert!(well && said.contains(lost), "{said}");
    let (well, said) = follow(&["--follow", "--after", "7"]);
    assert!(well && said.contains(unknown), "{said}");

    // The cursor goes backwards: it breaks off and names what to go on with, as far as it knows that.
    let (well, said) = follow(&["--follow", "--after", "9", "--held", "3"]);
    assert!(
        !well && said.contains("go on with --after 9 --held 3"),
        "{said}"
    );
    let (well, said) = follow(&["--follow", "--after", "9"]);
    assert!(
        !well && said.trim_end().ends_with("go on with --after 9"),
        "{said}"
    );
    // One page says nothing about a loss, so there the number has no place.
    assert!(!follow(&["--held", "3"]).0);
    std::fs::remove_dir_all(&dir).unwrap();
}
