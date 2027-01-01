//! weapon against the real majordomus: its MCP-over-HTTP server (`majordomus serve`), started
//! here on a free port serving a throwaway copy of this checkout's own `.ai` layer, so nothing it
//! does touches a live server or this checkout's shared lease. Nothing leaves the machine.
//!
//! majordomus states what each tool does in its MCP annotations (`readOnlyHint`,
//! `destructiveHint`, `openWorldHint`), so weapon derives the effects with no operator `effects`
//! map: a read tool runs, and a tool that changes the repository is refused unless the operator
//! lists it in `allow`.
//!
//! One test starts it as a program instead, over its standard input and output (`majordomus mcp`).
//!
//! `scripts/neighbours.sh` names the binary in `WEAPON_MAJORDOMUS` and runs this; a missing binary
//! is an error, never a skip. The test is marked ignored so a plain `cargo test` leaves it out.

mod common;
use common::{start, Neighbour};

use std::path::Path;

use serde_json::json;
use weapon_core::audit::Audit;
use weapon_core::config::{Config, RemoteMcp};
use weapon_core::remote::{Caller, Effect, Hub};

/// Copy a directory tree. The layer is small; a recursive copy keeps the test free of a shell.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

/// This checkout's tracked `.ai` layer (manifest + `repo/`, never `local/`), copied into `repo` so
/// majordomus serves a real supervised layer that is nobody's live checkout. `--discovery
/// filesystem` reads it without a git index, so the fixture needs no commit.
fn fixture(repo: &Path) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("weapon checkout root");
    std::fs::create_dir_all(repo.join(".ai")).unwrap();
    std::fs::copy(
        root.join(".ai/manifest.yaml"),
        repo.join(".ai/manifest.yaml"),
    )
    .unwrap();
    copy_dir(&root.join(".ai/repo"), &repo.join(".ai/repo"));
}

/// Start a majordomus server on a free port serving a throwaway fixture of this checkout's layer.
fn serve() -> Neighbour {
    start("WEAPON_MAJORDOMUS", "majordomus", |c, port, dir| {
        let repo = dir.join("repo");
        fixture(&repo);
        c.args([
            "serve",
            "--discovery",
            "filesystem",
            "--idle",
            "0",
            "--host",
            "127.0.0.1",
        ]);
        c.arg("--repo").arg(&repo);
        c.arg(format!("--port={port}"));
    })
}

/// A weapon Hub onto that server, with the given `allow` list and no `effects` map.
fn attach(server: &Neighbour, allow: Vec<String>) -> Hub {
    server.hub(RemoteMcp {
        name: "majordomus".into(),
        allow,
        ..RemoteMcp::default()
    })
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn majordomus_reads_run_and_every_change_is_closed_without_allow() {
    let server = serve();
    let mut hub = attach(&server, vec![]);
    let tools = hub.tools("majordomus").unwrap();

    // A read tool runs and answers.
    let health = tools
        .iter()
        .find(|t| t.name == "majordomus_health")
        .expect("majordomus_health is served");
    assert_eq!(health.effect, Effect::Read, "health is read-only");
    let answer = hub
        .call("majordomus", "majordomus_health", &json!({}))
        .unwrap();
    assert!(answer.is_object() || answer.is_array(), "{answer}");

    // Every tool that is not read-only is refused with no `allow`, so none reaches the server.
    let changing: Vec<_> = tools.iter().filter(|t| t.effect != Effect::Read).collect();
    assert!(
        changing.len() >= 5,
        "majordomus declares writers: {changing:?}"
    );
    for tool in &changing {
        let why = hub.call("majordomus", &tool.name, &json!({})).unwrap_err();
        assert!(
            why.contains("is not in `allow`") || why.contains("may reach the network"),
            "{}: {why}",
            tool.name,
        );
    }

    // The audit holds the one read; a write is there only as refused.
    let audit = server.audit();
    assert_eq!(
        audit.matches("majordomus_health").count(),
        1,
        "the read is recorded once: {audit}"
    );
    let refused = |l: &str| l.contains("\"refused\"");
    let sent = |l: &str| l.contains("worktree_create") && !refused(l);
    assert!(
        !audit.lines().any(sent),
        "no write reached the server: {audit}"
    );
}

/// The same server as a program that weapon starts. `--standalone` keeps it from joining or starting a
/// server that others share, and it is only read.
#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn majordomus_answers_as_a_program_too() {
    let binary = std::env::var("WEAPON_MAJORDOMUS").expect("scripts/neighbours.sh names it");
    let dir = std::env::temp_dir().join(format!("weapon-mj-program-{}", std::process::id()));
    fixture(&dir);
    let words = ["mcp", "--standalone", "--discovery", "filesystem", "--repo"];
    let mut command = vec![binary];
    command.extend(words.map(String::from));
    command.push(dir.display().to_string());
    let mut cfg = Config {
        federation: vec![RemoteMcp {
            name: "majordomus".into(),
            command,
            folder: dir.clone(),
            pass_env: vec!["PATH".into()],
            ..RemoteMcp::default()
        }],
        ..Config::default()
    };
    let mut hub = Hub::new(&cfg, Audit::new(dir.join("audit.jsonl")), "test");
    let tools = hub.tools("majordomus").unwrap();
    assert!(tools.iter().any(|t| t.effect == Effect::Change));
    // Nobody approved a tool of the real server, so none runs.
    let waits = hub.call("majordomus", "majordomus_health", &json!({}));
    assert!(waits.unwrap_err().contains("was not approved yet"));
    drop(hub);
    // The operator approves the one that reads, by the hash that weapon tells.
    let health = tools.iter().find(|t| t.name == "majordomus_health");
    let hash = health.unwrap().sha256.clone();
    cfg.federation[0].approved = [("majordomus_health".into(), hash)].into();
    let mut hub = Hub::new(&cfg, Audit::new(dir.join("audit.jsonl")), "test");
    let answer = hub.call("majordomus", "majordomus_health", &json!({}));
    assert!(answer.unwrap()["checks"].is_array());
    for tool in tools.iter().filter(|t| t.effect != Effect::Read) {
        let asked = hub.call("majordomus", &tool.name, &json!({}));
        assert!(asked.is_err(), "{}", tool.name);
    }
    let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    let count = |action: &str| log.matches(&format!("\"action\":\"{action}\"")).count();
    // Both hubs speak with the one program.
    assert_eq!(count("remote.start"), 1, "{log}");
    assert_eq!(count("remote.call"), 1, "{log}");
    drop((hub, cfg));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn a_tool_that_changes_the_repository_reaches_the_server_only_through_allow() {
    let server = serve();
    let mut hub = attach(&server, vec![]);
    let changer = hub
        .tools("majordomus")
        .unwrap()
        .into_iter()
        .find(|t| t.effect == Effect::Change)
        .expect("majordomus declares a change tool (openWorldHint false)");

    // Without `allow`, weapon refuses locally, before the server.
    let refused = hub
        .call("majordomus", &changer.name, &json!({}))
        .unwrap_err();
    assert!(refused.contains("is not in `allow`"), "{refused}");

    // With `allow`, the same call is forwarded: whatever the server answers, it is no longer
    // weapon's local refusal.
    let mut allowed = attach(&server, vec![changer.name.clone()]);
    if let Err(why) = allowed.call("majordomus", &changer.name, &json!({})) {
        assert!(
            !why.contains("is not in `allow`"),
            "still refused locally: {why}"
        );
    }
}
