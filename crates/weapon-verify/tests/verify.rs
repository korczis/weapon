//! An export that somebody changed, in each way we could think of, and the program as the recipient runs it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use weapon_verify::statement::{Statement, NAMESPACE};
use weapon_verify::{verify, Reference, Told, Verdict};

fn hash(bytes: impl AsRef<[u8]>) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A folder that ends with its test.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder() -> Folder {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let n = MADE.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("weapon-verify-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Folder(dir)
}

/// The key of a witness, made for the test.
fn key(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let mut made = Command::new("ssh-keygen");
    made.args(["-q", "-t", "ed25519", "-N", "", "-C", name, "-f"])
        .arg(&path);
    assert!(made.status().unwrap().success());
    path
}

fn signers(dir: &Path, name: &str, key: &Path) -> PathBuf {
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    let list = dir.join("signers");
    std::fs::write(&list, format!("{name} {public}")).unwrap();
    list
}

const LETTER: &[u8] = b"It ends in June.\n";
const LINES: &[u8] = b"June\n";

/// The entries of a case: a letter, a run over it and what the run made.
fn entries() -> Vec<Value> {
    let artifact = |id: &str, bytes: &[u8], made: Value| json!({ "what": "artifact", "of": { "id": id, "sha256": hash(bytes), "made": made } });
    vec![
        json!({ "what": "opened", "of": { "title": "Constructed" } }),
        artifact("a1", LETTER, Value::Null),
        json!({ "what": "run", "of": { "id": "x1", "tool": "table" } }),
        artifact("a2", LINES, json!({ "from": ["a1"], "run": "x1" })),
    ]
}

/// Write an export whose parts fit each other. Gives the hash of each line.
fn export(dir: &Path, entries: &[Value]) -> Vec<String> {
    let (mut text, mut hashes) = (String::new(), Vec::<String>::new());
    for (at, entry) in entries.iter().enumerate() {
        let before = hashes.last().map_or("start", String::as_str);
        let line = format!(
            "{}\n",
            json!({ "n": at + 1, "prev": before, "entry": entry })
        );
        hashes.push(hash(&line));
        text += &line;
    }
    std::fs::create_dir_all(dir.join("objects")).unwrap();
    std::fs::create_dir_all(dir.join("statements")).unwrap();
    for bytes in [LETTER, LINES] {
        std::fs::write(dir.join("objects").join(hash(bytes)), bytes).unwrap();
    }
    std::fs::write(dir.join("journal.jsonl"), text).unwrap();
    let manifest = json!({ "form": "weapon-evidence/1", "case": "c-1-1", "lines": entries.len(),
        "head": hashes.last(), "statements": [1] });
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    hashes
}

fn sign(dir: &Path, key: &Path, statement: &Statement) {
    let path = dir.join("statements/1.txt");
    let _ = std::fs::remove_file(path.with_extension("txt.sig"));
    std::fs::write(&path, statement.text()).unwrap();
    let mut signed = Command::new("ssh-keygen");
    signed
        .args(["-q", "-Y", "sign", "-n", NAMESPACE, "-f"])
        .arg(key)
        .arg(&path);
    assert!(signed.output().unwrap().status.success());
}

fn stood(lines: usize, head: &str) -> Statement {
    Statement {
        by: "witness".into(),
        case: "c-1-1".into(),
        lines,
        head: head.into(),
        at: "2026-12-31T20:00:00Z".into(),
    }
}

fn change(dir: &Path, name: &str, with: impl Fn(String) -> String) {
    let path = dir.join(name);
    std::fs::write(&path, with(std::fs::read_to_string(&path).unwrap())).unwrap();
}

fn said(told: &Told, verdict: Verdict, word: &str) {
    let found = told
        .checks
        .iter()
        .any(|c| c.verdict == verdict && c.why.contains(word));
    assert!(found, "{word}: {told:#?}");
    assert_eq!(told.verdict(), verdict, "{told:#?}");
}

#[test]
fn an_export_that_agrees_with_itself_proves_nothing_without_a_reference() {
    let dir = folder();
    export(&dir.0, &entries());
    let told = verify(&dir.0, &Reference::default());
    said(&told, Verdict::Unknown, "nothing from outside");
    assert_eq!((told.lines, told.confirmed), (4, 0));
}

#[test]
fn a_hash_that_came_another_way_confirms_the_lines_up_to_its_own() {
    let dir = folder();
    let hashes = export(&dir.0, &entries());
    let with = |head: &str| {
        verify(
            &dir.0,
            &Reference {
                head: Some(head),
                signers: None,
            },
        )
    };
    said(
        &with(&hashes[3].to_uppercase()),
        Verdict::Holds,
        "every line",
    );
    let some = with(&hashes[1]);
    said(&some, Verdict::Unknown, "not the last 2");
    assert_eq!(some.confirmed, 2);
    said(
        &with(&hash("another")),
        Verdict::Broken,
        "no line has the hash",
    );
    // Somebody writes the whole case anew, and all its parts fit.
    let mut anew = entries();
    anew[0]["of"]["title"] = json!("Another");
    export(&dir.0, &anew);
    said(&with(&hashes[3]), Verdict::Broken, "no line has the hash");
}

#[test]
fn a_witness_confirms_what_it_signed_and_nobody_else_can() {
    let (dir, keys) = (folder(), folder());
    let hashes = export(&dir.0, &entries());
    let (own, other) = (key(&keys.0, "own"), key(&keys.0, "other"));
    let list = signers(&keys.0, "witness", &own);
    let look = || {
        verify(
            &dir.0,
            &Reference {
                head: None,
                signers: Some(&list),
            },
        )
    };
    sign(&dir.0, &own, &stood(4, &hashes[3]));
    said(
        &look(),
        Verdict::Holds,
        "witness signed at 2026-12-31T20:00:00Z that line 4",
    );
    sign(&dir.0, &other, &stood(4, &hashes[3]));
    said(&look(), Verdict::Broken, "not signed with the key you have");
    // Signed, and about another journal, another line or another case.
    for (lines, head) in [
        (4, hash("x")),
        (3, hashes[3].clone()),
        (9, hashes[3].clone()),
        (0, hashes[3].clone()),
    ] {
        sign(&dir.0, &own, &stood(lines, &head));
        said(&look(), Verdict::Broken, "signed another line");
    }
    sign(
        &dir.0,
        &own,
        &Statement {
            case: "c-2-2".into(),
            ..stood(4, &hashes[3])
        },
    );
    said(&look(), Verdict::Broken, "about another case");
    // The words were changed after they were signed.
    sign(&dir.0, &own, &stood(3, &hashes[2]));
    change(&dir.0, "statements/1.txt", |_| stood(4, &hashes[3]).text());
    said(&look(), Verdict::Broken, "not signed with the key you have");
    change(&dir.0, "statements/1.txt", |t| t + "and more\n");
    said(&look(), Verdict::Broken, "is not a statement");
    std::fs::remove_file(dir.0.join("statements/1.txt")).unwrap();
    said(&look(), Verdict::Broken, "statement 1 is missing");
    change(&dir.0, "manifest.json", |t| {
        t.replace("[1]", "[\"../../elsewhere\"]")
    });
    said(&look(), Verdict::Broken, "without a number");
}

#[test]
fn a_list_of_signers_that_cannot_be_read_is_no_wrong_signature() {
    let (dir, keys) = (folder(), folder());
    let hashes = export(&dir.0, &entries());
    sign(&dir.0, &key(&keys.0, "own"), &stood(4, &hashes[3]));
    let nowhere = keys.0.join("nowhere");
    let told = verify(
        &dir.0,
        &Reference {
            head: None,
            signers: Some(&nowhere),
        },
    );
    said(
        &told,
        Verdict::Unknown,
        "was not checked: the list of signers",
    );
}

#[test]
fn whatever_was_changed_is_found() {
    type Harm = fn(&Path);
    let all: [(&str, &str, Harm); 13] = [
        ("an artifact", "a1 is not what was put in", |d| {
            std::fs::write(d.join("objects").join(hash(LETTER)), "It ends in July.\n").unwrap();
        }),
        ("an artifact gone", "a2 is missing", |d| {
            std::fs::remove_file(d.join("objects").join(hash(LINES))).unwrap();
        }),
        (
            "a link in its place",
            "a1 is missing: it is not a file",
            |d| {
                let path = d.join("objects").join(hash(LETTER));
                std::fs::write(d.join("copy"), LETTER).unwrap();
                std::fs::remove_file(&path).unwrap();
                std::os::unix::fs::symlink(d.join("copy"), &path).unwrap();
            },
        ),
        ("a line", "line 2 does not follow", |d| {
            change(d, "journal.jsonl", |t| t.replace("Constructed", "Another"));
        }),
        ("a line taken out", "line 2 does not follow", |d| {
            change(d, "journal.jsonl", |t| {
                let lines: Vec<_> = t.split_inclusive('\n').collect();
                [lines[0], lines[2], lines[3]].concat()
            });
        }),
        ("the end cut off", "another state of the journal", |d| {
            change(d, "journal.jsonl", |t| {
                t.split_inclusive('\n').take(3).collect()
            });
        }),
        ("the middle of a line", "not whole", |d| {
            change(d, "journal.jsonl", |t| t[..t.len() - 9].into());
        }),
        ("no journal", "No such file", |d| {
            std::fs::remove_file(d.join("journal.jsonl")).unwrap();
        }),
        ("what is no line", "line 1 is not readable", |d| {
            change(d, "journal.jsonl", |_| "{\n".into());
        }),
        ("no manifest", "No such file", |d| {
            std::fs::remove_file(d.join("manifest.json")).unwrap();
        }),
        ("what is no manifest", "expected", |d| {
            change(d, "manifest.json", |_| "no".into());
        }),
        ("no hash", "line 2 names no hash", |d| {
            let mut all = entries();
            all[1]["of"]["sha256"] = json!("../../elsewhere");
            export(d, &all);
        }),
        ("an origin", "made from: a2", |d| {
            let mut all = entries();
            all[3]["of"]["made"]["from"] = json!(["a7"]);
            export(d, &all);
        }),
    ];
    for (name, word, harm) in all {
        let dir = folder();
        export(&dir.0, &entries());
        harm(&dir.0);
        let told = verify(&dir.0, &Reference::default());
        println!("{name}");
        said(&told, Verdict::Broken, word);
    }
}

/// What was made names a run that stands before it, and at least one source.
#[test]
fn an_origin_stands_before_what_was_made_from_it() {
    for (key, wrong) in [
        ("run", json!("x9")),
        ("from", json!(["a2"])),
        ("from", json!(null)),
    ] {
        let dir = folder();
        let mut all = entries();
        all[3]["of"]["made"][key] = wrong;
        all[3]["of"].as_object_mut().unwrap().remove("id");
        export(&dir.0, &all);
        said(
            &verify(&dir.0, &Reference::default()),
            Verdict::Broken,
            "made from: ?",
        );
    }
}

#[test]
fn what_was_left_out_is_told_and_is_never_whole() {
    let dir = folder();
    let hashes = export(&dir.0, &entries());
    std::fs::remove_file(dir.0.join("objects").join(hash(LETTER))).unwrap();
    let left = r#"{"left_out":[{"id":"a1","why":"privileged \u001b[2J"}],"#;
    change(&dir.0, "manifest.json", |t| t.replacen('{', left, 1));
    let told = verify(
        &dir.0,
        &Reference {
            head: Some(&hashes[3]),
            signers: None,
        },
    );
    said(
        &told,
        Verdict::Unknown,
        "a1 was left out: privileged \u{fffd}[2J",
    );
}

#[test]
fn a_form_of_tomorrow_is_not_guessed() {
    let dir = folder();
    export(&dir.0, &entries());
    change(&dir.0, "manifest.json", |t| {
        t.replace("evidence/1", "evidence/2")
    });
    said(
        &verify(&dir.0, &Reference::default()),
        Verdict::Unknown,
        "a form that this program does not know",
    );
}

#[test]
fn only_the_text_of_a_statement_is_one() {
    let good = stood(4, &hash("x"));
    assert_eq!(Statement::read(&good.text()), Some(good.clone()));
    for bad in [
        Statement {
            by: "-f".into(),
            ..good.clone()
        },
        Statement {
            by: String::new(),
            ..good.clone()
        },
        Statement {
            by: "a b".into(),
            ..good.clone()
        },
        Statement {
            head: "x".into(),
            ..good.clone()
        },
        Statement {
            case: "../x".into(),
            ..good.clone()
        },
    ] {
        assert_eq!(Statement::read(&bad.text()), None, "{bad:?}");
    }
    let text = good.text();
    for bad in [
        text.replace("lines 4", "lines +4"),
        text.replace("/1\n", "/2\n"),
        text.replace("by ", "of "),
        "weapon-checkpoint/1\n".into(),
    ] {
        assert_eq!(Statement::read(&bad), None, "{bad}");
    }
    assert_eq!(Told::default().verdict(), Verdict::Unknown);
}

/// The program, as the recipient starts it.
#[test]
fn the_recipient_reads_the_answer_in_its_exit_code() {
    let (dir, keys) = (folder(), folder());
    let hashes = export(&dir.0, &entries());
    let own = key(&keys.0, "own");
    sign(&dir.0, &own, &stood(4, &hashes[3]));
    let list = signers(&keys.0, "witness", &own);
    let run = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_weapon-verify"))
            .args(words)
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code(), String::from_utf8(text).unwrap())
    };
    let export = dir.0.to_str().unwrap();
    let (code, told) = run(&[
        export,
        "--signers",
        list.to_str().unwrap(),
        "--head",
        &hashes[3],
    ]);
    assert_eq!(code, Some(0), "{told}");
    assert!(
        told.contains("4 of 4 lines are confirmed from outside: holds"),
        "{told}"
    );
    assert!(told.contains("Not judged"), "{told}");
    let (code, told) = run(&[export]);
    assert!(code == Some(12) && told.contains("cannot tell"), "{told}");
    let (code, told) = run(&["--head", &hash("x"), export]);
    assert!(code == Some(10) && told.contains("BROKEN"), "{told}");
    for wrong in [
        &[][..],
        &[export, export],
        &["--other", export],
        &[export, "--head"],
        &[export, "--signers"],
    ] {
        let (code, told) = run(wrong);
        assert!(code == Some(2) && told.contains("usage"), "{told}");
    }
}

