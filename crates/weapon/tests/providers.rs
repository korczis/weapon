//! `weapon providers` from outside: the built program, with a shell script in the place of whois and no
//! other program of the arsenal on its `PATH`. Nothing is sent anywhere.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn weapon(dir: &Path, args: &[&str]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
    command.arg("--config").arg(dir.join("weapon.toml"));
    command.args(args).env("PATH", dir.join("bin"));
    let out = command.output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    (out.status.success(), text)
}

fn providers(dir: &Path) -> Value {
    let (went, told) = weapon(dir, &["providers"]);
    assert!(went, "{told}");
    serde_json::from_str(&told).unwrap()
}

fn one<'a>(told: &'a Value, name: &str) -> &'a Value {
    let mut all = told["providers"].as_array().unwrap().iter();
    all.find(|p| p["name"] == name).unwrap()
}

#[test]
fn a_provider_answered_only_when_the_log_says_so() {
    let dir = std::env::temp_dir().join(format!("weapon-providers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let whois = dir.join("bin/whois");
    let answers = |script: &str| {
        std::fs::write(&whois, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&whois, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    answers("echo 'Registrant: nobody'");
    let text = format!(
        "root = '{0}'\naudit_log = '{0}/audit.jsonl'\n\
         [[federation]]\nname = 'far'\nurl = 'http://127.0.0.1:9/mcp'\n",
        dir.display()
    );
    std::fs::write(dir.join("weapon.toml"), text).unwrap();

    let told = providers(&dir);
    let known = one(&told, "whois");
    assert_eq!(known["installed"]["is"], true);
    assert_eq!(one(&told, "dig")["installed"]["is"], false);
    assert_eq!(one(&told, "far")["installed"]["is"], Value::Null);
    assert!(known["answered"].is_null() && known["failed"].is_null());
    assert!(!dir.join("audit.jsonl").exists(), "a look leaves no line");

    assert!(weapon(&dir, &["arsenal", "run", "whois", "example.com"]).0);
    let told = providers(&dir);
    let script = dir.join("ask.rhai");
    std::fs::write(&script, "to_json(operate(\"providers\", #{}))").unwrap();
    let (went, said) = weapon(&dir, &["rhai", script.to_str().unwrap()]);
    let said: Value = serde_json::from_str(&said).unwrap();
    assert!(went && one(&said, "whois") == one(&told, "whois"), "{said}");
    let answered = one(&told, "whois")["answered"].clone();
    assert!(answered["line"].as_u64().unwrap() > 0 && answered["ts"].is_string());

    // It fails afterwards: both are told, and the later line is the failure.
    answers("exit 3");
    weapon(&dir, &["arsenal", "run", "whois", "example.com"]);
    assert!(!weapon(&dir, &["tools", "far"]).0);
    let told = providers(&dir);
    let now = one(&told, "whois");
    assert_eq!(now["answered"], answered);
    assert_eq!(now["failed"]["why"], "exit code 3");
    assert!(now["failed"]["line"].as_u64() > answered["line"].as_u64());
    assert_eq!(
        one(&told, "far")["failed"]["why"],
        "not asked, no connection"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
