//! `weapon arsenal run` from outside: the built program, with a shell script in the place of
//! nmap. Nothing is sent anywhere.

use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use weapon_core::audit::{Audit, GO};
use weapon_core::transport::Transport;
use weapon_core::Config;
use weapon_flow::server::{fingerprint, Again, Keeping, Server, What};
use weapon_flow::store::{Job, Request, State, Store};
use weapon_flow::turn::Turn;

mod common;
use common::{serving, ANY};

/// A folder of its own with an engagement, a configuration and a program called `nmap`.
struct Desk(PathBuf);

impl Desk {
    /// The script is a stand-in for nmap. In it `$D` is the folder.
    fn new(name: &str, script: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("weapon-run-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir(dir.join("tmp")).unwrap();
        let at = dir.display();
        let write = |file: &str, text: String| std::fs::write(dir.join(file), text).unwrap();
        write(
            "bin/nmap",
            format!("#!/bin/sh\n[ -n \"$1\" ] || exit 0\nD='{at}'\n{script}\n"),
        );
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(dir.join("bin/nmap"), runs).unwrap();
        // macOS examines a new program at its first start, which can take longer than a limit here.
        // Linux refuses to start a file that is open for writing (error 26), and a process that
        // another test forked while this one wrote holds it until it becomes its program. Nobody
        // opens it for writing again, so one start that succeeds settles both.
        let mut first = Command::new(dir.join("bin/nmap"));
        let first = (0..100).find_map(|_| match first.status() {
            Err(e) if e.raw_os_error() == Some(26) => {
                std::thread::sleep(Duration::from_millis(50));
                None
            }
            other => Some(other),
        });
        assert!(first.expect("the script is still busy").unwrap().success());
        write(
            "engagement.toml",
            "reference = 'letter'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
             seconds = 60\nexpires = '2999-01-01T00:00:00Z'"
                .into(),
        );
        write(
            "weapon.toml",
            format!(
                "root = '{at}'\nengagement = '{at}/engagement.toml'\naudit_log = '{at}/audit.jsonl'\n\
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
        // The home of the program, which a guard that is killed leaves behind, goes with the desk.
        command.env("TMPDIR", self.0.join("tmp"));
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
        let end = line().unwrap();
        self.belongs(&end);
        end["detail"].clone()
    }

    /// Whether a line says how a run ended that the log holds.
    fn belongs(&self, end: &Value) {
        let log = std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap();
        let of = |l: &&str| end["of"] == weapon_core::library::hash(format!("{l}\n").as_bytes());
        let run = log.lines().find(of).expect("its beginning");
        assert!(run.contains("\"arsenal.run\""), "{end}");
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
            started.elapsed() < Duration::from_secs(30),
            "waited for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Wait for weapon, but not for ever.
fn ends(weapon: &mut Child) -> std::process::ExitStatus {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(40) {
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

/// Dead, or waiting for a parent to notice: in a container that can take for ever.
fn dies(pid: &str) {
    let state = || Command::new("ps").args(["-o", "stat=", "-p", pid]).output();
    let gone = |state: Vec<u8>| state.is_empty() || state.trim_ascii().starts_with(b"Z");
    until("the program to die", || gone(state().unwrap().stdout));
}

/// What nmap writes last, when it has done everything.
const DONE: &str = r#"echo '<finished exit="success"/>'"#;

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

/// The limit leaves a slow machine the time to start the script.
fn the_limit_holds_after(name: &str) {
    let desk = Desk::new(&format!("still{name}"), LONG);
    let mut weapon = desk.start(10);
    let pid = desk.number("pid");
    assert!(signal(name, &weapon.id().to_string()));
    dies(&pid);
    assert!(desk.end().to_string().contains("time is over"));
    assert!(signal("-CONT", &weapon.id().to_string()));
    assert_eq!(ends(&mut weapon).code(), Some(1));
}

#[test]
fn the_limit_holds_while_weapon_is_suspended() {
    the_limit_holds_after("-TSTP");
}

#[test]
fn the_limit_holds_while_weapon_is_stopped() {
    the_limit_holds_after("-STOP");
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
    // The next run need not wait for that reader.
    let engagement = desk.0.join("engagement.toml");
    until("the turn", || Turn::first(&engagement).is_ok());
    // The reader comes back long after the end, and still gets all of it.
    std::thread::sleep(Duration::from_secs(2));
    let out = BufReader::new(weapon.stdout.take().unwrap());
    let last = out.lines().last().unwrap().unwrap();
    assert!(last.contains("time is over"), "{last}");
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
    assert_eq!(desk.end()["exit"], 3);
}

#[test]
fn the_program_gets_a_clean_environment() {
    let desk = Desk::new(
        "clean",
        &format!("/usr/bin/env > $D/env; /bin/ls -A \"$HOME\" > $D/home; {DONE}"),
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
    assert_eq!(desk.end()["exit"], 0);
}

#[test]
fn a_flood_of_elements_does_not_hold_the_clock() {
    let script = "while :; do printf '<port </port>%.0s' $(/usr/bin/seq 1 80000); done";
    let desk = Desk::new("flood", script);
    desk.told(2);
    let took = desk.seconds();
    assert!((2.0..4.0).contains(&took), "{took}");
    assert!(desk.end().to_string().contains("time is over"));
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
    assert!(desk
        .end()
        .to_string()
        .contains("guard of the program was killed"));

    // It does not stand still when it is asked to, so its clock goes on.
    let desk = Desk::new("guard-stop", LONG);
    let mut weapon = desk.start(10);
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
    let desk = Desk::new("escaped", &format!("{away}\nsleep 1; {DONE}"));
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
    assert!(events[1]["text"].to_string().contains("bin/nmap"));
    assert!(code != Some(0) && events.last().unwrap()["code"] == code.unwrap());
    assert_eq!(desk.end()["exit"], code.unwrap());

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
    assert_eq!(desk.end()["exit"], 0);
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

/// Short lines grow when they are told, so the program ends long before its last line is read.
const SHORT_LINES: &str = "/usr/bin/yes | /usr/bin/head -n 20000";

#[test]
fn a_guard_that_is_killed_while_nobody_reads_leaves_nothing() {
    let script = format!("{SHORT_LINES}; echo $$ > $D/pid; exec sleep 60");
    let desk = Desk::new("unread", &script);
    let mut weapon = desk.start(30);
    let pid = desk.number("pid");
    assert!(signal("-KILL", &guard(&weapon)));
    dies(&pid);
    assert!(desk.end()["error"].to_string().contains("guard"));
    assert!(signal("-TERM", &weapon.id().to_string()));
    assert_eq!(ends(&mut weapon).code(), Some(1));
}

#[test]
fn a_run_has_one_end() {
    let desk = Desk::new("one-end", SHORT_LINES);
    let mut weapon = desk.start(60);
    assert_eq!(desk.end()["exit"], 0);
    assert!(signal("-KILL", &guard(&weapon)));
    let out = BufReader::new(weapon.stdout.take().unwrap());
    let last = out.lines().last().unwrap().unwrap();
    let last: Value = serde_json::from_str(&last).unwrap();
    assert_eq!(last, serde_json::json!({ "event": "exited", "code": 0 }));
    // The program ended well, and the guard was killed before it had told all of the output.
    assert_eq!(ends(&mut weapon).code(), Some(1));
    let log = std::fs::read_to_string(desk.0.join("audit.jsonl")).unwrap();
    assert_eq!(log.matches("arsenal.end").count(), 1, "{log}");
    // The end in the log says 0, so what is missing stands there too.
    let cut: Vec<_> = log.lines().filter(|l| l.contains("arsenal.cut")).collect();
    assert_eq!(cut.len(), 1, "{log}");
    desk.belongs(&cut[0].parse().unwrap());
}

#[test]
fn a_guard_that_stands_still_does_not_hold_up_a_signal() {
    let desk = Desk::new("guard-still", LONG);
    let mut weapon = desk.start(60);
    let (pid, child) = (desk.number("pid"), desk.number("child"));
    assert!(signal("-STOP", &guard(&weapon)));
    assert!(signal("-INT", &weapon.id().to_string()));
    assert_eq!(ends(&mut weapon).code(), Some(1));
    dies(&pid);
    dies(&child);
    desk.end();
}

#[test]
fn a_guard_killed_at_any_moment_leaves_nothing() {
    for pause in 0..12 {
        let desk = Desk::new(&format!("early-{pause}"), LONG);
        let mut weapon = desk.start(30);
        let log = desk.0.join("audit.jsonl");
        until("the start in the log", || log.exists());
        std::thread::sleep(Duration::from_millis(pause));
        assert!(signal("-KILL", &guard(&weapon)));
        assert_eq!(ends(&mut weapon).code(), Some(1));
        desk.end();
        // Whatever was started has written its number by now, or never will.
        std::thread::sleep(Duration::from_millis(300));
        let pid = std::fs::read_to_string(desk.0.join("pid")).unwrap_or_default();
        if !pid.is_empty() {
            dies(pid.trim());
        }
    }
}

#[test]
fn a_program_waits_until_the_first_process_knows_its_group() {
    let desk = Desk::new("gate", "echo $$ > $D/pid; exec sleep 60");
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    let command = desk.command(30);
    let arguments: Vec<_> = command.get_args().map(|a| a.to_owned()).collect();
    let mut direct = Command::new(env!("CARGO_BIN_EXE_weapon"));
    direct.arg("--guarded").args(arguments);
    let given = command.get_envs().filter_map(|(n, v)| Some((n, v?)));
    direct.envs(given).stdout(Stdio::null());
    let mut guard = direct
        .stdin(std::os::fd::OwnedFd::from(theirs))
        .spawn()
        .unwrap();
    drop((command, direct));
    let mut told = String::new();
    // Kept open, or the guard would stop for that reason.
    let mut ours = BufReader::new(ours);
    ours.read_line(&mut told).unwrap();
    // The number of the group, and when its first process started.
    assert!(told.starts_with("begun "), "{told}");
    told.clear();
    ours.read_line(&mut told).unwrap();
    let told = told.trim().strip_prefix("group ").unwrap();
    let (group, born) = told.split_once(' ').unwrap();
    assert!(!born.is_empty());
    let group = group.to_string();
    std::thread::sleep(Duration::from_secs(1));
    assert!(signal("-0", &group), "it does not wait");
    assert!(!desk.0.join("pid").exists());
    assert!(signal("-KILL", &guard.id().to_string()));
    ends(&mut guard);
    dies(&group);
    assert!(!desk.0.join("pid").exists());
}

#[test]
fn a_terminal_that_stops_writers_in_the_background_gets_the_refusal() {
    let desk = Desk::new("tostop", "echo ran > $D/ran");
    let (at, weapon) = (desk.0.display(), env!("CARGO_BIN_EXE_weapon"));
    let script = format!(
        "stty tostop\nPATH={at}/bin:/usr/bin:/bin TMPDIR={at}/tmp {weapon} --config \
         {at}/weapon.toml arsenal run nmap 198.51.100.1 --ports 80 --rate 10 --seconds 5\n\
         echo \"exit $?\"\n"
    );
    std::fs::write(desk.0.join("in.sh"), script).unwrap();
    let mut terminal = Command::new("script");
    let run = format!("sh {at}/in.sh");
    match cfg!(target_os = "linux") {
        true => terminal.args(["-q", "-c", &run, "/dev/null"]),
        false => terminal.args(["-q", "/dev/null", "sh", &format!("{at}/in.sh")]),
    };
    terminal.stdin(Stdio::null()).stdout(Stdio::piped());
    let mut terminal = terminal.spawn().unwrap();
    let mut out = terminal.stdout.take().unwrap();
    ends(&mut terminal);
    let mut told = String::new();
    std::io::Read::read_to_string(&mut out, &mut told).unwrap();
    assert!(
        told.contains("outside") || told.contains("engagement"),
        "{told}"
    );
    assert!(told.contains("exit 1"), "{told}");
}

#[test]
fn a_relative_folder_for_temporary_files_is_understood() {
    let desk = Desk::new(
        "reltmp",
        &format!("echo \"$HOME\" > $D/home; echo \"$TMPDIR\" > $D/told; {DONE}"),
    );
    let mut command = desk.command(30);
    assert!(command
        .env("TMPDIR", "tmp")
        .current_dir(&desk.0)
        .status()
        .unwrap()
        .success());
    let tmp = desk.0.join("tmp").canonicalize().unwrap();
    for file in ["home", "told"] {
        let told = desk.number(file);
        let told = Path::new(&told);
        assert!(told.is_absolute(), "{told:?}");
    }
    assert_eq!(Path::new(&desk.number("told")).canonicalize().unwrap(), tmp);
    assert_eq!(std::fs::read_dir(tmp).unwrap().count(), 0);
}

#[test]
fn a_slow_reader_gets_all_of_a_run_that_was_stopped_at_its_limit() {
    let desk = Desk::new("slow", &format!("{SHORT_LINES}; exec sleep 60"));
    let mut weapon = desk.start(8);
    assert!(desk.end().to_string().contains("time is over"));
    std::thread::sleep(Duration::from_secs(3));
    let out = BufReader::new(weapon.stdout.take().unwrap());
    let lines: Vec<_> = out.lines().map(Result::unwrap).collect();
    // The start, what the program wrote, and the end.
    assert_eq!(lines.len(), 20_002);
    assert_eq!(ends(&mut weapon).code(), Some(1));
}

#[test]
fn a_program_that_closes_its_output_is_waited_for() {
    let desk = Desk::new("closed", "exec > /dev/null 2>&1; sleep 2; exit 4");
    let (events, code) = desk.told(60);
    assert_eq!((events.len(), code), (2, Some(4)));
    assert!(desk.seconds() >= 1.9);
}

impl Desk {
    fn store(&self) -> Store {
        Store::new(self.0.join("audit.jsonl.jobs"))
    }

    /// The process that keeps a job, before it is started.
    fn keeper(&self, seconds: u64) -> Command {
        let cfg = Config::load(Some(&self.0.join("weapon.toml"))).unwrap();
        let keeping = Keeping {
            caller: "test".into(),
            label: None,
            config: fingerprint(&cfg),
            waits: false,
        };
        let mut command = self.command(seconds);
        command.args(["--kept", &json!(keeping).to_string()]);
        command
    }

    /// Ask for a run that is kept as a job.
    fn job(&self, seconds: u64) -> Result<Job, String> {
        self.store()
            .job(&weapon_flow::ask(self.keeper(seconds), &self.audit())?)
    }

    fn audit(&self) -> Audit {
        Audit::new(self.0.join("audit.jsonl"))
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap_or_default()
    }
}

fn over(job: &Job) -> State {
    until("the end of the job", || job.state() != Ok(State::Running));
    job.state().unwrap()
}

fn parent(pid: &str) -> String {
    ps("ppid=", pid)
}

fn ps(what: &str, pid: &str) -> String {
    let out = Command::new("ps").args(["-o", what, "-p", pid]).output();
    let text = String::from_utf8(out.unwrap().stdout).unwrap();
    text.trim().into()
}

#[test]
fn a_job_goes_on_without_the_one_that_asked_and_is_read_again() {
    let script = r#"echo '<address addr="192.0.2.1"/><port protocol="tcp" portid="80"><state state="open"/></port>'
        echo $$ > $D/pid; while [ ! -e $D/go ]; do sleep 0.05; done; echo last"#;
    let desk = Desk::new("job", &format!("{script}; {DONE}"));
    let job = desk.job(30).unwrap();
    let pid = desk.number("pid");
    assert_eq!(job.state(), Ok(State::Running));
    until("the finding", || job.page(0, 9).unwrap().events.len() >= 3);
    let first = job.page(0, 9).unwrap();
    assert_eq!((first.finished, &first.end), (false, &None));
    assert_eq!(first.events[0]["event"], "started");
    assert_eq!(first.events[0]["pid"].to_string(), pid);
    assert_eq!(first.events[1]["finding"]["title"], "80/tcp");
    std::fs::write(desk.0.join("go"), "").unwrap();
    assert_eq!(over(&job), State::Succeeded);
    assert_eq!(job.page(0, 3).unwrap().events, first.events);
    let rest = job.page(first.cursor, 9).unwrap();
    assert_eq!(rest.events[0]["text"], "last");
    assert!(rest.finished && rest.end.unwrap()["code"] == 0);
    // Who asked is in the log, with the start and with the end.
    let log = desk.log();
    assert_eq!(log.matches(r#""caller":"test""#).count(), 2, "{log}");
    assert_eq!(job.request().unwrap().caller, "test");
}

#[test]
fn a_job_is_stopped_by_whoever_asks_for_it() {
    let desk = Desk::new("jobstop", LONG);
    let job = desk.job(30).unwrap();
    let (pid, child) = (desk.number("pid"), desk.number("child"));
    // Another request knows the folder of the jobs and the id, and nothing else.
    desk.store().job(&job.id).unwrap().stop().unwrap();
    assert_eq!(over(&job), State::Cancelled);
    dies(&pid);
    dies(&child);
    assert!(desk.end()["error"].is_string());
}

#[test]
fn one_run_at_a_time_inside_an_engagement() {
    let desk = Desk::new("turns", LONG);
    let job = desk.job(30).unwrap();
    desk.number("pid");
    let why = desk.job(30).unwrap_err();
    assert!(why.contains("one runs at a time"), "{why}");
    // A run in a terminal waits for its turn as well.
    let out = desk.command(30).output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("one runs at a time"), "{said}");
    // And so does another configuration that names the same engagement.
    let other = Desk::new("turns2", LONG);
    let file = |desk: &Desk| desk.0.join("engagement.toml").display().to_string();
    let text = std::fs::read_to_string(other.0.join("weapon.toml")).unwrap();
    let text = text.replace(&file(&other), &file(&desk));
    std::fs::write(other.0.join("weapon.toml"), text).unwrap();
    assert!(other.job(30).unwrap_err().contains("one runs at a time"));
    assert_eq!(desk.log().matches("one runs at a time").count(), 2);
    assert_eq!(desk.store().jobs().unwrap().len(), 1);
    job.stop().unwrap();
    over(&job);
    until("the turn", || other.job(30).is_ok());
    let theirs = &other.store().jobs().unwrap()[0];
    theirs.stop().unwrap();
    over(theirs);
}

#[test]
fn of_several_starts_at_once_one_runs() {
    let desk = Desk::new("twins", LONG);
    let made: Vec<_> = std::thread::scope(|s| {
        let asked: Vec<_> = (0..4).map(|_| s.spawn(|| desk.job(30))).collect();
        asked.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let made: Vec<_> = made.iter().flatten().collect();
    assert_eq!(made.len(), 1);
    made[0].stop().unwrap();
    over(made[0]);
}

#[test]
fn a_job_whose_keeper_is_killed_is_lost_and_its_program_dead() {
    let desk = Desk::new("jobkill", LONG);
    let job = desk.job(30).unwrap();
    let (pid, child) = (desk.number("pid"), desk.number("child"));
    assert!(signal("-KILL", &parent(&parent(&pid))));
    dies(&pid);
    dies(&child);
    assert_eq!(over(&job), State::Lost);
    assert!(job.page(0, 9).unwrap().finished);
    // The guard has written the end into the log, and frees the turn.
    desk.end();
    until("the turn", || desk.job(30).is_ok());
    let next = &desk.store().jobs().unwrap()[0];
    next.stop().unwrap();
    over(next);
}

/// Kill the keeper and the guard of a program at once, so that nobody ends it.
fn orphan(pid: &str) {
    let guard = parent(pid);
    let keeper = parent(&guard);
    // Each would end the program when the other is gone. The keeper stands still meanwhile; a guard
    // that did would be woken by the system when its keeper ends.
    assert!(signal("-STOP", &keeper));
    until("the stop", || ps("state=", &keeper).starts_with('T'));
    assert!(signal("-KILL", &guard) && signal("-KILL", &keeper));
    until("the end of the guard", || parent(pid) != guard);
    assert!(!parent(pid).is_empty(), "the program ended with its guards");
}

#[test]
fn a_program_that_lost_both_its_guards_holds_the_next_run_back_until_it_is_stopped() {
    let desk = Desk::new("orphan", LONG);
    desk.federate();
    let id = desk.scan(30).unwrap()["id"].as_str().unwrap().to_string();
    let (pid, child) = (desk.number("pid"), desk.number("child"));
    orphan(&pid);
    let job = desk.store().job(&id).unwrap();
    assert_eq!(over(&job), State::Lost);
    let why = desk.scan(30).unwrap_err();
    assert!(why.contains("its program still runs"), "{why}");
    let why = desk.job(30).unwrap_err();
    assert!(why.contains(&format!("process group {pid}")), "{why}");
    let stopped = desk.ask(&["stop", "nmap", &id]).unwrap();
    assert_eq!(stopped["state"], "cancelled");
    dies(&pid);
    dies(&child);
    let end = job.end().unwrap().unwrap().to_string();
    assert!(
        end.contains("the processes that kept it were gone"),
        "{end}"
    );
    // The log tells a stop that worked from one that was only asked for.
    let log = std::fs::read_to_string(desk.0.join("audit.jsonl")).unwrap();
    let ends = log
        .lines()
        .filter(|l| l.contains("arsenal.end") && l.contains(&id));
    let ends: Vec<_> = ends
        .filter(|l| l.contains(&format!("\"group\":{pid}")))
        .collect();
    assert_eq!(ends.len(), 1, "{log}");
    desk.belongs(&ends[0].parse().unwrap());
    assert_eq!(
        desk.ask(&["stop", "nmap", &id]).unwrap()["state"],
        "cancelled"
    );
    let next = desk.job(30).unwrap();
    until("its start", || !next.page(0, 1).unwrap().events.is_empty());
    // One that was lost while another runs: whose program that is, is not known from here.
    let lost = desk
        .store()
        .create(&next.request().unwrap())
        .map(|kept| kept.job.clone());
    let lost = lost.unwrap();
    std::fs::copy(
        desk.0
            .join("audit.jsonl.jobs")
            .join(&next.id)
            .join("events.jsonl"),
        desk.0
            .join("audit.jsonl.jobs")
            .join(&lost.id)
            .join("events.jsonl"),
    )
    .unwrap();
    until("the loss", || lost.state() == Ok(State::Lost));
    let why = desk.ask(&["stop", "nmap", &lost.id]).unwrap_err();
    assert!(why.contains("not over yet"), "{why}");
    next.stop().unwrap();
    over(&next);
}

#[test]
fn a_stop_ends_what_a_failed_job_left() {
    let desk = Desk::new("failedleft", LONG);
    desk.federate();
    let id = desk.scan(30).unwrap()["id"].as_str().unwrap().to_string();
    let pid = desk.number("pid");
    orphan(&pid);
    let job = desk.store().job(&id).unwrap();
    assert_eq!(over(&job), State::Lost);
    job.finish(&json!({ "event": "failed", "why": "its start cannot be read" }))
        .unwrap();
    let stopped = desk.ask(&["stop", "nmap", &id]).unwrap();
    assert_eq!(stopped["state"], "failed");
    dies(&pid);
    let log = std::fs::read_to_string(desk.0.join("audit.jsonl")).unwrap();
    assert!(log.contains(&format!("\"group\":{pid}")), "{log}");
}

#[test]
fn a_group_whose_record_is_gone_is_named_and_not_killed() {
    let desk = Desk::new("norecord", "exit 3");
    let first = desk.job(30).unwrap();
    over(&first);
    let mut sleep = Command::new("/bin/sleep");
    let mut other = sleep.arg("60").process_group(0).spawn().unwrap();
    let mut kept = desk.store().create(&first.request().unwrap()).unwrap();
    let began = json!({ "event": "began", "pid": other.id() });
    writeln!(kept.events, "{began}").unwrap();
    let job = kept.job.clone();
    drop(kept);
    until("the loss", || job.state() == Ok(State::Lost));
    let mut server = desk.server();
    let ask = json!({ "job": job.id });
    let why = call(&mut server, "jobs_cancel", ask.clone()).unwrap_err();
    assert!(why.contains(&format!("kill -9 -{}", other.id())), "{why}");
    assert_eq!(other.try_wait().unwrap(), None);
    other.kill().unwrap();
    other.wait().unwrap();
    assert_eq!(
        call(&mut server, "jobs_cancel", ask).unwrap()["state"],
        "cancelled"
    );
    // This stop ended nothing, and the log does not say that it did.
    let log = std::fs::read_to_string(desk.0.join("audit.jsonl")).unwrap();
    let ends = log
        .lines()
        .filter(|l| l.contains("arsenal.end") && l.contains(&job.id));
    assert_eq!(ends.count(), 0, "{log}");
}

#[test]
fn old_jobs_are_deleted_only_with_the_setting_and_only_when_nothing_of_them_runs() {
    let desk = Desk::new("forget", FOUND);
    desk.federate();
    let request = {
        let first = desk.job(30).unwrap();
        over(&first);
        first.request().unwrap()
    };
    let store = desk.store();
    let jobs = desk.0.join("audit.jsonl.jobs");
    // Jobs of two days ago, each with a number of its own: a flow or not, its program and its end.
    let mut hours = 48;
    let mut old = |flow: bool, pid: Option<u32>, end: Option<Value>| {
        hours += 1;
        let mut asked = request.asked.clone();
        if flow {
            asked = json!({ "flow": "recon" });
        }
        let created = chrono::Utc::now() - chrono::TimeDelta::hours(hours);
        let request = Request {
            created,
            asked,
            ..request.clone()
        };
        let mut kept = store.create(&request).unwrap();
        writeln!(kept.events, "{}", json!({ "event": "started", "pid": pid })).unwrap();
        if let Some(end) = end {
            kept.job.finish(&end).unwrap();
        }
        let folder = std::fs::File::open(jobs.join(&kept.job.id)).unwrap();
        folder.set_modified(created.into()).unwrap();
        kept.job.clone()
    };
    let mut sleep = Command::new("/bin/sleep");
    let mut other = sleep.arg("60").process_group(0).spawn().unwrap();
    let failed = json!({ "event": "failed", "why": "x" });
    let left = |n: u32| json!({ "event": "failed", "why": "x", "left": n });
    let gone = [
        old(false, Some(999_999), Some(failed.clone())),
        old(true, Some(999_999), Some(left(0))),
        old(false, None, Some(failed.clone())),
    ];
    let stay = [
        // Its program lives, it left no end, a job of the flow may still run, and so may a program whose
        // number nobody was told.
        old(false, Some(other.id()), Some(failed.clone())),
        old(false, Some(999_999), None),
        old(true, Some(999_999), Some(left(1))),
        old(false, None, Some(left(1))),
        old(
            false,
            None,
            Some(json!({ "event": "failed", "why": "x", "left": null })),
        ),
        // A number that cannot be asked for is no proof that nothing runs.
        old(false, Some(u32::MAX), Some(failed.clone())),
        // What was asked for cannot be read.
        old(false, Some(999_999), Some(failed.clone())),
    ];
    std::fs::write(jobs.join(&stay[6].id).join("asked.json"), "{").unwrap();
    let there = |job: &Job| store.job(&job.id).is_ok();
    until("the loss", || stay[1].state() == Ok(State::Lost));
    let scan = || {
        let id = desk.scan(30).unwrap()["id"].as_str().unwrap().to_string();
        over(&store.job(&id).unwrap());
    };
    scan();
    assert!(gone.iter().chain(&stay).all(there), "without the setting");

    let file = desk.0.join("weapon.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("keep_jobs_days = 1\n{text}")).unwrap();
    // One that cannot be deleted is told, and the scan runs all the same.
    let mode = |name: &str, mode| {
        std::fs::set_permissions(jobs.join(name), PermissionsExt::from_mode(mode)).unwrap();
    };
    // Nor does anything go that the log does not tell of.
    let log = |mode| {
        let log = desk.0.join("audit.jsonl");
        std::fs::set_permissions(log, PermissionsExt::from_mode(mode)).unwrap();
    };
    let action =
        json!({ "range": ["192.0.2.0/28"], "ports": "80", "rate": 10, "deadline-seconds": 30 });
    log(0o400);
    let refused = call(&mut desk.server(), "scan_start", action.clone());
    let refused = store.job(refused.unwrap()["id"].as_str().unwrap()).unwrap();
    assert_eq!(over(&refused), State::Failed);
    log(0o600);
    let why = refused.end().unwrap().unwrap().to_string();
    assert!(why.contains("the audit log cannot be written"), "{why}");
    assert!(
        gone.iter().chain(&stay).all(there),
        "the log has no word of it"
    );
    // With a key it would look for the job of that key first, and be refused.
    mode("", 0o300);
    let begun = call(&mut desk.server(), "scan_start", action);
    mode("", 0o700);
    over(&store.job(begun.unwrap()["id"].as_str().unwrap()).unwrap());
    assert!(
        desk.log().contains(r#""why":"the jobs in "#),
        "{}",
        desk.log()
    );
    assert!(gone.iter().chain(&stay).all(there), "they cannot be listed");
    mode(&gone[1].id, 0o500);
    scan();
    // What is left of it has no name of a job any more, and goes the next time.
    let rest = format!(".{}", gone[1].id);
    assert!(!there(&gone[1]) && jobs.join(&rest).exists());
    mode(&rest, 0o700);
    assert!(
        desk.log().contains(r#""why":"the job n-"#),
        "{}",
        desk.log()
    );
    let before = store.jobs().unwrap().len();
    scan();
    // The others went with the scan before, and this one is new.
    assert_eq!(store.jobs().unwrap().len(), before + 1);
    assert!(!gone.iter().any(there) && stay.iter().all(there) && !jobs.join(rest).exists());
    for job in &gone {
        let line = json!({ "days": 1, "job": job.id }).to_string();
        assert!(desk.log().contains(&line), "{}", desk.log());
    }
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn a_stop_waits_for_no_log() {
    let desk = Desk::new("nolog", LONG);
    desk.federate();
    let id = desk.scan(30).unwrap()["id"].as_str().unwrap().to_string();
    let pid = desk.number("pid");
    let log = desk.0.join("audit.jsonl");
    std::fs::set_permissions(&log, PermissionsExt::from_mode(0o400)).unwrap();
    let stopped = desk.ask(&["stop", "nmap", &id]).unwrap();
    assert_eq!(stopped["state"], "cancelled");
    dies(&pid);
    // Anything else is not done without it.
    let why = desk.ask(&["jobs", "nmap"]).unwrap_err();
    assert!(why.contains("audit log cannot be written"), "{why}");
}

#[test]
fn two_logs_in_one_folder_have_jobs_of_their_own() {
    let desk = Desk::new("twologs", FOUND);
    desk.federate();
    let id = desk.scan(30).unwrap()["id"].as_str().unwrap().to_string();
    over(&desk.store().job(&id).unwrap());
    let request = desk.store().job(&id).unwrap().request().unwrap();
    let engagement = desk.0.join("engagement.toml").canonicalize().unwrap();
    assert_eq!(request.engagement, Some(engagement));
    let file = desk.0.join("weapon.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("audit.jsonl", "other.jsonl")).unwrap();
    let jobs = desk.ask(&["jobs", "nmap"]).unwrap();
    assert_eq!(jobs["jobs"], json!([]), "{jobs}");
    assert!(desk.ask(&["stop", "nmap", &id]).is_err());
}

#[test]
fn no_token_is_in_the_hash_of_a_configuration() {
    let cfg = Config::default();
    let mut other = cfg.clone();
    (other.local_token, other.exec_token) = ("1111".into(), "2222".into());
    assert_eq!(fingerprint(&cfg), fingerprint(&other));
    other.engagement = "other.toml".into();
    assert_ne!(fingerprint(&cfg), fingerprint(&other));
}

#[test]
fn a_scan_is_asked_over_http_and_goes_on_without_the_server() {
    let desk = Desk::new(
        "http",
        &format!("{FOUND}; while [ ! -e $D/go ]; do sleep 0.05; done"),
    );
    desk.federate();
    let file = desk.0.join("weapon.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let text = format!("bind = '{ANY}'\nlocal_token = 'local'\n{text}");
    std::fs::write(&file, text).unwrap();
    let server = serving(desk.weapon(&["serve"]));
    let post = |name: &str, token: &str, input: &Value| {
        let asked = ureq::post(&format!("{}/{name}", server.url));
        match asked
            .set("authorization", &format!("Bearer {token}"))
            .send_json(input)
        {
            Ok(told) => Ok(told.into_json::<Value>().unwrap()),
            Err(ureq::Error::Status(code, _)) => Err(code),
            Err(e) => panic!("{e}"),
        }
    };
    let action: Value = serde_json::from_str(&action(30)).unwrap();
    let scan = json!({ "remote": "nmap", "action": action });
    assert_eq!(post("scan", "wrong", &scan), Err(401));
    assert!(desk.store().jobs().unwrap().is_empty());
    let id = post("scan", "local", &scan).unwrap()["id"].clone();
    let one = json!({ "remote": "nmap", "job": id });
    until("the records", || {
        post("records", "local", &one).unwrap()["total"] == 2
    });
    let records = post("records", "local", &one).unwrap();
    let told = (&records["state"], &records["partial"]);
    assert_eq!(told, (&"running".into(), &true.into()));
    drop(server);
    std::fs::write(desk.0.join("go"), "").unwrap();
    let job = desk.store().job(id.as_str().unwrap()).unwrap();
    assert_eq!(over(&job), State::Succeeded);
    assert_eq!(job.request().unwrap().caller, "http");
}

#[test]
fn a_job_whose_guard_is_killed_fails_and_its_program_is_dead() {
    let desk = Desk::new("jobguard", LONG);
    let job = desk.job(30).unwrap();
    let pid = desk.number("pid");
    assert!(signal("-KILL", &parent(&pid)));
    dies(&pid);
    assert_eq!(over(&job), State::Failed);
    let end = job.end().unwrap().unwrap().to_string();
    assert!(end.contains("the guard of the program was killed"), "{end}");
}

#[test]
fn the_limit_of_a_job_holds_while_its_keeper_stands_still() {
    let desk = Desk::new("jobstill", LONG);
    let job = desk.job(10).unwrap();
    let pid = desk.number("pid");
    let keeper = parent(&parent(&pid));
    assert!(signal("-STOP", &keeper));
    job.stop().unwrap();
    dies(&pid);
    assert!(desk.end().to_string().contains("time is over"));
    assert_eq!(job.state(), Ok(State::Running));
    assert!(signal("-CONT", &keeper));
    over(&job);
}

#[test]
fn a_job_without_its_folder_is_stopped() {
    let desk = Desk::new("jobgone", LONG);
    desk.job(30).unwrap();
    let pid = desk.number("pid");
    std::fs::remove_dir_all(desk.0.join("audit.jsonl.jobs")).unwrap();
    dies(&pid);
    desk.end();
}

#[test]
fn what_is_refused_makes_no_job() {
    let desk = Desk::new("jobno", LONG);
    let text = std::fs::read_to_string(desk.0.join("weapon.toml")).unwrap();
    let calm = text.replace("elevated = true", "elevated = false");
    std::fs::write(desk.0.join("weapon.toml"), calm).unwrap();
    let why = desk.job(30).unwrap_err();
    assert!(why.contains("elevated"), "{why}");
    std::fs::write(desk.0.join("weapon.toml"), text).unwrap();
    assert!(desk.job(61).is_err());
    let log = desk.log();
    assert_eq!(log.lines().count(), 2, "{log}");
    assert!(!desk.0.join("audit.jsonl.jobs").exists() && !desk.0.join("pid").exists());
}

/// The operator hears which file has ended and since when. A caller of a server hears since when, and
/// no path of this machine.
#[test]
fn an_ended_engagement_is_named_to_the_operator_only() {
    let desk = Desk::new("ended", LONG);
    desk.federate();
    let file = desk.0.join("engagement.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("2999-", "2001-")).unwrap();
    let why = "the engagement has expired: it ended 2001-01-01 00:00:00 UTC; when the client \
               agrees to a new end, write it as `expires`";
    let whole = format!("{why}; the file is {}", file.display());
    let out = desk.command(5).output().unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success() && said.contains(&whole), "{said}");
    let said = desk.scan(5).unwrap_err();
    assert!(said.contains(&whole), "{said}");

    let said = desk.job(5).unwrap_err();
    assert!(
        said.contains(why) && !said.contains("the file is"),
        "{said}"
    );
    let action: Value = serde_json::from_str(&action(5)).unwrap();
    let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params":
        { "name": "weapon_scan", "arguments": { "remote": "nmap", "action": action } } });
    let mut mcp = desk.weapon(&["mcp"]);
    let mcp = mcp.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
    let mut mcp = mcp.unwrap();
    writeln!(mcp.stdin.take().unwrap(), "{ask}").unwrap();
    let out = mcp.wait_with_output().unwrap();
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(told["result"]["content"][0]["text"], why);
    assert!(!desk.0.join("pid").exists(), "nothing started");
}

#[test]
fn many_jobs_of_many_engagements_end_as_they_should() {
    std::thread::scope(|s| {
        for n in 0..4 {
            s.spawn(move || {
                let desk = Desk::new(&format!("jobs{n}"), &format!("sleep 60 & echo on; {DONE}"));
                let engagement = desk.0.join("engagement.toml");
                for _ in 0..20 {
                    let job = desk.job(30).unwrap();
                    let state = over(&job);
                    let end = job.end();
                    assert_eq!(state, State::Succeeded, "{end:?}");
                    until("the turn", || Turn::first(&engagement).is_ok());
                }
            });
        }
    });
}

/// An exit code of 0 with half of the output: what is missing would read as nothing found.
#[test]
fn a_scan_that_does_not_say_that_it_is_done_has_failed() {
    let half =
        r#"echo '<host><address addr="192.0.2.1"/><port protocol="tcp" portid="80"><state st'"#;
    let desk = Desk::new("half", half);
    let job = desk.job(30).unwrap();
    assert_eq!(over(&job), State::Failed);
    let end = job.end().unwrap().unwrap().to_string();
    assert!(end.contains("did not say that it was done"), "{end}");
    let out = desk.command(30).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("did not say that it was done"), "{said}");
    // The program ended with 0, and the log does not leave it at that.
    let log = std::fs::read_to_string(desk.0.join("audit.jsonl")).unwrap();
    let cut: Vec<_> = log.lines().filter(|l| l.contains("arsenal.cut")).collect();
    assert_eq!(cut.len(), 2, "{log}");
    assert!(cut[0].contains("did not say that it was done"), "{log}");
    cut.iter().for_each(|l| desk.belongs(&l.parse().unwrap()));
    // Neither is a report about fewer addresses than nmap was given whole.
    let desk = Desk::new("fewer", &format!("echo '<hosts total=\"0\"/>'; {DONE}"));
    let job = desk.job(30).unwrap();
    assert_eq!(over(&job), State::Failed);
    let end = job.end().unwrap().unwrap().to_string();
    assert!(end.contains("did not report every address"), "{end}");
    // One that failed gives its own reason.
    let desk = Desk::new("halfcode", &format!("{half}; exit 4"));
    let job = desk.job(30).unwrap();
    assert_eq!(over(&job), State::Failed);
    assert_eq!(job.end().unwrap().unwrap()["code"], 4);
}

#[test]
fn a_job_with_more_events_than_it_may_keep_has_failed() {
    // An event spells each of these bytes with the six letters \u0000, so 72 MB are kept or refused.
    let desk = Desk::new("joblarge", "head -c 12000000 /dev/zero");
    let job = desk.job(60).unwrap();
    assert_eq!(over(&job), State::Failed);
    let end = job.end().unwrap().unwrap().to_string();
    assert!(end.contains("too many events"), "{end}");
}

/// One open port on each of two hosts, as nmap writes them.
const FOUND: &str = r#"echo '<address addr="192.0.2.1"/><port protocol="tcp" portid="80"><state state="open"/><service name="http"/></port>'
    echo '<address addr="192.0.2.2"/><port protocol="tcp" portid="80"><state state="open"/></port>'
    echo '<finished exit="success"/>'"#;

impl Desk {
    /// Make nmap a scanner of the configuration, with the table that weapon ships.
    fn federate(&self) {
        let scan: toml::Value =
            toml::from_str(include_str!("../../../federation/nmap.toml")).unwrap();
        let mut entry = toml::toml! {
            name = "nmap"
            url = "local:nmap"
            allow = ["nmap_scan_start", "nmap_jobs_cancel"]
        };
        entry.insert("scan".into(), scan);
        let file = self.0.join("weapon.toml");
        let mut cfg: toml::Table =
            toml::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        cfg.insert("federation".into(), vec![entry].into());
        std::fs::write(file, toml::to_string(&cfg).unwrap()).unwrap();
    }

    fn weapon(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(self.0.join("weapon.toml"));
        command.args(args).env("TMPDIR", self.0.join("tmp"));
        command.env("PATH", format!("{}/bin:/usr/bin:/bin", self.0.display()));
        command
    }

    /// The answer of an operation, or what it said on its error output.
    fn ask(&self, args: &[&str]) -> Result<Value, String> {
        answer(self.weapon(args))
    }

    fn scan(&self, seconds: u64) -> Result<Value, String> {
        self.ask(&["scan", "nmap", &action(seconds)])
    }

    fn server(&self) -> Server {
        let file = self.0.join("weapon.toml");
        let var = |name: &str, value: String| (name.into(), value.into());
        // Where a measured program writes what it ran.
        let measured = std::env::var("LLVM_PROFILE_FILE").ok();
        let again = Again {
            program: env!("CARGO_BIN_EXE_weapon").into(),
            args: vec!["--config".into(), file.clone().into()],
            vars: [
                var("PATH", format!("{}/bin:/usr/bin:/bin", self.0.display())),
                var("TMPDIR", self.0.join("tmp").display().to_string()),
                // The configuration takes the default of `root` from it.
                var("HOME", std::env::var("HOME").unwrap()),
            ]
            .into_iter()
            .chain(measured.map(|file| var("LLVM_PROFILE_FILE", file)))
            .collect(),
            counted: std::sync::Arc::default(),
        };
        let tool = weapon_arsenal::catalog::get("nmap").unwrap();
        Server::new(
            What::Program(tool),
            Config::load(Some(&file)).unwrap(),
            "test",
            again,
            self.audit(),
        )
    }
}

fn action(seconds: u64) -> String {
    json!({ "targets": ["192.0.2.0/28"], "ports": "80", "rate": 10, "seconds": seconds,
        "exclude": ["192.0.2.7"] })
    .to_string()
}

fn answer(mut command: Command) -> Result<Value, String> {
    let out = command.output().unwrap();
    match out.status.success() {
        true => Ok(serde_json::from_slice(&out.stdout).unwrap()),
        false => Err(String::from_utf8(out.stderr).unwrap()),
    }
}

fn call(server: &mut Server, tool: &str, arguments: Value) -> Result<Value, String> {
    let params = json!({ "name": format!("nmap_{tool}"), "arguments": arguments });
    let told = server.request("tools/call", params).unwrap();
    match told["isError"] == true {
        true => Err(told["content"][0]["text"].as_str().unwrap().into()),
        false => Ok(told["structuredContent"].clone()),
    }
}

#[test]
fn nmap_is_a_scanner_for_every_operation() {
    let desk = Desk::new("scanner", FOUND);
    desk.federate();
    let plan = desk.ask(&["scan", "nmap", &action(30), "--plan"]).unwrap();
    assert!(!desk.0.join("audit.jsonl.jobs").exists(), "{plan}");
    let job = desk.scan(30).unwrap();
    let id = job["id"].as_str().unwrap().to_string();
    assert_eq!(job["plan"]["ports"], "80");
    let out = desk
        .weapon(&["events", "nmap", &id, "--follow"])
        .output()
        .unwrap();
    let told = String::from_utf8(out.stdout).unwrap();
    let told: Vec<Value> = told
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        told.iter().filter(|e| e["name"] == "nmap.record").count(),
        2,
        "{told:?}"
    );
    let last = told.last().unwrap();
    assert_eq!(
        (&last["name"], &last["data"]["state"]),
        (&"nmap.state".into(), &"succeeded".into())
    );
    let end: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(
        end,
        json!({ "state": "succeeded", "records": 2, "partial": false, "missed": 0, "lost": false, "unsure": false })
    );
    let past = desk
        .ask(&["records", "nmap", &id, "--offset", "999"])
        .unwrap();
    assert_eq!((&past["records"], &past["total"]), (&json!([]), &2.into()));
    let records = desk.ask(&["records", "nmap", &id]).unwrap();
    let state = (&records["state"], &records["partial"]);
    assert_eq!(state, (&"succeeded".into(), &false.into()));
    assert_eq!(records["records"][0]["ip"], "192.0.2.1", "{records}");
    assert_eq!(records["records"][0]["port"], 80);
    assert_eq!(records["records"][0]["service"], "http");
    let jobs = desk.ask(&["jobs", "nmap"]).unwrap();
    assert_eq!(
        (&jobs["jobs"][0]["id"], &jobs["jobs"][0]["open"]),
        (&json!(id), &json!(false))
    );

    // The second time one of the hosts is silent.
    let script = std::fs::read_to_string(desk.0.join("bin/nmap")).unwrap();
    let open = r#"<port protocol="tcp" portid="80"><state state="open"/></port>"#;
    let silent = r#"<extraports state="filtered" count="1"><extrareasons reason="no-response" count="1" proto="tcp" ports="80"/></extraports>"#;
    assert_eq!(script.matches(open).count(), 1);
    std::fs::write(desk.0.join("bin/nmap"), script.replace(open, silent)).unwrap();
    until("the turn", || {
        Turn::first(&desk.0.join("engagement.toml")).is_ok()
    });
    let later = desk.scan(30).unwrap()["id"].as_str().unwrap().to_string();
    over(&desk.store().job(&later).unwrap());
    let both = desk.ask(&["compare", "nmap", &id, &later]).unwrap();
    assert_eq!(
        (&both["opened"], &both["closed"], &both["caveats"]),
        (&json!([]), &json!([]), &json!([]))
    );
    let one = json!({ "ip": "192.0.2.2", "port": 80, "proto": "tcp", "open_in": "before" });
    assert_eq!(both["unanswered"], json!([one]), "{both}");
    let back = desk.ask(&["compare", "nmap", &later, &id]).unwrap();
    assert_eq!(back["unanswered"][0]["open_in"], "after", "{back}");
    let log = desk.log();
    assert_eq!(log.matches("\"remote.emit\"").count(), 2, "{log}");
    assert_eq!(log.matches("arsenal.run").count(), 2, "{log}");
}

#[test]
fn a_scan_is_stopped_and_refused_as_with_any_scanner() {
    let desk = Desk::new("scanstop", LONG);
    desk.federate();
    let job = desk.scan(30).unwrap();
    let pid = desk.number("pid");
    let stopped = desk
        .ask(&["stop", "nmap", job["id"].as_str().unwrap()])
        .unwrap();
    assert_eq!(stopped["state"], "cancelled");
    dies(&pid);
    assert!(desk.log().contains("arsenal.stop"));
    let offline = action(30).replace('{', r#"{"offline":true,"#);
    let why = desk.ask(&["scan", "nmap", &offline]).unwrap_err();
    assert!(why.contains("without transmitting"), "{why}");
    let why = desk.scan(61).unwrap_err();
    assert!(why.contains("deadline"), "{why}");
    // Elevated mode is asked for here too, and the way it is turned on reaches the keeper.
    let file = desk.0.join("weapon.toml");
    let calm = std::fs::read_to_string(&file)
        .unwrap()
        .replace("elevated = true", "elevated = false");
    std::fs::write(&file, calm).unwrap();
    let why = desk.scan(30).unwrap_err();
    assert!(why.contains("elevated"), "{why}");
    let mut by_environment = desk.weapon(&["scan", "nmap", &action(30)]);
    by_environment
        .env("WEAPON_ELEVATED", "1")
        // The folder is told as a person tells it, from where they stand.
        .current_dir(&desk.0)
        .args(["--root", "bin"]);
    let job = answer(by_environment).unwrap();
    let job = desk.store().job(job["id"].as_str().unwrap()).unwrap();
    job.stop().unwrap();
    over(&job);
}

#[test]
fn a_keeper_with_another_configuration_refuses() {
    let desk = Desk::new("switch", LONG);
    let mut command = desk.command(30);
    let keeping = Keeping {
        caller: "test".into(),
        label: None,
        config: "another".into(),
        waits: false,
    };
    command.args(["--kept", &json!(keeping).to_string()]);
    let why = weapon_flow::ask(command, &desk.audit()).unwrap_err();
    assert!(why.contains("another configuration"), "{why}");
    assert!(desk.log().contains("another configuration"));
    assert!(!desk.0.join("audit.jsonl.jobs").exists());
}

/// The operator breaks the configuration under a running server, in the line of a token. The keeper of
/// a job cannot read it, and what it says reaches the caller.
#[test]
fn a_broken_configuration_is_not_quoted_to_who_asks_for_a_job() {
    let desk = Desk::new("broken", "touch \"$D/started\"");
    desk.federate();
    let mut server = desk.server();
    let file = desk.0.join("weapon.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("exec_token = 'topsecret\n{text}")).unwrap();
    let action = json!({ "range": ["192.0.2.0/30"], "ports": "80", "rate": 10, "deadline-seconds": 60, "idempotency-key": "k" });
    let why = call(&mut server, "scan_start", action).unwrap_err();
    assert!(
        why.contains("line 1") && !why.contains("topsecret"),
        "{why}"
    );
    assert!(!desk.0.join("started").exists());
}

#[test]
fn the_server_answers_as_a_scanner_does() {
    let desk = Desk::new("server", FOUND);
    let mut server = desk.server();
    let hello = server
        .request("initialize", json!({ "protocolVersion": "1" }))
        .unwrap();
    assert_eq!(
        (&hello["protocolVersion"], &hello["serverInfo"]["name"]),
        (&"1".into(), &"nmap".into())
    );
    assert!(server.request("tools/none", json!({})).is_err());
    assert!(server
        .request("tools/call", json!({ "name": "nmap_none" }))
        .is_err());
    let listed = server.request("tools/list", json!({})).unwrap();
    assert_eq!(listed["tools"].as_array().unwrap().len(), 7);

    let mut scan = json!({ "range": ["192.0.2.0/28"], "ports": "80", "rate": 10,
        "deadline-seconds": 30, "idempotency-key": "k" });
    let mut two = scan.clone();
    two["range"] = json!(["192.0.2.0/30", "192.0.2.8/30"]);
    let plan = call(&mut server, "scan_plan", two).unwrap();
    assert_eq!(plan["ranges"], json!(["192.0.2.0/30", "192.0.2.8/30"]));
    assert!(call(&mut server, "scan_start", json!({ "x": 1 }))
        .unwrap_err()
        .contains("arguments"));
    let plan = call(&mut server, "scan_plan", scan.clone()).unwrap();
    let job = call(&mut server, "scan_start", scan.clone()).unwrap();
    assert_eq!(
        (&job["plan"], &job["label"], &job["caller"]),
        (&plan, &"k".into(), &"test".into())
    );
    let id = job["id"].as_str().unwrap();
    over(&desk.store().job(id).unwrap());
    // Asked again with the same key it is the same job, and no other scan may have that key.
    assert_eq!(
        call(&mut server, "scan_start", scan.clone()).unwrap()["id"],
        id
    );
    scan["rate"] = 9.into();
    let why = call(&mut server, "scan_start", scan).unwrap_err();
    assert!(why.contains("another plan"), "{why}");
    assert_eq!(desk.store().jobs().unwrap().len(), 1);

    let first = call(
        &mut server,
        "jobs_results",
        json!({ "job": id, "limit": 1 }),
    )
    .unwrap();
    assert_eq!((&first["next"], &first["total"]), (&1.into(), &2.into()));
    assert_eq!(first["records"].as_array().unwrap().len(), 1);
    let ask = json!({ "job": id, "offset": 1, "limit": 1 });
    let second = call(&mut server, "jobs_results", ask.clone()).unwrap();
    assert_eq!(
        (&second["next"], &second["records"][0]["ip"]),
        (&Value::Null, &"192.0.2.2".into())
    );
    // A server that has not read the first page finds the same.
    assert_eq!(
        call(&mut desk.server(), "jobs_results", ask).unwrap(),
        second
    );
    let list = call(&mut server, "jobs_list", json!({ "after": id })).unwrap();
    assert_eq!(list, json!({ "jobs": [], "next": null, "unreadable": 0 }));
    // A job of another program is none of this one.
    let request = Request {
        created: chrono::Utc::now(),
        caller: "test".into(),
        asked: json!({ "tool": "whois" }),
        engagement: None,
        label: None,
        plan: Value::Null,
        log: Value::Null,
    };
    let other = desk.store().create(&request).unwrap();
    let why = call(&mut server, "jobs_get", json!({ "job": other.job.id })).unwrap_err();
    assert!(why.contains("no job of nmap"), "{why}");
    let list = call(&mut server, "jobs_list", json!({ "limit": 1 })).unwrap();
    assert_eq!(
        (&list["jobs"][0]["id"], &list["next"]),
        (&id.into(), &Value::Null)
    );
    // One that cannot be read is told as a number, and the others are listed.
    let request = desk.store().job(id).unwrap().request().unwrap();
    let broken = desk.store().create(&request).unwrap();
    let folder = desk.0.join("audit.jsonl.jobs").join(&broken.job.id);
    std::fs::remove_file(folder.join("lock")).unwrap();
    let list = call(&mut server, "jobs_list", json!({})).unwrap();
    assert_eq!(
        (&list["jobs"][0]["id"], &list["unreadable"]),
        (&id.into(), &1.into())
    );
}

#[test]
fn a_job_that_failed_or_was_lost_says_why() {
    let desk = Desk::new("reasons", "echo found; echo wrong >&2; exit 3");
    let mut server = desk.server();
    let scan =
        json!({ "range": ["192.0.2.0/28"], "ports": "80", "rate": 10, "deadline-seconds": 30 });
    let id = call(&mut server, "scan_start", scan).unwrap()["id"].clone();
    over(&desk.store().job(id.as_str().unwrap()).unwrap());
    let job = call(&mut server, "jobs_get", json!({ "job": id })).unwrap();
    assert_eq!(
        (&job["state"], &job["partial"]),
        (&"failed".into(), &true.into())
    );
    assert!(
        job["reason"].as_str().unwrap().contains("the code 3"),
        "{job}"
    );
    let page = call(&mut server, "jobs_events", json!({ "job": id })).unwrap();
    let lines: Vec<_> = page["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "line")
        .collect();
    assert_eq!(lines.len(), 2, "{page}");
    // Kept by this process, which leaves no end.
    let request = desk
        .store()
        .job(id.as_str().unwrap())
        .unwrap()
        .request()
        .unwrap();
    let mut kept = desk.store().create(&request).unwrap();
    let id = kept.job.id.clone();
    let ask = json!({ "job": id, "wait-ms": 300 });
    let page = call(&mut server, "jobs_events", ask.clone()).unwrap();
    assert_eq!(
        (&page["events"], &page["finished"]),
        (&json!([]), &false.into())
    );
    let job = call(&mut server, "jobs_cancel", json!({ "job": id })).unwrap();
    assert_eq!(
        (&job["state"], &job["stopping"]),
        (&"running".into(), &true.into())
    );
    kept.events
        .write_all(b"{\"event\":\"new\"}\n{\"event\":\"li")
        .unwrap();
    drop(kept);
    // A process that another test starts at this moment has the lock until it is a program.
    let job = desk.store().job(&id).unwrap();
    until("the lock", || job.state() == Ok(State::Lost));
    let page = call(&mut server, "jobs_events", ask).unwrap();
    assert_eq!(page["events"][0]["type"], "unknown");
    let told = page["events"][1]["data"].to_string();
    assert!(
        told.contains("lost") && told.contains("may still run"),
        "{told}"
    );
    let few = call(&mut server, "jobs_results", json!({ "job": id })).unwrap();
    assert_eq!((&few["state"], &few["total"]), (&"lost".into(), &0.into()));
    // It left no program that a stop could end, and that is known from now on.
    let job = call(&mut server, "jobs_cancel", json!({ "job": id })).unwrap();
    assert_eq!(job["state"], "cancelled");
    let why = job["reason"].as_str().unwrap();
    assert!(why.contains("and so was its program"), "{why}");
    // The end is told once: whoever goes on from the cursor hears nothing again.
    let next = json!({ "job": id, "after": page["cursor"] });
    let rest = call(&mut server, "jobs_events", next).unwrap();
    assert_eq!(
        (&rest["events"], &rest["cursor"]),
        (&json!([]), &page["cursor"])
    );
    assert_eq!(rest["finished"], true);
}

/// A terminal obeys the character that a scanned host can put in here.
#[test]
fn nothing_a_host_says_reaches_the_terminal_as_a_command() {
    let desk = Desk::new("escape", r"printf 'evil\302\2332J\n'");
    desk.federate();
    let id = desk.scan(30).unwrap()["id"].as_str().unwrap().to_string();
    over(&desk.store().job(&id).unwrap());
    for way in [
        &["events", "nmap", &id][..],
        &["events", "nmap", &id, "--follow"],
    ] {
        let out = desk.weapon(way).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains(r"evil\u009b2J"), "{text}");
        assert!(!text.contains('\u{9b}'), "{text}");
    }
}

/// Without a session of its own a job would end with the terminal, and without somebody who knows its
/// id nobody could stop it.
#[test]
fn a_keeper_that_cannot_do_its_work_starts_nothing() {
    let desk = Desk::new("unkept", LONG);
    let mut leader = desk.keeper(30);
    // The first process of a group cannot begin a session.
    leader.process_group(0);
    let why = weapon_flow::ask(leader, &desk.audit()).unwrap_err();
    assert!(why.contains("no session"), "{why}");
    assert!(!desk.0.join("audit.jsonl.jobs").exists());

    let (ours, theirs) = UnixStream::pair().unwrap();
    drop(ours);
    let mut keeper = desk.keeper(30);
    keeper.stdout(OwnedFd::from(theirs)).stdin(Stdio::piped());
    let out = keeper.spawn().unwrap().wait_with_output().unwrap();
    assert!(!out.status.success());
    assert!(!desk.0.join("audit.jsonl.jobs").exists());

    // The one that asked goes after its word.
    let mut keeper = desk.keeper(30);
    let (ours, theirs) = UnixStream::pair().unwrap();
    let same = theirs.try_clone().unwrap();
    keeper.stdout(OwnedFd::from(theirs)).stdin(Stdio::piped());
    let mut keeper = keeper.spawn().unwrap();
    let mut said = String::new();
    BufReader::new(&ours).read_line(&mut said).unwrap();
    assert!(said.contains("ready"), "{said}");
    // A program that another test starts may hold a copy of ours, so closing that is not enough.
    same.shutdown(Shutdown::Write).unwrap();
    writeln!(keeper.stdin.take().unwrap(), "{GO}").unwrap();
    keeper.wait().unwrap();
    let job = &desk.store().jobs().unwrap()[0];
    assert_eq!(job.state(), Ok(State::Failed));
    let end = job.end().unwrap().unwrap().to_string();
    assert!(end.contains("nobody waits"), "{end}");
    assert!(!desk.0.join("pid").exists());
}

/// The guard alone, with the test as the first process.
struct Guard {
    process: Child,
    wire: UnixStream,
    words: BufReader<UnixStream>,
}

impl Guard {
    fn new(desk: &Desk) -> Self {
        let (wire, theirs) = UnixStream::pair().unwrap();
        let asked = "--guarded arsenal run nmap 192.0.2.0/28 --ports 80 --rate 10 --seconds 30";
        let asked: Vec<_> = asked.split(' ').collect();
        let mut command = desk.weapon(&asked);
        command.stdin(OwnedFd::from(theirs)).stdout(Stdio::piped());
        let process = command.spawn().unwrap();
        let words = BufReader::new(wire.try_clone().unwrap());
        let mut guard = Self {
            process,
            wire,
            words,
        };
        assert!(guard.word().starts_with("begun "));
        assert!(guard.word().starts_with("group "));
        guard.wire.write_all(b"\n").unwrap();
        guard
    }

    fn word(&mut self) -> String {
        let mut word = String::new();
        self.words.read_line(&mut word).unwrap();
        word.trim_end().into()
    }
}

/// Lines that fit into the pipe of the program, while their events do not fit into the next one.
const MANY: &str = r"head -c 10000 /dev/zero | tr '\0' '\n'";

/// The end is told before the rest of the output, which a slow reader may never get.
#[test]
fn a_guard_that_gives_up_output_says_so_after_the_end() {
    for hangs_up in [false, true] {
        let desk = Desk::new(&format!("cut{hangs_up}"), MANY);
        let mut guard = Guard::new(&desk);
        assert_eq!(guard.word(), "killed");
        assert!(guard.word().contains(r#""code":0"#));
        match hangs_up {
            true => drop(guard.process.stdout.take()),
            false => guard.wire.shutdown(Shutdown::Write).unwrap(),
        }
        assert_eq!(guard.word(), "cut not all of the output was read");
        guard.process.wait().unwrap();
    }
}

#[test]
fn a_guard_whose_output_nobody_takes_stops_the_program() {
    let desk = Desk::new("untaken", "while :; do echo on; sleep 0.05; done");
    let mut guard = Guard::new(&desk);
    drop(guard.process.stdout.take());
    assert_eq!(guard.word(), "killed");
    let end = guard.word();
    // The signal of the broken pipe and the failed write say the same, and either can be first.
    let why = ["nobody reads it", "the signal PIPE"];
    assert!(why.iter().any(|why| end.contains(why)), "{end}");
    guard.process.wait().unwrap();
}

/// Whoever asks, the log of the guard names them, and elevated mode is asked for.
#[test]
fn a_script_and_a_model_start_nmap_through_the_same_gate() {
    let desk = Desk::new("ways", FOUND);
    desk.federate();
    let engagement = desk.0.join("engagement.toml");
    let action = action(30);
    let script = desk.0.join("scan.rhai");
    let asks =
        format!("operate(\"scan\", #{{ remote: \"nmap\", action: parse_json(`{action}`) }})");
    std::fs::write(&script, asks).unwrap();
    let message = |id: u32, method: &str, params: Value| {
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string() + "\n"
    };
    let action: Value = serde_json::from_str(&action).unwrap();
    let call =
        json!({ "name": "weapon_scan", "arguments": { "remote": "nmap", "action": action } });
    let input = [
        message(1, "initialize", json!({})),
        message(2, "tools/call", call),
    ]
    .concat();
    let run = |args: &[&str]| {
        let mut command = desk.weapon(args);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut weapon = command.stderr(Stdio::piped()).spawn().unwrap();
        let _ = weapon.stdin.take().unwrap().write_all(input.as_bytes());
        let out = weapon.wait_with_output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let ways: [(&str, &[&str]); 2] = [
        ("cli", &["rhai", script.to_str().unwrap()]),
        ("mcp", &["mcp"]),
    ];
    for (n, (caller, args)) in ways.iter().enumerate() {
        until("the turn", || Turn::first(&engagement).is_ok());
        let told = run(args);
        let jobs = desk.store().jobs().unwrap();
        assert_eq!(jobs.len(), n + 1, "{told}");
        assert_eq!(over(&jobs[0]), State::Succeeded);
        assert_eq!(jobs[0].request().unwrap().caller, *caller);
        let log = desk.log();
        let started = |l: &&str| l.contains("arsenal.run") && l.contains(&format!("\"{caller}\""));
        assert_eq!(log.lines().filter(started).count(), 1, "{log}");
    }
    let file = desk.0.join("weapon.toml");
    let calm = std::fs::read_to_string(&file)
        .unwrap()
        .replace("elevated = true", "elevated = false");
    std::fs::write(&file, calm).unwrap();
    for (_, args) in ways {
        let told = run(args);
        assert!(told.contains("elevated"), "{told}");
    }
    assert_eq!(desk.store().jobs().unwrap().len(), 2);
}

/// The real nmap, asked for this machine only. It shows what the script in its place cannot: that nmap
/// takes the plan as it is meant and that its answer is read.
#[test]
#[ignore = "needs nmap; it connects to this machine"]
fn the_real_nmap_reads_the_plan_as_it_is_meant() {
    // nmap has a name for the service of this port, so the record shows one.
    let bind = |port: u16| std::net::TcpListener::bind(("127.0.0.1", port));
    let open = bind(10_000).or_else(|_| bind(0)).unwrap();
    let port = open.local_addr().unwrap().port();
    // So many that nmap tells those of the same state together.
    let ports = format!("{}-{port}", port - 39);
    let desk = Desk::new("real", "");
    desk.federate();
    std::fs::remove_file(desk.0.join("bin/nmap")).unwrap();
    let grant = format!(
        "reference = 'this machine'\ntargets = ['127.0.0.0/29']\nexclude = ['127.0.0.2']\n\
         ports = '{ports}'\nrate = 100\nseconds = 60\nexpires = '2999-01-01T00:00:00Z'"
    );
    std::fs::write(desk.0.join("engagement.toml"), grant).unwrap();
    let action = json!({ "targets": ["127.0.0.0/30"], "ports": ports,
        "rate": 100, "seconds": 60, "exclude": ["127.0.0.3"] });
    let mut command = desk.weapon(&["scan", "nmap", &action.to_string()]);
    command.env("PATH", std::env::var("PATH").unwrap());
    let job = answer(command).unwrap();
    assert_eq!(job["plan"]["ranges"], json!(["127.0.0.0/31"]));
    let id = job["id"].as_str().unwrap();
    let kept = desk.store().job(id).unwrap();
    until("the end of nmap", || kept.state() != Ok(State::Running));
    let events = kept.page(0, 500).unwrap();
    assert_eq!(kept.state(), Ok(State::Succeeded), "{events:?}");
    let records = desk.ask(&["records", "nmap", id]).unwrap();
    let records = records["records"].as_array().unwrap();
    let (open, silent): (Vec<_>, Vec<_>) = records.iter().partition(|r| r["status"] == "open");
    let found: Vec<_> = open.iter().map(|r| (&r["ip"], &r["port"])).collect();
    assert_eq!(found, [(&json!("127.0.0.1"), &json!(port))], "{records:?}");
    // On macOS the other address answers nothing, and nobody reads that as closed. Linux refuses there.
    let told =
        |r: &&Value| r["status"] == "filtered" && r["ports"].is_string() && r["port"].is_null();
    assert!(silent.iter().all(told), "{records:?}");
    assert_eq!(silent.is_empty(), !cfg!(target_os = "macos"), "{records:?}");
    // What nmap itself says it scanned: two addresses, neither of them an excluded one.
    let text = |e: &Value| e["text"].as_str().map(String::from);
    let lines: Vec<_> = events.events.iter().filter_map(text).collect();
    let output = lines.join("\n");
    assert!(output.contains("total=\"2\""), "{output}");
    assert!(output.contains("numservices=\"40\""), "{output}");
    assert!(
        !output.contains("127.0.0.2") && !output.contains("127.0.0.3"),
        "{output}"
    );
    // The script in nmap's place speaks as this one does, or the other tests prove nothing.
    if std::env::var_os("WEAPON_RECORD").is_some() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../weapon-arsenal/tests/nmap.xml"
        );
        std::fs::write(file, output.trim_start().to_string() + "\n").unwrap();
    }
    let (now, recorded) = (shape(&output), shape(RECORDED));
    let new: Vec<_> = now.difference(&recorded).collect();
    // Not captured, so that whoever reads the run sees it. weapon reads none of these names.
    let _ = match new.is_empty() {
        true => Ok(()),
        false => writeln!(
            std::io::stderr(),
            "nmap also writes what the record does not have: {new:?}"
        ),
    };
    // Only this port has a name for certain.
    assert!(port != 10_000 || now.contains("service@name"), "{output}");
    for needed in [
        "host",
        "address@addr",
        "port@portid",
        "port@protocol",
        "state@state",
        "finished@exit",
        "hosts@total",
        "extraports@state",
        "extraports@count",
        "extrareasons@ports",
        "extrareasons@proto",
    ] {
        assert!(now.contains(needed), "{needed} is gone: {output}");
    }
}

/// What the real nmap answered to the test above, written by it with `WEAPON_RECORD=1`.
const RECORDED: &str = include_str!("../../weapon-arsenal/tests/nmap.xml");

/// The names of the elements of an output, each also with the names of its attributes.
fn shape(output: &str) -> std::collections::BTreeSet<String> {
    let mut all = std::collections::BTreeSet::new();
    for element in output.split('<').skip(1) {
        let element = element.split('>').next().unwrap_or_default();
        let name: String = element
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if name.is_empty() {
            continue;
        }
        // The names stand before each `="`; a value holds no quote.
        let mut parts: Vec<_> = element.split("=\"").collect();
        parts.pop();
        let names = parts.iter().filter_map(|p| p.split([' ', '"']).next_back());
        all.extend(names.map(|key| format!("{name}@{key}")));
        all.insert(name);
    }
    all
}

#[test]
fn the_script_in_the_place_of_nmap_speaks_like_nmap() {
    let recorded = shape(RECORDED);
    for script in [FOUND, DONE] {
        let odd: Vec<_> = shape(script)
            .into_iter()
            .filter(|s| !recorded.contains(s))
            .collect();
        assert!(odd.is_empty(), "{odd:?}");
    }
    // The whole record, through weapon.
    let desk = Desk::new("recorded", "cat $D/nmap.xml");
    let ours = RECORDED.replace("127.0.0.", "192.0.2.");
    let ours = ours.replace("total=\"2\"", "total=\"16\"");
    std::fs::write(desk.0.join("nmap.xml"), ours).unwrap();
    let job = desk.job(30).unwrap();
    assert_eq!(over(&job), State::Succeeded);
    let events = job.page(0, 500).unwrap().events;
    let found = |kind: &str| {
        events
            .iter()
            .filter(|e| e["finding"]["kind"] == kind)
            .count()
    };
    assert!(
        found("open-port") > 0 && found("no-answer") > 0,
        "{events:?}"
    );
}

#[test]
fn ports_without_an_answer_are_counted_and_not_taken_for_closed() {
    let silent = r#"echo '<host><address addr="192.0.2.1"/><ports><extraports state="filtered" count="1"><extrareasons reason="no-response" count="1" proto="tcp" ports="80"/></extraports></ports></host>'
    echo '<finished exit="success"/>'"#;
    let desk = Desk::new("silent", silent);
    desk.federate();
    let job = desk.scan(30).unwrap();
    let kept = desk.store().job(job["id"].as_str().unwrap()).unwrap();
    over(&kept);
    let told = call(&mut desk.server(), "jobs_get", json!({ "job": job["id"] })).unwrap();
    assert_eq!(
        (&told["state"], &told["unanswered"]),
        (&"succeeded".into(), &1.into()),
        "{told}"
    );
    let id = job["id"].as_str().unwrap();
    let records = &desk.ask(&["records", "nmap", id]).unwrap()["records"];
    assert_eq!(
        (
            &records[0]["status"],
            &records[0]["port"],
            &records[0]["ports"],
            &records[1]
        ),
        (&"filtered".into(), &Value::Null, &"80".into(), &Value::Null),
        "{records}"
    );
    let events = call(
        &mut desk.server(),
        "jobs_events",
        json!({ "job": job["id"] }),
    )
    .unwrap();
    let events = events["events"].as_array().unwrap();
    // A page that follows the job finds the ports where the table says.
    let scan: weapon_core::config::ScanTools =
        toml::from_str(include_str!("../../../federation/nmap.toml")).unwrap();
    let places = scan.places();
    let data = events
        .iter()
        .find(|e| e["type"] == places["kinds"]["record"])
        .unwrap();
    let at = |place: &Value| data["data"].pointer(place.as_str().unwrap()).unwrap();
    assert_eq!(at(&places["record"]["ports"]), "80");
    let words = places["unanswered"].as_array().unwrap();
    assert!(words.contains(at(&places["record"]["status"])));
    let silent = json!({ "ports": 1 });
    assert!(
        events
            .iter()
            .any(|e| e["type"] == "unanswered" && e["data"] == silent),
        "{events:?}"
    );
}
