//! `weapon invoke` as an operator runs it: the capability's output and exit code come back, the call
//! is in the audit log, and a machine that may run nothing says so and leaves a line too.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn invoke(dir: &Path, words: &[&str]) -> Output {
    let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
    weapon.arg("--config").arg(dir.join("weapon.toml"));
    weapon.arg("--root").arg(dir).arg("invoke");
    weapon.args(words).current_dir(dir).output().unwrap()
}

/// The exception to "a scan starts only inside the engagement", which every page that promises it links to.
#[test]
fn a_script_of_yours_runs_without_an_engagement() {
    let dir = std::env::temp_dir().join(format!("weapon-beside-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    // It would start a scanner; here it only says so, and nothing is sent.
    let script = "echo \"scanner --rate 100 192.0.2.0/28\"\n";
    std::fs::write(dir.join("scripts/scan.sh"), script).unwrap();
    let config = "audit_log = \"audit.jsonl\"\n";
    std::fs::write(dir.join("weapon.toml"), config).unwrap();

    let out = invoke(&dir, &["local-scan-sh"]);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{said}");
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(told["stdout"], "scanner --rate 100 192.0.2.0/28\n");
    let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    let actions = log.lines().map(|line| {
        let line: Value = serde_json::from_str(line).unwrap();
        line["action"].as_str().unwrap().to_string()
    });
    assert_eq!(actions.collect::<Vec<_>>(), ["invoke", "end"], "{log}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_command_runs_a_capability_and_passes_its_exit_code_on() {
    let dir = std::env::temp_dir().join(format!("weapon-invoke-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::write(dir.join("scripts/say.sh"), "echo \"said $1\"\nexit $2\n").unwrap();
    let config = dir.join("weapon.toml");
    std::fs::write(&config, "audit_log = \"audit.jsonl\"\n").unwrap();
    let log = || std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    let last = || -> Value { serde_json::from_str(log().lines().last().unwrap()).unwrap() };

    let out = invoke(&dir, &["local-say-sh", "x", "0"]);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{said}");
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(told["stdout"], "said x\n");
    assert!(log().contains("local-say-sh"), "{}", log());

    let out = invoke(&dir, &["local-say-sh", "x", "3"]);
    assert_eq!(out.status.code(), Some(3));
    let of = weapon_core::library::hash(format!("{}\n", log().lines().nth(2).unwrap()).as_bytes());
    assert_eq!(
        (&last()["of"], &last()["detail"]["exit"]),
        (&of.into(), &3.into())
    );
    assert!(last()["detail"]["ms"].is_u64() && !log().contains("said x"));
    // Nobody looks whether its output is whole.
    assert!(last()["detail"].get("cut").is_none());
    let out = invoke(&dir, &["no-such-capability"]);
    assert!(!out.status.success() && out.stdout.is_empty());
    assert_eq!(last()["action"], "refused");
    // No shell reads what a script gets, and one reads what a recipe gets.
    let out = invoke(&dir, &["local-say-sh", "x; echo injected", "0"]);
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(told["stdout"], "said x; echo injected\n");
    let greet = "local-proj-just-greet";
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    std::fs::write(
        dir.join("proj/justfile"),
        "greet name:\n\t@echo hello {{name}}\n",
    )
    .unwrap();
    let out = invoke(&dir, &[greet, "world"]);
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(told["stdout"], "hello world\n");
    let out = invoke(&dir, &[greet, "x; echo injected"]);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        out.stdout.is_empty() && said.contains("puts it into a shell"),
        "{said}"
    );
    assert_eq!(last()["action"], "refused");
    // With exec mode on, whoever types the command has the shell already.
    let open = "audit_log = \"audit.jsonl\"\nexec_token = \"exec-token-of-thirty-two-letters\"\n[modes]\nexec = true\n";
    std::fs::write(&config, open).unwrap();
    let out = invoke(&dir, &[greet, "x; echo injected"]);
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(told["stdout"], "hello x\ninjected\n");
    assert_eq!(last()["action"], "end");

    let off = "audit_log = \"audit.jsonl\"\n[modes]\norchestrate = false\n";
    std::fs::write(&config, off).unwrap();
    let before = log().lines().count();
    let out = invoke(&dir, &["local-say-sh", "x", "0"]);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(said.contains("orchestrate"), "{said}");
    assert_eq!(log().lines().count(), before + 1, "the refusal is logged");
    std::fs::remove_dir_all(&dir).unwrap();
}
