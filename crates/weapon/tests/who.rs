//! Who works on a case: a person, a service or an agent shows a token of their own over the command, HTTP,
//! MCP and a script, and the log and the case name them beside the names that are only typed.

mod common;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

const ANN: &str = "ann-ann-ann-ann-ann-ann-ann-ann-ann";
const BEN: &str = "ben-ben-ben-ben-ben-ben-ben-ben-ben";
const BOT: &str = "bot-bot-bot-bot-bot-bot-bot-bot-bot";

const PRINCIPALS: &str = "
[[principal]]
id = 'ann'
kind = 'person'
token_env = 'TOKEN_OF_ANN'
[[principal]]
id = 'ben'
kind = 'person'
token_env = 'TOKEN_OF_BEN'
[[principal]]
id = 'assistant'
kind = 'agent'
for = 'ann'
token_env = 'TOKEN_OF_BOT'
";

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn place(name: &str, principals: &str) -> Place {
    let dir = std::env::temp_dir().join(format!("weapon-who-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = format!(
        "audit_log = 'audit.jsonl'\nbind = '{}'\nlocal_token = 'local'\n[modes]\nintrospect = true\norchestrate = true\n{principals}",
        common::ANY
    );
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    Place(dir)
}

impl Place {
    /// weapon as somebody runs it whose own token is `own`.
    fn command(&self, own: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command
            .arg("--config")
            .arg(self.0.join("weapon.toml"))
            .arg("--root")
            .arg(&self.0);
        command.current_dir(&self.0).env("WEAPON_TOKEN", own);
        let tokens = [
            ("TOKEN_OF_ANN", ANN),
            ("TOKEN_OF_BEN", BEN),
            ("TOKEN_OF_BOT", BOT),
        ];
        command.envs(tokens).stdin(Stdio::null());
        command
    }

    fn typed(&self, own: &str, args: &[&str]) -> Value {
        let out = self.command(own).arg("case").args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", said(&out));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn mcp(&self, own: &str, name: &str, input: &Value) -> Value {
        let mut child = self.command(own);
        let child = child
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = child.spawn().unwrap();
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": input } });
        writeln!(child.stdin.take().unwrap(), "{call}").unwrap();
        let told: Value =
            serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
        serde_json::from_str(told["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    /// The lines of the log that begin a change of a case, as (door, who).
    fn log(&self) -> Vec<(String, Value)> {
        let text = std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap();
        let lines = text
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap());
        let of = lines.filter(|l| l["detail"]["asked"].is_string());
        of.map(|l| (l["caller"].as_str().unwrap().into(), l["who"].clone()))
            .collect()
    }
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn whoever_shows_their_own_token_is_named_on_every_surface() {
    let place = place("surfaces", PRINCIPALS);
    let mut serve = place.command(BEN);
    serve.arg("serve");
    let server = common::serving(serve);
    let http = |token: &str, name: &str, input: Value| {
        let ask = ureq::post(&format!("{}/{name}", server.url));
        match ask
            .set("authorization", &format!("Bearer {token}"))
            .send_json(input)
        {
            Ok(told) => told.into_json::<Value>().unwrap(),
            Err(ureq::Error::Status(code, _)) => json!(code),
            Err(why) => panic!("{why}"),
        }
    };
    let opened = json!({ "title": "t", "question": "q", "client": "c", "synthetic": true });
    assert_eq!(http("somebody-else", "open_case", opened.clone()), 401);
    let c = http(ANN, "open_case", opened)["case"]
        .as_str()
        .unwrap()
        .to_string();
    let c = c.as_str();
    let state =
        |text: &str| json!({ "case": c, "kind": "hypothesis", "text": text, "by": "the director" });
    // Typed by a person, an agent of theirs, a script, and by one who shows only the local token.
    place.typed(
        ANN,
        &["state", c, "hypothesis", "one", "--by", "the director"],
    );
    place.mcp(BOT, "weapon_state", &state("two"));
    let script = format!("operate(\"state\", parse_json(`{}`)).id", state("three"));
    http(BEN, "rhai", json!({ "script": script }));
    http("local", "state", state("four"));
    place.typed(
        "",
        &["state", c, "hypothesis", "five", "--by", "the director"],
    );

    let ann = json!({ "id": "ann", "kind": "person" });
    let ben = json!({ "id": "ben", "kind": "person" });
    let bot = json!({ "id": "assistant", "kind": "agent", "for": "ann" });
    let shown = |view: &str| place.typed("", &["show", c, view])["shown"].clone();
    let all = shown("statements");
    let who: Vec<_> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["who"].clone())
        .collect();
    // The server runs with the token of ben, and what others send it is not theirs.
    assert_eq!(
        who,
        [
            ann.clone(),
            bot.clone(),
            ben.clone(),
            json!(null),
            json!(null)
        ],
        "{all}"
    );
    assert!(all
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["by"] == "the director"));
    let doors: Vec<_> = place.log();
    // The stranger was turned away and is nobody.
    let wanted = [
        ("http", &json!(null)),
        ("http", &ann),
        ("cli", &ann),
        ("mcp", &bot),
        ("http", &ben),
        ("http", &json!(null)),
        ("cli", &json!(null)),
    ]
    .map(|(door, who)| (door.to_string(), who.clone()));
    assert_eq!(doors, wanted);
    // No token gets into the log or the case.
    let text =
        std::fs::read_to_string(place.0.join("audit.jsonl")).unwrap() + all.to_string().as_str();
    assert!([ANN, BEN, BOT].iter().all(|token| !text.contains(token)));

    // The agent of ann is not another pair of eyes, whatever name is typed.
    let review = |own: &str, item: &str| {
        place.typed(
            own,
            &[
                "review",
                c,
                item,
                "undecided",
                "--by",
                "somebody else",
                "--why",
                "w",
            ],
        );
    };
    review(BOT, "h1");
    review(BEN, "h2");
    review(ANN, "h4");
    let all = shown("statements");
    let eyes: Vec<_> = [0, 1, 3]
        .map(|n| all[n]["reviews"][0]["eyes"].clone())
        .into();
    assert_eq!(eyes, ["same", "two", "unknown"], "{all}");
}

#[test]
fn a_token_that_is_nobodys_and_principals_that_cannot_be_told_apart_stop_weapon() {
    let good = place("nobody", PRINCIPALS);
    let out = good
        .command("somebody-somebody-somebody-somebody")
        .args(["case", "list"])
        .output()
        .unwrap();
    assert!(
        !out.status.success() && said(&out).contains("a token of no [[principal]]"),
        "{}",
        said(&out)
    );
    assert!(!said(&out).contains("somebody"), "{}", said(&out));
    let one = |more: &str| format!("[[principal]]\nid = 'x'\n{more}\n");
    let person = "kind = 'person'\n";
    for (principals, why) in [
        (one(person).replace("'x'", "'a b'"), "needs an `id`"),
        (one("kind = 'agent'"), "name in `for` the person"),
        (
            one("kind = 'agent'\nfor = 'y'"),
            "no principal of the kind `person`",
        ),
        (
            one("kind = 'agent'\nfor = 'x'"),
            "no principal of the kind `person`",
        ),
        (one("kind = 'service'\nfor = 'x'"), "only an agent"),
        ([one(person), one(person)].concat(), "tell them apart"),
        (
            one("kind = 'person'\ntoken_env = 'TOKEN_OF_ANN'") + PRINCIPALS,
            "tell them apart",
        ),
        (
            one("kind = 'person'\ntoken_env = 'WEAPON_EXEC_TOKEN'"),
            "has another use",
        ),
        (
            one("kind = 'person'\ntoken_env = 'T'")
                + "[[federation]]\nname = 'f'\ncommand = ['f']\npass_env = ['T']\n",
            "has another use",
        ),
        (
            one("kind = 'person'\ntoken_env = 'SHORT'"),
            "less than 32 characters",
        ),
    ] {
        let bad = place("apart", &principals);
        let out = bad
            .command("")
            .env("SHORT", "short")
            .args(["case", "list"])
            .output()
            .unwrap();
        assert!(
            !out.status.success() && said(&out).contains(why),
            "{principals}: {}",
            said(&out)
        );
    }
}

/// A right has an end, and from then on its token opens nothing on any surface.
#[test]
fn a_token_whose_time_is_over_is_nobodys() {
    let ended = PRINCIPALS.replacen(
        "id = 'ann'",
        "id = 'ann'\nuntil = '2026-01-01T00:00:00Z'",
        1,
    );
    let lasting = "id = 'ben'\nuntil = '9999-01-01T00:00:00Z'";
    let place = place("ended", &ended.replacen("id = 'ben'", lasting, 1));
    // The agent of ann has no longer right than ann.
    for own in [ANN, BOT] {
        let out = place.command(own).args(["case", "list"]).output().unwrap();
        assert!(!out.status.success(), "{}", said(&out));
        assert!(
            said(&out).contains("whose `until` has passed"),
            "{}",
            said(&out)
        );
    }
    let mut serve = place.command(BEN);
    serve.arg("serve");
    let server = common::serving(serve);
    let opened = json!({ "title": "t", "question": "q", "client": "c", "synthetic": true });
    let ask = |token: &str| {
        let ask = ureq::post(&format!("{}/open_case", server.url));
        let ask = ask.set("authorization", &format!("Bearer {token}"));
        match ask.send_json(opened.clone()) {
            Ok(told) => told.status(),
            Err(ureq::Error::Status(code, _)) => code,
            Err(why) => panic!("{why}"),
        }
    };
    assert_eq!([ANN, BOT, BEN].map(ask), [401, 401, 200]);
}

/// A program that weapon starts learns no token of a person.
#[test]
fn no_program_learns_the_token_of_a_person() {
    let place = place("hidden", PRINCIPALS);
    let mut asked = place.command(ANN);
    asked
        .env("WEAPON_EXEC", "1")
        .env("WEAPON_EXEC_TOKEN", "exec-token-of-thirty-two-letters")
        .env("SEEN", "seen");
    std::fs::write(place.0.join("env.rhai"), "sh(\"env\")").unwrap();
    let out = asked.args(["rhai", "env.rhai"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("SEEN=seen"), "{text}{}", said(&out));
    assert!(
        ![ANN, BEN, BOT].iter().any(|token| text.contains(token)),
        "{text}"
    );
}