fn program(words: &[&str], input: &str) -> (Option<i32>, String, String) {
    use std::io::Write;
    use std::process::Stdio;
    let mut run = Command::new(env!("CARGO_BIN_EXE_weapon-verify"));
    run.args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut run = run.spawn().unwrap();
    // It may refuse its words before it reads.
    let _ = run.stdin.take().unwrap().write_all(input.as_bytes());
    let out = run.wait_with_output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// The exit code is the verdict, so a reader that closed the pipe before the answer came must not change it.
/// The reader is gone before the program starts.
#[test]
fn a_reader_that_has_gone_changes_no_verdict() {
    let (dir, other) = (folder(), folder());
    let hashes = export(&dir.0, &entries());
    export(&other.0, &entries());
    change(&other.0, "journal.jsonl", |text| {
        text.replace("Constructed", "Another")
    });
    let [whole, broken] = [&dir, &other].map(|d| d.0.to_str().unwrap());
    let all: [(&[&str], i32); 5] = [
        (&[whole, "--head", &hashes[3]], 0),
        (&[broken], 10),
        (&[whole], 12),
        (&["statement", whole, "--by", "anna"], 0),
        (&["statement", "/nowhere", "--by", "anna"], 10),
    ];
    for (words, code) in all {
        let (out, err) = (gone(), gone());
        let mut run = Command::new(env!("CARGO_BIN_EXE_weapon-verify"));
        let ended = run.args(words).stdout(out).stderr(err).status().unwrap();
        assert_eq!(ended.code(), Some(code), "{words:?}");
    }
}

/// The end of a pipe that nobody reads.
fn gone() -> std::io::PipeWriter {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer
}

/// An answer that could not be written was not given, so a good verdict does not stand for it.
#[test]
#[cfg(unix)]
fn an_answer_that_cannot_be_written_is_no_good_verdict() {
    use std::io::Write;
    let dir = folder();
    let hashes = export(&dir.0, &entries());
    // Full, and it does not wait for room: a write fails, and the other end is still there.
    let (_held, mut full) = std::os::unix::net::UnixStream::pair().unwrap();
    full.set_nonblocking(true).unwrap();
    while full.write(b"x").is_ok() {}
    let mut run = Command::new(env!("CARGO_BIN_EXE_weapon-verify"));
    run.arg(&dir.0).args(["--head", &hashes[3]]);
    let out = run.stdout(std::os::fd::OwnedFd::from(full)).output();
    let out = out.unwrap();
    let why = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(12), "{why}");
    assert!(why.contains("could not be written"), "{why}");
}

