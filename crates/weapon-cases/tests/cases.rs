//! A case from the first document to the report, on a disk, with constructed material only.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use serde_json::{json, Value};
use weapon_cases::case::{Entry, Method};
use weapon_cases::item::State;
use weapon_cases::journal::{hash, Journal};
use weapon_cases::pack::{self, Access, End, PACKS};
use weapon_cases::report::Language;
use weapon_cases::who::{By, Kind, Who};
use weapon_cases::{store, Artifact, Case, Cases, Item, Made, Opened, Outcome, Review, Run};

struct Shelf {
    root: PathBuf,
    cases: Cases,
}

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn shelf(name: &str) -> Shelf {
    let root = std::env::temp_dir().join(format!("weapon-cases-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    Shelf {
        cases: Cases::new(&root),
        root,
    }
}

fn opened(pack: &str) -> Opened {
    Opened {
        title: "Constructed case".into(),
        question: "What do the documents show?".into(),
        client: "Example Ltd".into(),
        synthetic: true,
        pack: Some(Method {
            id: pack.into(),
            version: 1,
        }),
        ..Default::default()
    }
}

fn artifact(name: &str) -> Artifact {
    serde_json::from_value(json!({ "name": name, "media": "text/plain", "source": "the client" }))
        .unwrap()
}

fn item(kind: &str, text: &str, facts: &[(&str, &str)], supports: &[&str]) -> Item {
    let facts: BTreeMap<_, _> = facts.iter().copied().collect();
    let told = json!({ "kind": kind, "text": text, "facts": facts, "supports": supports, "by": "an analyst" });
    serde_json::from_value(told).unwrap()
}

fn review(item: &str, to: State, supports: &[&str]) -> Review {
    let told = json!({ "item": item, "to": to, "by": "a reviewer", "why": "I read it", "supports": supports });
    serde_json::from_value(told).unwrap()
}

impl Shelf {
    fn open(&self, pack: &str) -> String {
        self.cases.open(opened(pack), "cli").unwrap().id
    }

    fn put(&self, id: &str, name: &str, text: &str) -> String {
        self.cases
            .add(id, artifact(name), text.as_bytes(), "cli")
            .unwrap()
            .id
    }

    fn say(
        &self,
        id: &str,
        kind: &str,
        text: &str,
        facts: &[(&str, &str)],
        supports: &[&str],
    ) -> Result<String, String> {
        self.cases.say(id, item(kind, text, facts, supports), "cli")
    }

    fn judge(&self, id: &str, item: &str, to: State, supports: &[&str]) -> Result<(), String> {
        self.cases.review(id, review(item, to, supports), "cli")
    }

    fn read(&self, id: &str) -> Case {
        self.cases.read(id).unwrap()
    }

    fn journal(&self, id: &str) -> PathBuf {
        self.root.join(id).join("journal.jsonl")
    }
}

const LETTER: &str =
    "Example Ltd confirms the contract.\nIt ends on 2027-06-30.\npassword: hunter2222\n";

#[test]
fn a_document_becomes_a_reviewed_report() {
    let shelf = shelf("whole");
    let id = shelf.open("compliance-evidence");
    let a = shelf.put(&id, "letter.txt", LETTER);
    let run = json!({ "tool": "a reader", "version": "1", "inputs": [a], "outcome": "partial",
        "began": store::now(), "ended": store::now(), "scope": "page 1", "limits": "Page 2 could not be read." });
    let run = shelf
        .cases
        .ran(&id, serde_json::from_value(run).unwrap(), "cli")
        .unwrap();
    let mut copy = artifact("letter.words");
    copy.made = Some(Made {
        from: vec![a.clone()],
        run,
    });
    let copy = shelf.cases.add(&id, copy, b"the words", "cli").unwrap().id;
    let q = shelf
        .say(
            &id,
            "requirement",
            "The contract has an end",
            &[("code", "4.2")],
            &[],
        )
        .unwrap();
    let s = shelf
        .say(
            &id,
            "assessment",
            "It has",
            &[("of", &q), ("result", "documented")],
            &["a1#L2"],
        )
        .unwrap();
    let f = shelf
        .say(
            &id,
            "finding",
            "The contract ends in June",
            &[],
            &["a1#L2", "a1#L3", &copy],
        )
        .unwrap();
    let d = shelf
        .say(
            &id,
            "decision",
            "The end is shown",
            &[("result", "decided")],
            &["a1#L2"],
        )
        .unwrap();
    let before = pack::progress(&shelf.read(&id));
    assert_eq!(
        (before.end, before.lacks.len()),
        (End::Open, 4),
        "{:?}",
        before.lacks
    );
    for one in [&s, &f, &d] {
        shelf.judge(&id, one, State::Confirmed, &[]).unwrap();
    }
    let case = shelf.read(&id);
    assert_eq!(pack::progress(&case).end, End::Answered);

    // A restart is only another reader: nothing is held in memory.
    let report = Cases::new(&shelf.root).report(&case, Language::En).unwrap();
    for wanted in [
        "A constructed example",
        "The question is answered",
        "supported by [a1#L2]: “It ends on 2027-06-30.”",
        "a part of the result only. Page 2 could not be read.",
        "made from a1 (a reader 1)",
        "## Method and its limits",
        &case.head,
    ] {
        assert!(report.text.contains(wanted), "{wanted}\n{}", report.text);
    }
    assert!(
        !report.text.contains("hunter2222") && !report.manifest.to_string().contains("hunter2222")
    );
    assert_eq!(report.manifest["text_sha256"], hash(report.text.as_bytes()));
    assert_eq!(report.manifest["end"], "answered");
    let czech = shelf.cases.report(&case, Language::Cs).unwrap();
    assert!(
        czech.text.contains("## Nálezy") && czech.text.contains("Vymyšlený příklad"),
        "{}",
        czech.text
    );
    assert!(!czech.text.contains("supported by"));
}

#[test]
fn a_statement_stands_on_what_is_there() {
    let shelf = shelf("cites");
    let id = shelf.open("reputation");
    shelf.put(&id, "letter.txt", LETTER);
    let say =
        |supports: &[&str]| shelf.say(&id, "claim", "It ends", &[("standing", "source")], supports);
    assert!(say(&[]).unwrap_err().contains("needs `supports`"));
    assert!(say(&["a1#L9"]).unwrap_err().contains("has 3 lines"));
    assert!(say(&["a7"]).unwrap_err().contains("no artifact `a7`"));
    // Another case is another shelf: its artifacts are not those of this one.
    let other = shelf.open("reputation");
    let own = item("claim", "It ends", &[("standing", "source")], &["a1#L2"]);
    assert!(shelf
        .cases
        .say(&other, own, "cli")
        .unwrap_err()
        .contains("no artifact `a1`"));
    assert_eq!(say(&["a1#L2"]).unwrap(), "c1");
    for (kind, text, why) in [
        ("rumour", "x", "no kind"),
        ("question", " ", "`text` is empty"),
    ] {
        assert!(shelf
            .say(&id, kind, text, &[], &[])
            .unwrap_err()
            .contains(why));
    }
}

#[test]
fn the_same_import_twice_is_one_artifact() {
    let shelf = shelf("again");
    let id = shelf.open("extortion");
    let first = shelf
        .cases
        .add(&id, artifact("mail.eml"), b"From: x", "cli")
        .unwrap();
    let again = shelf
        .cases
        .add(&id, artifact("mail.eml"), b"From: x", "cli")
        .unwrap();
    assert_eq!(
        (first.again, again.again, &first.id),
        (false, true, &again.id)
    );
    // From elsewhere it is a second one, and the bytes are kept once.
    let mut other = artifact("mail.eml");
    other.source = "the police".into();
    assert_eq!(
        shelf.cases.add(&id, other, b"From: x", "cli").unwrap().id,
        "a2"
    );
    assert_eq!(
        std::fs::read_dir(shelf.root.join(&id).join("objects"))
            .unwrap()
            .count(),
        1
    );

    let refused = |change: fn(&mut Artifact), bytes: &[u8]| {
        let mut one = artifact("x");
        change(&mut one);
        shelf.cases.add(&id, one, bytes, "cli").unwrap_err()
    };
    assert!(refused(|_| (), b"").contains("0"));
    assert!(refused(|a| a.source.clear(), b"x").contains("`source` is empty"));
    assert!(refused(|a| a.acquired = Some("soon".into()), b"x").contains("`acquired`"));
    assert!(refused(
        |a| a.made = Some(Made {
            from: vec![],
            run: "x1".into()
        }),
        b"x"
    )
    .contains("no run `x1`"));
    let run = |change: fn(&mut Value)| {
        let mut run = json!({ "tool": "t", "version": "1", "inputs": ["a1"], "outcome": "nothing_found",
            "began": "2026-12-31", "ended": "2026-12-31" });
        change(&mut run);
        shelf
            .cases
            .ran(&id, serde_json::from_value::<Run>(run).unwrap(), "cli")
    };
    assert_eq!(run(|_| ()).unwrap(), "x1");
    assert!(run(|r| r["ended"] = "late".into())
        .unwrap_err()
        .contains("`ended`"));
    assert!(run(|r| r["inputs"] = json!(["a9"]))
        .unwrap_err()
        .contains("a9"));
    assert!(run(|r| r["tool"] = "".into())
        .unwrap_err()
        .contains("`tool`"));
    assert!(refused(
        |a| a.made = Some(Made {
            from: vec!["a9".into()],
            run: "x1".into()
        }),
        b"x"
    )
    .contains("a9"));
    assert_eq!(shelf.read(&id).run("x1").unwrap().outcome, Outcome::Nothing);
}

#[test]
fn a_correction_keeps_what_it_corrects() {
    let shelf = shelf("corrected");
    let id = shelf.open("reputation");
    shelf.put(&id, "letter.txt", LETTER);
    let claim = |text: &str, old: Option<&str>| {
        let mut one = item("claim", text, &[("standing", "source")], &["a1#L2"]);
        one.replaces = old.map(Into::into);
        shelf.cases.say(&id, one, "cli")
    };
    claim("It ends in May", None).unwrap();
    shelf.judge(&id, "c1", State::Confirmed, &[]).unwrap();
    assert!(shelf
        .judge(&id, "c1", State::Rejected, &[])
        .unwrap_err()
        .contains("`replaces`"));
    assert_eq!(claim("It ends in June", Some("c1")).unwrap(), "c2");
    assert!(claim("again", Some("c1"))
        .unwrap_err()
        .contains("replaced by `c2` already"));
    assert!(shelf
        .judge(&id, "c1", State::Rejected, &[])
        .unwrap_err()
        .contains("review that one"));
    let mut other = item("question", "?", &[], &[]);
    other.replaces = Some("c2".into());
    assert!(shelf
        .cases
        .say(&id, other, "cli")
        .unwrap_err()
        .contains("is a claim and no question"));
    let case = shelf.read(&id);
    assert_eq!(case.of_kind("claim").count(), 1);
    assert_eq!(case.item("c1").unwrap().state, State::Confirmed);
    let text = shelf.cases.report(&case, Language::En).unwrap().text;
    assert!(
        text.contains("**c1** It ends in May *(confirmed → c2)*"),
        "{text}"
    );
}

#[test]
fn a_shared_name_stays_a_candidate() {
    let shelf = shelf("names");
    let id = shelf.open("company-before-signing");
    shelf.put(
        &id,
        "register.txt",
        "J. Example, director\nJ. Example, bankrupt\n",
    );
    for line in ["a1#L1", "a1#L2"] {
        shelf
            .say(&id, "entity", "J. Example", &[("type", "person")], &[line])
            .unwrap();
    }
    let join = |basis: &str| {
        let facts = [
            ("from", "e1"),
            ("to", "e2"),
            ("relation", "same_as"),
            ("standing", "candidate"),
            ("basis", basis),
        ];
        shelf
            .say(&id, "relation", "Perhaps one person", &facts, &["a1#L1-2"])
            .unwrap()
    };
    let name = join("name");
    assert!(shelf
        .judge(&id, &name, State::Confirmed, &[])
        .unwrap_err()
        .contains("strangers"));
    shelf.judge(&id, &name, State::Undecided, &[]).unwrap();
    shelf
        .judge(&id, &join("identifier"), State::Confirmed, &[])
        .unwrap();
}

/// Only what is named is read again, and everything when nothing is named.
#[test]
fn a_verification_reads_what_it_names() {
    let shelf = shelf("verified");
    let id = shelf.open("recovery");
    let (good, bad) = (
        shelf.put(&id, "good.txt", "good\n"),
        shelf.put(&id, "bad.txt", "bad\n"),
    );
    let objects = std::fs::read_dir(shelf.root.join(&id).join("objects")).unwrap();
    for object in objects.map(|one| one.unwrap().path()) {
        if std::fs::read(&object).unwrap() == b"bad\n" {
            std::fs::write(object, "worse\n").unwrap();
        }
    }
    let verify = |named: &[&String]| {
        let told = json!({ "act": "verified", "artifacts": named, "by": "Ann", "why": "Before the handover" });
        let entry = serde_json::from_value(told).unwrap();
        shelf.cases.handle(&id, entry, "cli")
    };
    assert!(verify(&[&good]).is_ok());
    for named in [&[&bad][..], &[&good, &bad], &[]] {
        assert!(verify(named).unwrap_err().contains("its hash differs"));
    }
}

#[test]
fn an_action_is_verified_by_evidence_only() {
    let shelf = shelf("actions");
    let id = shelf.open("recovery");
    shelf.put(&id, "restore.log", "restored 10 of 10\nchecked\n");
    let m = shelf
        .say(
            &id,
            "action",
            "Restore the mail",
            &[("owner", "the client's IT")],
            &[],
        )
        .unwrap();
    assert!(Case::is_open(shelf.read(&id).item(&m).unwrap()));
    let why = shelf
        .judge(&id, &m, State::Verified, &["a1#L2"])
        .unwrap_err();
    assert!(
        why.contains("draft and cannot become verified; it leads to rejected, reviewed, cancelled"),
        "{why}"
    );
    shelf.judge(&id, &m, State::Reviewed, &[]).unwrap();
    shelf.judge(&id, &m, State::Authorized, &[]).unwrap();
    assert!(shelf
        .judge(&id, &m, State::Performed, &[])
        .unwrap_err()
        .contains("a place that shows it"));
    shelf.judge(&id, &m, State::Performed, &["a1#L1"]).unwrap();
    shelf.judge(&id, &m, State::Unverified, &[]).unwrap();
    shelf.judge(&id, &m, State::Verified, &["a1#L2"]).unwrap();
    let case = shelf.read(&id);
    assert!(!Case::is_open(case.item(&m).unwrap()));
    let text = shelf.cases.report(&case, Language::En).unwrap().text;
    assert!(
        text.contains("carried out and verified") && text.contains("shown by [a1#L2]: “checked”"),
        "{text}"
    );
    let blank: Review =
        serde_json::from_value(json!({ "item": m, "to": "failed", "by": "", "why": "x" })).unwrap();
    assert!(shelf
        .cases
        .review(&id, blank, "cli")
        .unwrap_err()
        .contains("`by`"));
    assert!(shelf
        .judge(&id, "m9", State::Reviewed, &[])
        .unwrap_err()
        .contains("no item `m9`"));
}

#[test]
fn not_knowing_is_a_result() {
    let shelf = shelf("undecided");
    let id = shelf.open("suspected-leak");
    shelf.put(&id, "audit.jsonl", "{\"opened\":\"list.xlsx\"}\n");
    let d = shelf.say(
        &id,
        "decision",
        "The export ends before the sale",
        &[("result", "cannot_decide")],
        &["a1#L1"],
    );
    shelf
        .judge(&id, &d.unwrap(), State::Confirmed, &[])
        .unwrap();
    // Not without saying what is not known.
    assert_eq!(pack::progress(&shelf.read(&id)).end, End::Open);
    shelf
        .say(&id, "question", "Who downloaded it after March?", &[], &[])
        .unwrap();
    let case = shelf.read(&id);
    assert_eq!(pack::progress(&case).end, End::CannotDecide);
    let text = shelf.cases.report(&case, Language::Cs).unwrap().text;
    assert!(
        text.contains("Z dostupných podkladů nelze rozhodnout") && text.contains("## Co chybí"),
        "{text}"
    );
    // Nor when another decision says the opposite.
    let d = shelf
        .say(
            &id,
            "decision",
            "It left",
            &[("result", "decided")],
            &["a1#L1"],
        )
        .unwrap();
    shelf.judge(&id, &d, State::Confirmed, &[]).unwrap();
    let both = pack::progress(&shelf.read(&id));
    assert!(both.end == End::Open && both.lacks.iter().any(|l| l.contains("contradict")));
}

#[test]
fn events_stand_in_the_order_of_time() {
    let shelf = shelf("time");
    let id = shelf.open("taken-over-account");
    shelf.put(&id, "audit.txt", "a\nb\n");
    shelf
        .say(
            &id,
            "event",
            "later",
            &[("at", "2026-05-02T01:30:00+02:00")],
            &["a1#L1"],
        )
        .unwrap();
    shelf
        .say(
            &id,
            "event",
            "earlier",
            &[("at", "2026-05-01T23:00:00Z")],
            &["a1#L2"],
        )
        .unwrap();
    let case = shelf.read(&id);
    let order: Vec<_> = case
        .timeline()
        .iter()
        .map(|e| e.item.text.clone())
        .collect();
    assert_eq!(order, ["earlier", "later"]);
    // The zone stays as the source wrote it.
    assert!(shelf
        .cases
        .report(&case, Language::En)
        .unwrap()
        .text
        .contains("+02:00 · later"));
}

#[test]
fn what_was_changed_behind_weapon_shows() {
    let shelf = shelf("changed");
    let id = shelf.open("extortion");
    shelf.put(&id, "mail.txt", "pay\n");
    let case = shelf.read(&id);
    let object = shelf
        .root
        .join(&id)
        .join("objects")
        .join(&case.artifacts[0].sha256);
    std::fs::write(&object, "do not pay\n").unwrap();
    assert!(shelf
        .cases
        .bytes(&case, "a1")
        .unwrap_err()
        .contains("its hash differs"));
    assert!(shelf.cases.report(&case, Language::En).is_err());
    std::fs::remove_file(&object).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", &object).unwrap();
    assert!(shelf
        .cases
        .bytes(&case, "a1")
        .unwrap_err()
        .contains("not a file"));

    let journal = shelf.journal(&id);
    let text = std::fs::read_to_string(&journal).unwrap();
    std::fs::write(&journal, text.replacen("Example Ltd", "Another Ltd", 1)).unwrap();
    assert!(shelf
        .cases
        .read(&id)
        .unwrap_err()
        .contains("line 2: it does not follow"));
    // It hides no other case.
    let other = shelf.open("extortion");
    let all = shelf.cases.all().unwrap();
    assert_eq!(
        (
            all.len(),
            all[0].0.as_str(),
            all[0].1.is_ok(),
            all[1].1.is_err()
        ),
        (2, other.as_str(), true, true)
    );
    std::fs::write(&journal, text.replacen("\"version\":2", "\"version\":3", 1)).unwrap();
    assert!(shelf
        .cases
        .read(&id)
        .unwrap_err()
        .contains("knows forms up to 2"));
    for wrong in ["nothing\n", "{\"version\":1}\n"] {
        std::fs::write(&journal, wrong).unwrap();
        assert!(shelf.cases.read(&id).unwrap_err().contains("line 1: "));
    }
    std::fs::remove_file(&journal).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", &journal).unwrap();
    assert!(shelf.cases.read(&id).unwrap_err().contains("is not a file"));
}

/// A crash leaves a part of a line. Nobody was told that it stands, so the next line takes its place.
#[test]
fn a_line_cut_by_a_crash_was_never_said() {
    let shelf = shelf("crash");
    let id = shelf.open("extortion");
    let journal = shelf.journal(&id);
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&journal)
        .unwrap();
    file.write_all(b"{\"n\":2,\"version\":1,\"pr").unwrap();
    assert_eq!(shelf.read(&id).lines, 1);
    shelf.put(&id, "a", "b");
    assert_eq!(shelf.read(&id).lines, 2);
    let held = Journal::open(&journal).unwrap();
    assert!(matches!(held.lines[1].entry, Entry::Artifact(_)));
    // Who holds it keeps the others out, and they say so in the end.
    assert!(shelf.cases.read(&id).unwrap_err().contains("journal"));
}

