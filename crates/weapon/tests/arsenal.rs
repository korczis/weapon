//! `weapon arsenal run` from outside: the built program, with a shell script in the place of
//! nmap. Nothing is sent anywhere.

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// A folder of its own with an engagement, a configuration and a program called `nmap`.
struct Desk(PathBuf);

impl Desk {
    /// In the script `$D` is the folder.
    fn new(name: &str, script: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("weapon-run-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let at = dir.display();
        let write = |file: &str, text: String| std::fs::write(dir.join(file), text).unwrap();
        write(
            "bin/nmap",
            format!("#!/bin/sh\n[ -n \"$1\" ] || exit 0\nD='{at}'\n{script}\n"),
        );
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(dir.join("bin/nmap"), runs).unwrap();
        // macOS examines a new program at its first start, which can take longer than a limit here.
        assert!(Command::new(dir.join("bin/nmap"))
            .status()
            .unwrap()
            .success());
        write(
            "engagement.toml",
            "reference = 'letter'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
             seconds = 60\nexpires = '2999-01-01T00:00:00Z'"
                .into(),
        );
        write(
            "weapon.toml",
            format!(
                "engagement = '{at}/engagement.toml'\naudit_log = '{at}/audit.jsonl'\n\
                 [modes]\nelevated = true\n"
            ),
        );
        Self(dir)
    }

    fn command(&self, seconds: u64) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(self.0.join("weapon.toml"));
        command.args(["arsenal", "run", "nmap", "192.0.2.0/28", "--ports", "80"]);
        command.args(["--rate", "10", "--seconds", &seconds.to_string()]);
        command.env("PATH", format!("{}/bin:/usr/bin:/bin", self.0.display()));
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    fn start(&self, seconds: u64) -> Child {
        self.command(seconds).spawn().unwrap()
    }

    /// Run to the end: what it told, and its exit code.
    fn told(&self, seconds: u64) -> (Vec<Value>, Option<i32>) {
        let out = self.command(seconds).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let events = text.lines().map(|l| serde_json::from_str(l).unwrap());
        (events.collect(), out.status.code())
    }

    /// A number the script wrote, once it is there.
    fn number(&self, file: &str) -> String {
        let read = || std::fs::read_to_string(self.0.join(file)).unwrap_or_default();
        until("the script to write", || read().ends_with('\n'));
        read().trim().into()
    }

    /// How long the run took by the log. The clock of a test also counts its own work.
    fn seconds(&self) -> f64 {
        self.end();
        let log = std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap();
        let at = |line: &str| {
            let line: Value = serde_json::from_str(line).unwrap();
            let at = line["ts"].as_str().unwrap();
            let at: chrono::DateTime<chrono::Utc> = at.parse().unwrap();
            at.timestamp_millis() as f64 / 1000.0
        };
        let times: Vec<_> = log.lines().map(at).collect();
        times[1] - times[0]
    }

    /// The end of the run as the log tells it, once it is there.
    fn end(&self) -> Value {
        let line = || {
            let log = std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap_or_default();
            let line = log.lines().find(|l| l.contains("arsenal.end"))?.to_string();
            serde_json::from_str::<Value>(&line).ok()
        };
        until("the end in the log", || line().is_some());
        line().unwrap()["detail"]["end"].clone()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "waited for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Wait for weapon, but not for ever.
fn ends(weapon: &mut Child) -> std::process::ExitStatus {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(20) {
        if let Some(status) = weapon.try_wait().unwrap() {
            return status;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = weapon.kill();
    panic!("weapon did not end")
}

fn signal(name: &str, pid: &str) -> bool {
    let kill = Command::new("/bin/kill").args([name, pid]).output();
    kill.unwrap().status.success()
}

fn dies(pid: &str) {
    until("the program to die", || !signal("-0", pid));
}

/// A program with a child, both of which would go on for a minute.
const LONG: &str = "sleep 60 & echo $! > $D/child; echo $$ > $D/pid; echo on; wait";

#[test]
fn whatever_ends_weapon_ends_the_program() {
    for name in [
        "-HUP", "-INT", "-QUIT", "-USR1", "-USR2", "-PIPE", "-TERM", "-ALRM", "-KILL",
    ] {
        let desk = Desk::new(&format!("signal{name}"), LONG);
        let mut weapon = desk.start(30);
        let (pid, child) = (desk.number("pid"), desk.number("child"));
        assert!(signal(name, &weapon.id().to_string()));
        assert!(!ends(&mut weapon).success(), "{name}");
        dies(&pid);
        dies(&child);
        desk.end();
    }
}

#[test]
fn the_limit_holds_while_weapon_stands_still() {
    for name in ["-TSTP", "-STOP"] {
        let desk = Desk::new(&format!("still{name}"), LONG);
        let mut weapon = desk.start(3);
        let pid = desk.number("pid");
        assert!(signal(name, &weapon.id().to_string()));
        dies(&pid);
        assert!(desk.end().to_string().contains("time is over"));
        assert!(signal("-CONT", &weapon.id().to_string()));
        assert_eq!(ends(&mut weapon).code(), Some(1));
    }
}

#[test]
fn a_stalled_reader_costs_no_time_and_little_memory() {
    let script = r"echo $$ > $D/pid; exec tr '\0' '\377' < /dev/zero";
    let desk = Desk::new("stalled", script);
    let mut weapon = desk.start(7);
    let pid = desk.number("pid");
    let both = [weapon.id().to_string(), guard(&weapon)];
    std::thread::sleep(Duration::from_secs(3));
    for id in both {
        let size = Command::new("ps").args(["-o", "rss=", "-p", &id]).output();
        let size = String::from_utf8(size.unwrap().stdout).unwrap();
        let size: u64 = size.trim().parse().unwrap();
        assert!(size < 40_000, "{size} KiB");
    }
    dies(&pid);
    assert!(desk.end().to_string().contains("time is over"));
    std::io::copy(&mut weapon.stdout.take().unwrap(), &mut std::io::sink()).unwrap();
    assert_eq!(ends(&mut weapon).code(), Some(1));
}

#[test]
fn a_reader_that_leaves_stops_the_program() {
    let desk = Desk::new(
        "left",
        "echo $$ > $D/pid; while echo on; do sleep 0.1; done",
    );
    let mut weapon = desk.start(30);
    let pid = desk.number("pid");
    let mut first = String::new();
    let mut out = BufReader::new(weapon.stdout.take().unwrap());
    out.read_line(&mut first).unwrap();
    assert!(first.contains("started"), "{first}");
    drop(out);
    assert_eq!(ends(&mut weapon).code(), Some(1));
    dies(&pid);
    desk.end();
}

#[test]
fn children_do_not_outlive_a_program_that_ended() {
    let script = "sleep 60 > /dev/null 2>&1 & echo $! > $D/child; exit 3";
    let desk = Desk::new("children", script);
    let (events, code) = desk.told(30);
    assert_eq!(code, Some(3));
    assert_eq!(events.last().unwrap()["code"], 3);
    dies(&desk.number("child"));
    assert_eq!(desk.end()["code"], 3);
}

#[test]
fn the_program_gets_a_clean_environment() {
    let desk = Desk::new(
        "clean",
        "/usr/bin/env > $D/env; /bin/ls -A \"$HOME\" > $D/home",
    );
    let mut command = desk.command(30);
    command
        .env("NMAP_ARGS", "-sV 127.0.0.1")
        .env("NMAPDIR", "/x");
    command.env("AWS_SECRET_ACCESS_KEY", "k").env("LANG", "C");
    command
        .env("WEAPON_LOCAL_TOKEN", "t")
        .env("HTTPS_PROXY", "http://127.0.0.1:1");
    assert!(command.status().unwrap().success());
    let told = std::fs::read_to_string(desk.0.join("env")).unwrap();
    let value = |name: &str| {
        told.lines()
            .find_map(|l| l.strip_prefix(&format!("{name}=")))
    };
    for line in told.lines() {
        let name = line.split('=').next().unwrap();
        // The last three are the shell's own.
        let known = [
            "PATH",
            "LANG",
            "TMPDIR",
            "HOME",
            "XDG_CONFIG_HOME",
            "PWD",
            "SHLVL",
            "_",
        ];
        let known = known.contains(&name) || name.starts_with("LC_");
        // macOS adds its own to every process.
        assert!(known || name == "__CF_USER_TEXT_ENCODING", "{line}");
    }
    assert_eq!(value("LANG"), Some("C"));
    let home = value("HOME").unwrap();
    assert_ne!(Some(home), std::env::var("HOME").ok().as_deref());
    assert_eq!(value("XDG_CONFIG_HOME"), Some(home));
    assert_eq!(std::fs::read_to_string(desk.0.join("home")).unwrap(), "");
    desk.end();
    until("the folder to go", || !Path::new(home).exists());
}

#[test]
fn a_run_is_told_and_logged_whole() {
    let script = r#"echo '<address addr="192.0.2.1"/><port protocol="tcp" portid="80"><state state="open"/></port>'
        printf 'a\302\233b\177\377\r\n'; echo slow >&2"#;
    let desk = Desk::new("whole", script);
    let out = desk.command(30).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    // No control character reaches the terminal, not even those JSON lets through.
    assert!(
        text.chars().all(|c| c == '\n' || !c.is_control()),
        "{text:?}"
    );
    let events: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let program = desk.0.join("bin/nmap").display().to_string();
    assert_eq!(events[0]["event"], "started");
    assert_eq!(events[0]["plan"]["program"], program);
    let place = |what: &dyn Fn(&Value) -> bool| events.iter().position(what).unwrap();
    let found = place(&|e| e["finding"]["title"] == "80/tcp");
    assert_eq!(events[found]["finding"]["target"], "192.0.2.1");
    assert!(found < place(&|e| e["text"].to_string().contains("portid")));
    place(&|e| e["text"] == "a\u{9b}b\u{7f}\u{fffd}");
    place(&|e| e["channel"] == "stderr" && e["text"] == "slow");
    assert_eq!(events.last().unwrap()["event"], "exited");
    let log = std::fs::read_to_string(desk.0.join("audit.jsonl")).unwrap();
    let first: Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
    assert_eq!(first["action"], "arsenal.run");
    assert_eq!(first["detail"]["plan"]["program"], program);
    assert_eq!(desk.end()["code"], 0);
}

#[test]
fn a_flood_of_elements_does_not_hold_the_clock() {
    let script = "while :; do printf '<port </port>%.0s' $(/usr/bin/seq 1 80000); done";
    let desk = Desk::new("flood", script);
    let (events, _) = desk.told(2);
    let took = desk.seconds();
    assert!((2.0..4.0).contains(&took), "{took}");
    assert!(events.last().unwrap()["why"]
        .to_string()
        .contains("time is over"));
}

/// The process that `weapon` started to guard the program.
fn guard(weapon: &Child) -> String {
    let all = Command::new("ps").args(["-axo", "pid=,ppid="]).output();
    let all = String::from_utf8(all.unwrap().stdout).unwrap();
    let mut pairs = all.lines().filter_map(|l| l.trim().split_once(' '));
    let id = weapon.id().to_string();
    let (pid, _) = pairs.find(|(_, parent)| parent.trim() == id).unwrap();
    pid.into()
}

#[test]
fn a_guard_that_is_killed_or_told_to_stop_leaves_nothing() {
    let desk = Desk::new("guard-kill", LONG);
    let mut weapon = desk.start(30);
    let (pid, child) = (desk.number("pid"), desk.number("child"));
    assert!(signal("-KILL", &guard(&weapon)));
    assert_eq!(ends(&mut weapon).code(), Some(1));
    dies(&pid);
    dies(&child);
    assert_eq!(desk.end()["killed"], true);

    // It does not stand still when it is asked to, so its clock goes on.
    let desk = Desk::new("guard-stop", LONG);
    let mut weapon = desk.start(3);
    let pid = desk.number("pid");
    assert!(signal("-TSTP", &guard(&weapon)));
    assert_eq!(ends(&mut weapon).code(), Some(1));
    dies(&pid);
    assert!(desk.end().to_string().contains("time is over"));
}

#[test]
fn a_process_that_escaped_does_not_hold_up_the_end() {
    // It leaves the group and keeps the output open. Nothing here can kill it; it ends itself.
    let away = "/usr/bin/perl -e 'use POSIX; setsid; print qq(away\\n); $|=1; sleep 20' &";
    let desk = Desk::new("escaped", &format!("{away}\nsleep 1; exit 0"));
    let started = Instant::now();
    let (_, code) = desk.told(30);
    assert_eq!(code, Some(0));
    assert!(started.elapsed() < Duration::from_secs(12));
}

#[test]
fn a_program_that_cannot_start_and_a_log_that_cannot_be_written_are_failures() {
    let desk = Desk::new("cannot", "");
    std::fs::write(desk.0.join("bin/nmap"), "#!/nowhere/sh\n").unwrap();
    let (events, code) = desk.told(30);
    assert_eq!((events.len(), code), (1, Some(1)));
    assert!(events[0]["why"].to_string().contains("bin/nmap: "));
    assert_eq!(desk.end()["event"], "failed");

    let desk = Desk::new("unlogged", "echo ran > $D/ran");
    std::fs::create_dir(desk.0.join("audit.jsonl")).unwrap();
    let (events, code) = desk.told(30);
    assert_eq!((events.len(), code), (0, Some(1)));
    assert!(!desk.0.join("ran").exists());
}

#[test]
fn the_guard_judges_too() {
    // Started by hand it is no way around the engagement.
    let desk = Desk::new("byhand", "echo ran > $D/ran");
    let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
    command.arg("--guarded").arg("--config");
    command.arg(desk.0.join("weapon.toml"));
    command.args(["arsenal", "run", "nmap", "198.51.100.1", "--ports", "80"]);
    command.args(["--rate", "10", "--seconds", "5"]);
    command.env("PATH", format!("{}/bin", desk.0.display()));
    let out = command.stdin(Stdio::piped()).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(!desk.0.join("ran").exists());
    let log = std::fs::read_to_string(desk.0.join("audit.jsonl")).unwrap();
    assert!(log.contains("refused"));
}

#[test]
fn a_signal_ends_weapon_also_when_only_output_is_left() {
    // Short lines grow when they are told, so the program ends long before its last line is read.
    let desk = Desk::new("rest", "/usr/bin/yes | /usr/bin/head -n 20000");
    let mut weapon = desk.start(30);
    assert_eq!(desk.end()["code"], 0);
    assert!(weapon.try_wait().unwrap().is_none());
    let started = Instant::now();
    assert!(signal("-TERM", &weapon.id().to_string()));
    ends(&mut weapon);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn without_a_place_for_its_home_nothing_starts() {
    let desk = Desk::new("homeless", "echo ran > $D/ran");
    let out = desk.command(30).env("TMPDIR", "/nowhere").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("not started"));
    assert!(!desk.0.join("ran").exists());
}
