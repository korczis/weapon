//! `.mcp.json` tells an agent that works in this repository how to start weapon. What it names has to answer.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn registered() -> Value {
    let text = std::fs::read_to_string(root().join(".mcp.json")).unwrap();
    serde_json::from_str::<Value>(&text).unwrap()["mcpServers"]["weapon"].clone()
}

/// What weapon answers when it is started as `.mcp.json` says, but with the program of this build.
fn answers(asked: &[Value]) -> Vec<Value> {
    let args: Vec<String> = serde_json::from_value(registered()["args"].clone()).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
    // What the shell of the one who runs the tests has set is not part of the registration.
    for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("WEAPON_")) {
        command.env_remove(name);
    }
    let mut child = command
        .args(args)
        .current_dir(root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    for one in asked {
        writeln!(pipe, "{one}").unwrap();
    }
    drop(pipe);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut told: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    told.sort_by_key(|one| one["id"].as_u64());
    told
}

#[test]
fn an_agent_in_this_repository_finds_the_tools_of_weapon() {
    let params = json!({ "name": "weapon_list", "arguments": { "query": "local-root-just-mcp" } });
    let told = answers(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": params }),
    ]);
    assert_eq!(told[0]["result"]["serverInfo"]["name"], "weapon");
    let tools = told[1]["result"]["tools"].as_array().unwrap();
    for name in ["weapon_list", "weapon_invoke", "weapon_providers"] {
        assert!(tools.iter().any(|tool| tool["name"] == name), "{name}");
    }
    // The folder it reads is this repository.
    let listed = told[2]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(listed.contains("local-root-just-mcp"), "{}", told[2]);
}

#[test]
fn the_registration_opens_nothing_that_is_closed() {
    let asked = registered();
    // No configuration, no variable and no path of one machine: whoever clones gets the defaults.
    assert_eq!(
        asked,
        json!({ "command": "weapon", "args": ["--root", ".", "mcp"] })
    );
    let params = json!({ "name": "weapon_summary", "arguments": {} });
    let told =
        answers(&[json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params })]);
    let said = told[0]["result"]["content"][0]["text"].as_str().unwrap();
    let modes = serde_json::from_str::<Value>(said).unwrap()["modes"].clone();
    assert_eq!(modes["exec"], false);
    assert_eq!(modes["elevated"], false);
}
