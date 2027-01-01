//! `lookup` from outside: the built program, with shell scripts in the place of whois and nmap. Nothing
//! is sent anywhere.

use std::ffi::OsString;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::lookup::{Lookup, Question};
use weapon_core::Config;
use weapon_flow::lookup::{look_up, LONGEST};
use weapon_flow::server::Again;

mod common;
use common::{serving, Served, ANY};

/// A folder of its own with a configuration and stand-ins that do what `script` says. In it `$D` is
/// the folder and `$1` the target.
struct Desk(PathBuf);

impl Desk {
    fn new(name: &str, script: &str, more: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("weapon-ask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let at = dir.display();
        for tool in &weapon_arsenal::catalog::TOOLS {
            let file = dir.join("bin").join(tool.program);
            std::fs::write(&file, format!("#!/bin/sh\nD='{at}'\n{script}\n")).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let text = format!("root = '{at}'\naudit_log = '{at}/audit.jsonl'\n{more}\n");
        std::fs::write(dir.join("weapon.toml"), text).unwrap();
        Self(dir)
    }

    fn path(&self) -> String {
        format!("{}/bin:/usr/bin:/bin", self.0.display())
    }

    fn ask(&self, tool: &str, longest: Duration, gone: bool) -> Result<Value, String> {
        let home = std::env::var_os("HOME").unwrap();
        self.ask_at(home, tool, longest, gone)
    }

    fn ask_at(
        &self,
        home: OsString,
        tool: &str,
        longest: Duration,
        gone: bool,
    ) -> Result<Value, String> {
        let weapon = env!("CARGO_BIN_EXE_weapon");
        self.ask_through(weapon, home, tool, longest, &AtomicBool::new(gone))
    }

    /// Ask through a program that is started in the place of weapon.
    fn ask_through(
        &self,
        program: &str,
        home: OsString,
        tool: &str,
        longest: Duration,
        gone: &AtomicBool,
    ) -> Result<Value, String> {
        let file = self.0.join("weapon.toml");
        let again = Again {
            program: program.into(),
            args: vec!["--config".into(), file.clone().into()],
            // The home is a part of the configuration, which both have to read alike.
            vars: vec![("PATH".into(), self.path().into()), ("HOME".into(), home)],
            counted: Arc::default(),
        };
        let cfg = Config::load(Some(&file)).unwrap();
        let question = Question {
            cfg: &cfg,
            audit: &Audit::new(&cfg.audit_log),
            caller: "mcp",
            asked: &Lookup {
                tool: tool.into(),
                target: "example.com".into(),
            },
            gone,
        };
        look_up(&again, &question, longest)
    }

    /// A server whose local token is `local`.
    fn serve(&self) -> Served {
        let file = self.0.join("weapon.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        let door = format!("bind = '{ANY}'\nlocal_token = 'local'\n{text}");
        std::fs::write(&file, door).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(file).arg("serve");
        command.env("PATH", self.path());
        serving(command)
    }

    fn log(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap_or_default();
        let lines = text.lines().map(|l| serde_json::from_str(l).unwrap());
        lines.collect()
    }

    /// Wait until the program has written its number to the file `pid`.
    fn program_runs(&self) {
        let until = Instant::now() + Duration::from_secs(30);
        let pid = self.0.join("pid");
        while std::fs::read_to_string(&pid).map_or(true, |text| !text.ends_with('\n')) {
            assert!(Instant::now() < until, "the program did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The program wrote its number to the file `pid`. Wait until it is gone.
    fn program_is_gone(&self) {
        let pid = std::fs::read_to_string(self.0.join("pid")).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        let runs = || Command::new("kill").args(["-0", pid.trim()]).output();
        while runs().unwrap().status.success() {
            assert!(Instant::now() < until, "{pid} still runs");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_answer_holds_what_the_program_said_and_the_log_who_asked() {
    // Longer than weapon waits before it asks for the first time whether somebody still listens.
    let slow = "echo \"registrar: $1\"\necho hm >&2\nsleep 1\nexit 3";
    let desk = Desk::new("whole", slow, "");
    let told = desk.ask("whois", LONGEST, false).unwrap();
    assert_eq!((&told["code"], &told["cut"]), (&json!(3), &Value::Null));
    let lines = told["lines"].as_array().unwrap();
    for (channel, text) in [("stdout", "registrar: example.com"), ("stderr", "hm")] {
        let line = json!({ "channel": channel, "text": text });
        assert!(lines.contains(&line), "{told}");
    }
    let log = desk.log();
    let actions: Vec<_> = log.iter().map(|l| l["action"].as_str().unwrap()).collect();
    assert_eq!(actions, ["arsenal.run", "arsenal.end"]);
    assert!(log.iter().all(|l| l["caller"] == "mcp"), "{log:?}");
    assert!(!desk.0.join("audit.jsonl.jobs").exists());
}

#[test]
fn a_program_that_sends_packets_is_refused_and_not_started() {
    let elevated = "[modes]\nelevated = true";
    let desk = Desk::new("active", "touch \"$D/started\"", elevated);
    let why = desk.ask("nmap", LONGEST, false).unwrap_err();
    assert!(why.contains("a scan runs it"), "{why}");
    let log = desk.log();
    assert_eq!((log.len(), &log[0]["action"]), (1, &json!("refused")));
    assert!(!desk.0.join("started").exists());
    let why = desk.ask("nobody", LONGEST, false).unwrap_err();
    assert!(why.contains("nobody"), "{why}");
}

#[test]
fn a_mode_that_is_off_refuses_and_names_the_caller() {
    let desk = Desk::new(
        "mode",
        "touch \"$D/started\"",
        "[modes]\norchestrate = false",
    );
    let why = desk.ask("whois", LONGEST, false).unwrap_err();
    assert!(why.contains("orchestrate"), "{why}");
    assert_eq!(desk.log()[0]["caller"], "mcp");
    assert!(!desk.0.join("started").exists());
}

#[test]
fn an_answer_that_takes_too_long_is_cut_and_its_program_ends() {
    let slow = "echo $$ > \"$D/pid\"\necho first\nsleep 600";
    let desk = Desk::new("slow", slow, "");
    let told = desk.ask("whois", Duration::from_secs(12), false).unwrap();
    assert_eq!(told["cut"], "it took longer than 12 seconds");
    assert_eq!(told["lines"][0]["text"], "first", "{told}");
    assert_eq!(told["code"], Value::Null);
    desk.program_is_gone();
}

#[test]
fn an_answer_that_is_too_long_is_cut_and_its_program_ends() {
    let desk = Desk::new("long", "echo $$ > \"$D/pid\"\nexec yes 0123456789", "");
    let told = desk.ask("whois", LONGEST, false).unwrap();
    let cut = told["cut"].as_str().unwrap();
    assert!(cut.contains("more than one answer holds"), "{cut}");
    let lines = told["lines"].as_array().unwrap().len();
    assert!((1000..100_000).contains(&lines), "{lines}");
    desk.program_is_gone();
}

#[test]
fn nobody_waits_so_nothing_is_told() {
    let desk = Desk::new("gone", "sleep 600", "");
    let why = desk.ask("whois", LONGEST, true).unwrap_err();
    assert!(why.contains("nobody waits"), "{why}");
    assert!(desk.log().is_empty(), "no run was started");
}

#[test]
fn a_caller_who_goes_while_it_runs_ends_the_program() {
    let desk = Desk::new("went", "echo $$ > \"$D/pid\"\nexec sleep 600", "");
    let (gone, home) = (AtomicBool::new(false), std::env::var_os("HOME").unwrap());
    let weapon = env!("CARGO_BIN_EXE_weapon");
    let why = std::thread::scope(|s| {
        s.spawn(|| {
            desk.program_runs();
            gone.store(true, Ordering::SeqCst);
        });
        desk.ask_through(weapon, home, "whois", LONGEST, &gone)
    });
    assert!(why.unwrap_err().contains("nobody waits"));
    desk.program_is_gone();
}

#[test]
fn a_weapon_that_does_not_start_again_is_told() {
    let desk = Desk::new("lost", "exit 0", "");
    let home = std::env::var_os("HOME").unwrap();
    let why = desk.ask_through(
        "/nowhere/weapon",
        home,
        "whois",
        LONGEST,
        &AtomicBool::new(false),
    );
    let why = why.unwrap_err();
    assert!(why.contains("`whois` was not started"), "{why}");
}

#[test]
fn a_run_that_is_stopped_from_outside_says_why() {
    // The parent of the program is its guard.
    let desk = Desk::new("fails", "kill -TERM $PPID\nsleep 600", "");
    let why = desk.ask("whois", LONGEST, false).unwrap_err();
    assert_eq!(why, "`whois`: stopped by the signal TERM");
}

/// A run that weapon refuses the second time, here because it reads another configuration, is an error
/// that says why.
#[test]
fn a_run_with_another_configuration_is_refused_and_says_so() {
    let desk = Desk::new("other", "touch \"$D/started\"", "");
    // A root in the home of the caller, which is another one for the run.
    let file = desk.0.join("weapon.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let own = format!("root = '{}'", desk.0.display());
    assert!(text.contains(&own));
    std::fs::write(&file, text.replace(&own, "root = '~/dev'")).unwrap();
    let other = desk.0.join("home").into_os_string();
    let why = desk.ask_at(other, "whois", LONGEST, false).unwrap_err();
    assert!(why.contains("its error output says why"), "{why}");
    assert!(!desk.0.join("started").exists());
}

fn post(server: &Served, token: &str, target: &str) -> Result<Value, (u16, String)> {
    let ask = ureq::post(&format!("{}/lookup", server.url));
    let ask = ask.set("authorization", &format!("Bearer {token}"));
    match ask.send_json(json!({ "tool": "whois", "target": target })) {
        Ok(told) => Ok(told.into_json().unwrap()),
        Err(ureq::Error::Status(code, told)) => Err((code, told.into_string().unwrap())),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn over_http_it_takes_the_token_and_no_url() {
    let desk = Desk::new("http", "echo \"for $1\"", "");
    let server = desk.serve();
    assert_eq!(post(&server, "wrong", "example.com").unwrap_err().0, 401);
    let told = post(&server, "local", "Example.com").unwrap();
    assert_eq!(told["lines"][0]["text"], "for example.com");
    assert_eq!(
        (&told["target"], &told["cut"]),
        (&json!("example.com"), &Value::Null)
    );
    let (_, why) = post(&server, "local", "https://me:secret@example.com").unwrap_err();
    assert!(why.contains("not a URL"), "{why}");
    let log = json!(desk.log()).to_string();
    assert!(log.contains("\"caller\":\"http\""), "{log}");
    assert!(
        !log.contains("secret") && !why.contains("secret"),
        "{why} {log}"
    );
}

/// The operator breaks the configuration under a running server. weapon is started again to ask, reads
/// that file and fails, and the caller learns nothing of what stands there.
#[test]
fn a_broken_configuration_is_not_told_to_the_caller() {
    let desk = Desk::new("broken", "echo asked", "");
    let server = desk.serve();
    let file = desk.0.join("weapon.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("exec_token = 'topsecret\n{text}")).unwrap();
    let (_, why) = post(&server, "local", "example.com").unwrap_err();
    assert!(
        why.contains("was not asked") && !why.contains("topsecret"),
        "{why}"
    );
}

/// A program that died by a signal has no code, and its answer is whole all the same.
#[test]
fn a_program_that_was_killed_has_told_all_it_said() {
    let desk = Desk::new("signal", "echo all of it; kill -KILL $$", "");
    let told = desk.ask("whois", LONGEST, false).unwrap();
    assert_eq!(told["lines"][0]["text"], "all of it");
    assert_eq!((&told["code"], &told["cut"]), (&Value::Null, &Value::Null));
}

/// The caller goes while the program runs. It ends, and the log says why.
#[test]
fn a_caller_who_leaves_ends_the_program() {
    let desk = Desk::new("leaves", "echo $$ > \"$D/pid\"\nexec sleep 600", "");
    let server = desk.serve();
    let at = server.url.trim_start_matches("http://");
    let asked = json!({ "tool": "whois", "target": "example.com" }).to_string();
    let mut caller = std::net::TcpStream::connect(at).unwrap();
    let head = format!("POST /lookup HTTP/1.1\r\nhost: {at}\r\nauthorization: Bearer local");
    let kind = format!(
        "content-type: application/json\r\ncontent-length: {}",
        asked.len()
    );
    write!(caller, "{head}\r\n{kind}\r\n\r\n{asked}").unwrap();
    // It leaves when the program runs, however long the start took.
    desk.program_runs();
    drop(caller);
    desk.program_is_gone();
    let log = json!(desk.log()).to_string();
    assert!(log.contains("nobody waits for the answer"), "{log}");
}

#[test]
fn a_program_that_sends_packets_is_refused_over_http() {
    let desk = Desk::new("active-http", "touch \"$D/started\"", "");
    let server = desk.serve();
    let ask = ureq::post(&format!("{}/lookup", server.url)).set("authorization", "Bearer local");
    let told = ask.send_json(json!({ "tool": "nmap", "target": "192.0.2.7" }));
    let why = told
        .unwrap_err()
        .into_response()
        .unwrap()
        .into_string()
        .unwrap();
    assert!(why.contains("a scan runs it"), "{why}");
    assert!(!desk.0.join("started").exists());
}

/// The program says nothing, so no closed pipe tells it, and the server has no time to stop it.
/// The run writes its own lines, so the server has to wait for them.
#[test]
fn a_server_that_is_told_to_stop_ends_the_program_and_leaves_no_beginning_open() {
    let desk = Desk::new("term", "echo $$ > \"$D/pid\"\nexec sleep 300", "");
    let mut server = desk.serve();
    let url = format!("{}/lookup", server.url);
    let asked = std::thread::spawn(move || {
        let ask = ureq::post(&url).set("authorization", "Bearer local");
        ask.send_json(json!({ "tool": "whois", "target": "example.com" }))
            .is_err()
    });
    desk.program_runs();
    assert!(server.stop().success());
    let log = std::fs::read_to_string(desk.0.join("audit.jsonl")).unwrap();
    let count = |action: &str| log.matches(&format!("\"action\":\"{action}\"")).count();
    assert_eq!(
        (count("arsenal.run"), count("arsenal.end")),
        (1, 1),
        "{log}"
    );
    assert!(asked.join().unwrap());
    desk.program_is_gone();
}

#[test]
fn a_program_ends_with_a_server_that_is_killed() {
    let desk = Desk::new("killed", "echo $$ > \"$D/pid\"\nexec sleep 600", "");
    let server = desk.serve();
    std::thread::scope(|all| {
        let url = server.url.clone();
        let asked = all.spawn(move || {
            let ask = ureq::post(&format!("{url}/lookup")).set("authorization", "Bearer local");
            ask.send_json(json!({ "tool": "whois", "target": "example.com" }))
                .is_err()
        });
        desk.program_runs();
        drop(server);
        assert!(asked.join().unwrap());
    });
    desk.program_is_gone();
}

/// The lab of the site answers these cases by its model, `lookup` in site/static/assets/labs.js.
#[test]
fn the_lab_of_the_site_answers_as_the_program_does() {
    let all = include_str!("../../../tests/lab-vectors.json");
    let all: Value = serde_json::from_str(all).unwrap();
    let cases = all["lookup"].as_array().unwrap();
    for tool in &weapon_arsenal::catalog::TOOLS {
        assert!(
            cases.iter().any(|c| c["in"]["tool"] == tool.id),
            "{}",
            tool.id
        );
    }
    let refusals = [
        ("orchestrate mode is disabled", "mode"),
        ("not a URL", "url"),
        ("`lookups` is 0", "closed"),
        ("sends packets", "active"),
        ("only from the command line", "local"),
        ("neither IPv4 addresses nor", "target"),
        ("takes a host name", "name"),
    ];
    let desk = Desk::new("lab", "echo \"${0##*/} $*\"", "");
    let file = desk.0.join("weapon.toml");
    let plain = std::fs::read_to_string(&file).unwrap();
    for case in cases {
        let asked = &case["in"];
        let (most, on) = (&asked["lookups"], &asked["orchestrate"]);
        let text = format!("lookups = {most}\n{plain}[modes]\norchestrate = {on}\n");
        std::fs::write(&file, text).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(&file).args(["lookup", "--"]);
        command.args([
            asked["tool"].as_str().unwrap(),
            asked["target"].as_str().unwrap(),
        ]);
        let out = command.env("PATH", desk.path()).output().unwrap();
        let said = match serde_json::from_slice::<Value>(&out.stdout) {
            Ok(told) => json!({ "runs": told["lines"][0]["text"] }),
            Err(_) => {
                let why = String::from_utf8_lossy(&out.stderr);
                let known = refusals.iter().find(|(text, _)| why.contains(text));
                json!({ "refused": known.unwrap_or_else(|| panic!("{asked}: {why}")).1 })
            }
        };
        assert_eq!(said, case["out"], "{asked}");
    }
}

/// The command and a script give the same answer, and an operator can close them.
#[test]
fn every_door_asks_and_the_setting_closes_them() {
    let desk = Desk::new("doors", "echo \"for $1\"", "");
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(desk.0.join("weapon.toml"));
        let out = command.args(args).env("PATH", desk.path()).output();
        let out = out.unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (text(&out.stdout), text(&out.stderr))
    };
    let script = desk.0.join("ask.rhai");
    let ask = r#"operate("lookup", #{ tool: "whois", target: "example.com" }).lines[0].text"#;
    std::fs::write(&script, ask).unwrap();
    let script = script.display().to_string();
    let doors: [&[&str]; 2] = [&["lookup", "whois", "example.com"], &["rhai", &script]];
    let active = desk.0.join("active.rhai");
    let ask = r#"operate("lookup", #{ tool: "nmap", target: "192.0.2.7" })"#;
    std::fs::write(&active, ask).unwrap();
    let (told, why) = run(&["rhai", &active.display().to_string()]);
    assert!(why.contains("a scan runs it"), "{told} {why}");
    for door in doors {
        let (told, why) = run(door);
        assert!(told.contains("for example.com"), "{told} {why}");
    }
    let file = desk.0.join("weapon.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("lookups = 0\n{text}")).unwrap();
    for door in doors {
        let (told, why) = run(door);
        assert!(why.contains("`lookups` is 0"), "{told} {why}");
    }
}