/// The recipient signs what the program prints, and the signature then confirms the export.
#[test]
fn a_recipient_confirms_the_receipt() {
    let (dir, keys) = (folder(), folder());
    let hashes = export(&dir.0, &entries());
    let own = key(&keys.0, "own");
    let at = dir.0.to_str().unwrap();
    let (code, words, _) = program(&["statement", at, "--by", "witness"], "");
    assert_eq!(code, Some(0));
    let told = Statement::read(&words).unwrap();
    assert_eq!((told.lines, &told.head), (4, &hashes[3]));
    sign(&dir.0, &own, &told);
    let list = signers(&keys.0, "witness", &own);
    let (code, told, _) = program(&[at, "--signers", list.to_str().unwrap()], "");
    assert!(code == Some(0), "{told}");
    let (code, _, why) = program(&["statement", at, "--by", "a b"], "");
    assert!(
        code == Some(10) && why.contains("not fit to be signed"),
        "{why}"
    );
    let (code, _, why) = program(&["statement", "/nowhere", "--by", "me"], "");
    assert!(code == Some(10) && why.contains("No such file"), "{why}");
    for wrong in [
        &["statement", at][..],
        &["statement", "--by", "me"],
        &["statement", at, "--by"],
    ] {
        assert_eq!(program(wrong, "").0, Some(2));
    }
}

