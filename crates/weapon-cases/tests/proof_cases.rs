//! The code answers the cases that `lean/Check.lean` puts to the model of a case.

use std::collections::BTreeMap;

use serde_json::{json, Value};
use weapon_cases::case::{Dated, Judged};
use weapon_cases::image::{copied_from, judge, Agrees, Hashes, Seen};
use weapon_cases::item::{Course, State};
use weapon_cases::who::Eyes;
use weapon_cases::{outcome, pack, Case, Item, Outcome, Review};

/// Put every case of one question to `answer`.
fn asked(question: &str, answer: impl Fn(&Value) -> Value) {
    let all: Value = serde_json::from_str(include_str!("../../../tests/proof-cases.json")).unwrap();
    for case in all[question].as_array().unwrap() {
        assert_eq!(case["out"], answer(&case["in"]), "{question}: {case}");
    }
}

fn state(word: &Value) -> State {
    serde_json::from_value(word.clone()).unwrap()
}

#[test]
fn a_review_leads_where_its_model_says() {
    asked("review", |case| {
        let course = if case["action"] == true {
            Course::Action
        } else {
            Course::Statement
        };
        state(&case["from"])
            .leads_to(state(&case["to"]), course)
            .into()
    });
    // The last state stands first.
    asked("went", |case| {
        let way: Vec<_> = case["way"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .map(state)
            .collect();
        let steps = way
            .windows(2)
            .all(|two| two[0].leads_to(two[1], Course::Action));
        (way.first() == Some(&State::Draft) && steps).into()
    });
}

#[test]
fn several_runs_say_together_what_their_model_says() {
    asked("together", |case| {
        let all: Vec<Outcome> = serde_json::from_value(case["all"].clone()).unwrap();
        let told = outcome::together(&all);
        json!({ "whole": told.is_whole(), "found": told == Outcome::Found })
    });
}

/// The lab of the site answers the same cases, in `tests/site-suite.mjs`.
#[test]
fn the_cases_lab_agrees() {
    let all: Value = serde_json::from_str(include_str!("../../../tests/lab-vectors.json")).unwrap();
    for case in all["cases"].as_array().unwrap() {
        let runs: Vec<Outcome> = serde_json::from_value(case["in"].clone()).unwrap();
        assert_eq!(json!(outcome::together(&runs)), case["out"], "{case}");
    }
}

fn said(kind: &str, id: &str, facts: &[(&str, &str)], state: State) -> Judged {
    let facts: BTreeMap<_, _> = facts
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let item: Item = serde_json::from_value(
        json!({ "id": id, "kind": kind, "text": "x", "by": "b", "facts": facts }),
    )
    .unwrap();
    let review: Review =
        serde_json::from_value(json!({ "item": id, "to": state, "by": "b", "why": "w" })).unwrap();
    Judged {
        item,
        at: String::new(),
        who: None,
        state,
        reviews: vec![Dated {
            at: String::new(),
            who: None,
            eyes: Eyes::Unknown,
            review,
        }],
        replaced_by: None,
    }
}

#[test]
fn a_case_ends_as_its_model_says() {
    asked("ending", |case| {
        let is = |name: &str| case[name] == true;
        let mut of = Case::default();
        // The service asks for a measure at least, so without one a step is left.
        of.opened.pack = Some(
            pack::pack("own-exposure")
                .map(|p| weapon_cases::case::Method {
                    id: p.id.clone(),
                    version: p.version,
                })
                .unwrap(),
        );
        if case["left"] == 0 {
            let artifact = json!({ "id": "a1", "name": "n", "media": "m", "source": "s" });
            of.artifacts.push(serde_json::from_value(artifact).unwrap());
            of.items.push(said(
                "entity",
                "e1",
                &[("type", "service")],
                State::Confirmed,
            ));
            of.items.push(said("finding", "f1", &[], State::Confirmed));
            of.items
                .push(said("action", "m1", &[("owner", "o")], State::Reviewed));
        }
        // The step of the decision itself is done by either of them, so it is never the one that is left.
        for (name, id, result) in [
            ("decided", "d1", "decided"),
            ("cannot_decide", "d2", "cannot_decide"),
        ] {
            if is(name) {
                of.items.push(said(
                    "decision",
                    id,
                    &[("result", result)],
                    State::Confirmed,
                ));
            }
        }
        if is("asks") {
            of.items.push(said("question", "u1", &[], State::Draft));
        }
        json!(pack::progress(&of).end)
    });
}

#[test]
fn whose_eyes_a_review_had_is_what_the_model_says() {
    use weapon_cases::who::{eyes, Kind, Who};
    let who = |word: &Value| {
        let (kind, n) = word.as_str().unwrap().split_once(' ')?;
        let (kind, id, acts_for) = match kind {
            "person" => (Kind::Person, n.into(), None),
            "agent" => (Kind::Agent, "3".into(), Some(n.into())),
            _ => (Kind::Service, n.into(), None),
        };
        Some(Who { id, kind, acts_for })
    };
    asked("eyes", |case| {
        json!(eyes(
            who(&case["wrote"]).as_ref(),
            who(&case["reviewed"]).as_ref()
        ))
    });
}

#[test]
fn an_image_is_judged_as_its_model_says() {
    asked("image", |case| {
        let is = |name: &str| case[name] == true;
        let verdict = judge(Seen {
            refused: is("refused"),
            read: is("read"),
            stored: is("stored"),
            same: is("same"),
            errors: is("errors"),
            success: is("success"),
        });
        let copied = |reference: &Agrees| {
            let content = Hashes {
                sha256: Some("h".into()),
                ..Hashes::default()
            };
            let told = weapon_cases::image::Judged {
                verdict,
                stored: Hashes::default(),
                content,
                damaged_sectors: Vec::new(),
                more_damage: 0,
                reference: *reference,
                reference_from: None,
                says: String::new(),
            };
            copied_from(&told).is_ok()
        };
        let all = [
            Agrees::NotGiven,
            Agrees::Yes,
            Agrees::No,
            Agrees::NotCompared,
        ];
        let copied: Vec<_> = all.into_iter().filter(copied).collect();
        json!({ "verdict": verdict, "copied": copied })
    });
}

/// The statements go into a real case with a text of lines, one of pages, bytes that are no text, and a text
/// that somebody changes on the disk.
#[test]
fn a_statement_is_accepted_as_its_model_says() {
    use weapon_cases::Cases;
    let root = std::env::temp_dir().join(format!("weapon-cited-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let shelf = Cases::new(&root);
    asked("cited", |case| {
        let opened = json!({ "title": "t", "question": "q", "client": "c", "synthetic": true });
        let opened = serde_json::from_value(opened).unwrap();
        let id = shelf.open(opened, "test").unwrap().id;
        for (n, one) in case["case"].as_array().unwrap().iter().enumerate() {
            let held = one["holds"].as_array().unwrap().iter();
            // The number keeps the artifacts apart: the same bytes are entered once.
            let held = held.map(|h| match h == true {
                true => format!("text {n}"),
                false => " ".into(),
            });
            let bytes = match one["by"].as_str().unwrap() {
                "lines" => held
                    .map(|line| line + "\n")
                    .collect::<String>()
                    .into_bytes(),
                "pages" => held
                    .map(|page| page + "\u{c}")
                    .collect::<String>()
                    .into_bytes(),
                _ => vec![0xff],
            };
            let new = json!({ "name": "n", "media": "m", "source": "s" });
            let new = serde_json::from_value(new).unwrap();
            shelf.add(&id, new, &bytes, "test").unwrap();
            if one["intact"] == false {
                let hash = &shelf.read(&id).unwrap().artifacts[n].sha256;
                std::fs::write(root.join(&id).join("objects").join(hash), "text").unwrap();
            }
        }
        let kind = if case["needs"] == true {
            "observation"
        } else {
            "question"
        };
        let said = json!({ "kind": kind, "text": "x", "by": "b",
            "supports": case["supports"], "contradicts": case["contradicts"] });
        let said: Item = serde_json::from_value(said).unwrap();
        shelf.say(&id, said, "test").is_ok().into()
    });
    std::fs::remove_dir_all(root).unwrap();
}

/// The entries go into a real case, whose artifact is changed on the disk where the case of the model says so.
#[test]
fn what_happened_to_the_material_is_entered_as_its_model_says() {
    use weapon_cases::{Cases, Handling};
    let root = std::env::temp_dir().join(format!("weapon-handling-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let shelf = Cases::new(&root);
    asked("handling", |case| {
        let opened = json!({ "title": "t", "question": "q", "client": "c", "synthetic": true });
        let id = shelf
            .open(serde_json::from_value(opened).unwrap(), "test")
            .unwrap()
            .id;
        let one = json!({ "name": "n", "media": "text/plain", "source": "s" });
        shelf
            .add(&id, serde_json::from_value(one).unwrap(), b"bytes", "test")
            .unwrap();
        let hash = shelf.read(&id).unwrap().artifacts[0].sha256.clone();
        let object = root.join(&id).join("objects").join(hash);
        let enter = |entry: &Value| {
            let bytes: &[u8] = if entry["intact"] == true {
                b"bytes"
            } else {
                b"other"
            };
            std::fs::write(&object, bytes).unwrap();
            let new = json!({ "act": entry["act"], "by": "b", "why": "w",
                "to": (entry["to"] == true).then_some("somebody"),
                "of": entry["of"].as_u64().map(|n| format!("k{n}")),
                "keep_days": (entry["days"] == true).then_some(30) });
            let new: Handling = serde_json::from_value(new).unwrap();
            shelf.handle(&id, new, "test").is_ok()
        };
        let all = case["all"].as_array().unwrap();
        json!(all.iter().map(enter).collect::<Vec<_>>())
    });
    std::fs::remove_dir_all(root).unwrap();
}
