//! A stand-in for an MCP server that is started by a command. It answers like one, and each of its tools
//! breaks one rule on purpose. The real ones are asked by `crates/weapon/tests/by_command.rs` and
//! `crates/weapon/tests/majordomus.rs`.

use std::io::{BufRead, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

use rustix::process::{getpgrp, kill_process, setsid, Signal};
use serde_json::{json, Value};

fn say(line: &Value) {
    raw(format!("{line}\n").as_bytes());
}

/// Whoever is not read any more has nothing left to do.
fn raw(bytes: &[u8]) {
    let mut out = std::io::stdout().lock();
    if out.write_all(bytes).and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

fn answer(id: &Value, told: Value) {
    say(&json!({ "jsonrpc": "2.0", "id": id, "result": { "structuredContent": told } }));
}

fn tools() -> Value {
    let reads = [
        "echo",
        "about",
        "later",
        "now",
        "die",
        "endless",
        "lines",
        "bytes",
        "garbage",
        "asks",
        "mute",
        "slow",
        "cancelled",
        "shout",
        "leave",
        "hang",
        "unwatched",
        "deaf",
    ];
    let mut all: Vec<Value> = reads
        .iter()
        .map(|name| json!({ "name": name, "annotations": { "readOnlyHint": true } }))
        .collect();
    all.push(json!({ "name": "change", "annotations": { "openWorldHint": false } }));
    all.push(json!({ "name": "silent" }));
    json!({ "tools": all })
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    match &*mode {
        "quits" => std::process::exit(7),
        // It left the group of the server and holds its output open, until its input ends.
        "lingers" => {
            let _ = std::io::stdin().read_to_end(&mut Vec::new());
            return;
        }
        // It leaves the group it was started in.
        "away" => {
            setsid().unwrap();
        }
        // What became of the server when it closed its input.
        "deaf" => {
            let id = std::env::args().nth(2).unwrap().parse().unwrap();
            answer(&id, json!("closed"));
            loop {
                std::thread::park();
            }
        }
        _ => {}
    }
    let mut lines = std::io::stdin().lock().lines();
    let mut next = move || -> Value {
        match lines.next() {
            Some(Ok(line)) => serde_json::from_str(&line).expect("weapon sends JSON"),
            // Nothing but a signal ends this one.
            _ if std::env::args().nth(1).as_deref() == Some("away") => loop {
                std::thread::park();
            },
            _ => std::process::exit(0),
        }
    };
    let (mut met, mut pinged, mut held, mut cancelled) = (0, 0, None, Vec::new());
    loop {
        let asked = next();
        let id = &asked["id"];
        match asked["method"].as_str().unwrap_or_default() {
            "initialize" if mode == "broken" => {
                say(&json!({ "id": id, "error": { "code": 1, "message": "no" } }));
            }
            "initialize" => {
                met += 1;
                // It greets when the test says so.
                while mode == "waits" && !std::path::Path::new("greet").exists() {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                say(&json!({ "id": id, "result": { "protocolVersion": "2024-11-05" } }));
            }
            "tools/list" => say(&json!({ "id": id, "result": tools() })),
            "ping" => {
                pinged += 1;
                say(&json!({ "id": id, "result": {} }));
            }
            "notifications/cancelled" => cancelled.push(asked["params"]["requestId"].clone()),
            "tools/call" => match asked["params"]["name"].as_str().unwrap_or_default() {
                "about" => {
                    let vars: Vec<String> = std::env::vars().map(|(name, _)| name).collect();
                    answer(
                        id,
                        json!({ "vars": vars, "folder": std::env::current_dir().unwrap(),
                            "args": std::env::args().skip(1).collect::<Vec<_>>(),
                            "path": std::env::var("PATH").ok(), "pinged": pinged,
                            "pid": std::process::id(), "met": met }),
                    );
                }
                // The first question is answered after the second.
                "later" => held = Some(id.clone()),
                "now" => {
                    answer(id, json!("now"));
                    held.take().iter().for_each(|id| answer(id, json!("later")));
                }
                "die" => std::process::exit(3),
                "endless" => loop {
                    raw(&[b'x'; 65536]);
                },
                "lines" => loop {
                    say(&json!({ "method": "notifications/message" }));
                },
                "bytes" => loop {
                    say(&json!({ "method": "x".repeat(1 << 20) }));
                },
                "garbage" => {
                    raw(b"Compiling 3 files\n\n[1]\n\xff\n");
                    answer(&json!(999), json!("nobody asked"));
                    answer(&json!(id.to_string()), json!("the number as a text"));
                    answer(id, json!("whole"));
                    answer(id, json!("once more"));
                }
                "asks" => {
                    let long = "i".repeat(300);
                    for (id, method) in [
                        (json!("s"), "sampling/createMessage"),
                        (json!("r"), "roots/list"),
                        (json!(7), "elicitation/create"),
                        (json!(8), "elicitation/create"),
                        (json!(long), "roots/list"),
                        (json!([1]), "roots/list"),
                        (json!("w"), "weapon/exec"),
                        (json!("p"), "ping"),
                    ] {
                        say(&json!({ "id": id, "method": method, "params": {} }));
                    }
                    let told: Vec<Value> = (0..6).map(|_| next()).collect();
                    answer(id, json!(told));
                }
                "mute" => {}
                "hang" => loop {
                    std::thread::park();
                },
                "unwatched" => {
                    kill_process(getpgrp(), Signal::KILL).unwrap();
                    loop {
                        std::thread::park();
                    }
                }
                "deaf" => {
                    let mut own = Command::new(std::env::current_exe().unwrap());
                    let own = own.args(["deaf", &id.to_string()]);
                    panic!("{}", own.stdin(Stdio::null()).exec());
                }
                "slow" => say(&json!({ "method": "notifications/progress" })),
                "cancelled" => answer(id, json!(cancelled)),
                "shout" => {
                    let _ = std::io::stderr().write_all(&[b'e'; 1 << 20]);
                    answer(id, json!("heard"));
                }
                "leave" => {
                    let own = std::env::current_exe().unwrap();
                    let mut child = Command::new(own);
                    child.arg("lingers").process_group(0);
                    child.stderr(Stdio::null()).spawn().unwrap();
                    std::process::exit(4);
                }
                _ => answer(id, asked["params"]["arguments"].clone()),
            },
            _ => {}
        }
    }
}
