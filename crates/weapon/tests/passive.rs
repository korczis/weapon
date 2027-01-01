//! A lookup in a public register through a joined server: the built weapon, asked through every door, and
//! the answers that prismatic's real server gave. Nothing is sent anywhere.

use serde_json::{json, Value};

mod common;
use common::{recorded, Weapon, ANY};

/// What prismatic answered, see the file.
fn prismatic() -> String {
    let told: Value = serde_json::from_str(include_str!("recorded/prismatic.json")).unwrap();
    recorded(move |asked| match asked["method"].as_str().unwrap() {
        "initialize" => told["initialize"].clone(),
        "tools/list" => json!({ "tools": told["tools"] }),
        "tools/call" => told[asked["params"]["name"].as_str().unwrap()].clone(),
        _ => Value::Null,
    })
}

fn weapon(name: &str, passive: &[&str]) -> Weapon {
    let dir = std::env::temp_dir().join(format!("weapon-passive-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("root")).unwrap();
    let config = json!({
        "root": dir.join("root"), "bind": ANY, "local_token": "local",
        "audit_log": dir.join("audit.jsonl"),
        "federation": [{ "name": "prismatic", "url": prismatic(), "new_tools": "run", "passive": passive }],
    });
    std::fs::write(dir.join("weapon.toml"), toml::to_string(&config).unwrap()).unwrap();
    Weapon::serve(dir)
}

/// Its run goes on and is read by its id, and a register that did not answer is told from one that holds
/// nothing.
#[test]
fn every_door_asks_a_lookup_that_the_operator_named() {
    let weapon = weapon("named", &["osint.czech-ares"]);
    let asked = |tool: &str, args: Value| {
        let input = json!({ "remote": "prismatic", "tool": tool, "args": args });
        let text = args.to_string();
        weapon.everywhere("call", &input, &["call", "prismatic", tool, &text])
    };
    for told in asked("osint.czech-ares", json!({ "query": "00006947" })) {
        let told = told.unwrap();
        assert_eq!(told["status"], "running", "{told}");
        let run = json!({ "run_id": told["run_id"] });
        for told in asked("osint.run.get", run) {
            let told = told.unwrap();
            assert_eq!(told["status"], "failed", "{told}");
            assert_eq!(told["reason"], "timeout", "{told}");
        }
    }
    let input = json!({ "remote": "prismatic" });
    for told in weapon.everywhere("tools", &input, &["tools", "prismatic"]) {
        let told = told.unwrap();
        let mut all = told["tools"].as_array().unwrap().iter();
        let tool = all.find(|t| t["name"] == "osint.czech-ares").unwrap();
        // It may be asked, and it is still told as what leaves this machine.
        assert_eq!(tool["effect"], "emit", "{tool}");
        assert_eq!(tool["permitted"], true, "{tool}");
    }
    std::fs::remove_dir_all(&weapon.dir).unwrap();
}

#[test]
fn no_door_asks_a_lookup_that_nobody_named() {
    let weapon = weapon("unnamed", &[]);
    let input = json!({ "remote": "prismatic", "tool": "osint.czech-ares", "args": {} });
    let words = ["call", "prismatic", "osint.czech-ares", "{}"];
    for told in weapon.everywhere("call", &input, &words) {
        let why = told.unwrap_err();
        assert!(why.contains("`passive` for prismatic"), "{why}");
    }
    let log = std::fs::read_to_string(weapon.dir.join("audit.jsonl")).unwrap();
    assert!(!log.contains("\"action\":\"remote.call\""), "{log}");
    std::fs::remove_dir_all(&weapon.dir).unwrap();
}
