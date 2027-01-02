//! `weapon_jq`, the one local program that answers over MCP (ADR 0030), from outside: the built weapon, with
//! the real jq where its behaviour counts and a shell script where weapon's does. A test that needs the
//! real one leaves it out where there is none, but not in CI.
//!
//! One run over MCP goes at a time for each user of the machine, so the tests of this file take turns, and
//! one that is told to come later asks again: somebody else may test weapon on the same machine.
#![cfg(unix)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use weapon_arsenal::Door;
use weapon_core::Config;
use weapon_flow::server::{fingerprint, Keeping};

mod common;
use common::{Weapon, ANY};

const WEAPON: &str = env!("CARGO_BIN_EXE_weapon");
/// More than any answer takes on a busy machine.
const LATE: Duration = Duration::from_secs(90);
/// What stands nowhere but where the caller gets it back.
const SECRET: &str = "s3cret";
/// A filter that never ends and needs no memory.
const SPINS: &str = "def f: f; f";

static ONE: Mutex<()> = Mutex::new(());

/// A folder of its own with a configuration, which goes with the test.
struct Desk {
    dir: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Desk {
    fn new(name: &str) -> Self {
        let turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("weapon-jq-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["bin", "home", "root"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let desk = Self {
            dir: dir.canonicalize().unwrap(),
            _turn: turn,
        };
        desk.configure("[mcp]\njq = true\n");
        desk
    }

    fn configure(&self, more: &str) {
        let at = self.dir.display();
        let text = format!(
            "root = '{at}/root'\nbind = '{ANY}'\nlocal_token = 'local'\naudit_log = '{at}/audit.jsonl'\n{more}"
        );
        std::fs::write(self.dir.join("weapon.toml"), text).unwrap();
    }

    /// With a script in the place of a program. In it `$D` is the folder.
    fn script(&self, program: &str, script: &str) {
        let (file, at) = (self.dir.join("bin").join(program), self.dir.display());
        std::fs::write(&file, format!("#!/bin/sh\nD='{at}'\n{script}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn with(name: &str, script: &str) -> Self {
        let desk = Self::new(name);
        desk.script("jq", script);
        desk
    }

    fn command(&self, config: &str) -> Command {
        let mut command = Command::new(WEAPON);
        command.arg("--config").arg(self.dir.join(config));
        let path = std::env::var("PATH").unwrap();
        command.env("PATH", format!("{}/bin:{path}", self.dir.display()));
        command.env("HOME", self.dir.join("home"));
        command.env("SECRET", SECRET).current_dir(&self.dir);
        command
    }

    fn started(&self) -> bool {
        self.dir.join("started").exists()
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.join(file)).unwrap_or_default()
    }

    fn log(&self) -> Vec<Value> {
        let text = self.read("audit.jsonl");
        let lines = text.lines().map(|l| serde_json::from_str(l).unwrap());
        lines.collect()
    }
}

/// A client of `weapon mcp`.
struct Mcp {
    child: Child,
    into: Option<ChildStdin>,
    told: Receiver<(usize, Value)>,
    /// Answers that came before somebody asked for them, and how many bytes each had.
    early: HashMap<String, (usize, Value)>,
    next: i64,
}

impl Drop for Mcp {
    fn drop(&mut self) {
        drop(self.into.take());
        common::ended(&mut self.child);
    }
}

impl Mcp {
    /// Its error output goes to the file `said`.
    fn new(desk: &Desk) -> Self {
        let mut said = std::fs::File::options();
        let said = said
            .create(true)
            .append(true)
            .open(desk.dir.join("said"))
            .unwrap();
        let mut command = desk.command("weapon.toml");
        command.env("RUST_LOG", "debug").arg("mcp").stderr(said);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let (into, from) = (child.stdin.take(), child.stdout.take().unwrap());
        let (to, told) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(from).lines() {
                let line = line.unwrap();
                let value = serde_json::from_str(&line).unwrap();
                let _ = to.send((line.len(), value));
            }
        });
        Self {
            child,
            into,
            told,
            early: HashMap::new(),
            next: 1000,
        }
    }

    fn send(&mut self, line: &str) {
        writeln!(self.into.as_mut().unwrap(), "{line}").unwrap();
    }

    fn call(&mut self, id: i64, name: &str, args: &Value) {
        let params = json!({ "name": name, "arguments": args });
        self.ask(id, &params);
    }