#[test]
fn two_writers_lose_nothing() {
    let shelf = shelf("writers");
    let id = shelf.open("extortion");
    std::thread::scope(|all| {
        for who in 0..4 {
            let (shelf, id) = (&shelf, &id);
            all.spawn(move || {
                (0..5)
                    .for_each(|n| drop(shelf.put(id, &format!("{who}-{n}"), &format!("{who} {n}"))))
            });
        }
    });
    let mut ids: Vec<_> = shelf
        .read(&id)
        .artifacts
        .into_iter()
        .map(|a| a.id)
        .collect();
    ids.dedup();
    assert_eq!(ids.len(), 20);
}

/// The disk refuses: what was asked for is told as not done, and nothing half made stays behind.
#[test]
fn what_the_disk_refuses_is_told() {
    let shelf = shelf("refused");
    let id = shelf.open("extortion");
    let objects = shelf.root.join(&id).join("objects");
    std::fs::create_dir_all(objects.join(hash(b"x")).join("full")).unwrap();
    let told = shelf.cases.add(&id, artifact("x"), b"x", "cli");
    assert!(told.err().unwrap().contains("the artifact was not written"));
    assert_eq!(std::fs::read_dir(&objects).unwrap().count(), 1);
    assert!(shelf.read(&id).artifacts.is_empty());
    std::fs::create_dir_all(shelf.root.join(format!(".{id}")).join("full")).unwrap();
    let told = shelf.cases.forget(&id).unwrap_err();
    assert!(told.contains("the case was not deleted whole"), "{told}");
    assert_eq!(shelf.read(&id).id, id);
}

