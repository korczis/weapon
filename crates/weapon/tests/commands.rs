//! The commands that only print an answer or wait for a signal, as an operator runs them: the built program in a
//! folder of its own. Nothing is sent anywhere.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-commands-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let text = "root = '.'\naudit_log = 'log/audit.jsonl'\n";
    std::fs::write(dir.join("weapon.toml"), text).unwrap();
    dir.canonicalize().unwrap()
}

/// Whether it went well, what it printed and what it said beside that.
fn weapon(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
    command.arg("--config").arg(dir.join("weapon.toml"));
    command
        .args(args)
        .current_dir(dir)
        .env("PATH", dir.join("bin"));
    let out = command.output().unwrap();
    let [told, said] = [out.stdout, out.stderr].map(|all| String::from_utf8(all).unwrap());
    (out.status.success(), told, said)
}

#[test]
fn a_script_is_checked_and_not_run() {
    let dir = folder("check");
    std::fs::write(dir.join("good.rhai"), "print(\"ran\"); sh(\"true\")").unwrap();
    std::fs::write(dir.join("bad.rhai"), "let = 1").unwrap();
    let (well, told, _) = weapon(&dir, &["rhai", "--check", "good.rhai"]);
    assert!(well && told.is_empty(), "{told}");
    let (well, told, said) = weapon(&dir, &["rhai", "--check", "bad.rhai"]);
    assert!(
        !well && told.is_empty() && said.contains("name of a variable"),
        "{said}"
    );
    assert!(!dir.join("log").exists(), "a check leaves no line");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_script_runs_without_a_root_and_is_told_so() {
    let dir = folder("rootless");
    std::fs::write(dir.join("sum.rhai"), "40 + 2").unwrap();
    let (well, told, said) = weapon(&dir, &["--root", "gone", "rhai", "sum.rhai"]);
    assert!(well && told.contains("42"), "{told} {said}");
    assert!(said.contains("gone is not a folder"), "{said}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_engagement_and_the_programs_are_shown() {
    let dir = folder("shown");
    let (well, told, said) = weapon(&dir, &["engagement"]);
    assert!(well && told.contains("null"), "{told} {said}");
    let (well, told, _) = weapon(&dir, &["arsenal", "tools"]);
    assert!(well && told.starts_with("| Tool | Mode |"), "{told}");
    assert!(told.contains("| `whois` | passive |") && told.contains("| `nmap` | active |"));
    let (well, _, said) = weapon(&dir, &["library", "none", "{\"op\":\"ask\"}"]);
    assert!(!well && said.contains("no library `none`"), "{said}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A plan says what would run, and the program in its place shows that it did not.
#[test]
fn a_plan_starts_nothing() {
    let dir = folder("plan");
    let whois = dir.join("bin/whois");
    let started = dir.join("started");
    let script = format!("#!/bin/sh\n: > '{}'\n", started.display());
    std::fs::write(&whois, script).unwrap();
    std::fs::set_permissions(&whois, std::fs::Permissions::from_mode(0o755)).unwrap();
    let run = ["arsenal", "run", "whois", "example.com"];
    let (well, told, said) = weapon(&dir, &[&run[..], &["--plan"]].concat());
    let plan: serde_json::Value = serde_json::from_str(&told).expect(&said);
    assert!(well && plan.to_string().contains("example.com"), "{plan}");
    assert!(!started.exists(), "the plan was carried out");
    assert!(weapon(&dir, &run).0 && started.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// `weapon discover | head -1`: the reader goes before the answer is written. The command ends as it would
/// have, without a word about a panic, and the code of a recipe is not lost.
#[test]
fn a_reader_that_has_gone_changes_no_exit_code() {
    let dir = folder("unread");
    std::fs::write(dir.join("justfile"), "three:\n\t@exit 3\n").unwrap();
    std::fs::write(dir.join("sum.rhai"), "40 + 2").unwrap();
    let (_, listed, _) = weapon(&dir, &["list"]);
    let id = listed.split_whitespace().next().unwrap();
    let all: [(&[&str], i32); 8] = [
        (&["discover"], 0),
        (&["list"], 0),
        (&["describe", id], 0),
        (&["summary"], 0),
        (&["functions"], 0),
        (&["rhai", "sum.rhai"], 0),
        (&["arsenal", "tools"], 0),
        (&["invoke", id], 3),
    ];
    for (args, code) in all {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(dir.join("weapon.toml"));
        let out = command.args(args).current_dir(&dir).stdout(writer);
        let out = out.output().unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?}: {said}");
        assert!(!said.contains("panicked"), "{args:?}: {said}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
