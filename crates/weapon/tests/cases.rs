//! A case over the command, HTTP, MCP and a script: one shelf, one meaning. All material is constructed.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

const MAIL: &str = "Received: from sender.example by a.example.com; Fri, 1 May 2026 08:00:00 +0000\r\n\
    From: Somebody <x@sender.example>\r\nTo: ann@example.com\r\nSubject: Pay\r\n\r\nPay by Friday.\r\npassword: hunter2222\r\n";

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn place(name: &str) -> Place {
    let dir = std::env::temp_dir().join(format!("weapon-case-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config = format!("audit_log = 'audit.jsonl'\nbind = '{}'\nlocal_token = 'local'\n[modes]\nintrospect = true\n", common::ANY);
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    std::fs::write(dir.join("mail.eml"), MAIL).unwrap();
    Place(dir)
}

impl Place {
    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command
            .arg("--config")
            .arg(self.0.join("weapon.toml"))
            .arg("--root")
            .arg(&self.0);
        command.current_dir(&self.0);
        command
    }

    fn typed(&self, args: &[&str]) -> Output {
        self.command()
            .arg("case")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn case(&self, args: &[&str]) -> Value {
        let out = self.typed(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn refused(&self, args: &[&str]) -> String {
        let out = self.typed(args);
        assert!(!out.status.success(), "{args:?}");
        String::from_utf8(out.stderr).unwrap()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap()
    }
}

fn id(told: &Value) -> String {
    told["case"].as_str().unwrap().into()
}

const BY: [&str; 2] = ["--by", "an analyst"];

#[test]
fn a_mail_becomes_a_reviewed_report_from_the_command_line() {
    let place = place("typed");
    let c = id(&place.case(&[
        "open",
        "Constructed threat",
        "--question",
        "What was sent?",
        "--client",
        "Example Ltd",
        "--service",
        "extortion",
        "--synthetic",
        "--keep-days",
        "30",
    ]));
    let add = [
        "add",
        &c,
        "mail.eml",
        "--source",
        "the client",
        "--media",
        "message/rfc822",
        "--acquired",
        "2026-05-02",
    ];
    let added = place.case(&add);
    assert_eq!(
        (&added["id"], &added["again"]),
        (&json!("a1"), &json!(false))
    );
    assert_eq!(place.case(&add)["again"], true);
    let read = place.case(&["read", &c, "a1", "mail"]);
    assert_eq!(
        (&read["outcome"], &read["made"][1]["id"]),
        (&json!("found"), &json!("a3")),
        "{read}"
    );
    let shown = place.case(&["text", &c, "a3"]);
    assert_eq!(
        shown["shown"][0],
        json!({ "place": "a3#L1", "untrusted_text": "Pay by Friday.", "cut": false })
    );
    assert_eq!(shown["made_by"]["tool"], "weapon mail");
    // A secret in the mail is evidence and leaves the case in no answer.
    assert!(!shown.to_string().contains("hunter2222"));
    let state = |kind: &str, text: &str, more: &[&str]| {
        place.case(&[&["state", &c, kind, text][..], &BY, more].concat())["id"].clone()
    };
    state(
        "event",
        "The mail came",
        &["--fact", "at=2026-05-01T08:00:00Z", "--supports", "a2#L1"],
    );
    state(
        "entity",
        "The sender's address",
        &[
            "--fact",
            "type=account",
            "--fact",
            "identifier=x@sender.example",
            "--fact",
            "scheme=mail",
            "--supports",
            "a2#L2",
        ],
    );
    assert_eq!(
        state(
            "decision",
            "One mail with a deadline",
            &["--fact", "result=decided", "--supports", "a3#L1"]
        ),
        "d1"
    );
    let judged = place.case(&[
        "review",
        &c,
        "d1",
        "confirmed",
        "--by",
        "a reviewer",
        "--why",
        "It says so",
    ]);
    assert_eq!(
        (&judged["stands"]["end"], &judged["leads_to"]),
        (&json!("answered"), &json!([])),
        "{judged}"
    );

    let told = place.case(&["report", &c, "--language", "cs", "--keep", "--to", "out"]);
    let text = std::fs::read_to_string(place.0.join("out/report.md")).unwrap();
    assert_eq!(told["text"], text);
    assert!(
        text.contains("“Pay by Friday.”") && text.contains("Otázka je zodpovězena"),
        "{text}"
    );
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(place.0.join("out/manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["head"], told["manifest"]["head"]);
    assert!(place
        .refused(&["report", &c, "--to", "out"])
        .contains("out"));
    // The report that was kept is there as it was, whatever the case becomes.
    let kept = told["kept"]["artifacts"][0].as_str().unwrap();
    state("question", "Who wrote it?", &[]);
    assert!(place.case(&["text", &c, kept])["shown"]
        .to_string()
        .contains("Otázka je zodpovězena"));

    for (view, wanted) in [
        ("overview", "\"head\""),
        ("artifacts", "mail.eml"),
        ("statements", "\"q"),
        ("runs", "weapon mail"),
        ("timeline", "The mail came"),
    ] {
        let told = place.case(&["show", &c, view]).to_string();
        assert!(
            told.contains(wanted) || (view == "statements" && told.contains("Who wrote it?")),
            "{view}: {told}"
        );
    }
    let listed = place.case(&["list"]);
    assert_eq!(
        (&listed["cases"][0]["case"], &listed["cases"][0]["due"]),
        (&json!(c), &json!(false))
    );
    assert_eq!(listed["services"].as_array().unwrap().len(), 9);

    // The log says that something was done to which case, and nothing of what was said.
    let log = place.log();
    assert!(log.contains(&c) && log.contains("\"asked\":\"review\""));
    for word in [
        "Constructed threat",
        "Example Ltd",
        "One mail with",
        "hunter2222",
        "an analyst",
        "mail.eml",
        "x@sender",
    ] {
        assert!(!log.contains(word), "{word} stands in the log");
    }
    assert!(place
        .refused(&["forget", &c, "--title", "another"])
        .contains("another title"));
    assert_eq!(
        place.case(&["forget", &c, "--title", "Constructed threat"])["deleted"],
        true
    );
    assert!(place.refused(&["show", &c]).contains("no such case"));
}

#[test]
fn what_is_wrong_is_refused_with_its_reason() {
    let place = place("wrong");
    let c = id(&place.case(&["open", "t", "--question", "q", "--client", "c"]));
    let state = ["state", &c, "claim", "x", "--by", "me"];
    for (args, why) in [
        (
            vec![
                "open",
                "t",
                "--question",
                "q",
                "--client",
                "c",
                "--service",
                "magic",
            ],
            "no service `magic`",
        ),
        (vec!["add", &c, "gone.txt", "--source", "s"], "gone.txt"),
        (vec!["show", &c, "everything"], "unknown variant"),
        (vec!["read", &c, "a1", "fax"], "no reader `fax`"),
        (vec!["read", &c, "a1", "mail"], "no artifact `a1`"),
        (
            vec!["review", &c, "c1", "confirmed", "--by", "b", "--why", "w"],
            "no item `c1`",
        ),
        (
            vec![
                "review",
                &c,
                "c1",
                "confirmed",
                "--by",
                "b",
                "--why",
                "w",
                "--supports",
                "x",
            ],
            "is no place",
        ),
        ([&state[..], &["--fact", "x"]].concat(), "write name=value"),
        (
            [&state[..], &["--supports", "page 4"]].concat(),
            "is no place",
        ),
        (
            [&state[..], &["--fact", "standing=source"]].concat(),
            "needs `supports`",
        ),
        (vec!["show", "../.."], "no such case"),
    ] {
        let told = place.refused(&args);
        assert!(told.contains(why), "{args:?}: {told}");
    }
    // Without its log weapon changes nothing.
    std::fs::remove_file(place.0.join("audit.jsonl")).unwrap();
    std::fs::create_dir(place.0.join("audit.jsonl")).unwrap();
    assert!(place
        .refused(&["open", "t", "--question", "q", "--client", "c"])
        .contains("nothing was changed"));
    assert_eq!(place.case(&["list"])["cases"].as_array().unwrap().len(), 1);
}

fn mcp(place: &Place, name: &str, input: &Value) -> Value {
    use std::io::Write;
    let mut child = place
        .command()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": format!("weapon_{name}"), "arguments": input } });
    writeln!(child.stdin.take().unwrap(), "{call}").unwrap();
    let out = child.wait_with_output().unwrap();
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    let text = told["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{told}"));
    serde_json::from_str(text).unwrap_or(json!(text))
}

fn script(dir: &Path, place: &Place, name: &str, input: &Value) -> Value {
    let file = dir.join("ask.rhai");
    std::fs::write(
        &file,
        format!("to_json(operate(\"{name}\", parse_json(`{input}`)))"),
    )
    .unwrap();
    let out = place.command().arg("rhai").arg(&file).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Each surface takes one step of the same case, and then all of them tell the same of it.
#[test]
fn one_case_goes_through_every_surface() {
    let place = place("surfaces");
    let mut serve = place.command();
    serve.arg("serve");
    let server = common::serving(serve);
    let http = |name: &str, input: Value| {
        let ask =
            ureq::post(&format!("{}/{name}", server.url)).set("authorization", "Bearer local");
        match ask.send_json(input) {
            Ok(told) => told.into_json::<Value>().unwrap(),
            Err(ureq::Error::Status(_, told)) => told.into_json().unwrap(),
            Err(why) => panic!("{why}"),
        }
    };
    let c = id(&http(
        "open_case",
        json!({ "title": "t", "question": "q", "client": "c", "service": "taken-over-account", "synthetic": true }),
    ));
    let row = |id: &str, at: &str, does: &str| json!({ "uuid": id, "published": at, "eventType": does, "actor": { "alternateId": "ann@example.com" } });
    let export = json!([
        row("2", "2026-05-01T09:00:00Z", "user.mfa.reset"),
        row("1", "2026-05-01T08:00:00Z", "user.session.start")
    ])
    .to_string();
    let added = mcp(
        &place,
        "add_evidence",
        &json!({ "case": c, "name": "okta.json", "media": "application/json", "source": "the client", "text": export }),
    );
    assert_eq!(added["id"], "a1", "{added}");
    let input = json!({ "case": c, "artifact": "a1", "reader": "okta", "events": 10 });
    let read = script(&place.0, &place, "read_evidence", &input);
    assert_eq!(read["stated"], json!(["t1", "t2"]), "{read}");
    // Once more adds nothing a second time.
    assert_eq!(http("read_evidence", input)["stated"], json!([]));
    for both in [
        json!({}),
        json!({ "text": "a", "base64": "YQ==" }),
        json!({ "base64": "%" }),
    ] {
        let mut input = json!({ "case": c, "name": "n", "media": "m", "source": "s" });
        input
            .as_object_mut()
            .unwrap()
            .extend(both.as_object().unwrap().clone());
        assert!(http("add_evidence", input)["error"]
            .as_str()
            .unwrap()
            .contains("base64"));
    }
    let typed =
        json!({ "case": c, "kind": "claim", "text": "x", "by": "b", "facts": { "standing": 1 } });
    assert!(http("state", typed)["error"]
        .as_str()
        .unwrap()
        .contains("is a text"));

    // What was asked elsewhere is kept with its outcome, and a silence makes the whole a part.
    let silent = json!({ "case": c, "source": "the mail provider", "asked": "sign-ins of May", "outcome": "denied",
        "at": "2026-05-04", "by": "an analyst" });
    assert_eq!(mcp(&place, "source", &silent)["together"], "denied");
    let typed = place.case(&[
        "source",
        &c,
        "the bank",
        "changed payees",
        "found",
        "--at",
        "2026-05-04",
        "--by",
        "an analyst",
        "--answer",
        "a1",
        "--limits",
        "One account only",
    ]);
    assert_eq!(
        (&typed["id"], &typed["together"]),
        (&json!("x4"), &json!("partial")),
        "{typed}"
    );
    assert_eq!(
        http("case", json!({ "case": c }))["shown"]["sources"],
        json!({ "asked": 2, "together": "partial" })
    );
    assert!(!place.log().contains("the bank"));

    let input = json!({ "case": c, "view": "timeline" });
    let told = http("case", input.clone());
    assert_eq!(
        told["shown"][0]["text"], "ann@example.com: user.session.start",
        "{told}"
    );
    assert_eq!(told, mcp(&place, "case", &input));
    assert_eq!(told, script(&place.0, &place, "case", &input));
    assert_eq!(told, place.case(&["show", &c, "timeline"]));
    let page = http(
        "case",
        json!({ "case": c, "view": "statements", "offset": 1 }),
    );
    assert_eq!(
        (page["shown"].as_array().unwrap().len(), &page["next"]),
        (1, &Value::Null)
    );
}

#[test]
fn a_long_artifact_is_read_in_pages() {
    let place = place("pages");
    let c = id(&place.case(&["open", "t", "--question", "q", "--client", "c"]));
    std::fs::write(place.0.join("long.txt"), "line\n".repeat(450)).unwrap();
    std::fs::write(place.0.join("raw.bin"), [0xff, 0x00]).unwrap();
    place.case(&["add", &c, "long.txt", "--source", "s"]);
    place.case(&["add", &c, "raw.bin", "--source", "s"]);
    let (mut offset, mut places) = (Some(0), Vec::new());
    while let Some(from) = offset {
        let told = place.case(&["text", &c, "a1", "--offset", &from.to_string()]);
        places.extend(
            told["shown"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["place"].clone()),
        );
        offset = told["next"].as_u64();
    }
    places.dedup();
    assert_eq!((places.len(), &places[449]), (450, &json!("a1#L450")));
    let raw = place.case(&["text", &c, "a2"]);
    assert_eq!(
        (&raw["is_text"], &raw["lines"], &raw["artifact"]["bytes"]),
        (&json!(false), &json!(0), &json!(2))
    );
}