#[test]
fn a_case_is_deleted_whole_and_only_by_its_id() {
    let shelf = shelf("forget");
    assert_eq!(shelf.cases.all().unwrap().len(), 0);
    let id = shelf.open("extortion");
    shelf.put(&id, "mail.txt", "pay\n");
    for wrong in ["", "..", "c-1", "c-1-", "c-1-1/..", "objects"] {
        assert_eq!(shelf.cases.forget(wrong).unwrap_err(), "no such case");
        assert!(shelf.cases.add(wrong, artifact("x"), b"x", "cli").is_err());
    }
    shelf.cases.forget(&id).unwrap();
    assert!(shelf.cases.read(&id).is_err());
    assert_eq!(std::fs::read_dir(&shelf.root).unwrap().count(), 0);

    let mut kept = opened("extortion");
    kept.keep_days = Some(30);
    let case = shelf.cases.open(kept, "cli").unwrap();
    let now = chrono::Utc::now();
    assert!(!store::is_due(&case, now) && store::is_due(&case, now + chrono::Duration::days(31)));
    let mut empty = opened("extortion");
    empty.client.clear();
    assert!(shelf
        .cases
        .open(empty, "cli")
        .unwrap_err()
        .contains("`client`"));
}

#[test]
fn a_shelf_that_is_no_folder_is_told() {
    let shelf = shelf("file");
    std::fs::write(&shelf.root, "x").unwrap();
    assert!(shelf
        .cases
        .open(opened("extortion"), "cli")
        .unwrap_err()
        .contains("no case in"));
    assert!(shelf.cases.all().unwrap_err().contains("the cases in"));
    let nowhere = Cases::new(shelf.root.join("a/b"));
    assert!(nowhere.open(opened("extortion"), "cli").is_err());
    std::fs::remove_file(&shelf.root).unwrap();
}

