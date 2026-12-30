//! The command line answers what MCP answers: the same capability, summary, functions and filters.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

/// A workspace of its own: two scripts and a recipe, and `look` for introspect mode.
fn workspace(name: &str, look: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-surfaces-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::write(dir.join("scripts/one.sh"), "echo one\n").unwrap();
    std::fs::write(dir.join("justfile"), "# Say it\nsay:\n    echo said\n").unwrap();
    let config = format!("audit_log = 'audit.jsonl'\n[modes]\nintrospect = {look}\n");
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    dir
}

fn weapon(dir: &Path, args: &[&str], stdin: &str) -> Output {
    let config = dir.join("weapon.toml");
    let mut child = Command::new(env!("CARGO_BIN_EXE_weapon"))
        .arg("--config")
        .arg(config)
        .arg("--root")
        .arg(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    // A command that reads nothing may be gone already.
    let _ = pipe.write_all(stdin.as_bytes());
    drop(pipe);
    child.wait_with_output().unwrap()
}

fn text(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn cli(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&text(weapon(dir, args, ""))).unwrap()
}

/// The answer of a tool over MCP.
fn mcp(dir: &Path, name: &str, arguments: Value) -> Value {
    let params = json!({ "name": name, "arguments": arguments });
    let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    let told: Value =
        serde_json::from_str(&text(weapon(dir, &["mcp"], &format!("{ask}\n")))).unwrap();
    let said = told["result"]["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(said).unwrap_or_else(|_| panic!("{told}"))
}

#[test]
fn the_command_line_answers_what_mcp_does() {
    let dir = workspace("same", true);
    let all = cli(&dir, &["discover"]);
    let id = all[0]["id"].as_str().unwrap();
    assert_eq!(
        cli(&dir, &["describe", id]),
        mcp(&dir, "weapon_describe", json!({ "id": id }))
    );
    assert_eq!(
        cli(&dir, &["summary"]),
        mcp(&dir, "weapon_summary", json!({}))
    );
    assert_eq!(
        cli(&dir, &["functions"]),
        mcp(&dir, "weapon_rhai_functions", json!({}))
    );
    let tag = all[0]["tags"][0].as_str().unwrap();
    for (word, value) in [("kind", "script"), ("tag", tag), ("query", "SAY")] {
        let told = mcp(&dir, "weapon_list", json!({ word: value }));
        let ids: Vec<&str> = told
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        let listed = text(weapon(&dir, &["list", &format!("--{word}"), value], ""));
        let listed: Vec<&str> = listed
            .lines()
            .map(|l| l.split(' ').next().unwrap())
            .collect();
        assert!(!ids.is_empty(), "{word}: {told}");
        assert_eq!(listed, ids, "{word}");
    }
    let unknown = weapon(&dir, &["list", "--kind", "ghost"], "");
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown kind `ghost`"));
    let gone = weapon(&dir, &["describe", "gone"], "");
    assert_eq!(gone.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&gone.stderr).contains("unknown capability: gone"));
    assert!(
        !dir.join("audit.jsonl").exists(),
        "a read of its own registry is not logged"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_kind_has_one_name_on_every_surface() {
    let dir = workspace("kinds", true);
    std::fs::create_dir_all(dir.join(".weapon/scripts")).unwrap();
    std::fs::write(dir.join(".weapon/scripts/two.rhai"), "2").unwrap();
    std::fs::create_dir_all(dir.join("tool/src")).unwrap();
    std::fs::write(dir.join("tool/src/main.rs"), "").unwrap();
    std::fs::write(dir.join("tool/Cargo.toml"), "[package]\nname = 'tool'\n").unwrap();
    let mut config = std::fs::read_to_string(dir.join("weapon.toml")).unwrap();
    config += "[[federation]]\nname = 'peer'\nurl = 'http://127.0.0.1:9/mcp'\n";
    std::fs::write(dir.join("weapon.toml"), config).unwrap();

    let told = cli(&dir, &["summary"]);
    let mut names = Vec::new();
    for one in told["kinds"].as_array().unwrap() {
        let kind = one["kind"].as_str().unwrap();
        names.push(kind);
        let listed = text(weapon(&dir, &["list", "--kind", kind], ""));
        assert_eq!(listed.lines().count() as u64, one["count"], "{listed}");
        for line in listed.lines() {
            let mut words = line.split_whitespace();
            let id = words.next().unwrap();
            assert_eq!(words.next(), Some(kind), "{line}");
            assert_eq!(cli(&dir, &["describe", id])["kind"], kind);
        }
        for listed in mcp(&dir, "weapon_list", json!({ "kind": kind }))
            .as_array()
            .unwrap()
        {
            assert_eq!(listed["kind"], kind);
        }
    }
    let all = [
        "just_recipe",
        "cargo_bin",
        "script",
        "mcp_server",
        "rhai_pipeline",
    ];
    assert_eq!(names, all, "{told}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn with_introspection_off_only_the_modes_are_told() {
    let dir = workspace("closed", false);
    let told = cli(&dir, &["summary"]);
    assert_eq!(told["modes"]["introspect"], false);
    assert_eq!(told["capabilities"], Value::Null);
    assert!(!weapon(&dir, &["describe", "x"], "").status.success());
    let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(
        log.contains("\"asked\":\"describe\"") && log.contains("refused"),
        "{log}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
