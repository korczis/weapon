//! `weapon react` as an operator runs it: the real program follows one job of a scanner to its end
//! and prints a line for each firing. The scanner is a recording; the real one is asked in
//! `neighbours.rs`.

use std::io::{BufRead, BufReader};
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
    let remote = json!({ "name": "masscan", "url": scanner(), "scan": table });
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
    let out = react(&dir, &["handlers.rhai", "--remote", "gone"]);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success() && said.contains("gone"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A scanner that weapon starts by a command and that answers on its input and output. It lists one job, and the
/// job has one record.
const STARTED: &str = r#"echo $$ > "$1"
say() { printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$1"; }
while read -r asked; do
  id=${asked##*\"id\":}; id=${id%%[,\}]*}
  case $asked in
    *'"initialize"'*) say '{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"s","version":"1"}}' ;;
    *'"tools/list"'*) say '{"tools":[{"name":"masscan_jobs_events","annotations":{"readOnlyHint":true,"openWorldHint":false}},{"name":"masscan_jobs_list","annotations":{"readOnlyHint":true,"openWorldHint":false}}]}' ;;
    *masscan_jobs_list*) say '{"content":[],"structuredContent":{"jobs":[{"id":"j1","state":"running"}],"next":null}}' ;;
    *masscan_jobs_events*) say '{"content":[],"structuredContent":{"cursor":1,"missed":0,"finished":true,"events":[{"type":"record","data":{"ip":"192.0.2.7","port":443}}]}}' ;;
  esac
done"#;

/// Without a job the command watches them all, until a signal ends it. The scanner ends with it, and the log says so.
#[test]
fn the_command_watches_every_job_until_it_is_told_to_stop() {
    let dir = std::env::temp_dir().join(format!("weapon-watch-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("root")).unwrap();
    let dir = dir.canonicalize().unwrap();
    let table = include_str!("../../../federation/masscan.toml");
    let table: toml::Value = toml::from_str(table).unwrap();
    let (log, pid) = (dir.join("audit.jsonl"), dir.join("pid"));
    let command = json!(["/bin/sh", "-c", STARTED, "own", pid]);
    let joined = |command: Value| {
        let remote = json!({ "name": "masscan", "command": command, "scan": table });
        let config = json!({ "root": "root", "audit_log": log, "federation": [remote] });
        std::fs::write(dir.join("weapon.toml"), toml::to_string(&config).unwrap()).unwrap();
    };
    joined(command);
    let script = r#"on("masscan.record", |e| { print(e.data.ip); });"#;
    std::fs::write(dir.join("handlers.rhai"), script).unwrap();
    let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
    weapon.arg("--config").arg(dir.join("weapon.toml"));
    weapon
        .args(["react", "handlers.rhai"])
        .current_dir(&dir)
        .stdout(Stdio::piped());
    let mut watch = common::Ended(weapon.stderr(Stdio::null()).spawn().unwrap());
    let mut told = String::new();
    let mut from = BufReader::new(watch.0.stdout.take().unwrap());
    from.read_line(&mut told).unwrap();
    let firing: Value = serde_json::from_str(&told).expect("one line for one firing");
    assert_eq!(firing["printed"], json!(["192.0.2.7"]));
    let kill = |args: &[&str]| {
        let mut kill = Command::new("/bin/kill");
        kill.args(args).stderr(Stdio::null()).status().unwrap()
    };
    assert!(kill(&[&watch.0.id().to_string()]).success());
    assert_eq!(watch.0.wait().unwrap().code(), Some(128 + 15));
    let own = std::fs::read_to_string(&pid).unwrap();
    assert!(
        !kill(&["-0", own.trim()]).success(),
        "the scanner still runs"
    );
    let lines = std::fs::read_to_string(&log).unwrap();
    assert_eq!(
        lines.matches("\"action\":\"remote.end\"").count(),
        1,
        "{lines}"
    );

    // A scanner that does not tell its jobs at the first look ends the watch.
    joined(json!(["/bin/sh", "-c", "exit 3"]));
    let out = weapon.stderr(Stdio::piped()).output().unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        !out.status.success() && said.contains("exit code 3"),
        "{said}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A reading that breaks off names the place to go on from, and one that nobody reads any more ends.
#[test]
fn a_following_that_breaks_off_says_where_to_go_on() {
    let dir = std::env::temp_dir().join(format!("weapon-breaks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let table = include_str!("../../../federation/masscan.toml");
    let table: toml::Value = toml::from_str(table).unwrap();
    let joined = |url: String| {
        let remote = json!({ "name": "masscan", "url": url, "scan": table });
        let config = json!({ "audit_log": dir.join("audit.jsonl"), "federation": [remote] });
        std::fs::write(dir.join("weapon.toml"), toml::to_string(&config).unwrap()).unwrap();
    };
    let follow = |after: &str| {
        let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
        weapon.arg("--config").arg(dir.join("weapon.toml"));
        weapon.args(["events", "masscan", "j1", "--follow", "--after", after]);
        weapon
    };
    joined(recorded(|asked| match asked["method"].as_str() {
        Some("tools/call") => json!({ "structuredContent": {}, "content": [] }),
        _ => answer(asked),
    }));
    let out = follow("7").output().unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        !out.status.success() && said.contains("go on with --after 7"),
        "{said}"
    );

    joined(scanner());
    let mut unread = follow("0");
    let unread = unread.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut unread = unread.spawn().unwrap();
    drop(unread.stdout.take());
    let out = unread.wait_with_output().unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        out.status.success() && !said.contains("interrupted"),
        "{said}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
