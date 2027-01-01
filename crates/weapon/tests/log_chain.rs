//! The chain of the audit log as the built program keeps it: the server and the command line write to one
//! file at once, one of them is killed, and `weapon audit` says what became of the log.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use common::{ended, serving};

/// A folder with a script that says something, and one that runs until it is told to end.
fn desk(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-chain-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::write(dir.join("scripts/say.sh"), "echo \"said $1\"\nexit $1\n").unwrap();
    let long =
        "touch \"$1/on\"\nwhile [ ! -e \"$1/off\" ]; do sleep 0.05; done\ntouch \"$1/over\"\n";
    std::fs::write(dir.join("scripts/long.sh"), long).unwrap();
    std::fs::write(dir.join("weapon.toml"), OPEN).unwrap();
    dir
}

/// `long.sh` writes where it is told to, which is a sign.
const OPEN: &str = "audit_log = \"audit.jsonl\"\n[modes]\nelevated = true\n";

fn weapon(dir: &Path, words: &[&str]) -> Command {
    let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
    weapon.arg("--config").arg(dir.join("weapon.toml"));
    weapon.arg("--root").arg(dir).args(words).current_dir(dir);
    weapon
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    weapon
}

fn audit(dir: &Path, words: &[&str]) -> (Option<i32>, Value) {
    let Output {
        status,
        stdout,
        stderr,
    } = weapon(dir, words).output().unwrap();
    let told = serde_json::from_slice(&stdout);
    let told = told.unwrap_or_else(|_| String::from_utf8(stderr).unwrap().into());
    (status.code(), told)
}