#[test]
fn a_witness_remembers_and_signs_no_shorter_and_no_other_past() {
    use weapon_verify::witness::parts;
    let keys = folder();
    let own = key(&keys.0, "own");
    let memory = keys.0.join("memory");
    let words = [
        "witness",
        "--by",
        "far-away",
        "--key",
        own.to_str().unwrap(),
        "--memory",
        memory.to_str().unwrap(),
    ];
    let ask = |lines, head: &str| program(&words, &stood(lines, head).text());
    let (code, answer, why) = ask(4, &hash("4"));
    assert_eq!(code, Some(0), "{why}");
    let (told, signature) = parts(&answer).unwrap();
    // It signs with its own name and clock, whatever it was asked with.
    let told_by = Statement::read(told).unwrap();
    assert!(
        told_by.by == "far-away" && told_by.at != stood(4, "").at,
        "{told}"
    );
    std::fs::write(keys.0.join("sig"), signature).unwrap();
    let list = signers(&keys.0, "far-away", &own);
    assert_eq!(
        weapon_verify::checked(&keys.0.join("sig"), told, "far-away", &list),
        Ok(true)
    );
    // The same once more, and a longer one.
    assert_eq!(ask(4, &hash("4")).0, Some(0));
    assert_eq!(ask(6, &hash("6")).0, Some(0));
    for (lines, head, why) in [(5, "5", "had 6 lines already"), (6, "x", "was another one")] {
        let (code, answer, told) = ask(lines, &hash(head));
        assert!(
            code == Some(10) && answer.is_empty() && told.contains(why),
            "{told}"
        );
    }
    let kept = std::fs::read_to_string(memory.join("c-1-1")).unwrap();
    assert_eq!(kept.lines().count(), 2, "{kept}");
    assert!(program(&words, "sign this").2.contains("not a statement"));
    std::fs::write(memory.join("c-1-1"), "nothing\n").unwrap();
    assert!(ask(7, &hash("7")).2.contains("cannot be read"));
    let gone = [
        "witness",
        "--by",
        "w",
        "--key",
        "/nowhere",
        "--memory",
        memory.to_str().unwrap(),
    ];
    let asked = Statement {
        case: "c-3-3".into(),
        ..stood(1, &hash("1"))
    };
    assert!(program(&gone, &asked.text()).2.contains("ssh-keygen: "));
    // What was not signed is not remembered.
    assert_eq!(std::fs::read_to_string(memory.join("c-3-3")).unwrap(), "");
    for wrong in [
        &gone[..5],
        &[&gone[..], &["more"]].concat(),
        &["witness", "-x"],
    ] {
        assert_eq!(program(wrong, "").0, Some(2));
    }
}