/// The file was written by the first weapon that had cases. Whatever its form becomes, it has to be read
/// with all its places, and its report has to name the state it was made from.
#[test]
fn a_case_of_the_first_form_is_read_for_ever() {
    let shelf = shelf("first");
    let from = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/form-1");
    let id = "c-1798700000000000-10000";
    let to = shelf.root.join(id);
    std::fs::create_dir_all(to.join("objects")).unwrap();
    std::fs::copy(from.join("journal.jsonl"), to.join("journal.jsonl")).unwrap();
    for object in std::fs::read_dir(from.join("objects")).unwrap() {
        let object = object.unwrap();
        std::fs::copy(object.path(), to.join("objects").join(object.file_name())).unwrap();
    }
    let case = shelf.read(id);
    assert_eq!(case.head, include_str!("form-1/head").trim());
    assert_eq!(pack::progress(&case).end, End::Answered);
    let text = shelf.cases.report(&case, Language::En).unwrap().text;
    assert!(
        text.contains("supported by [a1#L2]: “The backup was restored on 2026-05-04.”"),
        "{text}"
    );
}

#[test]
fn every_service_can_be_followed() {
    assert_eq!(PACKS.len(), 10);
    for one in PACKS.iter() {
        assert_eq!(PACKS.iter().filter(|p| p.id == one.id).count(), 1);
        let texts = [&one.title, &one.question, &one.output, &one.limits]
            .into_iter()
            .chain(one.steps.iter().map(|s| &s.about));
        assert!(
            texts
                .into_iter()
                .all(|t| !t.en.is_empty() && !t.cs.is_empty() && t.en != t.cs),
            "{}",
            one.id
        );
        // Each ends with a decision that a person judged, and starts from what was handed over.
        assert!(
            one.steps[0].holds == "original" && one.steps.last().unwrap().holds == "decision",
            "{}",
            one.id
        );
        for step in &one.steps {
            let own = ["original", "derived", "source"].contains(&step.holds.as_str());
            assert!(
                own || weapon_cases::item::kind(&step.holds).is_ok(),
                "{}: {}",
                one.id,
                step.holds
            );
            assert_eq!(
                one.steps.iter().filter(|s| s.id == step.id).count(),
                1,
                "{}: {}",
                one.id,
                step.id
            );
            for (name, value) in step.having.iter().filter(|_| !own) {
                let fact = weapon_cases::item::kind(&step.holds)
                    .unwrap()
                    .facts
                    .iter()
                    .find(|f| f.name == name);
                let weapon_cases::item::Holds::OneOf(all) = fact.unwrap().holds else {
                    panic!("{name}")
                };
                assert!(all.contains(&value.as_str()), "{value}");
            }
        }
    }
    // A register names only those that stand before it, so the way through them never turns in a circle.
    for one in PACKS.iter() {
        let mut before = Vec::new();
        for register in &one.registers {
            let (id, at) = (&register.id, &one.id);
            for text in [
                &register.name,
                &register.asked_by,
                &register.shows,
                &register.hides,
            ] {
                assert!(
                    !text.en.is_empty() && !text.cs.is_empty() && text.en != text.cs,
                    "{at}: {id}"
                );
            }
            assert!(
                register.href.is_empty() || register.href.starts_with("https://"),
                "{at}: {id}"
            );
            assert!(
                register.after.iter().all(|a| before.contains(&a)),
                "{at}: {id}"
            );
            assert!(!before.contains(&id), "{at}: {id} stands there twice");
            // What no case keeps cannot be asked for by it.
            assert!(
                register.access != Access::Shown || register.optional,
                "{at}: {id}"
            );
            before.push(id);
        }
    }
    assert!(pack::pack("nothing")
        .unwrap_err()
        .contains("company-before-signing"));
}

