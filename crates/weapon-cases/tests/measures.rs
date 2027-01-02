//! Who may have a measure sent to a device, and what may be said of it afterwards.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use weapon_cases::item::State;
use weapon_cases::measure::{Order, Stage, Told, Wanted};
use weapon_cases::report::Language;
use weapon_cases::who::{By, Kind, Who};
use weapon_cases::{Cases, Opened, Review};

struct Shelf(PathBuf, Cases, String);

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn who(id: &str, kind: Kind) -> Who {
    Who {
        id: id.into(),
        kind,
        acts_for: (kind == Kind::Agent).then(|| "anna".into()),
    }
}

fn by(who: &Who) -> By<'_> {
    By {
        door: "cli",
        who: Some(who),
        script: false,
    }
}

fn shelf(name: &str) -> Shelf {
    let root = std::env::temp_dir().join(format!("weapon-measures-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cases = Cases::new(&root);
    let opened = Opened {
        title: "Constructed case".into(),
        question: "Is the device safe?".into(),
        client: "Example Ltd".into(),
        ..Default::default()
    };
    let id = cases.open(opened, "test").unwrap().id;
    Shelf(root, cases, id)
}

impl Shelf {
    fn proposed(&self, measure: &str) -> String {
        let mut facts = json!({ "owner": "the client", "measure": measure, "system": "edr", "device": "d1",
            "device_name": "desk-1", "before": "collected_first", "touches": "open connections" });
        if measure == "isolate" {
            facts["keeps"] = json!("management_only");
        }
        let item = json!({ "kind": "action", "text": "A measure", "facts": facts, "by": "anna" });
        let item = serde_json::from_value(item).unwrap();
        self.1.say(&self.2, item, "test").unwrap()
    }

    /// An authorized measure that the action limits to a time.
    fn until(&self, due: &str) -> String {
        let facts = json!({ "owner": "the client", "measure": "release", "system": "edr", "device": "d1", "due": due,
            "device_name": "desk-1", "before": "collected_first", "touches": "open connections" });
        let item = json!({ "kind": "action", "text": "A measure", "facts": facts, "by": "anna" });
        let item = self
            .1
            .say(&self.2, serde_json::from_value(item).unwrap(), "test")
            .unwrap();
        self.moved(&item, State::Reviewed, "test");
        self.moved(&item, State::Authorized, by(&who("boss", Kind::Person)));
        item
    }

    fn shows(&self, text: &str) {
        let artifact =
            json!({ "name": "console.txt", "media": "text/plain", "source": "a person" });
        let artifact = serde_json::from_value(artifact).unwrap();
        self.1
            .add(&self.2, artifact, text.as_bytes(), "test")
            .unwrap();
    }

    fn moves<'a>(&self, item: &str, to: State, caller: impl Into<By<'a>>) -> Result<(), String> {
        let shown = self
            .1
            .read(&self.2)?
            .artifacts
            .first()
            .map(|a| a.id.clone());
        let review = Review {
            item: item.into(),
            to,
            by: "somebody".into(),
            why: "a reason".into(),
            supports: shown.map(|id| id.try_into().unwrap()).into_iter().collect(),
        };
        self.1.review(&self.2, review, caller)
    }

    fn moved<'a>(&self, item: &str, to: State, caller: impl Into<By<'a>>) {
        self.moves(item, to, caller).unwrap();
    }

    fn authorized(&self, measure: &str) -> String {
        let item = self.proposed(measure);
        self.moved(&item, State::Reviewed, "test");
        self.moved(&item, State::Authorized, by(&who("boss", Kind::Person)));
        item
    }

    fn sent<'a>(&self, item: &str, caller: impl Into<By<'a>>) -> Result<String, String> {
        let order = Order {
            id: String::new(),
            item: item.into(),
            mark: String::new(),
            system: "edr".into(),
            simulated: true,
            address: "here".into(),
            by: "anna".into(),
            why: "it spreads".into(),
        };
        Ok(self.1.order(&self.2, order, caller)?.order.id)
    }

    fn told(&self, order: &str, stage: Stage) -> Result<(), String> {
        let told = Told {
            order: order.into(),
            stage,
            remote: (stage == Stage::Accepted).then(|| "r1".into()),
            answer: None,
            why: "it said so".into(),
        };
        self.1.told(&self.2, told, "test")
    }
}