/// The code answers the cases that `lean/Check.lean` puts to the model.
fn asked(question: &str, answer: impl Fn(&Value) -> Value) {
    let all: Value = serde_json::from_str(include_str!("../../../tests/proof-cases.json")).unwrap();
    for case in all[question].as_array().unwrap() {
        assert_eq!(case["out"], answer(&case["in"]), "{question}: {case}");
    }
}

#[test]
fn a_verdict_is_that_of_its_model() {
    asked("verdict", |case| {
        let dir = folder();
        let number = |name: &str| case[name].as_u64().unwrap() as usize;
        // One line is a case that was only opened; the parts that can be harmed are then beside it.
        let mut all = entries();
        if number("lines") == 1 {
            all = vec![all[1].clone()];
        }
        let hashes = export(&dir.0, &all);
        if case["left_out"] == true {
            std::fs::remove_file(dir.0.join("objects").join(hash(LETTER))).unwrap();
            let left = r#"{"left_out":[{"id":"a1","why":"w"}],"#;
            change(&dir.0, "manifest.json", |t| t.replacen('{', left, 1));
        }
        if case["broken"] == true {
            change(&dir.0, "manifest.json", |t| {
                t.replace("\"lines\":", "\"lines\":7")
            });
        }
        let head = number("confirmed")
            .checked_sub(1)
            .map(|at| hashes[at].as_str());
        json!(verify(
            &dir.0,
            &Reference {
                head,
                signers: None
            }
        )
        .verdict()
        .word())
    });
}

