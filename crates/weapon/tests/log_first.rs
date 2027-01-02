//! The audit line stands before the program starts, and what cannot be logged does not start.
//! Asked from outside, of the real binary over MCP: the program that is run reads the log itself.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

/// A folder with one script, which leaves a mark and tells how many lines the log has.
fn examined(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-first-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("root/scripts")).unwrap();
    let text = "touch \"$1/ran\"\ngrep -c '\"action\":\"invoke\"' \"$1/audit.jsonl\"\n";
    std::fs::write(dir.join("root/scripts/look.sh"), text).unwrap();
    dir
}

/// The answer of `weapon mcp` to one call.
fn asked(dir: &Path, log: &str, tool: &str, args: Value) -> String {
    let config = dir.join("weapon.toml");
    let text = format!(
        "root = {:?}\naudit_log = {:?}\nexec_token = 'exec-token-of-thirty-two-letters'\n[modes]\nexec = true\nelevated = true\n",
        dir.join("root"),
        dir.join(log)
    );
    std::fs::write(&config, text).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_weapon"))
        .arg("--config")
        .arg(&config)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": tool, "arguments": args } });
    let mut pipe = child.stdin.take().unwrap();
    writeln!(pipe, "{call}").unwrap();
    drop(pipe);
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

/// Ask for the script, or for the same work through the shell.
fn both(dir: &Path, log: &str) -> [String; 2] {
    let ran = dir.join("ran");
    let invoke = json!({ "id": "local-look-sh", "args": [dir] });
    let command = format!(
        "touch {ran:?}; grep -c '\"action\":\"exec\"' {:?}",
        dir.join(log)
    );
    let exec = json!({ "command": command, "token": "exec-token-of-thirty-two-letters" });
    [("weapon_invoke", invoke), ("weapon_exec", exec)].map(|(tool, args)| {
        let _ = std::fs::remove_file(&ran);
        let answer = asked(dir, log, tool, args);
        format!("ran {} {answer}", ran.exists())
    })
}

#[test]
fn a_program_that_starts_finds_its_own_line_in_the_log() {
    let dir = examined("line");
    for answer in both(&dir, "audit.jsonl") {
        assert!(answer.starts_with("ran true"), "{answer}");
        assert!(
            answer.contains(r#"\"stdout\":\"1\\n\""#) || answer.contains(r#"1\\n"#),
            "{answer}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_cannot_be_logged_does_not_start() {
    let dir = examined("deaf");
    // The log is a folder, so no line can be written.
    for answer in both(&dir, "root") {
        assert!(answer.starts_with("ran false"), "{answer}");
        assert!(answer.contains("directory"), "{answer}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