#[test]
fn a_measure_is_started_by_a_person_after_another_one_permitted_it() {
    let shelf = shelf("who");
    let anna = who("anna", Kind::Person);
    let item = shelf.proposed("isolate");
    let refused = |item: &str, caller: By| shelf.sent(item, caller).unwrap_err();
    assert!(refused(&item, by(&anna)).contains("is draft, and only an authorized"));
    shelf.moved(&item, State::Reviewed, "test");
    assert!(refused(&item, by(&anna)).contains("is reviewed"));
    // Somebody typed a name, and showed nothing.
    let typed = shelf.moves(&item, State::Authorized, "cli").unwrap_err();
    assert!(typed.contains("by a person with a token"), "{typed}");

    let item = shelf.authorized("isolate");
    assert!(refused(&item, "test".into()).contains("started by a person"));
    for kind in [Kind::Agent, Kind::Service] {
        assert!(refused(&item, by(&who("robot", kind))).contains("started by a person"));
    }
    assert!(refused(&item, by(&who("boss", Kind::Person))).contains("does not start it"));
    assert!(refused("m9", by(&anna)).contains("m9"));
    assert_eq!(shelf.sent(&item, by(&anna)).unwrap(), "o1");

    // An agent may not permit one either, and what a person does by hand is not sent.
    let other = shelf.proposed("release");
    shelf.moved(&other, State::Reviewed, "test");
    let robot = shelf.moves(&other, State::Authorized, by(&who("robot", Kind::Agent)));
    assert!(robot.unwrap_err().contains("may propose one"));
    let by_hand =
        json!({ "kind": "action", "text": "Call them", "facts": { "owner": "x" }, "by": "anna" });
    let by_hand = serde_json::from_value(by_hand).unwrap();
    let by_hand = shelf.1.say(&shelf.2, by_hand, "test").unwrap();
    assert!(refused(&by_hand, by(&anna)).contains("a person carries it out"));
}

#[test]
fn what_is_not_known_is_never_sent_again() {
    let shelf = shelf("again");
    let anna = who("anna", Kind::Person);
    let item = shelf.authorized("isolate");
    let first = shelf.sent(&item, by(&anna)).unwrap();
    // weapon ended before any answer: the order alone says that something may have happened.
    let again = || shelf.sent(&item, by(&anna)).unwrap_err();
    assert!(again().contains("not known; ask the system"));
    shelf.told(&first, Stage::NotKnown).unwrap();
    assert!(again().contains("not known; ask the system"));
    // The same under another action is a second try too, and connecting again is not.
    let twin = shelf.authorized("isolate");
    let refused = shelf.sent(&twin, by(&anna)).unwrap_err();
    assert!(refused.contains("the same was sent as `o1`"), "{refused}");
    let back = shelf.authorized("release");
    assert_eq!(shelf.sent(&back, by(&anna)).unwrap(), "o2");
    // The system was asked and never got it.
    shelf.told(&first, Stage::Absent).unwrap();
    let third = shelf.sent(&item, by(&anna)).unwrap();
    shelf.told(&third, Stage::Accepted).unwrap();
    assert!(again().contains("accepted, not confirmed"));
    let lost = shelf.told(&third, Stage::Absent).unwrap_err();
    assert!(lost.contains("is accepted and cannot become absent"));
    shelf.told(&third, Stage::NotKnown).unwrap();
    let lost = shelf.told(&third, Stage::Absent).unwrap_err();
    assert!(lost.contains("is not_known and cannot become absent"));
    shelf.told(&third, Stage::Confirmed).unwrap();
    assert!(again().contains("confirmed by the system"));
    assert!(shelf
        .told("o9", Stage::Failed)
        .unwrap_err()
        .contains("no order `o9`"));

    let case = shelf.1.read(&shelf.2).unwrap();
    assert_eq!(case.order(&third).unwrap().remote(), Some("r1"));
    for (language, accepted) in [
        (Language::En, "accepted, not confirmed"),
        (Language::Cs, "přijato, nepotvrzeno"),
    ] {
        let text = shelf.1.report(&case, language).unwrap().text;
        assert!(text.contains("o3") && text.contains(accepted), "{text}");
    }
}

#[test]
fn a_replaced_measure_and_a_strange_answer_are_refused() {
    let shelf = shelf("replaced");
    let anna = who("anna", Kind::Person);
    let item = shelf.authorized("release");
    let old = shelf
        .1
        .read(&shelf.2)
        .unwrap()
        .item(&item)
        .unwrap()
        .item
        .clone();
    let newer = weapon_cases::Item {
        replaces: Some(item.clone()),
        ..old
    };
    shelf.1.say(&shelf.2, newer, by(&anna)).unwrap();
    assert!(shelf
        .sent(&item, by(&anna))
        .unwrap_err()
        .contains("was replaced by"));
    let item = shelf.authorized("release");
    let order = shelf.sent(&item, by(&anna)).unwrap();
    let told = Told {
        order,
        stage: Stage::Accepted,
        remote: None,
        answer: Some("a7".into()),
        why: "it said so".into(),
    };
    assert!(shelf
        .1
        .told(&shelf.2, told, "test")
        .unwrap_err()
        .contains("a7"));
}

