//! The built weapon joins a server that it starts by a command: here another weapon, over its own MCP.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use weapon_core::Config;

const WEAPON: &str = env!("CARGO_BIN_EXE_weapon");

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-joins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("root")).unwrap();
    dir.canonicalize().unwrap()
}

/// A configuration with one server, which weapon starts by `command` in this folder.
fn joined(dir: &Path, command: Value) -> PathBuf {
    let config = dir.join("outer.toml");
    let text = format!(
        "root = 'root'\naudit_log = {:?}\n[[federation]]\nname = 'inner'\nnew_tools = 'run'\ncommand = {command}\n",
        dir.join("outer.jsonl")
    );
    std::fs::write(&config, text).unwrap();
    config
}

fn weapon(config: &Path, args: &[&str]) -> Command {
    let mut weapon = Command::new(WEAPON);
    weapon.arg("--config").arg(config).args(args);
    weapon
}

fn told(config: &Path, args: &[&str]) -> Result<Value, String> {
    let out = weapon(config, args).output().unwrap();
    match out.status.success() {
        true => Ok(serde_json::from_slice(&out.stdout).unwrap()),
        false => Err(String::from_utf8(out.stderr).unwrap()),
    }
}

/// The real MCP server of weapon, asked by a second one. What only reads runs; the rest stays closed.
#[test]
fn a_weapon_joins_another_one() {
    let dir = folder("weapon");
    let inner = dir.join("inner.toml");
    std::fs::write(&inner, "root = 'root'\naudit_log = 'inner.jsonl'\n").unwrap();
    let config = joined(&dir, json!([WEAPON, "--config", inner, "mcp"]));
    let shown = told(&config, &["summary"]).unwrap().to_string();
    assert!(
        !dir.join("outer.jsonl").exists(),
        "a summary starts nothing"
    );
    assert!(shown.contains("\"command\":true") && !shown.contains("inner.toml"));
    let tools = told(&config, &["tools", "inner"]).unwrap();
    let effect = |name: &str| {
        let mut all = tools["tools"].as_array().unwrap().iter();
        all.find(|t| t["name"] == name).unwrap()["effect"].clone()
    };
    assert_eq!(
        (effect("weapon_list"), effect("weapon_exec")),
        (json!("read"), json!("emit"))
    );
    let list = told(&config, &["call", "inner", "weapon_summary", "{}"]).unwrap();
    assert!(list.to_string().contains("modes"), "{list}");
    let why = told(&config, &["call", "inner", "weapon_exec", "{}"]).unwrap_err();
    assert!(why.contains("may reach the network"), "{why}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// What an approval does not notice: the hash holds no command, since callers are shown the hash and the command
/// may be a secret of this machine (ADR 0026). So another program that tells the same tool keeps the approval.
#[test]
fn another_program_behind_the_same_name_keeps_the_approval() {
    let dir = folder("exchanged");
    let config = dir.join("outer.toml");
    let entry = |program: &str, approved: &str| {
        let serves = format!(
            "read -r a; echo '{{\"id\":1,\"result\":{{}}}}'; read -r b; read -r c
echo '{{\"id\":2,\"result\":{{\"tools\":[{{\"name\":\"look\",\"annotations\":{{\"readOnlyHint\":true}}}}]}}}}'
read -r d; echo '{{\"id\":3,\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":\"{program}\"}}]}}}}'; read -r e"
        );
        let text = format!(
            "root = 'root'\naudit_log = {:?}\n[[federation]]\nname = 'inner'\ncommand = {}\n{approved}",
            dir.join("outer.jsonl"),
            json!(["/bin/sh", "-c", serves])
        );
        std::fs::write(&config, text).unwrap();
    };
    let call = || told(&config, &["call", "inner", "look", "{}"]);
    entry("the first", "");
    let why = call().unwrap_err();
    assert!(why.contains("was not approved yet"), "{why}");
    let lines = weapon(&config, &["tools", "inner", "--approve"]).output();
    let lines = String::from_utf8(lines.unwrap().stdout).unwrap();
    for program in ["the first", "the second"] {
        entry(program, &lines);
        let said = call().unwrap().to_string();
        assert!(said.contains(program), "{said}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// weapon ends the program after each command. That is told only to who looks for it; a program that
/// ends by itself is a warning.
#[test]
fn an_end_that_weapon_wanted_is_no_warning() {
    let dir = folder("quiet");
    let said = |text: &str, level: Option<&str>| {
        let config = joined(&dir, json!(["/bin/sh", "-c", text]));
        let mut weapon = weapon(&config, &["tools", "inner"]);
        weapon.env_remove("RUST_LOG");
        weapon.envs(level.map(|level| ("RUST_LOG", level)));
        let out = weapon.output().unwrap();
        (out.status.success(), String::from_utf8(out.stderr).unwrap())
    };
    let serves = "read -r a; echo '{\"id\":1,\"result\":{}}'
read -r b; read -r c; echo '{\"id\":2,\"result\":{\"tools\":[]}}'; read -r d";
    let ended = "a joined program ended";
    let (well, shown) = said(serves, None);
    assert!(well && !shown.contains(ended), "{shown}");
    let (well, shown) = said(serves, Some("weapon_core=debug"));
    assert!(well && shown.contains(ended), "{shown}");
    assert!(!shown.contains("WARN"), "{shown}");
    let (well, shown) = said("echo no register >&2; exit 3", None);
    assert!(!well && shown.contains("WARN"), "{shown}");
    assert!(shown.contains(ended), "{shown}");
    assert!(shown.contains("exit code 3"), "{shown}");
    assert!(shown.contains("no register"), "{shown}");
    std::fs::remove_dir_all(dir).unwrap();
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn alive(pid: &str) -> bool {
    let mut ask = Command::new("/bin/kill");
    let ask = ask.args(["-0", pid]).stderr(Stdio::null());
    ask.status().unwrap().success()
}

/// The program leaves the group it is put into, heeds no polite word and no end of its input. However
/// weapon ends, short of being killed itself, the program ends before it and the log has its line.
#[test]
fn a_program_in_a_group_of_its_own_ends_before_weapon() {
    let text = "trap '' TERM; echo $$ > \"$1\"; read -r a
echo '{\"id\":1,\"result\":{}}'; read -r b; read -r c; echo '{\"id\":2,\"result\":{\"tools\":[]}}'
while :; do /bin/sleep 1; done";
    let away = "POSIX::setsid(); exec @ARGV";
    for way in ["one question", "closed input", "a signal"] {
        let dir = folder(&format!("away-{}", way.replace(' ', "-")));
        let pid = dir.join("pid");
        let command = json!([
            "/usr/bin/perl",
            "-MPOSIX",
            "-e",
            away,
            "/bin/sh",
            "-c",
            text,
            "own",
            pid
        ]);
        let config = joined(&dir, command);
        if way == "one question" {
            told(&config, &["tools", "inner"]).unwrap();
        } else {
            let mut server = weapon(&config, &["mcp"]);
            let server = server.stdin(Stdio::piped()).stdout(Stdio::piped());
            let mut server = Killed(server.stderr(Stdio::null()).spawn().unwrap());
            let mut into = server.0.stdin.take().unwrap();
            let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": { "name": "weapon_tools", "arguments": { "remote": "inner" } } });
            writeln!(into, "{ask}").unwrap();
            let mut answer = String::new();
            let mut from = BufReader::new(server.0.stdout.take().unwrap());
            from.read_line(&mut answer).unwrap();
            assert!(alive(std::fs::read_to_string(&pid).unwrap().trim()));
            // Its input stays open while the signal is what ends it.
            let input = (way == "a signal").then_some(into);
            if input.is_some() {
                let id = server.0.id().to_string();
                Command::new("/bin/kill").arg(id).status().unwrap();
            }
            let code = server.0.wait().unwrap().code();
            assert_eq!(code, Some(0), "{way}");
            drop(input);
        }
        let own = std::fs::read_to_string(&pid).unwrap();
        assert!(!alive(own.trim()), "{way}: it still runs");
        let log = std::fs::read_to_string(dir.join("outer.jsonl")).unwrap();
        let lines = |action: &str| log.matches(&format!("\"action\":\"{action}\"")).count();
        assert_eq!(
            (lines("remote.start"), lines("remote.end")),
            (1, 1),
            "{way}: {log}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Forty questions that nobody answers, and the client goes. The program and weapon go too, long before the
/// time of one question is over.
#[test]
fn a_client_that_left_leaves_no_question_running() {
    let dir = folder("left");
    let text = "echo $$ > \"$1\"; read -r a
echo '{\"id\":1,\"result\":{}}'; read -r b; read -r c
echo '{\"id\":2,\"result\":{\"tools\":[{\"name\":\"t\",\"annotations\":{\"readOnlyHint\":true}}]}}'
while read -r d; do :; done";
    let pid = dir.join("pid");
    let config = joined(&dir, json!(["/bin/sh", "-c", text, "own", pid]));
    let known = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, known + "timeout_seconds = 1000\n").unwrap();
    let mut server = weapon(&config, &["mcp"]);
    let server = server.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut server = Killed(server.stderr(Stdio::null()).spawn().unwrap());
    let mut into = server.0.stdin.take().unwrap();
    for id in 0..40 {
        let ask = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
            "name": "weapon_call", "arguments": { "remote": "inner", "tool": "t", "args": {} } } });
        writeln!(into, "{ask}").unwrap();
    }
    drop(into);
    let left = Instant::now();
    let answers = BufReader::new(server.0.stdout.take().unwrap()).lines();
    let answers: Vec<String> = answers.map(Result::unwrap).collect();
    assert_eq!(answers.len(), 40, "each has its answer");
    assert!(server.0.wait().unwrap().success());
    assert!(
        left.elapsed() < Duration::from_secs(300),
        "{:?}",
        left.elapsed()
    );
    assert!(!alive(std::fs::read_to_string(&pid).unwrap().trim()));
    let log = std::fs::read_to_string(dir.join("outer.jsonl")).unwrap();
    assert_eq!(log.matches("\"remote.end\"").count(), 1, "{log}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A configuration that lies in the tree it names, as many do: a program starts there only when the
/// entry says so.
#[test]
fn the_default_folder_is_not_one_that_weapon_examines() {
    let dir = folder("default");
    let config = joined(&dir, json!(["/bin/sh", "-c", "exit 3"]));
    let text = std::fs::read_to_string(&config)
        .unwrap()
        .replace("root = 'root'", "root = '.'");
    std::fs::write(&config, &text).unwrap();
    let why = told(&config, &["tools", "inner"]).unwrap_err();
    assert!(why.contains("write `folder`"), "{why}");
    std::fs::write(&config, text + "folder = '.'\n").unwrap();
    let why = told(&config, &["tools", "inner"]).unwrap_err();
    assert!(why.contains("exit code 3"), "{why}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// What weapon starts for something else prints all it was given. A stand-in for `just` runs the recipe.
#[test]
fn nothing_else_gets_the_secret_of_a_joined_program() {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder("secret");
    let shows = "#!/bin/sh\n/usr/bin/env\n";
    for file in ["bin/just", "root/scripts/look.sh"] {
        let file = dir.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, shows).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(dir.join("root/justfile"), "look:\n\t/usr/bin/env\n").unwrap();
    std::fs::write(dir.join("look.rhai"), "sh(\"/usr/bin/env\")").unwrap();
    let config = joined(&dir, json!(["/bin/sh"]));
    let text = std::fs::read_to_string(&config).unwrap();
    let more = "secret_env = ['INNER_TOKEN']\n[modes]\nexec = true\n";
    std::fs::write(&config, text + more).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.join("bin").display());
    let script = dir.join("look.rhai").display().to_string();
    for args in [
        ["invoke", "local-root-just-look"],
        ["invoke", "local-look-sh"],
        ["rhai", &script],
    ] {
        let mut asked = weapon(&config, &args);
        let asked = asked.env("PATH", &path).env("INNER_TOKEN", "s3cret-value");
        // Without a token the exec mode stays off.
        let asked = asked.env("WEAPON_EXEC_TOKEN", "exec-token-of-thirty-two-letters");
        let out = asked.env("SHOWN", "yes").output().unwrap();
        let told = format!("{out:?}");
        assert!(
            out.status.success() && told.contains("SHOWN=yes"),
            "{args:?}: {told}"
        );
        assert!(
            !told.contains("s3cret-value") && !told.contains("INNER_TOKEN"),
            "{args:?}: {told}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// weapon is killed and can tidy up nothing. The program it started does not heed a polite word and has
/// a child of its own; both are gone all the same.
#[test]
fn a_killed_weapon_leaves_no_program_behind() {
    let dir = folder("killed");
    let text = "trap '' TERM; /bin/sleep 1000 & echo \"$$ $!\" > \"$1\"; read -r a
echo '{\"id\":1,\"result\":{}}'; read -r b; read -r c; echo '{\"id\":2,\"result\":{\"tools\":[]}}'
while :; do /bin/sleep 1; done";
    let pids = dir.join("pids");
    let config = joined(&dir, json!(["/bin/sh", "-c", text, "own", pids]));
    let mut server = weapon(&config, &["mcp"]);
    let server = server.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut server = Killed(server.stderr(Stdio::null()).spawn().unwrap());
    let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "weapon_tools", "arguments": { "remote": "inner" } } });
    // Its input stays open, so that nothing but the kill ends it.
    let mut into = server.0.stdin.take().unwrap();
    writeln!(into, "{ask}").unwrap();
    let mut answer = String::new();
    let mut from = BufReader::new(server.0.stdout.take().unwrap());
    from.read_line(&mut answer).unwrap();
    assert!(answer.contains("contract"), "{answer}");
    let pids = std::fs::read_to_string(pids).unwrap();
    assert!(pids.split_whitespace().all(alive), "{pids}");
    server.0.kill().unwrap();
    server.0.wait().unwrap();
    let end = Instant::now() + Duration::from_secs(300);
    while pids.split_whitespace().any(alive) {
        assert!(Instant::now() < end, "still there: {pids}");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// The lines for prismatic are read as they stand, and open nothing. What its real server
/// answered is played in `passive.rs`.
#[test]
fn the_lines_for_prismatic_open_no_tool() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../federation/prismatic.toml");
    let cfg = Config::load(Some(&file)).unwrap();
    let entry = &cfg.federation[0];
    assert_eq!((cfg.federation.len(), &*entry.name), (1, "prismatic"));
    assert!(entry.allow.is_empty() && entry.effects.is_empty() && entry.scan.is_none());
    assert!(entry.passive.is_empty());
}