#[test]
fn a_witness_signs_what_its_model_signs() {
    asked("signs", |case| {
        let past = case["past"].as_array().unwrap().iter();
        let past: String = past.map(|p| format!("{} {}\n", p[0], p[1])).collect();
        let lines = case["lines"].as_u64().unwrap() as usize;
        json!(weapon_verify::witness::against(&past, lines, &case["head"].to_string()).is_ok())
    });
}

/// The lab of the site answers the same cases, in `tests/site-suite.mjs`.
#[test]
fn the_export_lab_agrees() {
    let all: Value = serde_json::from_str(include_str!("../../../tests/lab-vectors.json")).unwrap();
    let keys = folder();
    let own = key(&keys.0, "own");
    let list = signers(&keys.0, "witness", &own);
    for case in all["export"].as_array().unwrap() {
        let (asked, dir) = (&case["in"], folder());
        let number = |name: &str| asked[name].as_u64().unwrap() as usize;
        let mut entries = entries();
        entries
            .extend((5..=20).map(|n| json!({ "what": "item", "of": { "id": format!("c{n}") } })));
        let hashes = export(&dir.0, &entries);
        if number("signed") > 0 {
            let head = &hashes[number("signed") - 1];
            sign(&dir.0, &own, &stood(number("signed"), head));
        }
        match asked["change"].as_str().unwrap() {
            "original" => std::fs::write(dir.0.join("objects").join(hash(LETTER)), "x").unwrap(),
            "line" => change(&dir.0, "journal.jsonl", |t| {
                let lines = t.split_inclusive('\n').enumerate();
                let one = |(n, line): (usize, &str)| match n + 1 == number("at") {
                    true => line.replace("\"item\"", "\"note\""),
                    false => line.into(),
                };
                lines.map(one).collect()
            }),
            "anew" => {
                entries[number("at") - 1]["what"] = json!("note");
                export(&dir.0, &entries);
            }
            "left" => {
                std::fs::remove_file(dir.0.join("objects").join(hash(LETTER))).unwrap();
                let left = r#"{"left_out":[{"id":"a1","why":"w"}],"#;
                change(&dir.0, "manifest.json", |t| t.replacen('{', left, 1));
            }
            _ => {}
        }
        if number("signed") == 0 {
            change(&dir.0, "manifest.json", |t| t.replace("[1]", "[]"));
        }
        let kind = &asked["reference"];
        let reference = Reference {
            head: (kind == "head").then(|| hashes[19].as_str()),
            signers: (kind == "key").then_some(list.as_path()),
        };
        let told = match verify(&dir.0, &reference).verdict() {
            Verdict::Holds => "holds",
            Verdict::Unknown => "unknown",
            Verdict::Broken => "broken",
        };
        assert_eq!(case["out"], told, "{case}");
    }
}