/// Giving up on an action does not open a way around a lost answer. Only what was heard of the system does.
#[test]
fn an_order_is_closed_by_a_person_who_shows_how_the_device_stands() {
    let shelf = shelf("cancelled");
    let anna = who("anna", Kind::Person);
    let item = shelf.authorized("isolate");
    let first = shelf.sent(&item, by(&anna)).unwrap();
    // Whatever the system says of it, or no longer says: it may have been done.
    shelf.told(&first, Stage::Accepted).unwrap();
    let bare = shelf.moves(&item, State::Cancelled, by(&anna)).unwrap_err();
    assert!(bare.contains("how the device stands"), "{bare}");
    let twin = shelf.authorized("isolate");
    let again = || shelf.sent(&twin, by(&anna));
    assert!(again().unwrap_err().contains("the same was sent as `o1`"));
    shelf.shows("The console lists the device as connected\n");
    assert!(shelf.moves(&item, State::Cancelled, "cli").is_err());
    shelf.moved(&item, State::Cancelled, by(&anna));
    let second = again().unwrap();
    assert_eq!(second, "o2");
    // One that failed was not performed.
    shelf.told(&second, Stage::Failed).unwrap();
    let done = shelf.moves(&twin, State::Performed, by(&anna)).unwrap_err();
    assert!(done.contains("came to nothing"), "{done}");
    shelf.1.forget(&shelf.2).unwrap();
}

/// A permission is that of a person at the command or over HTTP, for one day, and no longer than the action says.
#[test]
fn a_permission_is_given_by_hand_and_ends() {
    use chrono::{Duration, Utc};
    let shelf = shelf("ends");
    let (anna, boss) = (who("anna", Kind::Person), who("boss", Kind::Person));
    let item = shelf.proposed("isolate");
    shelf.moved(&item, State::Reviewed, "test");
    let (door, script) = ("cli", true);
    for caller in [
        By {
            door: "mcp",
            script: false,
            who: Some(&boss),
        },
        By {
            door,
            script,
            who: Some(&boss),
        },
    ] {
        let refused = shelf.moves(&item, State::Authorized, caller).unwrap_err();
        assert!(refused.contains("may propose one"), "{refused}");
    }

    let item = shelf.authorized("isolate");
    let after = |item: &str, hours| {
        let case = shelf.1.read(&shelf.2).unwrap();
        case.permits(item, Some(&anna), Utc::now() + Duration::hours(hours))
    };
    assert!(after(&item, 23).is_ok());
    assert!(after(&item, 25)
        .unwrap_err()
        .contains("older than 24 hours"));
    let due = shelf.until(&(Utc::now() + Duration::hours(2)).to_rfc3339());
    assert!(after(&due, 1).is_ok());
    assert!(after(&due, 3).unwrap_err().contains("in `due` is over"));
    let today = shelf.until(&Utc::now().format("%Y-%m-%d").to_string());
    assert!(after(&today, 0).is_ok());
    assert!(after(&shelf.until("2020-01-01"), 0).is_err());
}

/// One at a time, each with a mark of its own, and the same in another case is the same too.
#[test]
fn two_orders_never_share_a_mark_and_cases_know_of_each_other() {
    let shelf = shelf("marks");
    let anna = who("anna", Kind::Person);
    let (cut, back) = (shelf.authorized("isolate"), shelf.authorized("release"));
    for item in [&cut, &back] {
        shelf.sent(item, by(&anna)).unwrap();
    }
    let case = shelf.1.read(&shelf.2).unwrap();
    let marks: Vec<_> = case.orders.iter().map(|s| s.order.mark.as_str()).collect();
    assert!(marks[0].contains("o1") && marks[1].contains("o2") && marks[0][..8] == marks[1][..8]);
    assert_eq!(case.orders[0].who.as_ref().unwrap().id, "anna");
    let wanted = Wanted::of(&case.item(&cut).unwrap().item.facts)
        .unwrap()
        .unwrap();
    assert_eq!(shelf.1.same_open(&shelf.2, &wanted).unwrap(), None);
    let elsewhere = Wanted {
        device: "d2".into(),
        ..wanted.clone()
    };
    assert_eq!(shelf.1.same_open("c-0-0", &elsewhere).unwrap(), None);
    let found = shelf.1.same_open("c-0-0", &wanted).unwrap();
    assert_eq!(found, Some((shelf.2.clone(), "o1".into())));

    let held = shelf.1.sending(Duration::ZERO).unwrap();
    assert!(shelf
        .1
        .sending(Duration::ZERO)
        .unwrap_err()
        .contains("another measure is being sent"));
    let waits = std::thread::scope(|all| {
        let waiting = all.spawn(|| shelf.1.sending(Duration::from_secs(20)).is_ok());
        std::thread::sleep(Duration::from_millis(100));
        drop(held);
        waiting.join().unwrap()
    });
    assert!(waits);
    assert!(shelf.1.sending(Duration::ZERO).is_ok());
    assert!(Cases::new(shelf.0.join("none"))
        .sending(Duration::ZERO)
        .is_err());
}