fn until(file: &Path) {
    let began = Instant::now();
    while !file.exists() {
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "no {}",
            file.display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_server_and_commands_that_write_at_once_keep_one_chain() {
    let dir = desk("many");
    let mut server = weapon(&dir, &["mcp"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = server.stdin.take().unwrap();
    let mut commands = Vec::new();
    for id in 0..8 {
        let args = json!({ "id": "local-say-sh", "args": ["0"] });
        let call = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "weapon_invoke", "arguments": args } });
        writeln!(pipe, "{call}").unwrap();
        commands.push(
            weapon(&dir, &["invoke", "local-say-sh", "3"])
                .spawn()
                .unwrap(),
        );
    }
    drop(pipe);
    for command in commands {
        assert_eq!(command.wait_with_output().unwrap().status.code(), Some(3));
    }
    assert!(server.wait_with_output().unwrap().status.success());
    let (code, told) = audit(&dir, &["audit"]);
    assert_eq!(
        (code, &told["state"], &told["lines"]),
        (Some(0), &json!("whole"), &json!(32))
    );
    let counts = ["open", "stray", "back", "cut"].map(|what| told[what]["count"].clone());
    assert_eq!(counts, [0, 0, 0, 0], "{told}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_weapon_that_is_killed_leaves_a_beginning_that_is_listed() {
    let dir = desk("killed");
    let at = dir.to_str().unwrap();
    let mut run = weapon(&dir, &["invoke", "local-long-sh", at])
        .spawn()
        .unwrap();
    until(&dir.join("on"));
    run.kill().unwrap();
    run.wait().unwrap();
    std::fs::write(dir.join("off"), "").unwrap();
    until(&dir.join("over"));
    let out = weapon(&dir, &["invoke", "local-say-sh", "0"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let (code, told) = audit(&dir, &["audit"]);
    assert_eq!(
        (code, &told["lines"], &told["open"]["count"]),
        (Some(0), &json!(3), &json!(1))
    );
    let open = &told["open"]["first"][0];
    assert_eq!(
        (&open["line"], &open["action"]),
        (&json!(1), &json!("invoke"))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_log_that_is_not_whole_ends_with_a_code_of_its_own() {
    let dir = desk("changed");
    for _ in 0..2 {
        let out = weapon(&dir, &["invoke", "local-say-sh", "0"])
            .output()
            .unwrap();
        assert!(out.status.success());
    }
    let log = dir.join("audit.jsonl");
    let text = std::fs::read_to_string(&log).unwrap();
    let last = text.lines().last().unwrap();
    let (code, told) = audit(&dir, &["audit", "--line", last]);
    assert_eq!((code, &told["noted"]["held"]), (Some(0), &json!(true)));
    let hash = told["last"]["hash"].as_str().unwrap();
    // The end is cut off: the chain is whole, and only the noted hash shows it.
    std::fs::write(&log, text.split_inclusive('\n').take(3).collect::<String>()).unwrap();
    assert_eq!(audit(&dir, &["audit"]).0, Some(0));
    let (code, told) = audit(&dir, &["audit", "--hash", hash]);
    assert_eq!(
        (code, &told["state"], &told["noted"]["held"]),
        (Some(1), &json!("whole"), &json!(false))
    );
    std::fs::write(&log, text.replacen("[\"0\"]", "[\"7\"]", 1)).unwrap();
    let (code, told) = audit(&dir, &["audit"]);
    assert_eq!(
        (code, &told["breaks"]["first"][0]["line"]),
        (Some(1), &json!(2))
    );
    // A line that nobody can read, and a log without a chain, are neither whole nor broken.
    std::fs::write(&log, format!("{text}?\n")).unwrap();
    let (code, told) = audit(&dir, &["audit"]);
    assert_eq!((code, &told["state"]), (Some(3), &json!("whole")));
    std::fs::write(&log, "{\"action\":\"old\"}\n").unwrap();
    let (code, told) = audit(&dir, &["audit"]);
    assert_eq!((code, &told["state"]), (Some(3), &json!("none")));
    // Whoever reads the answer or the help is told what neither can show.
    let limit = weapon_core::chain::LIMIT;
    let said = told["limit"].as_str().unwrap();
    assert!(
        said.starts_with(limit) && said.contains("lines up to 1,"),
        "{said}"
    );
    let help = weapon(&dir, &["audit", "--help"]).output().unwrap().stdout;
    let help = String::from_utf8(help).unwrap();
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(help.contains(limit), "{help}");
    std::fs::remove_file(&log).unwrap();
    let (code, why) = audit(&dir, &["audit"]);
    assert_eq!(code, Some(1));
    assert!(why.as_str().unwrap().contains("cannot be checked"), "{why}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
fn signal(name: &str, pid: u32) {
    let mut kill = Command::new("/bin/kill");
    assert!(kill
        .args([name, &pid.to_string()])
        .status()
        .unwrap()
        .success());
}

/// Waits until the script is gone that wrote its number to the desk.
#[cfg(unix)]
fn gone(dir: &Path) {
    let pid = std::fs::read_to_string(dir.join("pid")).unwrap();
    let state = || {
        let mut ps = Command::new("ps");
        ps.args(["-o", "stat=", "-p", pid.trim()])
            .output()
            .unwrap()
            .stdout
    };
    let began = Instant::now();
    // Dead, or waiting for a parent to notice.
    while !state().is_empty() && !state().starts_with(b"Z") {
        assert!(began.elapsed() < Duration::from_secs(60), "it goes on");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Nobody has to be killed for a beginning without an end, unless weapon itself is.
#[cfg(unix)]
#[test]
fn a_server_that_is_told_to_stop_leaves_no_beginning_open() {
    let dir = desk("term");
    let token = "local_token = \"door\"\nbind = \"127.0.0.1:0\"\n";
    std::fs::write(dir.join("weapon.toml"), format!("{token}{OPEN}")).unwrap();
    // The child of the script holds its output open, so the script alone is not enough.
    let script = "echo $$ > \"$1/pid\"\nsleep 300 &\ntouch \"$1/on\"\nwait\n";
    std::fs::write(dir.join("scripts/long.sh"), script).unwrap();
    let args = json!({ "id": "local-long-sh", "args": [dir] });
    for (surface, name) in [("serve", "-TERM"), ("mcp", "-INT")] {
        let mut server = weapon(&dir, &[surface])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = BufReader::new(server.stdout.take().unwrap()).lines();
        let mut pipe = server.stdin.take().unwrap();
        let asks = match surface {
            "serve" => {
                let line = said.next().unwrap().unwrap();
                let mut words = line.split_whitespace();
                let url = words.find(|w| w.starts_with("http")).unwrap();
                let (url, args) = (format!("{url}/invoke"), args.clone());
                Some(std::thread::spawn(move || {
                    let asked = ureq::post(&url).set("authorization", "Bearer door");
                    asked.send_json(args).map(|answer| answer.status())
                }))
            }
            _ => {
                let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": { "name": "weapon_invoke", "arguments": args } });
                writeln!(pipe, "{call}").unwrap();
                None
            }
        };
        until(&dir.join("on"));
        std::fs::remove_file(dir.join("on")).unwrap();
        let began = Instant::now();
        signal(name, server.id());
        assert!(server.wait().unwrap().success(), "{surface}");
        assert!(began.elapsed() < Duration::from_secs(30), "{surface}");
        // The caller learns that a signal ended it.
        match asks {
            Some(asks) => assert_eq!(asks.join().unwrap().unwrap(), 200),
            None => assert!(said.next().unwrap().unwrap().contains("exit")),
        }
        drop(pipe);
        gone(&dir);
    }
    let (code, told) = audit(&dir, &["audit"]);
    let read = (code, &told["lines"], &told["open"]["count"]);
    assert_eq!(read, (Some(0), &json!(4), &json!(0)));
    let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert_eq!(log.matches("ended by a signal").count(), 2, "{log}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The client is gone, and what it had asked for still runs.
#[cfg(unix)]
#[test]
fn an_mcp_server_without_a_reader_can_be_told_to_stop() {
    let dir = desk("unread");
    let script = "echo $$ > \"$1/pid\"\ntouch \"$1/on\"\nsleep 300\n";
    std::fs::write(dir.join("scripts/long.sh"), script).unwrap();
    let mut command = weapon(&dir, &["mcp"]);
    let mut server = command.stdin(Stdio::piped()).spawn().unwrap();
    let mut pipe = server.stdin.take().unwrap();
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "weapon_invoke", "arguments": { "id": "local-long-sh", "args": [dir] } } });
    writeln!(pipe, "{call}").unwrap();
    until(&dir.join("on"));
    drop(server.stdout.take());
    writeln!(
        pipe,
        "{}",
        json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" })
    )
    .unwrap();
    // It cannot be seen from outside when the answer found no reader. Both orders have to end.
    std::thread::sleep(Duration::from_millis(300));
    signal("-TERM", server.id());
    assert_eq!(ended(&mut server).code(), Some(1));
    gone(&dir);
    let (_, told) = audit(&dir, &["audit"]);
    assert_eq!(
        (&told["lines"], &told["open"]["count"]),
        (&json!(2), &json!(0))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// A pipe that nobody reads as the log: nothing starts, the caller hears why, and others are answered.
#[cfg(unix)]
#[test]
fn a_log_that_nobody_reads_is_given_up_on_every_surface() {
    let dir = desk("fifo");
    let log = dir.join("log.fifo");
    let made = Command::new("mkfifo").arg(&log).status().unwrap();
    assert!(made.success());
    let config = "audit_log = \"log.fifo\"\nlocal_token = \"door\"\nbind = \"127.0.0.1:0\"\n";
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    let script = "touch ran\n";
    std::fs::write(dir.join("scripts/say.sh"), script).unwrap();
    let out = weapon(&dir, &["invoke", "local-say-sh"]).output().unwrap();
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(
        !out.status.success() && why.contains("nobody reads"),
        "{why}"
    );
    let server = serving(weapon(&dir, &["serve"]));
    let ask = |path: &str, token: &str, body: Value| {
        // Kept for another question, a connection that the server closed first is an error on macOS.
        let asked = ureq::post(&format!("{}{path}", server.url)).set("connection", "close");
        let answer = match asked.set("authorization", token).send_json(body) {
            Err(ureq::Error::Status(_, answer)) => answer,
            answer => answer.unwrap(),
        };
        (answer.status(), answer.into_string().unwrap())
    };
    let strangers = std::thread::scope(|all| {
        let one = || ask("/invoke", "Bearer guess", json!({}));
        let many: Vec<_> = (0..30).map(|_| all.spawn(one)).collect();
        let known = ask("/invoke", "Bearer door", json!({ "id": "local-say-sh" }));
        assert_eq!(known.0, 400);
        assert!(known.1.contains("nobody reads"), "{}", known.1);
        assert!(!known.1.contains("log.fifo"), "a caller learns no path");
        many.into_iter()
            .map(|one| one.join().unwrap().0)
            .collect::<Vec<_>>()
    });
    assert_eq!(strangers, [401; 30]);
    let found = walk(&dir);
    assert!(!found.contains(&"ran".to_string()), "{found:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The names of all files of a desk.
#[cfg(unix)]
fn walk(dir: &Path) -> Vec<String> {
    let folders = [dir.to_path_buf(), dir.join("scripts")];
    let all = folders.iter().flat_map(|f| std::fs::read_dir(f).unwrap());
    let names = all.map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
    names.collect()
}
