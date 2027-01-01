//! A joined server that weapon starts by a command, asked through the same [`Hub`] as any other. The
//! server is a stand-in (`tests/server/server.rs`) whose tools break one rule each.
#![cfg(unix)]

use std::path::PathBuf;
use std::process::Command;
use std::sync::{Barrier, OnceLock};
use std::time::{Duration, Instant};

use rustix::process::{test_kill_process, Pid};
use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::config::NewTools;
use weapon_core::program::{MOST_LINES, STARTS, WINDOW_MINUTES};
use weapon_core::remote::{Caller, Hub};
use weapon_core::{Config, Registry, RemoteMcp};

const SERVER: &str = env!("CARGO_BIN_EXE_weapon-test-server");

/// A configuration with one server, and a folder for its log.
struct Desk {
    cfg: Config,
    dir: PathBuf,
}

impl Drop for Desk {
    fn drop(&mut self) {
        // The end of a program is written to the log, and would make the folder again.
        self.cfg = Config::default();
        until("every program ends", || {
            self.log("remote.end").len() == self.log("remote.start").len()
        });
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The variables of this process, set once and before any test reads them: `PATH` as it was, and a folder
/// that lies in an examined tree. The server runs once too, because the first run of a new program takes
/// long on a busy machine.
fn surroundings() -> &'static (String, PathBuf) {
    static ALL: OnceLock<(String, PathBuf)> = OnceLock::new();
    ALL.get_or_init(|| {
        // It stays, because every test here reads `PATH`.
        let tree = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("by-command-tree");
        std::fs::create_dir_all(tree.join("bin")).unwrap();
        let path = std::env::var("PATH").unwrap();
        let path = format!("{path}:{}", tree.join("bin").display());
        for (name, value) in [
            ("WEAPON_TEST_GIVEN", "v1"),
            ("WEAPON_TEST_OWN_KEY", "v2"),
            ("WEAPON_LOCAL_TOKEN", "s3cret"),
            ("PATH", &format!("here::{path}")),
        ] {
            std::env::set_var(name, value);
        }
        Command::new(SERVER).arg("quits").status().unwrap();
        (path, tree)
    })
}

impl Desk {
    fn new(name: &str, command: &[&str]) -> Self {
        surroundings();
        let dir = std::env::temp_dir().join(format!("weapon-by-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let entry = RemoteMcp {
            name: "own".into(),
            command: command.iter().map(|w| w.to_string()).collect(),
            // Only a test about this time sets one that runs out. No busy machine reaches this one.
            timeout_seconds: 300,
            folder: dir.clone(),
            new_tools: NewTools::Run,
            ..RemoteMcp::default()
        };
        let cfg = Config {
            root: dir.join("none"),
            federation: vec![entry],
            ..Config::default()
        };
        Self { cfg, dir }
    }

    fn entry(&mut self) -> &mut RemoteMcp {
        &mut self.cfg.federation[0]
    }

    fn hub(&self) -> Hub {
        Hub::new(&self.cfg, Audit::new(self.dir.join("log")), "test")
    }

    /// A hub whose caller waits this long and no longer. The process is the same.
    fn hurried(&self, seconds: u64) -> Hub {
        let mut cfg = self.cfg.clone();
        cfg.federation[0].hurry = Some(seconds);
        Hub::new(&cfg, Audit::new(self.dir.join("log")), "test")
    }

    fn log(&self, action: &str) -> Vec<Value> {
        let log = std::fs::read_to_string(self.dir.join("log")).unwrap_or_default();
        let lines = log
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap());
        lines.filter(|l| l["action"] == action).collect()
    }
}

fn call(hub: &mut Hub, tool: &str) -> Result<Value, String> {
    hub.call("own", tool, &json!({}))
}

fn alive(pid: &Value) -> bool {
    let pid = pid.as_i64().and_then(|pid| Pid::from_raw(pid as i32));
    test_kill_process(pid.unwrap()).is_ok()
}

/// Wait for something that is sure to come, and say so when it does not.
fn until(what: &str, came: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(300);
    while !came() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Looking at a configuration runs nothing; the first question does, and it is in the log before.
#[test]
fn a_program_starts_at_the_first_question_and_not_before() {
    let mut desk = Desk::new("first", &[SERVER, "--key=s3cret"]);
    let found = Registry::discover(&desk.cfg);
    assert!(found.get("mcp-own").unwrap().invocation.is_none());
    assert_eq!(format!("{:?}", desk.cfg.programs), "{}");
    let mut hub = desk.hub();
    assert!(desk.log("remote.start").is_empty());
    // With orchestrate mode off nobody is asked, so nothing is started.
    desk.cfg.modes.orchestrate = false;
    let why = desk.hub().tools("own").unwrap_err();
    assert_eq!(why, "orchestrate mode is disabled");
    assert!(desk.log("remote.start").is_empty());
    assert_eq!(hub.tools("own").unwrap().len(), 20);
    assert_eq!(format!("{:?}", desk.cfg.programs), "{\"own\"}");
    let started = desk.log("remote.start");
    let detail = json!({ "remote": "own", "program": SERVER, "arguments": 1, "folder": desk.dir,
        "variables": [] });
    assert_eq!((started.len(), &started[0]["detail"]), (1, &detail));
    assert_eq!(started[0]["caller"], "test");
}

/// The rules for tools are those of every server, and they hold before the question is sent.
#[test]
fn its_tools_are_judged_like_those_of_any_server() {
    let mut desk = Desk::new("judged", &[SERVER]);
    let mut hub = desk.hub();
    assert!(call(&mut hub, "change")
        .unwrap_err()
        .contains("not in `allow`"));
    assert!(call(&mut hub, "silent")
        .unwrap_err()
        .contains("may reach the network"));
    desk.entry().contract = "0".repeat(64);
    let why = desk.hub().tools("own").unwrap_err();
    assert!(why.contains("another contract"), "{why}");
    desk.entry().contract.clear();
    desk.entry().allow = vec!["change".into(), "silent".into()];
    let mut hub = desk.hub();
    let args = json!({ "a": 1 });
    assert_eq!(hub.call("own", "change", &args), Ok(args));
    assert!(call(&mut hub, "silent")
        .unwrap_err()
        .contains("may reach the network"));
    assert!(desk
        .log("remote.call")
        .iter()
        .all(|l| l["detail"]["tool"] == "change"));
    // What cannot be written to the log does not start.
    let blind = Desk::new("blind", &[SERVER]);
    let mut hub = Hub::new(&blind.cfg, Audit::new(&blind.dir), "test");
    let why = hub.check("own", "echo").unwrap_err();
    assert!(
        why.contains("nothing was sent, the audit log cannot be written"),
        "{why}"
    );
}

/// It gets the arguments as they stand, its folder, and the variables it names.
#[test]
fn a_program_gets_what_its_entry_names_and_nothing_else() {
    let odd = "$HOME; `id` *";
    let mut desk = Desk::new("gets", &[SERVER, odd]);
    let folder = desk.dir.canonicalize().unwrap();
    desk.cfg.root = surroundings().1.clone();
    desk.entry().folder = folder.clone();
    desk.entry().pass_env = vec!["PATH".into(), "WEAPON_TEST_GIVEN".into()];
    desk.entry().secret_env = vec!["WEAPON_TEST_OWN_KEY".into()];
    let about = call(&mut desk.hub(), "about").unwrap();
    // macOS gives every program one variable of its own, and one that is measured for coverage sets another.
    let vars = about["vars"].as_array().unwrap().iter();
    let mut vars: Vec<_> = vars
        .filter(|v| !v.as_str().unwrap().starts_with("__"))
        .collect();
    vars.sort_by_key(|v| v.to_string());
    assert_eq!(vars, ["PATH", "WEAPON_TEST_GIVEN", "WEAPON_TEST_OWN_KEY"]);
    // Neither the folder it starts in nor one of the examined tree is a place to look for programs.
    let (path, tree) = surroundings();
    let own = format!(":{}", tree.join("bin").display());
    assert_eq!(about["path"], path.strip_suffix(&own).unwrap());
    let elsewhere = Desk::new("elsewhere", &[SERVER]);
    let mut entry = elsewhere.cfg.federation[0].clone();
    entry.pass_env = vec!["PATH".into()];
    let cfg = Config {
        federation: vec![entry],
        ..elsewhere.cfg.clone()
    };
    let mut other = Hub::new(&cfg, Audit::new(elsewhere.dir.join("log")), "test");
    assert_eq!(call(&mut other, "about").unwrap()["path"], *path);
    // A program that weapon starts for something else does not get its secret.
    let registry = Registry::discover(&desk.cfg);
    assert!(desk.cfg.secrets().contains(&"WEAPON_TEST_OWN_KEY".into()) && !registry.is_empty());
    assert_eq!(
        (&about["folder"], &about["args"]),
        (&json!(folder), &json!([odd]))
    );
    let log = std::fs::read_to_string(desk.dir.join("log")).unwrap();
    assert!(!log.contains("v1") && !log.contains("v2") && !log.contains("$HOME"));
    // A token of weapon is refused also in a configuration that no file holds.
    desk.entry().pass_env = vec!["WEAPON_LOCAL_TOKEN".into()];
    let why = desk.hub().tools("own").unwrap_err();
    assert!(
        why.contains("no program gets it") && !why.contains("s3cret"),
        "{why}"
    );
}

#[test]
fn what_cannot_be_started_says_why() {
    let script = |desk: &Desk, text: &str, mode: u32| {
        use std::os::unix::fs::PermissionsExt;
        let file = desk.dir.join("program");
        std::fs::write(&file, text).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        vec![file.display().to_string()]
    };
    let mut desk = Desk::new("cannot", &["weapon-has-no-such-program"]);
    // The caller hears that it cannot be started, and the log says why. No path goes to the caller.
    let why = |desk: &Desk| {
        let told = desk.hub().tools("own").unwrap_err();
        let general = "own: the program of `own` cannot be started; the log of weapon says why";
        assert_eq!(told, general);
        let last = desk.log("refused").pop().unwrap()["detail"].clone();
        assert_eq!(last["asked"], "remote.start");
        assert_eq!(last["request"], json!({ "remote": "own" }));
        last["why"].as_str().unwrap().to_string()
    };
    // A program planted in the examined tree is not taken for one of the same name in PATH.
    let tree = &surroundings().1;
    let planted = tree.join("bin/weapon-test-planted");
    let _ = std::fs::remove_file(&planted);
    std::fs::rename(script(&desk, "#!/bin/sh\n", 0o755).remove(0), &planted).unwrap();
    desk.cfg.root = tree.clone();
    desk.entry().command = vec!["weapon-test-planted".into()];
    let told = why(&desk);
    assert!(
        told.contains("in the folder that weapon examines") && told.contains("whole path"),
        "{told}"
    );
    // So is a link in it that leads out.
    std::fs::remove_file(&planted).unwrap();
    std::os::unix::fs::symlink("/bin/sh", &planted).unwrap();
    assert!(why(&desk).contains("in the folder that weapon examines"));
    std::fs::remove_file(&planted).unwrap();
    desk.entry().command = vec!["weapon-has-no-such-program".into()];
    assert!(why(&desk).contains("in no absolute folder of PATH"));
    desk.entry().command = vec!["./here".into()];
    assert!(why(&desk).contains("in no absolute folder of PATH"));
    desk.entry().command = script(&desk, "", 0o644);
    assert!(why(&desk).contains("no program that can be started"));
    desk.entry().command = script(&desk, "", 0o4755);
    assert!(why(&desk).contains("runs as another user"));
    desk.entry().command = vec!["/bin/sh".into()];
    desk.entry().folder = desk.dir.join("gone");
    assert!(why(&desk).contains("`folder`"));
    // Left out, the folder is where weapon runs. In the examined tree that has to be written.
    desk.entry().folder = PathBuf::new();
    desk.cfg.root = std::env::current_dir().unwrap();
    let told = why(&desk);
    assert!(
        told.contains("it would start in .") && told.contains("write `folder`"),
        "{told}"
    );
    desk.cfg.root = desk.dir.join("none");
    desk.entry().pass_env = vec!["WEAPON_TEST_NOT_SET".into()];
    assert!(why(&desk).contains("WEAPON_TEST_NOT_SET, which is not set"));
    assert!(
        desk.log("remote.start").is_empty(),
        "nothing was started so far"
    );
    desk.entry().pass_env.clear();
    desk.entry().command = script(&desk, "#!/nowhere/sh\n", 0o755);
    // That was tried, so it is no refusal but a start with its end.
    let told = desk.hub().tools("own").unwrap_err();
    assert!(told.contains("the log of weapon says why"), "{told}");
    assert_eq!(desk.log("remote.start").len(), 1);
    let end = desk.log("remote.end")[0]["detail"].clone();
    assert!(end["why"].as_str().unwrap().contains("cannot be started"));
    assert_eq!(end["group_gone"], true);
    // A bare name is found in PATH.
    desk.entry().command = ["sh", "-c", "exit 5"].map(String::from).into();
    let told = desk.hub().tools("own").unwrap_err();
    assert!(
        told.contains("initialize: it ended with exit code 5"),
        "{told}"
    );
}

/// A module may be a link to a folder elsewhere. Discovery goes there, so that is an examined tree too:
/// neither the program nor what it looks up comes from it.
#[test]
fn a_linked_module_chooses_no_program() {
    let elsewhere = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("by-command-tree");
    let mut desk = Desk::new("module", &["weapon-test-in-module"]);
    std::fs::create_dir_all(desk.dir.join("root/external")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, desk.dir.join("root/external/client")).unwrap();
    desk.cfg.root = desk.dir.join("root");
    let planted = elsewhere.join("bin/weapon-test-in-module");
    let _ = std::fs::remove_file(&planted);
    std::os::unix::fs::symlink("/bin/sh", &planted).unwrap();
    desk.hub().tools("own").unwrap_err();
    std::fs::remove_file(&planted).unwrap();
    let refused = desk.log("refused")[0]["detail"]["why"].to_string();
    assert!(
        refused.contains("in the folder that weapon examines"),
        "{refused}"
    );
    desk.entry().command = vec![SERVER.into()];
    desk.entry().pass_env = vec!["PATH".into()];
    let path = call(&mut desk.hub(), "about").unwrap()["path"].to_string();
    assert!(
        !path.contains("by-command-tree") && path.contains("/bin"),
        "{path}"
    );
}

/// Whoever asks for a server that the configuration does not have leaves a line, as for a tool it has not.
#[test]
fn a_question_to_an_unknown_server_is_in_the_log() {
    let desk = Desk::new("unknown", &[SERVER]);
    let mut hub = desk.hub();
    hub.tools("other").unwrap_err();
    hub.call("other", "echo", &json!({})).unwrap_err();
    let refused = desk.log("refused");
    assert_eq!(refused.len(), 2);
    for line in refused {
        let line = &line["detail"];
        assert_eq!(line["request"]["remote"], "other");
        assert!(
            line["why"].to_string().contains("no federated server"),
            "{line}"
        );
    }
}

/// Eight callers at once: one process, met once, and each has the answer to its own question.
#[test]
fn callers_share_one_process_and_each_gets_its_own_answer() {
    let desk = Desk::new("shared", &[SERVER]);
    let ready = Barrier::new(8);
    let pids: Vec<Value> = std::thread::scope(|all| {
        let one = |own: u64| {
            let (desk, ready) = (&desk, &ready);
            move || {
                let mut hub = desk.hub();
                ready.wait();
                for n in 0..50 {
                    let args = json!({ "own": own, "n": n });
                    assert_eq!(hub.call("own", "echo", &args), Ok(args));
                }
                let about = call(&mut hub, "about").unwrap();
                assert_eq!(about["met"], 1);
                about["pid"].clone()
            }
        };
        let all: Vec<_> = (0..8).map(|own| all.spawn(one(own))).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert!(pids.iter().all(|pid| pid == &pids[0]), "{pids:?}");
    assert_eq!(desk.log("remote.start").len(), 1);
}

/// The answer to the first question comes after that to the second.
#[test]
fn answers_in_another_order_go_to_who_asked() {
    let desk = Desk::new("order", &[SERVER]);
    std::thread::scope(|all| {
        let first = all.spawn(|| call(&mut desk.hub(), "later"));
        until("the first question is sent", || {
            desk.log("remote.call").len() == 1
        });
        let mut hub = desk.hub();
        // The line is in the log a moment before the question is sent, so the second may be the first.
        while !first.is_finished() {
            assert_eq!(call(&mut hub, "now").unwrap(), "now");
        }
        assert_eq!(first.join().unwrap().unwrap(), "later");
    });
}

/// Lines that are no JSON, answers nobody asked for and one that comes twice reach nobody.
#[test]
fn what_answers_nobody_is_dropped() {
    let desk = Desk::new("garbage", &[SERVER]);
    let mut hub = desk.hub();
    for _ in 0..3 {
        assert_eq!(call(&mut hub, "garbage").unwrap(), "whole");
        assert_eq!(call(&mut hub, "shout").unwrap(), "heard");
    }
    assert_eq!(desk.log("remote.start").len(), 1);
}

/// Each of these ends the program, says why, and the next question has a new one.
#[test]
fn output_without_an_end_ends_the_program() {
    let many = format!("more than {MOST_LINES} lines or 16 MiB");
    for (tool, wanted) in [
        ("endless", "a line longer than 16 MiB"),
        ("lines", &many),
        ("bytes", &many),
        ("die", "it ended with exit code 3"),
        ("leave", "it ended with exit code 4"),
        ("unwatched", "the process that watches over it was ended"),
    ] {
        let desk = Desk::new(&format!("bounds-{tool}"), &[SERVER]);
        let mut hub = desk.hub();
        let pid = call(&mut hub, "about").unwrap()["pid"].clone();
        let why = call(&mut hub, tool).unwrap_err();
        assert!(why.contains(wanted), "{tool}: {why}");
        // The next one starts only when this one is gone.
        assert_eq!(call(&mut hub, "echo"), Ok(json!({})), "{tool}");
        assert!(!alive(&pid), "{tool}");
        let ends = desk.log("remote.end");
        let end = &ends[0]["detail"];
        assert!(end["why"].as_str().unwrap().contains(wanted), "{end}");
        assert_eq!((ends.len(), &end["group_gone"]), (1, &json!(true)));
    }
}

/// After so many starts in a short time weapon says what to do, and starts nothing.
#[test]
fn a_program_that_keeps_ending_is_left_alone() {
    let desk = Desk::new("again", &[SERVER, "quits"]);
    for n in 0..STARTS {
        let why = desk.hub().tools("own").unwrap_err();
        assert!(why.contains("it ended with exit code 7"), "{n}: {why}");
    }
    let why = desk.hub().tools("own").unwrap_err();
    let wanted = format!("started {STARTS} times in {WINDOW_MINUTES} minutes");
    assert!(
        why.contains(&wanted) && why.contains("ask again later"),
        "{why}"
    );
    assert_eq!(desk.log("remote.start").len(), STARTS);
    // Nobody has to guess from the log why no sixth one follows.
    let refused = desk.log("refused");
    assert_eq!(
        (refused.len(), &refused[0]["detail"]["asked"]),
        (1, &json!("remote.start"))
    );
    assert!(refused[0]["detail"]["why"].to_string().contains(&wanted));
    // One that refuses the greeting is not kept.
    let desk = Desk::new("broken", &[SERVER, "broken"]);
    let why = desk.hub().tools("own").unwrap_err();
    assert!(
        why.contains("initialize:") && why.contains("\"no\""),
        "{why}"
    );
    until("it is ended", || desk.log("remote.end").len() == 1);
}

/// A question without an answer ends in its time, and it alone: the program is told that nobody waits,
/// and is asked whether it lives. While it answers, it stays for everybody else.
#[test]
fn a_question_that_runs_out_of_time_ends_nothing_else() {
    let mut desk = Desk::new("time", &[SERVER]);
    desk.entry().timeout_seconds = 30;
    let mut other = desk.hub();
    let pid = call(&mut other, "about").unwrap()["pid"].clone();
    for (tool, pings) in [("slow", 1), ("mute", 2)] {
        let why = call(&mut desk.hub(), tool).unwrap_err();
        assert!(why.contains("tools/call: no answer in the time"), "{why}");
        until("it answers a ping", || {
            let about = call(&mut desk.hub(), "about").unwrap();
            assert_eq!(about["pid"], pid);
            about["pinged"] == pings
        });
    }
    let told = call(&mut other, "cancelled").unwrap();
    assert_eq!(told.as_array().unwrap().len(), 2);
    assert_eq!(desk.log("remote.start").len(), 1);
}

/// One that says nothing, not to a ping either, is dead. The next question has a new one.
#[test]
fn a_program_that_hangs_is_ended() {
    let mut desk = Desk::new("hangs", &[SERVER]);
    desk.entry().timeout_seconds = 30;
    let pid = call(&mut desk.hub(), "about").unwrap()["pid"].clone();
    let why = call(&mut desk.hub(), "hang").unwrap_err();
    assert!(why.contains("tools/call: no answer in the time"), "{why}");
    until("it is ended", || desk.log("remote.end").len() == 1);
    let end = desk.log("remote.end")[0]["detail"]["why"].to_string();
    assert!(end.contains("nothing to a ping"), "{end}");
    assert_ne!(call(&mut desk.hub(), "about").unwrap()["pid"], pid);
}

/// A caller in a hurry, such as a page that follows a job, ends its own wait and nothing of the others.
#[test]
fn a_caller_in_a_hurry_ends_only_its_own_wait() {
    let mut desk = Desk::new("hurry", &[SERVER, "waits"]);
    let folder = desk.dir.clone();
    desk.entry().folder = folder;
    let why = desk.hurried(1).tools("own").unwrap_err();
    assert!(
        why.contains("still starting") && why.contains("ask again"),
        "{why}"
    );
    std::fs::write(desk.dir.join("greet"), "").unwrap();
    // The start went on without its first caller.
    let pid = call(&mut desk.hub(), "about").unwrap()["pid"].clone();
    let why = call(&mut desk.hurried(20), "mute").unwrap_err();
    assert!(why.contains("no answer in the time"), "{why}");
    assert_eq!(call(&mut desk.hub(), "about").unwrap()["pid"], pid);
    assert_eq!(
        (desk.log("remote.start").len(), desk.log("remote.end").len()),
        (1, 0)
    );
}

/// weapon ends while a program still starts: that one ends too, with both its lines in the log.
#[test]
fn a_program_that_still_starts_ends_with_weapon() {
    let desk = Desk::new("early-end", &[SERVER, "waits"]);
    let why = desk.hurried(1).tools("own").unwrap_err();
    assert!(why.contains("still starting"), "{why}");
    desk.cfg.programs.end();
    let lines = |action: &str| desk.log(action).len();
    assert_eq!((lines("remote.start"), lines("remote.end")), (1, 1));
}

/// It greets, tells one tool and then talks without reading. Talking does not keep it.
#[test]
fn one_that_talks_and_reads_nothing_is_ended() {
    let text = r#"read -r a; echo '{"id":1,"result":{}}'
read -r b; read -r c; echo '{"id":2,"result":{"tools":[{"name":"t","annotations":{"readOnlyHint":true}}]}}'
while :; do echo '{"method":"n"}'; /bin/sleep 1; done"#;
    let mut desk = Desk::new("babble", &["/bin/sh", "-c", text]);
    desk.entry().timeout_seconds = 30;
    let mut hub = desk.hub();
    hub.tools("own").unwrap();
    // More than a pipe holds.
    let long = json!({ "a": "x".repeat(1 << 20) });
    let why = hub.call("own", "t", &long).unwrap_err();
    let own = "it read nothing in the time of a question";
    assert!(
        why.contains(own) || why.contains("no answer in the time"),
        "{why}"
    );
    until("it is ended", || desk.log("remote.end").len() == 1);
    let end = desk.log("remote.end")[0]["detail"]["why"].to_string();
    assert!(
        end.contains("it read nothing in the time of a question"),
        "{end}"
    );
}

/// It is ended also when it does not heed the first word, and a silent start is over in time.
#[test]
fn a_program_that_will_not_end_is_killed() {
    let mut desk = Desk::new("stubborn", &["/bin/sh", "-c"]);
    let text = "trap '' TERM; echo $$ > pid; while :; do /bin/sleep 1; done";
    let folder = desk.dir.clone();
    let entry = desk.entry();
    entry.command.push(text.into());
    entry.folder = folder;
    desk.entry().timeout_seconds = 30;
    let why = desk.hub().tools("own").unwrap_err();
    assert!(why.contains("initialize: no answer in the time"), "{why}");
    let pid = std::fs::read_to_string(desk.dir.join("pid")).unwrap();
    let pid: Value = serde_json::from_str(&pid).unwrap();
    until("the program is killed", || !alive(&pid));
}

/// What a server asks of weapon is refused with the code of MCP, and the log has each kind once.
#[test]
fn a_server_gets_nothing_of_what_it_asks() {
    let desk = Desk::new("asks", &[SERVER]);
    let mut hub = desk.hub();
    let told = call(&mut hub, "asks").unwrap();
    let told = told.as_array().unwrap();
    let ids: Vec<_> = told.iter().map(|t| t["id"].clone()).collect();
    assert_eq!(json!(ids), json!(["s", "r", 7, 8, "w", "p"]));
    for refused in &told[..5] {
        assert_eq!(refused["error"]["code"], -32601, "{refused}");
        assert!(refused.get("result").is_none());
    }
    assert_eq!(told[5]["result"], json!({}));
    let refused = desk.log("refused");
    let kinds: Vec<_> = refused
        .iter()
        .map(|l| &l["detail"]["request"]["method"])
        .collect();
    let wanted = [
        "sampling/createMessage",
        "roots/list",
        "elicitation/create",
        "another",
    ];
    assert_eq!(kinds, wanted);
    assert_eq!(refused[0]["caller"], "joined server");
}

/// The end of the last copy of the configuration is the end of the program.
#[test]
fn a_program_ends_with_its_configuration() {
    let mut desk = Desk::new("drop", &[SERVER]);
    let copy = desk.cfg.clone();
    let pid = call(&mut desk.hub(), "about").unwrap()["pid"].clone();
    desk.cfg = Config::default();
    assert!(alive(&pid), "a copy still holds it");
    drop(copy);
    until("the program ends", || !alive(&pid));
}

/// weapon ends a program also when that left the group, and its line is in the log when `end` returns.
#[test]
fn a_program_in_a_group_of_its_own_ends_with_weapon() {
    for way in ["end", "drop"] {
        let mut desk = Desk::new(&format!("away-{way}"), &[SERVER, "away"]);
        let pid = call(&mut desk.hub(), "about").unwrap()["pid"].clone();
        assert!(alive(&pid));
        match way {
            "end" => desk.cfg.programs.end(),
            _ => desk.cfg = Config::default(),
        }
        assert!(!alive(&pid), "{way}");
        assert_eq!(desk.log("remote.end").len(), 1, "{way}");
    }
}

/// A program that closed its input is ended at the next question, which does not wait for its time.
#[test]
fn one_that_closed_its_input_is_ended() {
    let desk = Desk::new("deaf", &[SERVER]);
    let mut hub = desk.hub();
    let pid = call(&mut hub, "about").unwrap()["pid"].clone();
    // The answer comes when the input is closed already.
    assert_eq!(call(&mut hub, "deaf").unwrap(), "closed");
    assert!(alive(&pid));
    let why = call(&mut hub, "echo").unwrap_err();
    assert!(why.contains("it closed its input"), "{why}");
}