    fn ask(&mut self, id: i64, params: &Value) {
        let asked = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params });
        self.send(&asked.to_string());
    }

    /// The next answer, whichever it is.
    fn any(&mut self, longest: Duration) -> Option<(usize, Value)> {
        self.told.recv_timeout(longest).ok()
    }

    fn answer(&mut self, id: impl Into<Value>) -> (usize, Value) {
        let id = id.into();
        loop {
            if let Some(told) = self.early.remove(&id.to_string()) {
                return told;
            }
            let told = self.any(LATE).expect("no answer");
            self.early.insert(told.1["id"].to_string(), told);
        }
    }

    /// What a tool said, and how many bytes the whole answer had.
    fn told(&mut self, name: &str, args: &Value) -> (Result<Value, String>, usize) {
        self.next += 1;
        self.call(self.next, name, args);
        let (bytes, answer) = self.answer(self.next);
        (text(&answer), bytes)
    }

    /// `weapon_jq`, again when somebody else on this machine has the place.
    fn jq(&mut self, args: &Value) -> Result<Value, String> {
        self.sized(args).0
    }

    fn sized(&mut self, args: &Value) -> (Result<Value, String>, usize) {
        let mut told = self.told("weapon_jq", args);
        for _ in 0..8 {
            match &told.0 {
                Err(why) if why.contains("ask again later") => {
                    std::thread::sleep(Duration::from_secs(1));
                    told = self.told("weapon_jq", args);
                }
                _ => break,
            }
        }
        told
    }
}

fn text(answer: &Value) -> Result<Value, String> {
    let result = &answer["result"];
    let Some(text) = result["content"][0]["text"].as_str() else {
        return Err(answer["error"]["message"].as_str().unwrap().into());
    };
    match result["isError"] == true {
        true => Err(text.into()),
        false => Ok(serde_json::from_str(text).unwrap()),
    }
}

/// The real programs: each jq in PATH and that of the system, one of a version.
fn real_jqs(test: &str) -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap();
    let mut all: Vec<(Vec<u8>, PathBuf)> = Vec::new();
    for dir in std::env::split_paths(&path).chain(["/usr/bin".into()]) {
        let file = dir.join("jq");
        let out = Command::new(&file).arg("--version").output();
        let Ok(out) = out.map(|out| out.stdout) else {
            continue;
        };
        if !out.is_empty() && all.iter().all(|(version, _)| *version != out) {
            all.push((out, file));
        }
    }
    let here = !all.is_empty();
    assert!(here || std::env::var_os("CI").is_none(), "CI has no jq");
    if !here {
        eprintln!("{test} is left out: jq is not installed");
    }
    all.into_iter().map(|(_, file)| file).collect()
}