/// The case is all that remembers an order, and its action is what closes it.
#[test]
fn what_was_sent_is_neither_forgotten_nor_replaced() {
    let shelf = shelf("kept");
    let anna = who("anna", Kind::Person);
    let item = shelf.authorized("isolate");
    let early = shelf.moves(&item, State::Performed, by(&anna)).unwrap_err();
    assert!(early.contains("was never sent"), "{early}");
    let facts = json!({ "owner": "the client" });
    let newer =
        json!({ "kind": "action", "text": "By hand", "facts": facts, "by": "x", "replaces": item });
    let beside = shelf.1.say(
        &shelf.2,
        serde_json::from_value(newer.clone()).unwrap(),
        "mcp",
    );
    assert!(beside.unwrap_err().contains("may propose one"));
    let order = shelf.sent(&item, by(&anna)).unwrap();
    let newer = shelf
        .1
        .say(&shelf.2, serde_json::from_value(newer).unwrap(), "mcp")
        .unwrap_err();
    assert!(newer.contains("was sent as `o1`, so it stays"), "{newer}");
    assert!(shelf
        .1
        .forget(&shelf.2)
        .unwrap_err()
        .contains("what came of `o1`"));
    // Another case cannot be read, and may hold the same.
    let case = shelf.1.read(&shelf.2).unwrap();
    let wanted = Wanted::of(&case.item(&item).unwrap().item.facts)
        .unwrap()
        .unwrap();
    let journal = shelf.0.join(&shelf.2).join("journal.jsonl");
    let whole = std::fs::read(&journal).unwrap();
    std::fs::write(&journal, "no journal\n").unwrap();
    let unread = shelf.1.same_open("c-0-0", &wanted).unwrap_err();
    assert!(unread.contains("may hold the same measure"), "{unread}");
    std::fs::write(&journal, whole).unwrap();
    shelf.told(&order, Stage::Accepted).unwrap();
    shelf.told(&order, Stage::Confirmed).unwrap();
    // Once it is closed, a review that says nobody could show it needs no place.
    shelf.shows("The console says isolated\n");
    shelf.moved(&item, State::Performed, by(&anna));
    let doubts = Review {
        item: item.clone(),
        to: State::Unverified,
        by: "anna".into(),
        why: "Nobody looked".into(),
        supports: Vec::new(),
    };
    shelf.1.review(&shelf.2, doubts, by(&anna)).unwrap();
    shelf.1.forget(&shelf.2).unwrap();
}

/// What `lean/Check.lean` asks the model of `lean/Weapon/Measures.lean`.
fn asked(question: &str) -> Vec<(Value, Value)> {
    let all: Value = serde_json::from_str(include_str!("../../../tests/proof-cases.json")).unwrap();
    let cases = all[question].as_array().unwrap().iter();
    cases.map(|c| (c["in"].clone(), c["out"].clone())).collect()
}

#[test]
fn a_stage_leads_where_its_model_says() {
    for (case, out) in asked("stage") {
        let stage = |name: &str| Stage::of(case[name].as_str().unwrap()).unwrap();
        let now = stage("now");
        let told = json!({ "leads": now.leads_to(stage("to")), "repeat": now.may_repeat() });
        assert_eq!(told, out, "{case}");
    }
}

/// The same orders and answers in a real case: what it refuses, the model refuses.
#[test]
fn the_orders_of_a_case_are_those_of_its_model() {
    let anna = who("anna", Kind::Person);
    for (case, out) in asked("orders") {
        let shelf = shelf("model");
        let item = shelf.authorized("isolate");
        let mut newest = String::new();
        for happened in case["happens"].as_array().unwrap() {
            match Stage::of(happened.as_str().unwrap()) {
                None => newest = shelf.sent(&item, by(&anna)).unwrap_or(newest),
                // What may not follow is refused, and the next question is what stands then.
                Some(stage) => drop(shelf.told(&newest, stage)),
            }
        }
        let read = shelf.1.read(&shelf.2).unwrap();
        let stages: Vec<_> = read.orders.iter().map(|s| s.stage()).collect();
        assert_eq!(json!(stages), out, "{case}");
    }
}