/// weapon asks nobody here, so what a person says of a source is kept with who said it.
#[test]
fn a_source_that_did_not_answer_is_told_from_one_without_a_record() {
    let shelf = shelf("sources");
    let id = shelf.open("company-before-signing");
    assert_eq!(shelf.read(&id).together(), None);
    let a = shelf.put(&id, "answer.txt", "No record.\n");
    let asked = |source: &str, outcome: &str, inputs: &[&str]| {
        let run = json!({ "tool": source, "version": "", "inputs": inputs, "outcome": outcome, "by": "an analyst",
            "began": "2026-12-31", "ended": "2026-12-31", "scope": "company 00000000", "limits": "Only companies in force." });
        shelf
            .cases
            .ran(&id, serde_json::from_value(run).unwrap(), "cli")
    };
    let done = || {
        let steps = pack::progress(&shelf.read(&id)).steps;
        steps.iter().any(|s| s.id == "sources" && s.done)
    };
    // What a reader of weapon did is no source that was asked.
    let run = json!({ "tool": "weapon table", "version": "1", "inputs": [a], "outcome": "nothing_found",
        "began": "2026-12-31", "ended": "2026-12-31", "limits": "The export covers one day." });
    shelf
        .cases
        .ran(&id, serde_json::from_value(run).unwrap(), "cli")
        .unwrap();
    assert!(!done());

    // A whole answer has to be there; a silence has nothing to show.
    let why = asked("Register A", "nothing_found", &[]).unwrap_err();
    assert!(why.contains("`answers`"), "{why}");
    asked("Register A", "nothing_found", &[&a]).unwrap();
    asked("Register B", "unavailable", &[]).unwrap();
    assert!(done());
    let told = |language| shelf.cases.report(&shelf.read(&id), language).unwrap().text;
    let text = told(Language::En);
    assert_eq!(shelf.read(&id).together(), Some(Outcome::Partial));
    for wanted in [
        "## Sources asked",
        "Register A: company 00000000. finished, no matching record in the named scope [a1]; asked by an analyst, 2026-12-31. Only companies in force.",
        "Register B: company 00000000. the source did not answer",
        "Not every source answered in full.",
        "weapon table : The export covers one day.",
    ] {
        assert!(text.contains(wanted), "{wanted}: {text}");
    }
    // Asked again, the last answer counts, and the silence stays in the journal.
    asked("Register B", "nothing_found", &[&a]).unwrap();
    assert_eq!(shelf.read(&id).together(), Some(Outcome::Nothing));
    assert!(told(Language::Cs).contains("žádný odpovídající záznam nemá"));
    asked("Register B", "found", &[&a]).unwrap();
    assert!(told(Language::En).contains("at least one has a record"));
    assert_eq!(
        (shelf.read(&id).sources().len(), shelf.read(&id).runs.len()),
        (2, 5)
    );
}

