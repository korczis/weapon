//! From an authorised operation to an export that its recipient verifies without weapon: the answer of a
//! program is kept whole, tied to the person who asked, handed over, and confirmed from outside. All material
//! is constructed, and the program is a stand-in.

mod common;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};
use weapon_verify::{signer, verify, Reference, Verdict};

const ANN: &str = "ann-ann-ann-ann-ann-ann-ann-ann-ann";
const BEN: &str = "ben-ben-ben-ben-ben-ben-ben-ben-ben";

/// A witness in five lines of shell: it signs what it reads, with a clock of its own.
const WITNESS: &str = r#"sed 's/^at .*/at 2026-12-31T21:00:00Z/' > "$D/asked"
ssh-keygen -q -Y sign -n weapon-checkpoint -f "$D/far" < "$D/asked" > "$D/signature" 2>/dev/null
cat "$D/asked" "$D/signature""#;

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn key(file: &Path) -> String {
    let mut made = Command::new("ssh-keygen");
    made.args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
        .arg(file);
    assert!(made.status().unwrap().success());
    let public = std::fs::read_to_string(file.with_extension("pub")).unwrap();
    public
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

fn program(file: &Path, script: &str) {
    let folder = file.parent().unwrap().display();
    std::fs::write(file, format!("#!/bin/sh\nD='{folder}'\n{script}\n")).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The examined tree, the programs, and a folder that stands for another machine lie beside each other.
fn place(name: &str) -> Place {
    let dir = std::env::temp_dir().join(format!("weapon-evidence-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for folder in ["tree", "bin", "elsewhere"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    let place = Place(dir.canonicalize().unwrap());
    let dir = &place.0;
    let (far, client) = (
        key(&dir.join("elsewhere/far")),
        key(&dir.join("elsewhere/client")),
    );
    let config = format!(
        "audit_log = 'audit.jsonl'\nroot = 'tree'\nbind = '{}'\nlocal_token = 'local'\n\
         [modes]\nintrospect = true\norchestrate = true\n\
         [[principal]]\nid = 'ann'\nkind = 'person'\ntoken_env = 'TOKEN_OF_ANN'\n\
         [[principal]]\nid = 'ben'\nkind = 'person'\ntoken_env = 'TOKEN_OF_BEN'\n\
         [[witness]]\nname = 'far-away'\nkey = '{far}'\ncommand = ['elsewhere/witness']\n\
         [[witness]]\nname = 'the-client'\nkey = '{client}'\n",
        common::ANY
    );
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    program(&dir.join("elsewhere/witness"), WITNESS);
    program(
        &dir.join("bin/whois"),
        "echo \"registrar: of $1\"\necho \"holder: Example Ltd\"",
    );
    place
}

impl Place {
    fn command(&self, own: &str) -> Command {
        let path = format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command
            .arg("--config")
            .arg(self.0.join("weapon.toml"))
            .current_dir(&self.0);
        command
            .env("WEAPON_TOKEN", own)
            .env("PATH", path)
            .stdin(Stdio::null());
        command.envs([("TOKEN_OF_ANN", ANN), ("TOKEN_OF_BEN", BEN)]);
        command
    }

    fn run(&self, own: &str, args: &[&str]) -> Output {
        self.command(own).arg("case").args(args).output().unwrap()
    }

    fn case(&self, own: &str, args: &[&str]) -> Value {
        let out = self.run(own, args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn refused(&self, args: &[&str]) -> String {
        let out = self.run(ANN, args);
        assert!(!out.status.success(), "{args:?}");
        String::from_utf8(out.stderr).unwrap()
    }

    fn open(&self) -> String {
        let told = self.case(
            ANN,
            &[
                "open",
                "Constructed",
                "--question",
                "Whose is it?",
                "--client",
                "Example Ltd",
                "--synthetic",
            ],
        );
        told["case"].as_str().unwrap().into()
    }

    /// The list of signers as the recipient keeps it, from keys that came another way.
    fn signers(&self) -> PathBuf {
        let key = |name: &str| {
            let public = std::fs::read_to_string(self.0.join("elsewhere").join(name)).unwrap();
            public
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ")
        };
        let list = self.0.join("elsewhere/signers");
        let lines =
            signer("far-away", &key("far.pub")) + signer("the-client", &key("client.pub")).as_str();
        std::fs::write(&list, lines).unwrap();
        list
    }
}

const LOOKUP: &str = r#"{"tool":"whois","target":"example.com"}"#;

/// The first goal of issue #91, in the order in which it happens.
#[test]
fn an_operation_becomes_an_export_that_its_recipient_verifies_without_weapon() {
    let place = place("whole");
    let c = place.open();
    let c = c.as_str();
    // An authorised operation leaves its whole answer, the run and the person.
    let kept = place.case(ANN, &["gather", c, "lookup", LOOKUP]);
    assert_eq!(
        (&kept["kept"]["id"], &kept["kept"]["run"]),
        (&json!("a1"), &json!("x1")),
        "{kept}"
    );
    let text = place.case(ANN, &["text", c, "a1"]);
    assert!(
        text.to_string().contains("registrar: of example.com"),
        "{text}"
    );
    let run = &place.case(ANN, &["show", c, "runs"])["shown"][0];
    // What a program said is not said to be all there is.
    assert_eq!(
        (&run["tool"], &run["outcome"], &run["scope"]),
        (
            &json!("whois"),
            &json!("partial"),
            &json!(LOOKUP.replace(
                "{\"tool\":\"whois\",\"target\":\"example.com\"}",
                "{\"target\":\"example.com\",\"tool\":\"whois\"}"
            ))
        )
    );
    let say = [
        "state",
        c,
        "claim",
        "Example Ltd holds it",
        "--by",
        "Ann",
        "--fact",
        "standing=source",
        "--supports",
        "a1",
    ];
    place.case(ANN, &say);
    place.case(
        BEN,
        &[
            "review",
            c,
            "c1",
            "confirmed",
            "--by",
            "Ben",
            "--why",
            "The answer says so",
            "--supports",
            "a1",
        ],
    );
    assert_eq!(
        place.case(ANN, &["show", c, "statements"])["shown"][0]["reviews"][0]["eyes"],
        "two"
    );
    // It is checked, exported, handed over, and the witness signs before the folder is written.
    place.case(
        BEN,
        &[
            "handle",
            c,
            "verified",
            "--by",
            "Ben",
            "--why",
            "Before the export",
        ],
    );
    let told = place.case(
        ANN,
        &["export", c, "--by", "Ann", "--why", "The client asked"],
    );
    assert_eq!(told["verified"]["verdict"], "holds", "{told:#}");
    assert_eq!(
        (
            &told["witnesses"][0]["witness"],
            &told["witnesses"][0]["at"]
        ),
        (&json!("far-away"), &json!("2026-12-31T21:00:00Z"))
    );
    let folder = PathBuf::from(told["folder"].as_str().unwrap());
    let head = told["head"].as_str().unwrap();
    place.case(
        ANN,
        &[
            "handle",
            c,
            "handed_over",
            "--by",
            "Ann",
            "--why",
            "By hand",
            "--to",
            "Example Ltd",
        ],
    );

    // The recipient has the folder, and keys and a hash that came another way.
    let got = place.0.join("elsewhere/got");
    let copied = Command::new("cp")
        .arg("-R")
        .arg(&folder)
        .arg(&got)
        .status()
        .unwrap();
    assert!(copied.success());
    let signers = place.signers();
    let whole = verify(
        &got,
        &Reference {
            head: Some(head),
            signers: Some(&signers),
        },
    );
    assert_eq!(
        (whole.verdict(), whole.confirmed),
        (Verdict::Holds, whole.lines),
        "{whole:#?}"
    );
    // And by hand, as README.txt in the folder says, with nothing of weapon.
    let by_hand = "set -e
        test \"$(tail -n 1 journal.jsonl | shasum -a 256 | cut -c1-64)\" = \"$HEAD\"
        ssh-keygen -Y verify -n weapon-checkpoint -f \"$SIGNERS\" -I far-away -s statements/1.txt.sig < statements/1.txt
        grep -q \"head $HEAD\" statements/1.txt
        cd objects; for one in *; do test \"$(shasum -a 256 < \"$one\" | cut -c1-64)\" = \"$one\"; done";
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", by_hand])
        .current_dir(&got)
        .env("HEAD", head)
        .env("SIGNERS", &signers);
    let out = shell.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // The recipient signs what they hold, and the case keeps it.
    let receipt = place.0.join("elsewhere/receipt.txt");
    std::fs::write(
        &receipt,
        weapon_verify::receipt(&got, "the-client", "2026-12-31T22:00:00Z").unwrap(),
    )
    .unwrap();
    let mut sign = Command::new("ssh-keygen");
    sign.args(["-q", "-Y", "sign", "-n", "weapon-checkpoint", "-f"])
        .arg(place.0.join("elsewhere/client"))
        .arg(&receipt);
    assert!(sign.output().unwrap().status.success());
    let taken = place.case(ANN, &["witness", c, "--signed", receipt.to_str().unwrap()]);
    assert_eq!(taken["witnesses"][0]["witness"], "the-client", "{taken}");
    // The same receipt once more is the same statement.
    assert_eq!(
        place.case(ANN, &["witness", c, "--signed", receipt.to_str().unwrap()])["witnesses"][0]
            ["statement"],
        2
    );
    place.case(
        ANN,
        &[
            "handle",
            c,
            "receipt_confirmed",
            "--by",
            "Ann",
            "--why",
            "Signed",
            "--of",
            "k3",
        ],
    );
    let way = place.case(ANN, &["show", c, "custody"])["shown"].clone();
    let steps: Vec<_> = way
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["what"].as_str().unwrap(),
                s["who"]["id"].as_str().unwrap(),
            )
        })
        .collect();
    let wanted = [
        ("processed", "ann"),
        ("made", "ann"),
        ("verified", "ben"),
        ("exported", "ann"),
        ("handed_over", "ann"),
        ("receipt_confirmed", "ann"),
    ];
    assert_eq!(steps, wanted);
    // Two lines came after what the client signed, and the case says so.
    let shown = &place.case(ANN, &["show", c])["shown"];
    assert_eq!(
        shown["confirmed"]["lines"].as_u64().unwrap() + 2,
        shown["lines"].as_u64().unwrap()
    );

    // Somebody writes the past anew, with hashes that fit each other. Only the reference from outside tells.
    let text = std::fs::read_to_string(got.join("journal.jsonl"))
        .unwrap()
        .replace("Example Ltd holds it", "Another Ltd holds it");
    let (mut anew, mut last) = (String::new(), String::new());
    for line in text.lines() {
        let mut one: Value = serde_json::from_str(line).unwrap();
        if !last.is_empty() {
            one["prev"] = json!(last);
        }
        let line = format!("{one}\n");
        last = weapon_cases::journal::hash(line.as_bytes());
        anew += &line;
    }
    let manifest = std::fs::read_to_string(got.join("manifest.json"))
        .unwrap()
        .replace(head, &last);
    std::fs::write(got.join("journal.jsonl"), anew).unwrap();
    std::fs::write(got.join("manifest.json"), manifest).unwrap();
    assert_eq!(
        verify(&got, &Reference::default()).verdict(),
        Verdict::Unknown
    );
    assert_eq!(
        verify(
            &got,
            &Reference {
                head: Some(head),
                signers: None
            }
        )
        .verdict(),
        Verdict::Broken
    );
    assert_eq!(
        verify(
            &got,
            &Reference {
                head: None,
                signers: Some(&signers)
            }
        )
        .verdict(),
        Verdict::Broken
    );
    // Nothing of a client went into the log.
    let log = std::fs::read_to_string(place.0.join("audit.jsonl")).unwrap();
    assert!(
        !log.contains("Example Ltd") && !log.contains("The client asked"),
        "{log}"
    );
}

/// What a program did, what was kept and what was confirmed are three results.
#[test]
fn a_failure_of_one_part_is_told_and_is_no_failure_of_another() {
    let place = place("parts");
    let c = place.open();
    let c = c.as_str();
    assert!(place
        .refused(&["gather", "c-9-9", "lookup", LOOKUP])
        .contains("no such case"));
    assert!(place
        .refused(&["gather", c, "lookup", "{"])
        .contains("the input: "));
    assert!(place
        .refused(&["gather", c, "call", r#"{"remote":"nobody","tool":"t"}"#])
        .contains("nobody"));
    // The program is gone: that is kept as a run without an answer and never as "nothing found".
    std::fs::remove_file(place.0.join("bin/whois")).unwrap();
    let why = place.refused(&[
        "gather",
        c,
        "lookup",
        r#"{"tool":"nothing","target":"example.com"}"#,
    ]);
    assert!(why.contains("the case keeps that as x1"), "{why}");
    let run = &place.case(ANN, &["show", c, "runs"])["shown"][0];
    assert_eq!(run["outcome"], "unavailable");
    assert!(
        run["limits"].as_str().unwrap().contains("is not known"),
        "{run}"
    );

    // The witness is silent, refuses, talks nonsense, or signs something else. The export is written each time.
    let witness = place.0.join("elsewhere/witness");
    let other = WITNESS.replace("s/^at .*/at 2026-12-31T21:00:00Z/", "s/^lines .*/lines 1/");
    let own = WITNESS.replace("/far\"", "/client\"");
    let longer = WITNESS.replace("s/^at .*/at 2026-12-31T21:00:00Z/", "s/^by /by  /");
    for (script, why) in [
        ("echo it is late >&2; exit 3", "it refused: it is late"),
        ("cat", "holds no signature"),
        (other.as_str(), "signed something else"),
        (longer.as_str(), "is not a statement"),
        (own.as_str(), "is not that of `far-away`"),
    ] {
        program(&witness, script);
        let told = place.case(ANN, &["export", c, "--by", "Ann", "--why", "w"]);
        assert!(
            told["witnesses"][0]["error"]
                .as_str()
                .unwrap()
                .contains(why),
            "{told:#}"
        );
        assert_eq!(told["verified"]["verdict"], "cannot tell", "{told:#}");
        assert!(Path::new(told["folder"].as_str().unwrap())
            .join("manifest.json")
            .is_file());
    }
    std::fs::remove_file(&witness).unwrap();
    let told = place.case(ANN, &["witness", c, "--name", "far-away"]);
    assert!(
        told["witnesses"][0]["error"].is_string() && told["confirmed"].is_null(),
        "{told}"
    );
    // Its program must not lie where anybody may have put it.
    program(&place.0.join("tree/witness"), WITNESS);
    std::os::unix::fs::symlink(place.0.join("tree/witness"), &witness).unwrap();
    let told = place.case(ANN, &["witness", c]);
    assert!(
        told["witnesses"][0]["error"]
            .as_str()
            .unwrap()
            .contains("weapon examines"),
        "{told}"
    );
    // The client has no program to ask.
    assert!(place
        .refused(&["witness", c, "--name", "the-client"])
        .contains("no such [[witness]]"));
}

#[test]
fn what_is_left_out_is_named_and_what_does_not_fit_is_refused() {
    let place = place("left");
    let c = place.open();
    let c = c.as_str();
    place.case(ANN, &["gather", c, "lookup", LOOKUP]);
    let export = |out: &str| {
        place.run(
            ANN,
            &["export", c, "--by", "Ann", "--why", "w", "--leave-out", out],
        )
    };
    let told: Value = serde_json::from_slice(&export("a1=It names a third person").stdout).unwrap();
    assert_eq!(told["verified"]["verdict"], "cannot tell", "{told:#}");
    let manifest =
        std::fs::read_to_string(Path::new(told["folder"].as_str().unwrap()).join("manifest.json"))
            .unwrap();
    assert!(manifest.contains("It names a third person"));
    let why = |out: Output| String::from_utf8(out.stderr).unwrap();
    assert!(why(export("a7=w")).contains("no artifact `a7`"));
    assert!(why(export("a1= ")).contains("say why `a1` is left out"));
    let handle = |act: &str, more: &[&str]| {
        why(place.run(
            ANN,
            &[&["handle", c, act, "--by", "Ann", "--why", "w"], more].concat(),
        ))
    };
    for (act, more, told) in [
        ("exported", &[][..], "entered by weapon"),
        ("handed_over", &[], "needs `to`"),
        ("copied", &["--to", "x"], "`to` belongs to handed_over"),
        ("receipt_confirmed", &["--of", "k1"], "no handover `k1`"),
        ("retention_changed", &[], "needs `keep_days`"),
        ("copied", &["--at", "yesterday"], "with its zone"),
        ("copied", &["--artifact", "a9"], "no artifact `a9`"),
    ] {
        assert!(
            handle(act, more).contains(told),
            "{act} {more:?}: {}",
            handle(act, more)
        );
    }
    place.case(
        ANN,
        &[
            "handle",
            c,
            "retention_changed",
            "--by",
            "Ann",
            "--why",
            "Agreed",
            "--keep-days",
            "9",
        ],
    );
    assert_eq!(
        place.case(ANN, &["show", c])["shown"]["opened"]["keep_days"],
        9
    );
    // A changed original is not verified, and no export of it is written.
    let folder = place.0.join("audit.jsonl.cases").join(c).join("objects");
    let object = std::fs::read_dir(&folder)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(object, "another").unwrap();
    assert!(handle("verified", &[]).contains("its hash differs"));
    assert!(place
        .refused(&["export", c, "--by", "Ann", "--why", "w"])
        .contains("its hash differs"));
    // A signed text is taken only whole, about this case, from somebody known.
    let file = place.0.join("signed.txt");
    let statement = |by: &str, case: &str, head: &str| {
        format!("weapon-checkpoint/1\nby {by}\ncase {case}\nlines 1\nhead {head}\nat 2026-12-31T20:00:00Z\n")
    };
    let head = "0".repeat(64);
    std::fs::write(place.0.join("signed.txt.sig"), "none").unwrap();
    for (words, told) in [
        ("hello".to_string(), "not a statement"),
        (statement("nobody", c, &head), "no [[witness]] `nobody`"),
        (
            statement("the-client", "c-1-1", &head),
            "about another case",
        ),
        (statement("the-client", c, &head), "has another hash"),
    ] {
        std::fs::write(&file, words).unwrap();
        let why = place.refused(&["witness", c, "--signed", file.to_str().unwrap()]);
        assert!(why.contains(told), "{why}");
    }
    // What was handed in is in the log by its hash alone, whatever it was.
    std::fs::write(&file, "a letter of the client").unwrap();
    place.refused(&["witness", c, "--signed", file.to_str().unwrap()]);
    let log = std::fs::read_to_string(place.0.join("audit.jsonl")).unwrap();
    assert!(!log.contains("a letter of the client"));
    // The export goes with the case.
    place.case(ANN, &["forget", c, "--title", "Constructed"]);
    assert!(!place.0.join("audit.jsonl.cases").join(c).exists());
}

/// Nobody can sign in the name of two, and a key is a key and no second line of the list.
#[test]
fn a_witness_that_does_not_fit_stops_weapon() {
    let place = place("fit");
    let good = std::fs::read_to_string(place.0.join("weapon.toml")).unwrap();
    let more =
        |name: &str, key: &str| format!("{good}[[witness]]\nname = \"{name}\"\nkey = \"{key}\"\n");
    for (text, why) in [
        (
            more("far-away", "ssh-ed25519 AAAA"),
            "two witnesses are named",
        ),
        (more("a b", "ssh-ed25519 AAAA"), "needs a `name`"),
        (more("x", "ssh-ed25519"), "needs a `key`"),
        (
            more("x", "ssh-ed25519 AAAA\\nfar-away ssh-ed25519"),
            "needs a `key`",
        ),
    ] {
        std::fs::write(place.0.join("weapon.toml"), text).unwrap();
        assert!(place.refused(&["list"]).contains(why), "{why}");
    }
}

#[test]
fn half_a_statement_is_refused() {
    let place = place("half");
    let c = place.open();
    let file = place.0.join("half.rhai");
    let ask = json!({ "case": c, "statement": "x" });
    std::fs::write(&file, format!("operate(\"witness\", parse_json(`{ask}`))")).unwrap();
    let out = place.command(ANN).arg("rhai").arg(file).output().unwrap();
    let why = place.refused(&["witness", &c, "--signed", "nowhere"]);
    assert!(why.contains("nowhere.sig: "), "{why}");
    assert!(!out.status.success());
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("belong together"));
}

/// The answer of a server is kept with the contract that was in force. When the case goes away meanwhile,
/// both are told: that nobody knows what the server did, and that the case did not keep even that.
#[test]
fn what_a_server_did_is_kept_or_the_loss_is_told() {
    let place = place("server");
    let c = place.open();
    let inner = place.0.join("inner.toml");
    std::fs::write(&inner, "root = 'tree'\naudit_log = 'inner.jsonl'\n").unwrap();
    let real = format!(
        "exec {:?} --config {inner:?} mcp",
        env!("CARGO_BIN_EXE_weapon")
    );
    let server = place.0.join("bin/server");
    let config = place.0.join("weapon.toml");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text += &format!("[[federation]]\nname = 'inner'\nnew_tools = 'run'\ncommand = [{server:?}]\n");
    // Nobody to ask is no failure of the export.
    text = text.replace("command = ['elsewhere/witness']\n", "");
    std::fs::write(&config, text).unwrap();
    program(&server, &real);
    let call = |tool: &str| json!({ "remote": "inner", "tool": tool, "args": {} }).to_string();
    let kept = place.case(ANN, &["gather", &c, "call", &call("weapon_summary")]);
    let run = &place.case(ANN, &["show", &c, "runs"])["shown"][0];
    let contract = run["version"].as_str().unwrap();
    assert!(
        contract.starts_with("contract ") && contract.len() > 20,
        "{run}"
    );
    assert_eq!(
        (&run["outcome"], &run["id"]),
        (&json!("partial"), &kept["kept"]["run"])
    );
    let told = place.case(ANN, &["export", &c, "--by", "Ann", "--why", "w"]);
    assert_eq!(told["witnesses"], json!([]));

    // The case was there when it was asked about, and is gone when the server starts.
    let journal = place
        .0
        .join("audit.jsonl.cases")
        .join(&c)
        .join("journal.jsonl");
    let gone = format!("rm -f {journal:?}\n{real}");
    program(&server, &gone);
    let why = place.refused(&["gather", &c, "call", &call("weapon_no_such_tool")]);
    assert!(why.contains("and the case did not keep that"), "{why}");
    // One that did answer is no failure: its answer is shown, and that nobody kept it.
    let c = place.open();
    let journal = place.0.join("audit.jsonl.cases").join(&c);
    let gone = format!("rm -f {:?}\n{real}", journal.join("journal.jsonl"));
    program(&server, &gone);
    let told = place.case(ANN, &["gather", &c, "call", &call("weapon_summary")]);
    assert!(told["kept"]["error"].is_string(), "{told:#}");
    assert!(told["answer"].to_string().contains("modes"), "{told:#}");
}

/// What one step answered on the command line, over HTTP, over MCP and in a script, each for its own case.
type Told = [Result<Value, String>; 4];

/// The four doors of weapon, with one case behind each and the same person in front of all of them.
struct Doors<'a> {
    place: &'a Place,
    server: common::Served,
    cases: [String; 4],
}

impl Doors<'_> {
    fn everywhere(&self, name: &str, words: &[&str], input: &Value) -> Told {
        let asked = |case: &str| {
            let mut input = input.clone();
            input["case"] = json!(case);
            input
        };
        let [typed, web, tool, script] = &self.cases;
        let mut line = vec![words[0], typed];
        line.extend(&words[1..]);
        [
            answer(self.place.run(ANN, &line)),
            self.http(name, asked(web)),
            self.mcp(name, &asked(tool)),
            self.rhai(name, &asked(script)),
        ]
    }

    fn http(&self, name: &str, input: Value) -> Result<Value, String> {
        let ask = ureq::post(&format!("{}/{name}", self.server.url));
        match ask
            .set("authorization", &format!("Bearer {ANN}"))
            .send_json(input)
        {
            Ok(told) => Ok(told.into_json().unwrap()),
            Err(ureq::Error::Status(_, told)) => Err(told.into_string().unwrap()),
            Err(why) => panic!("{why}"),
        }
    }

    fn mcp(&self, name: &str, input: &Value) -> Result<Value, String> {
        let mut weapon = self.place.command(ANN);
        let weapon = weapon.arg("mcp").stdin(Stdio::piped());
        let mut weapon = weapon.stdout(Stdio::piped()).spawn().unwrap();
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": format!("weapon_{name}"), "arguments": input } });
        writeln!(weapon.stdin.take().unwrap(), "{call}").unwrap();
        let out = weapon.wait_with_output().unwrap();
        let told = &serde_json::from_slice::<Value>(&out.stdout).unwrap()["result"];
        let text = told["content"][0]["text"].as_str().unwrap();
        match told["isError"] == true {
            true => Err(text.into()),
            false => Ok(serde_json::from_str(text).unwrap()),
        }
    }

    fn rhai(&self, name: &str, input: &Value) -> Result<Value, String> {
        let file = self.place.0.join("ask.rhai");
        let script = format!("to_json(operate(\"{name}\", parse_json(`{input}`)))");
        std::fs::write(&file, script).unwrap();
        answer(
            self.place
                .command(ANN)
                .arg("rhai")
                .arg(file)
                .output()
                .unwrap(),
        )
    }
}

fn answer(out: Output) -> Result<Value, String> {
    match out.status.success() {
        true => Ok(serde_json::from_slice(&out.stdout).unwrap()),
        false => Err(String::from_utf8(out.stderr).unwrap()),
    }
}

/// The same person gets the same decision at each door, whether it is a yes or a no.
#[test]
fn the_way_of_the_material_is_the_same_through_every_door() {
    let place = place("doors");
    let mut serve = place.command("");
    serve.arg("serve");
    let doors = Doors {
        place: &place,
        server: common::serving(serve),
        cases: std::array::from_fn(|_| place.open()),
    };
    // A refused operation leaves the attempt in the case, and no material.
    let scan = json!({ "tool": "nmap", "target": "192.0.2.7" });
    let refused = doors.everywhere(
        "gather",
        &["gather", "lookup", &scan.to_string()],
        &json!({ "operation": "lookup", "input": scan }),
    );
    for (told, case) in refused.iter().zip(&doors.cases) {
        assert!(told.as_ref().unwrap_err().contains("nmap"), "{told:?}");
        let shown = place.case(ANN, &["show", case, "runs"])["shown"].clone();
        assert_eq!(shown[0]["outcome"], "unavailable");
        assert!(place.refused(&["text", case, "a1"]).contains("a1"));
    }
    let whois: Value = serde_json::from_str(LOOKUP).unwrap();
    let kept = doors.everywhere(
        "gather",
        &["gather", "lookup", LOOKUP],
        &json!({ "operation": "lookup", "input": whois }),
    );
    for told in kept.map(Result::unwrap) {
        assert_eq!(
            (&told["kept"]["id"], &told["kept"]["run"]),
            (&json!("a1"), &json!("x2")),
            "{told}"
        );
    }
    let unheard = doors.everywhere(
        "handle",
        &[
            "handle",
            "receipt_confirmed",
            "--by",
            "Ann",
            "--why",
            "w",
            "--of",
            "k9",
        ],
        &json!({ "act": "receipt_confirmed", "by": "Ann", "why": "w", "of": "k9" }),
    );
    for told in unheard {
        assert!(told.as_ref().unwrap_err().contains("k9"), "{told:?}");
    }
    let checked = doors.everywhere(
        "handle",
        &["handle", "verified", "--by", "Ann", "--why", "w"],
        &json!({ "act": "verified", "by": "Ann", "why": "w" }),
    );
    assert!(checked.iter().all(Result::is_ok), "{checked:?}");
    for told in doors
        .everywhere("witness", &["witness"], &json!({}))
        .map(Result::unwrap)
    {
        assert_eq!(told["witnesses"][0]["witness"], "far-away", "{told}");
    }
    let sent = doors.everywhere(
        "export_case",
        &["export", "--by", "Ann", "--why", "w"],
        &json!({ "by": "Ann", "why": "w" }),
    );
    let signers = place.signers();
    for told in sent.map(Result::unwrap) {
        assert_eq!(told["verified"]["verdict"], "holds", "{told}");
        let outside = Reference {
            head: told["head"].as_str(),
            signers: Some(&signers),
        };
        let seen = verify(Path::new(told["folder"].as_str().unwrap()), &outside);
        assert_eq!(seen.verdict(), Verdict::Holds, "{seen:#?}");
    }
    // Each step is entered under the person who showed the token, whichever door they took.
    for case in &doors.cases {
        let way = place.case(ANN, &["show", case, "custody"])["shown"].clone();
        let way = way.as_array().unwrap();
        let steps: Vec<_> = way.iter().map(|s| (&s["what"], &s["who"]["id"])).collect();
        let wanted = ["processed", "processed", "made", "verified", "exported"]
            .map(|what| (json!(what), json!("ann")));
        assert!(
            steps.iter().copied().eq(wanted.iter().map(|(a, b)| (a, b))),
            "{steps:?}"
        );
    }
}

impl Place {
    fn audit(&self, more: &[&str]) -> (Option<i32>, Value) {
        let out = self.command(ANN).arg("audit").args(more).output().unwrap();
        let told = serde_json::from_slice(&out.stdout);
        let told = told.unwrap_or_else(|_| json!(String::from_utf8_lossy(&out.stderr)));
        (out.status.code(), told)
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap()
    }
}

/// The log as somebody would write it anew who wants one line of it to say something else.
fn chained_anew(log: &str, line: usize) -> String {
    let (mut anew, mut last) = (String::new(), None);
    for (at, text) in log.lines().enumerate() {
        let mut one: Value = serde_json::from_str(text).unwrap();
        if at + 1 == line {
            one["caller"] = json!("somebody else");
        }
        if let Some(last) = last {
            one["prev"] = json!(last);
        }
        let text = format!("{one}\n");
        last = Some(weapon_cases::journal::hash(text.as_bytes()));
        anew += &text;
    }
    anew
}

#[test]
fn the_audit_log_is_confirmed_by_a_witness_on_every_surface() {
    let place = place("log");
    place.open();
    assert_eq!(place.audit(&[]).1["confirmed"], json!(null));
    let (code, told) = place.audit(&["--witness"]);
    assert_eq!(
        (code, &told["witnesses"][0]["witness"]),
        (Some(0), &json!("far-away")),
        "{told}"
    );
    let lines = told["lines"].as_u64().unwrap();
    // The end of the asking came after what was signed, and the answer counts it.
    let wanted =
        json!({ "lines": lines, "by": "far-away", "at": "2026-12-31T21:00:00Z", "after": 1 });
    assert_eq!(place.audit(&[]).1["confirmed"], wanted);
    let mut serve = place.command("");
    serve.arg("serve");
    let doors = Doors {
        place: &place,
        server: common::serving(serve),
        cases: Default::default(),
    };
    for ask in [
        &|name: &str| doors.http(name, json!({})) as Result<Value, String>,
        &|name: &str| doors.mcp(name, &json!({})),
        &|name: &str| doors.rhai(name, &json!({})),
    ] as [&dyn Fn(&str) -> Result<Value, String>; 3]
    {
        let signed = ask("witness").unwrap();
        assert_eq!(signed["log"], told["log"], "{signed}");
        let seen = ask("audit").unwrap()["confirmed"].take();
        assert_eq!(
            (&seen["lines"], &seen["by"]),
            (&signed["lines"], &json!("far-away")),
            "{seen}"
        );
    }

    // Anybody can verify it by hand, with the public key that they have from elsewhere.
    let by_hand = "set -e
        words=audit.jsonl.statements/1.txt
        ssh-keygen -Y verify -n weapon-checkpoint -f \"$SIGNERS\" -I far-away -s $words.sig < $words
        n=$(sed -n 's/^lines //p' $words)
        test \"$(head -n $n audit.jsonl | tail -n 1 | shasum -a 256 | cut -c1-64)\" = \"$(sed -n 's/^head //p' $words)\"";
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", by_hand])
        .current_dir(&place.0)
        .env("SIGNERS", place.signers());
    assert!(shell.output().unwrap().status.success());
}

#[test]
fn a_log_that_contradicts_its_witness_is_refused_by_name() {
    let place = place("denied");
    place.open();
    place.open();
    assert_eq!(place.audit(&["--witness"]).0, Some(0));
    let log = place.log();
    let signed = log.lines().count() - 1;
    let put = |text: &str| std::fs::write(place.0.join("audit.jsonl"), text).unwrap();
    // Its chain is whole again both times, so only the witness shows it.
    let cut: String = log.split_inclusive('\n').take(2).collect();
    for (text, why) in [
        (cut, format!("the log had {signed} lines and now has 2")),
        (
            chained_anew(&log, 3),
            format!("line {signed} of the log was another one"),
        ),
    ] {
        put(&text);
        let (code, told) = place.audit(&[]);
        assert_eq!(
            (code, &told["state"], &told["breaks"]["count"]),
            (Some(1), &json!("broken"), &json!(0)),
            "{told}"
        );
        assert_eq!(
            (&told["denied"]["by"], &told["denied"]["why"]),
            (&json!("far-away"), &json!(why))
        );
        let (code, told) = place.audit(&["--witness"]);
        assert_eq!(code, Some(1));
        assert!(
            told.as_str()
                .unwrap()
                .contains("`far-away` signed otherwise: "),
            "{told}"
        );
    }
    // A line that was only changed breaks the chain, and nobody is asked to sign that.
    put(&log.replacen("\"caller\":\"cli\"", "\"caller\":\"CLI\"", 1));
    std::fs::remove_dir_all(place.0.join("audit.jsonl.statements")).unwrap();
    let (code, told) = place.audit(&["--witness"]);
    assert_eq!(code, Some(1));
    assert!(
        told.as_str()
            .unwrap()
            .contains("the chain of the log is not whole"),
        "{told}"
    );
}

#[test]
fn a_witness_that_is_away_leaves_an_unconfirmed_time_and_stops_nothing() {
    let place = place("away");
    place.open();
    assert_eq!(place.audit(&["--witness"]).0, Some(0));
    std::fs::remove_file(place.0.join("elsewhere/witness")).unwrap();
    let (code, told) = place.audit(&["--witness"]);
    assert_eq!(code, Some(1));
    assert!(told["witnesses"][0]["error"].is_string(), "{told}");
    place.open();
    let (code, told) = place.audit(&[]);
    // One end, the two lines of the failed asking and the two of the case.
    assert_eq!(
        (code, &told["confirmed"]["after"]),
        (Some(0), &json!(5)),
        "{told}"
    );

    // A text beside the log that nobody signed says nothing for it and nothing against it.
    let kept = place.0.join("audit.jsonl.statements");
    let words = std::fs::read_to_string(kept.join("1.txt")).unwrap();
    for (n, lines) in [(2, 1), (3, 99)] {
        let other = words.lines().map(|l| {
            if l.starts_with("lines ") {
                format!("lines {lines}\n")
            } else {
                format!("{l}\n")
            }
        });
        std::fs::write(kept.join(format!("{n}.txt")), other.collect::<String>()).unwrap();
        std::fs::copy(kept.join("1.txt.sig"), kept.join(format!("{n}.txt.sig"))).unwrap();
    }
    let strange = words
        .replace("by far-away", "by nobody")
        .replace("lines ", "lines 7");
    std::fs::write(kept.join("4.txt"), strange).unwrap();
    // The newest one says what the log says, and its signature belongs to another text.
    std::fs::write(
        kept.join("5.txt"),
        words.replace("T21:00:00Z", "T22:00:00Z"),
    )
    .unwrap();
    std::fs::copy(kept.join("1.txt.sig"), kept.join("5.txt.sig")).unwrap();
    std::fs::copy(kept.join("1.txt.sig"), kept.join("4.txt.sig")).unwrap();
    assert_eq!(place.audit(&[]).1["confirmed"], told["confirmed"]);
    assert_eq!(place.audit(&[]).0, Some(0));
}

#[test]
fn a_log_that_was_moved_away_keeps_its_statements_and_the_new_one_has_its_own() {
    let place = place("moved");
    place.open();
    let first = place.audit(&["--witness"]).1;
    std::fs::rename(place.0.join("audit.jsonl"), place.0.join("audit.1.jsonl")).unwrap();
    place.open();
    let (code, told) = place.audit(&[]);
    assert_eq!(
        (code, &told["confirmed"], &told["other_logs"]),
        (Some(0), &json!(null), &json!(1)),
        "{told}"
    );

    // The client signs the new one by hand, and a statement of the old one is not taken for it.
    let receipt = place.0.join("elsewhere/log.txt");
    let head = told["last"]["hash"].as_str().unwrap();
    let sign = |log: &str, lines: &Value, head: &str| {
        let words = format!("weapon-checkpoint/1\nby the-client\ncase {log}\nlines {lines}\nhead {head}\nat 2027-01-01T08:00:00Z\n");
        std::fs::write(&receipt, words).unwrap();
        let _ = std::fs::remove_file(receipt.with_extension("txt.sig"));
        let mut sign = Command::new("ssh-keygen");
        sign.args(["-q", "-Y", "sign", "-n", "weapon-checkpoint", "-f"])
            .arg(place.0.join("elsewhere/client"))
            .arg(&receipt);
        assert!(sign.output().unwrap().status.success());
        place.audit(&["--signed", receipt.to_str().unwrap()])
    };
    let old = first["log"].as_str().unwrap();
    let (code, why) = sign(old, &json!(1), head);
    assert!(
        code == Some(1) && why.as_str().unwrap().contains("about another log"),
        "{why}"
    );
    let line = place.log().lines().next().unwrap().to_string() + "\n";
    let name = format!("log-{}", weapon_cases::journal::hash(line.as_bytes()));
    let (code, why) = sign(&name, &json!(1), head);
    assert!(
        code == Some(1)
            && why
                .as_str()
                .unwrap()
                .contains("line 1 of the log has another hash"),
        "{why}"
    );
    let (code, taken) = sign(&name, &told["lines"], head);
    assert_eq!(
        (code, &taken["confirmed"]["by"]),
        (Some(0), &json!("the-client")),
        "{taken}"
    );

    // The old one is checked under its new name once its statements lie beside it.
    std::fs::rename(
        place.0.join("audit.jsonl.statements"),
        place.0.join("audit.1.jsonl.statements"),
    )
    .unwrap();
    let config = place.0.join("weapon.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text.replace("'audit.jsonl'", "'audit.1.jsonl'")).unwrap();
    assert_eq!(place.audit(&[]).1["confirmed"]["lines"], first["lines"]);
}

#[test]
fn nobody_is_asked_when_the_asking_cannot_be_written() {
    let place = place("unwritable");
    place.open();
    let log = place.0.join("audit.jsonl");
    let mut rights = std::fs::metadata(&log).unwrap().permissions();
    rights.set_readonly(true);
    std::fs::set_permissions(&log, rights).unwrap();
    let (code, told) = place.audit(&["--witness"]);
    assert_eq!(code, Some(1));
    assert!(
        told.as_str().unwrap().contains("nobody was asked, because"),
        "{told}"
    );
    assert!(!place.0.join("audit.jsonl.statements").exists());
}