/// The groups of the programs that run for one of these filters, each with its words. What weapon starts
/// before jq holds the filter as well, but not as the words of jq alone.
fn programs(mark: &str) -> HashMap<String, String> {
    let mut ps = Command::new("/bin/ps");
    let out = ps.args(["-axww", "-o", "pgid=,command="]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let ours = text.lines().filter(|line| {
        line.contains(mark)
            && line.contains("--unbuffered")
            && !line.contains("ulimit")
            && !line.contains("/usr/bin/env")
    });
    let split = ours.filter_map(|line| line.trim().split_once(' '));
    split.map(|(g, words)| (g.into(), words.into())).collect()
}

fn until(what: &str, longest: Duration, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + longest;
    while !done() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_caller_gets_what_jq_makes_of_its_data() {
    let real = real_jqs("a_caller_gets_what_jq_makes_of_its_data");
    for jq in real {
        let desk = Desk::new("answers");
        std::os::unix::fs::symlink(&jq, desk.dir.join("bin/jq")).unwrap();
        let mut mcp = Mcp::new(&desk);
        for (args, stdout, code) in [
            (
                json!({ "filter": ".a", "input": "{\"a\":[1, 2]}{\"a\":\"x\"}" }),
                json!(["[1,2]", "\"x\""]),
                0,
            ),
            (
                json!({ "filter": ".a", "input": "{\"a\":\"x y\"}", "raw-output": true }),
                json!(["x y"]),
                0,
            ),
            (
                json!({ "filter": "length", "input": "1 2 3", "slurp": true, "sort-keys": false }),
                json!(["3"]),
                0,
            ),
            // No input at all is an input too, and it ends.
            (json!({ "filter": ".", "input": "" }), json!([]), 0),
            (json!({ "filter": ".a", "input": "{" }), json!([]), 5),
            (json!({ "filter": ".a(", "input": "{}" }), json!([]), 3),
        ] {
            let told = mcp.jq(&args).unwrap();
            assert_eq!(told["stdout"], stdout, "{args}: {told}");
            assert_eq!((&told["code"], &told["cut"]), (&json!(code), &Value::Null));
            assert!(told["means"].is_string());
            assert_eq!(told["stderr"] == json!([]), code == 0, "{told}");
        }
    }
}

#[test]
fn nothing_starts_until_the_operator_opens_it_and_lets_the_caller_start_something() {
    let desk = Desk::with("closed", ": > $D/started; /bin/cat");
    let args = json!({ "filter": ".", "input": "[]" });
    for (config, wanted) in [
        ("", "`jq = true` under `[mcp]`"),
        ("[mcp]\njq = false\n", "`jq = true` under `[mcp]`"),
        (
            "[modes]\norchestrate = false\n[mcp]\njq = true\n",
            "orchestrate",
        ),
    ] {
        desk.configure(config);
        let why = Mcp::new(&desk).jq(&args).unwrap_err();
        assert!(why.contains(wanted), "{config}: {why}");
        // The guard judges it itself, whatever the one that starts it says.
        if config.contains("modes") {
            continue;
        }
        let out = desk.by_hand(true, &["filter=."]).output().unwrap();
        let why = String::from_utf8(out.stderr).unwrap();
        assert!(why.contains(wanted), "{why}");
    }
    assert!(!desk.started());
    assert!(desk.log().iter().all(|l| l["action"] == "refused"));
    desk.configure("[mcp]\njq = true\n");
    assert_eq!(Mcp::new(&desk).jq(&args).unwrap()["stdout"], json!(["[]"]));
    assert!(desk.started());
}

impl Desk {
    /// `weapon arsenal local jq` as the server of `weapon mcp` starts it, or its guard alone.
    fn by_hand(&self, guard: bool, values: &[&str]) -> Command {
        let mut command = self.command("weapon.toml");
        std::env::set_var("HOME", self.dir.join("home"));
        let cfg = Config::load(Some(&self.dir.join("weapon.toml"))).unwrap();
        let keeping = Keeping {
            caller: "mcp".into(),
            label: None,
            config: fingerprint(&cfg),
            waits: true,
            door: Door::Mcp,
        };
        command.args(guard.then_some("--guarded"));
        command.args(["--kept", &json!(keeping).to_string()]);
        command.args(["arsenal", "local", "--seconds", "10", "--", "jq"]);
        command.args(values).stdin(Stdio::null());
        command
    }
}

/// The first group of ADR 0030: the key opens one door, and no other way leads through it.
#[test]
fn no_other_door_reaches_jq_with_the_key_set() {
    let desk = Desk::with("doors", ": > $D/started; /bin/cat");
    std::env::set_var("PATH", {
        let path = std::env::var("PATH").unwrap();
        format!("{}/bin:{path}", desk.dir.display())
    });
    let weapon = Weapon::serve(desk.dir.clone());
    let args = json!({ "filter": ".", "input": "[]" });

    // HTTP has no such route, and what a page offers is made of these routes.
    for name in ["jq", "weapon_jq", "arsenal"] {
        let asked = ureq::post(&format!("{}/{name}", weapon.url));
        let told = asked
            .set("authorization", "Bearer local")
            .send_json(args.clone());
        assert!(matches!(told, Err(ureq::Error::Status(404 | 405, _))));
    }
    let paths = ureq::get(&format!("{}/openapi.json", weapon.url)).call();
    let paths: Value = paths.unwrap().into_json().unwrap();
    let paths = paths["paths"].as_object().unwrap();
    assert!(!paths.is_empty() && paths.keys().all(|path| !path.contains("jq")));

    // A lookup takes a name and a target, and a local program answers none.
    let asked = json!({ "tool": "jq", "target": "example.com" });
    for told in weapon.everywhere("lookup", &asked, &["lookup", "jq", "example.com"]) {
        let why = told.unwrap_err();
        assert!(why.contains("`jq` answers no lookup"), "{why}");
    }

    // A script has the operations and no more, whoever sends it.
    let script = |name: &str| format!("operate(\"{name}\", parse_json(`{args}`))");
    for name in ["jq", "weapon_jq", "arsenal"] {
        let script = script(name);
        assert!(weapon.mcp("rhai", &json!({ "script": script })).is_err());
        assert!(weapon.http("rhai", &json!({ "script": script })).is_err());
        let last = live(&weapon.url, &script);
        assert_eq!(last["type"], "error", "{last}");
    }
    // The outer weapon reads the tool as one that may send something, also where its operator took it in.
    let inner = json!([WEAPON, "--config", desk.dir.join("weapon.toml"), "mcp"]);
    let call = ["call", "inner", "weapon_jq", &args.to_string()];
    let mut approved = String::new();
    for more in ["new_tools = 'run'", "", "approve"] {
        let more = if more == "approve" { &approved } else { more };
        let text = format!(
            "root = 'root'\naudit_log = 'outer.jsonl'\n[[federation]]\nname = 'inner'\ncommand = {inner}\neffects = {{ weapon_jq = 'read' }}\n{more}\n"
        );
        std::fs::write(desk.dir.join("outer.toml"), text).unwrap();
        let outer = |words: &[&str]| {
            let out = desk.command("outer.toml").args(words).output().unwrap();
            let why = String::from_utf8(out.stderr).unwrap();
            (
                out.status.success(),
                String::from_utf8(out.stdout).unwrap(),
                why,
            )
        };
        let (well, _, why) = outer(&call);
        assert!(!well && !why.is_empty(), "{why}");
        if more.is_empty() {
            let (well, lines, why) = outer(&["tools", "inner", "--approve"]);
            assert!(well, "{why}");
            approved = lines;
            continue;
        }
        assert!(why.contains("may reach the network"), "{why}");
    }
    assert!(approved.contains("weapon_jq"), "{approved}");
    assert!(!desk.started());
    assert!(!desk.log().iter().any(|l| l["action"] == "arsenal.run"));
    // And the door it has is open all the while.
    Mcp::new(&desk).jq(&args).unwrap();
    assert!(desk.started());
}

/// The last word of `/live` on this script.
fn live(url: &str, script: &str) -> Value {
    let url = format!("{}/live", url.replace("http", "ws"));
    let run = json!({ "type": "run", "id": 1, "local": "local", "script": script });
    let work = async {
        let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        let frame = tokio_tungstenite::tungstenite::Message::text(run.to_string());
        socket.send(frame).await.unwrap();
        loop {
            let frame = socket.next().await.unwrap().unwrap();
            let told: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
            if ["result", "error", "refused"]
                .iter()
                .any(|t| told["type"] == *t)
            {
                return told;
            }
        }
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async { tokio::time::timeout(LATE, work).await.unwrap() })
}

/// The second group: a filter reads nothing but its input, and what the caller wrote stands nowhere.
#[test]
fn nothing_is_read_and_nothing_of_the_caller_is_kept() {
    for jq in real_jqs("nothing_is_read_and_nothing_of_the_caller_is_kept") {
        let desk = Desk::new("hostile");
        std::os::unix::fs::symlink(&jq, desk.dir.join("bin/jq")).unwrap();
        let at = desk.dir.display().to_string();
        // What a filter would find if it got out.
        let leak = format!("def leak: \"{SECRET}-file\";");
        std::fs::write(desk.dir.join("m.jq"), &leak).unwrap();
        std::fs::write(desk.dir.join("home/.jq"), &leak).unwrap();
        let data = desk.dir.join("d.json");
        std::fs::write(&data, format!("\"{SECRET}-file\"")).unwrap();
        let mut mcp = Mcp::new(&desk);
        let loads = format!("import \"d\" as $d {{search: \"{at}\"}}; $d");
        for filter in [
            loads.clone(),
            format!("include \"m\" {{search: \"{at}\"}}; leak"),
            format!("module {{}}; {loads}"),
            format!("-L {at} leak"),
            format!("--from-file={at}/m.jq"),
        ] {
            let why = mcp.jq(&json!({ "filter": filter, "input": "{}" }));
            let why = why.unwrap_err();
            assert!(why.contains("as `filter`") && !why.contains(&at), "{why}");
        }
        for filter in [
            format!(". | {loads}"),
            format!("({loads})"),
            "leak".into(),
            format!("\"{at}/m\" | modulemeta"),
        ] {
            let told = mcp.jq(&json!({ "filter": filter, "input": "{}" })).unwrap();
            assert!(
                told["stdout"] == json!([]) && told["code"] != 0,
                "{filter}: {told}"
            );
            assert!(!told.to_string().contains(SECRET), "{told}");
        }
        let filter = "[env, $ENV, $ARGS.named, input_filename]";
        let told = mcp.jq(&json!({ "filter": filter, "input": "{}" })).unwrap();
        // The jq of macOS calls it so, where others say null. Neither is the name of a file.
        let of = told["stdout"][0]
            .as_str()
            .unwrap()
            .replace("\"<stdin>\"", "null");
        assert_eq!(of, "[{},{},{},null]");
        // The name of a file is a text that is no JSON.
        let told = mcp.jq(&json!({ "filter": ".", "input": data })).unwrap();
        assert!(told["code"] == 5 && told["stdout"] == json!([]), "{told}");

        // The name of a field that the caller made up is not repeated, and no value of one.
        let with = |name: &str, value: Value| {
            let mut args = json!({ "filter": ".", "input": "{}" });
            args[name] = value;
            args
        };
        for args in [
            with(SECRET, json!("x")),
            with("path", json!(SECRET)),
            with("target", json!({ SECRET: SECRET })),
            with("tool", json!(SECRET)),
        ] {
            assert_eq!(mcp.jq(&args).unwrap_err(), "unknown field");
        }
        let params =
            json!({ "name": "weapon_jq", "arguments": with("slurp", json!(true)), SECRET: 1 });
        mcp.ask(1, &params);
        assert_eq!(text(&mcp.answer(1).1).unwrap_err(), "unknown field");
        for (args, wanted) in [
            (with("slurp", json!(SECRET)), "`slurp`"),
            (with("filter", json!({ SECRET: 1 })), "`filter`"),
            (with("filter", Value::Null), "`filter`"),
            (json!({ "filter": "." }), "needs `input`"),
            (with("input", json!({ SECRET: 1 })), "needs `input`"),
            (json!({ "input": SECRET }), "needs `filter`"),
            (json!([SECRET]), "needs `filter`"),
        ] {
            let why = mcp.jq(&args).unwrap_err();
            assert!(why.contains(wanted) && !why.contains(SECRET), "{why}");
        }
        // A run that is well tells its caller everything, and the log how much there was.
        let filter = format!(". + \"-{SECRET}-made\" | debug");
        let input = format!("\"{SECRET}-given\"");
        let told = mcp.jq(&json!({ "filter": filter, "input": input, "slurp": false }));
        let made = format!("\"{SECRET}-given-{SECRET}-made\"");
        assert_eq!(told.as_ref().unwrap()["stdout"], json!([made]), "{told:?}");
        assert!(told.unwrap()["stderr"][0]
            .as_str()
            .unwrap()
            .contains(SECRET));
        drop(mcp);
        for file in ["audit.jsonl", "said"] {
            let text = desk.read(file);
            assert!(!text.is_empty(), "{file}");
            for word in [SECRET, "modulemeta", "d.json", "input_filename", "-L "] {
                assert!(!text.contains(word), "{word} in {file}");
            }
        }
        let log = desk.log();
        let of = |action: &str| {
            let mut all = log.iter().rev();
            all.find(|l| l["action"] == action).unwrap()["detail"].clone()
        };
        let run = of("arsenal.run");
        let plan = &run["plan"];
        assert_eq!(
            (&plan["tool"], &plan["door"], &plan["input_bytes"]),
            (&json!("jq"), &json!("mcp"), &json!(input.len()))
        );
        let bytes = json!({ "filter": filter.len(), "slurp": 5 });
        assert_eq!(plan["value_bytes"], bytes);
        let end = of("arsenal.end");
        assert_eq!(end["exit"], 0);
        // What `debug` said counts as well.
        assert!(end["output_bytes"].as_u64() > Some(made.len() as u64));
        assert!(end["ms"].is_number(), "{end}");
        let refused = of("refused");
        assert!(
            refused.to_string().contains("\"door\":\"mcp\""),
            "{refused}"
        );
    }
}

/// The third group: many at once, from two servers, with one that is given up and a server that dies.
#[test]
fn one_runs_at_a_time_on_the_machine_and_the_others_wait_or_are_told_so() {
    let Some(jq) = real_jqs("one_runs_at_a_time").into_iter().next() else {
        return;
    };
    let desk = Desk::new("crowd");
    std::os::unix::fs::symlink(jq, desk.dir.join("bin/jq")).unwrap();
    desk.script("whois", "echo 'Domain Name: EXAMPLE.COM'");
    let mut both = [Mcp::new(&desk), Mcp::new(&desk)];
    let mark = format!("weapon-crowd-{}", std::process::id());
    let call = |server: usize, id: i64| {
        let filter = format!("\"{mark}-{server}-{id}-\" | {SPINS}");
        json!({ "filter": filter, "input": "{}" })
    };
    let running = || {
        let all = programs(&mark);
        assert!(all.len() <= 1, "two run at once: {all:?}");
        all.into_values().next().map(|words| {
            let mut own = words.split(&mark).nth(1).unwrap().split('-').skip(1);
            let server: usize = own.next().unwrap().parse().unwrap();
            (server, own.next().unwrap().parse::<i64>().unwrap())
        })
    };
    for id in 0..16 {
        both[0].call(id, "weapon_jq", &call(0, id));
    }
    until("none runs", LATE, || running().is_some());
    for id in 0..16 {
        both[1].call(id, "weapon_jq", &call(1, id));
    }
    // One of the first has the place and two of each wait; the rest is told so at once.
    for (server, many) in [(0, 13), (1, 14)] {
        for _ in 0..many {
            let (_, told) = both[server].any(LATE).unwrap();
            let why = text(&told).unwrap_err();
            assert!(why.contains("others wait already"), "{why}");
        }
        assert!(both[server].any(Duration::from_millis(200)).is_none());
    }
    // A guard looks for itself and does not trust the one that starts it.
    let out = desk.by_hand(true, &["filter=."]).output().unwrap();
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(
        why.contains("another run over MCP is not over yet"),
        "{why}"
    );
    // Nobody else waits for it.
    for server in &mut both {
        let began = Instant::now();
        let asked = json!({ "tool": "whois", "target": "example.com" });
        server.call(100, "weapon_summary", &json!({}));
        server.call(101, "weapon_lookup", &asked);
        text(&server.answer(100).1).unwrap();
        text(&server.answer(101).1).unwrap();
        eprintln!("another tool and a lookup took {:?}", began.elapsed());
        assert!(running().is_some(), "it was not meanwhile");
    }
    // The caller of the one that runs gives up. Its place goes to one that waits.
    let first = running().unwrap();
    assert_eq!(first.0, 0);
    let params = json!({ "requestId": first.1 });
    let gone = json!({ "method": "notifications/cancelled", "params": params });
    both[0].send(&gone.to_string());
    let mut next = None;
    until("nobody follows", LATE, || {
        next = running().filter(|one| *one != first);
        next.is_some()
    });
    // Then the server of the next one dies, and its run with it.
    let (dead, _) = next.unwrap();
    both[dead].child.kill().unwrap();
    until("the run outlives its server", LATE, || {
        running().is_none_or(|(server, _)| server != dead)
    });
    // Those of the other server come to an end, each by its time or by that of its wait.
    let other = &mut both[1 - dead];
    let left = if dead == 0 { 2 } else { 1 };
    for _ in 0..left {
        let (_, told) = other.any(LATE).expect("one never ends");
        // The bound on the processor time is as long as the time of a run, so either can be first.
        let why = match text(&told) {
            Err(why) => why,
            Ok(told) => told["cut"].as_str().unwrap().into(),
        };
        let known = [
            "its time is over",
            "no place for 10 seconds",
            "processor time",
        ];
        assert!(known.iter().any(|one| why.contains(one)), "{why}");
    }
    until("a program is left", LATE, || running().is_none());
    let told = other.jq(&json!({ "filter": ".+1", "input": "1" }));
    assert_eq!(told.unwrap()["stdout"], json!(["2"]));
}

/// The third group too: what a filter takes has an end, whatever it takes.
#[test]
fn a_filter_that_grows_without_end_is_ended() {
    let Some(jq) = real_jqs("a_filter_that_grows").into_iter().next() else {
        return;
    };
    let desk = Desk::new("grows");
    std::os::unix::fs::symlink(jq, desk.dir.join("bin/jq")).unwrap();
    let mut mcp = Mcp::new(&desk);
    let mark = format!("weapon-grows-{}", std::process::id());
    for filter in [
        "[range(1000000000)] | length",
        "def f: . + [., .]; [0] | until(false; f) | length",
        "last(repeat(1))",
        SPINS,
    ] {
        let filter = format!("\"{mark}\" | {filter}");
        let (began, mut most) = (Instant::now(), 0);
        mcp.call(7, "weapon_jq", &json!({ "filter": filter, "input": "{}" }));
        let told = loop {
            most = most.max(memory(&mark));
            if let Some(told) = mcp.any(Duration::from_millis(20)) {
                break told.1;
            }
            assert!(began.elapsed() < LATE);
        };
        let took = began.elapsed();
        eprintln!("{filter}: {took:?}, {most} MiB at most, {told}");
        let ended = match text(&told) {
            Err(why) => why.contains("too much memory") || why.contains("its time is over"),
            Ok(told) => told["cut"].is_string() || told["code"] != 0,
        };
        assert!(ended, "{filter}: {told}");
        // What grows ends by the bound on memory: by that of the guard, or where Linux gives it no more.
        let late = told.to_string().contains("its time is over");
        let grows = filter.contains("length");
        assert!(!(late && grows), "{filter}: {told}");
        assert!(grows || took > Duration::from_secs(8), "{filter}: {took:?}");
        assert!(took < Duration::from_secs(30), "{filter}: {took:?}");
        assert!(programs(&mark).is_empty());
    }
}

/// How many MiB the programs with this word have.
fn memory(mark: &str) -> u64 {
    let out = Command::new("/bin/ps")
        .args(["-axww", "-o", "rss=,command="])
        .output();
    let text = String::from_utf8_lossy(&out.unwrap().stdout).into_owned();
    let ours = text
        .lines()
        .filter(|l| l.contains(mark) && !l.contains("weapon.toml"));
    let each = ours.filter_map(|l| l.split_whitespace().next()?.parse::<u64>().ok());
    each.sum::<u64>() >> 10
}

/// The fourth group: what is refused starts nothing, and the next one is answered.
#[test]
fn a_message_too_large_and_a_log_that_cannot_be_written_start_nothing() {
    let desk = Desk::with("unheard", ": > $D/started; /bin/cat");
    let mut mcp = Mcp::new(&desk);
    let large = "1".repeat(2 << 20);
    mcp.call(1, "weapon_jq", &json!({ "filter": ".", "input": large }));
    mcp.send(r#"{"id":2,"method":"ping"}"#);
    let (_, told) = mcp.answer(Value::Null);
    assert_eq!(told["error"]["code"], -32600, "{told}");
    assert!(mcp.answer(2).1["result"].is_object());
    // What is no message and what cancels nothing are no end either.
    mcp.send("{");
    assert_eq!(mcp.answer(Value::Null).1["error"]["code"], -32700);
    mcp.send(r#"{"method":"notifications/cancelled","params":{"requestId":9}}"#);

    // The log is a folder now, so no line of it can be written.
    let (log, kept) = (desk.dir.join("audit.jsonl"), desk.dir.join("kept"));
    let _ = std::fs::rename(&log, &kept);
    std::fs::create_dir(&log).unwrap();
    let args = json!({ "filter": ".", "input": "[]" });
    let why = mcp.jq(&args).unwrap_err();
    assert!(why.contains("was not run") || why.contains("log"), "{why}");
    assert!(!why.contains(&desk.dir.display().to_string()), "{why}");
    mcp.send(r#"{"id":3,"method":"ping"}"#);
    assert!(mcp.answer(3).1["result"].is_object());
    assert!(!desk.started());

    std::fs::remove_dir(&log).unwrap();
    assert_eq!(mcp.jq(&args).unwrap()["stdout"], json!(["[]"]));
    assert!(desk.started());
}

/// Send a file to weapon as its server does, with the number of bytes to come. What is sent on stays open
/// until the end.
fn handed(mut command: Command, bytes: u64, input: &str) -> (Vec<Value>, String) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let (from, mut to) = std::io::pipe().unwrap();
    let input = input.to_string();
    weapon_flow::hand(
        &ours,
        &weapon_flow::Input {
            file: OwnedFd::from(from).into(),
            bytes: Some(bytes),
        },
    )
    .unwrap();
    command.stdin(OwnedFd::from(theirs));
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = command.spawn().unwrap();
    // The one who writes ends here, with all it has written or before.
    let writer = std::thread::spawn(move || drop(to.write_all(input.as_bytes())));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    drop(ours);
    let events = String::from_utf8(out.stdout).unwrap();
    let events = events.lines().map(|l| serde_json::from_str(l).unwrap());
    (events.collect(), String::from_utf8(out.stderr).unwrap())
}

/// The fifth group: jq takes an input that broke off for a whole one, and weapon does not.
#[test]
fn an_input_that_broke_off_is_no_answer_and_one_that_is_not_read_to_its_end_is() {
    let Some(jq) = real_jqs("an_input_that_broke_off").into_iter().next() else {
        return;
    };
    let desk = Desk::new("broken");
    std::os::unix::fs::symlink(jq, desk.dir.join("bin/jq")).unwrap();
    let count = ["filter=length", "slurp=true"];
    // Whoever has the place on this machine has it for a moment.
    let run = |bytes: u64| loop {
        let (events, why) = handed(desk.by_hand(false, &count), bytes, "1 2 3 ");
        if !why.contains("another run over MCP") {
            return events;
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    let whole = run(6);
    assert!(whole.iter().any(|e| e["text"] == "3"), "{whole:?}");
    assert_eq!(whole.last().unwrap()["event"], "exited");
    // The command line is made of the values, so it is not told.
    assert_eq!(whole[0]["plan"]["argv"], json!([]));
    let broken = run(8);
    let end = broken.last().unwrap();
    assert_eq!(end["event"], "failed", "{broken:?}");
    let why = "stopped, its input cannot be read: 2 of its 8 bytes did not come";
    assert_eq!(end["why"], why);

    // More than a pipe holds, and jq closes it after the first value.
    let input = "1 ".repeat(100_000);
    let args = json!({ "filter": "first(inputs)", "input": input, "null-input": true });
    let told = Mcp::new(&desk).jq(&args).unwrap();
    assert_eq!(
        (&told["stdout"], &told["cut"]),
        (&json!(["1"]), &Value::Null)
    );
}

/// The sixth group: as much as fits goes through, both ways, and what does not fit is said.
#[test]
fn a_full_input_and_a_full_answer_stand_nobody_still() {
    let desk = Desk::with("full", "/bin/sleep 1; /usr/bin/wc -c");
    let mut mcp = Mcp::new(&desk);
    let most = 256 << 10;
    let args = |bytes: usize| json!({ "filter": ".", "input": "1".repeat(bytes) });
    let told = mcp.jq(&args(most)).unwrap();
    let count = told["stdout"][0].as_str().unwrap().trim();
    assert_eq!(count, most.to_string());
    let why = mcp.jq(&args(most + 1)).unwrap_err();
    assert!(why.contains("more than 256 KiB"), "{why}");
    drop(mcp);

    for (way, script) in [
        ("lines without a byte", "/usr/bin/yes ''"),
        (
            "the worst of letters",
            "/usr/bin/yes \"$(printf '\\033\\\\\"')\"",
        ),
        ("long lines", "/usr/bin/yes \"$(printf '%09999d' 7)\""),
        ("on the other way", "/usr/bin/yes '' >&2"),
        ("one without an end", "/usr/bin/tr '\\000' 7 < /dev/zero"),
    ] {
        desk.script("jq", &format!("exec {script}"));
        let (told, bytes) = Mcp::new(&desk).sized(&args(1));
        let told = told.unwrap();
        let cut = told["cut"].as_str().unwrap();
        assert!(cut.contains("no room for more"), "{way}: {cut}");
        assert!(bytes <= 256 << 10, "{way}: {bytes}");
        let none = way == "one without an end";
        assert!(none || bytes > 200 << 10, "{way}: {bytes}");
    }
}

/// The command line of the program, which a wider reach would change: a new switch needs a key of its own.
#[test]
fn jq_gets_these_words_and_no_others() {
    let script = "/usr/bin/env > $D/env; printf '%s\\n' \"$@\" > $D/words; ulimit -c > $D/core; ulimit -t > $D/time; /bin/cat > /dev/null";
    let desk = Desk::with("words", script);
    let mut mcp = Mcp::new(&desk);
    let mut args = json!({ "filter": ".a = $x", "input": "[]" });
    mcp.jq(&args).unwrap();
    assert_eq!(desk.read("words"), "-c\n--unbuffered\n-L\n.\n--\n.a = $x\n");
    for name in [
        "raw-output",
        "raw-input",
        "slurp",
        "null-input",
        "sort-keys",
        "exit-status",
    ] {
        args[name] = json!(true);
    }
    mcp.jq(&args).unwrap();
    let words = "-c\n--unbuffered\n-L\n.\n-r\n-R\n-s\n-n\n-S\n-e\n--\n.a = $x\n";
    assert_eq!(desk.read("words"), words);
    assert_eq!(
        (desk.read("core").trim(), desk.read("time").trim()),
        ("0", "10")
    );
    assert!(!desk.read("env").contains(SECRET));
    for line in desk.read("env").lines() {
        let name = line.split('=').next().unwrap();
        let own = ["PWD", "SHLVL", "_", "__CF_USER_TEXT_ENCODING"];
        assert!(own.contains(&name), "{line}");
    }
}

/// An upgrade opens nothing, and nobody who copies an example does.
#[test]
fn no_configuration_of_the_repository_opens_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut git = Command::new("git");
    let git = git.args(["ls-files", "*.toml"]).current_dir(&root);
    let out = git.output().unwrap();
    let files = String::from_utf8(out.stdout).unwrap();
    assert!(files.contains("weapon.example.toml"));
    for file in files.lines() {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let read: toml::Value = toml::from_str(&text).unwrap();
        let key = read.get("mcp").and_then(|mcp| mcp.get("jq"));
        assert!(key.is_none(), "{file} opens jq over MCP");
    }
    assert!(!Config::default().mcp.jq);
}