/// The two of a couple are two questions to each register, and a forgotten one keeps the case open.
#[test]
fn a_register_is_asked_about_each_of_the_two() {
    let shelf = shelf("registers");
    let id = shelf.open("before-marriage");
    let a = shelf.put(&id, "answer.txt", "No record.\n");
    let asked = |source: &str, person: &str, outcome: &str| {
        let whole = ["found", "nothing_found"].contains(&outcome);
        let inputs: &[&str] = if whole { &[&a] } else { &[] };
        let run = json!({ "tool": source, "version": "", "inputs": inputs, "outcome": outcome, "by": "an analyst",
            "began": "2026-12-31", "ended": "2026-12-31", "scope": person, "limits": "" });
        shelf
            .cases
            .ran(&id, serde_json::from_value(run).unwrap(), "cli")
    };
    let stood = |register: &str| {
        let progress = pack::progress(&shelf.read(&id));
        let one = progress.registers.into_iter().find(|r| r.id == register);
        let one = one.unwrap();
        let lacks = progress.lacks.contains(&format!("register `{register}`"));
        (one.have, one.done, one.outcome, lacks)
    };
    assert_eq!(stood("insolvency"), (0, false, None, true));
    asked("insolvency", "A", "nothing_found").unwrap();
    // The same question again is no second person.
    asked("insolvency", "A", "nothing_found").unwrap();
    assert_eq!(
        stood("insolvency"),
        (1, false, Some(Outcome::Nothing), true)
    );
    let report = |language| {
        let case = shelf.read(&id);
        shelf.cases.report(&case, language).unwrap()
    };
    assert!(report(Language::En)
        .text
        .contains("- Insolvency register: not asked for everyone (1/2)"));
    // By its name in the other language, and silent: it was asked, and nothing is not what it says.
    asked(" insolvenční rejstřík", "B", "unavailable").unwrap();
    assert_eq!(
        stood("insolvency"),
        (2, true, Some(Outcome::Partial), false)
    );
    let told = report(Language::Cs);
    assert!(!told.text.contains("Insolvenční rejstřík: dotaz nebyl"));
    assert_eq!(told.manifest["registers"][1]["outcome"], "partial");
    for person in ["A", "B"] {
        asked("trades", person, "unavailable").unwrap();
    }
    assert_eq!(
        stood("trades"),
        (2, true, Some(Outcome::Unavailable), false)
    );
    // A register that only some need holds nothing up.
    assert_eq!(stood("vat"), (0, false, None, false));
    // Convictions stay between the two, by every name of the register.
    for name in ["criminal", "Criminal records", "Rejstřík trestů"] {
        let why = asked(name, "A", "nothing_found").unwrap_err();
        assert!(why.contains("show it to each other"), "{why}");
    }
    // Elsewhere the name means nothing.
    assert!(pack::progress(&shelf.read(&shelf.open("recovery")))
        .registers
        .is_empty());
}