/// A file as large as a disk is refused before the memory is full.
#[test]
fn a_file_without_an_end_is_not_read_whole() {
    let dir = folder();
    export(&dir.0, &entries());
    let manifest = std::fs::File::options()
        .write(true)
        .open(dir.0.join("manifest.json"));
    manifest.unwrap().set_len((256 << 20) + 1).unwrap();
    let told = verify(&dir.0, &Reference::default());
    said(&told, Verdict::Broken, "it is too long");
}

/// What is missing on the machine of a witness or a recipient is named, and is no verdict.
#[test]
fn what_is_missing_is_named() {
    use std::io::Write;
    use std::process::Stdio;
    let (dir, keys) = (folder(), folder());
    let hashes = export(&dir.0, &entries());
    let own = key(&keys.0, "own");
    sign(&dir.0, &own, &stood(4, &hashes[3]));
    let list = signers(&keys.0, "witness", &own);
    let run = |words: &[&str], input: &[u8]| {
        let mut run = Command::new(env!("CARGO_BIN_EXE_weapon-verify"));
        run.args(words).env("PATH", "").stdin(Stdio::piped());
        let mut run = run
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = run.stdin.take().unwrap().write_all(input);
        let out = run.wait_with_output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let at = dir.0.to_str().unwrap();
    let told = run(&[at, "--signers", list.to_str().unwrap()], b"");
    assert!(told.contains("was not checked: ssh-keygen: "), "{told}");
    let witness = |memory: &Path, input: &[u8]| {
        let (own, memory) = (own.to_str().unwrap(), memory.to_str().unwrap());
        run(
            &["witness", "--by", "w", "--key", own, "--memory", memory],
            input,
        )
    };
    let asked = stood(4, &hashes[3]).text();
    let told = witness(&keys.0.join("memory"), asked.as_bytes());
    assert!(told.contains("ssh-keygen: "), "{told}");
    let told = witness(&own.join("below"), asked.as_bytes());
    assert!(told.contains("the memory "), "{told}");
    let told = witness(&keys.0.join("memory"), &[0xff]);
    assert!(told.contains("UTF-8"), "{told}");
    change(&dir.0, "manifest.json", |_| "{".into());
    let told = run(&["statement", at, "--by", "me"], b"");
    assert!(told.contains("EOF"), "{told}");
}