/// A line of a key alone, and a token that was cut, have no known form. They are looked for in the whole text.
#[test]
fn a_secret_leaves_in_no_line_and_in_no_cut() {
    let shelf = shelf("secret-lines");
    let id = shelf.open("suspected-leak");
    let token = format!("ghp_{}", "A1b2".repeat(10));
    // The excerpt ends inside the token.
    let long = format!("{} {token}", "x".repeat(580));
    let key = "-----BEGIN PRIVATE KEY-----\nQUJDREVG\nR0hJSktM\n-----END PRIVATE KEY-----";
    let a = shelf.put(&id, "dump.txt", &format!("{key}\n{long}\nthe end\n"));
    for line in 2..=6 {
        let place = format!("{a}#L{line}");
        shelf
            .say(&id, "observation", "It is there", &[], &[&place])
            .unwrap();
    }
    let made = shelf.cases.report(&shelf.read(&id), Language::En).unwrap();
    for secret in ["QUJDREVG", "R0hJSktM", "ghp_"] {
        assert!(!made.text.contains(secret), "{secret}: {}", made.text);
    }
    // Every line keeps its number.
    assert!(made.text.contains("“the end”"), "{}", made.text);
}

/// An empty journal in the place of a lost one would show a case that never held anything.
#[test]
fn a_journal_that_is_gone_is_an_error() {
    let shelf = shelf("gone");
    let id = shelf.open("extortion");
    std::fs::remove_file(shelf.journal(&id)).unwrap();
    assert!(shelf.cases.read(&id).unwrap_err().contains("journal"));
    assert!(shelf.say(&id, "question", "Who?", &[], &[]).is_err());
    assert!(!shelf.journal(&id).exists());
    assert!(shelf.cases.all().unwrap()[0].1.is_err());
}

/// The report says whether two verified persons looked, one did twice, or nobody can tell.
#[test]
fn a_report_tells_whose_eyes_saw_a_finding() {
    let shelf = shelf("eyes");
    let id = shelf.open("compliance-evidence");
    shelf.put(&id, "letter.txt", LETTER);
    let person = |id: &str| Who {
        id: id.into(),
        kind: Kind::Person,
        acts_for: None,
    };
    let (ann, ben) = (person("ann"), person("ben"));
    let by = |who| By { door: "cli", who };
    for reviewer in [Some(&ben), Some(&ann), None] {
        let new = item("finding", "It ends in June", &[], &["a1#L2"]);
        let one = shelf.cases.say(&id, new, by(Some(&ann))).unwrap();
        let read = review(&one, State::Confirmed, &[]);
        shelf.cases.review(&id, read, by(reviewer)).unwrap();
    }
    let told = |language| {
        let report = shelf.cases.report(&shelf.read(&id), language).unwrap();
        serde_json::to_string(&report).unwrap()
    };
    let (en, cs) = (told(Language::En), told(Language::Cs));
    assert!(en.contains("verified as another person than the author"));
    assert!(en.contains("verified as the author"));
    assert!(en.contains("the name is not verified"));
    assert!(cs.contains("ověřeno jako jiná osoba než autor"));
}

/// An export that was cut off is begun again, and one of another past is not written.
#[test]
fn an_export_is_whole_or_is_not_there() {
    let shelf = shelf("export");
    let id = shelf.open("compliance-evidence");
    shelf.put(&id, "letter.txt", LETTER);
    let mut case = shelf.read(&id);
    let name = format!("{}-{}", case.lines, &case.head[..12]);
    let exports = shelf.root.join(&id).join("exports");
    let cut = exports.join(format!(".{name}"));
    std::fs::create_dir_all(&cut).unwrap();
    std::fs::write(cut.join("half"), "a").unwrap();
    let made = shelf.cases.export(&case, &BTreeMap::new()).unwrap();
    assert_eq!(made, exports.join(name));
    assert!(!cut.exists() && !made.join("half").exists());
    case.head = hash(b"another past");
    let why = shelf.cases.export(&case, &BTreeMap::new()).unwrap_err();
    assert!(why.contains("not the one that was read"), "{why}");
    std::fs::remove_file(shelf.journal(&id)).unwrap();
    let why = shelf.cases.export(&case, &BTreeMap::new()).unwrap_err();
    assert!(why.starts_with("the journal: "), "{why}");
}
