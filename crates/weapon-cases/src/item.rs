//! The kinds of statements, what each has to say, and the way of its review. The form of a caller, the
//! check here and the documents read the same table.

use std::collections::BTreeMap;

use crate::measure::{Before, Does, Keeps, Wanted};

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

/// What a fact of an item may hold.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Holds {
    Text,
    /// A date, or a time with its zone. It is kept as it was written.
    Time,
    /// The id of another item of the same case.
    Item,
    OneOf(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Fact {
    pub name: &'static str,
    pub about: &'static str,
    pub holds: Holds,
    pub required: bool,
}

/// Which way a review goes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Course {
    Statement,
    Action,
}

#[derive(Debug, Serialize)]
pub struct Kind {
    pub name: &'static str,
    pub about: &'static str,
    /// An id is this letter group and a number.
    #[serde(skip)]
    pub prefix: &'static str,
    /// Whether it may not stand without a place in an artifact.
    pub cites: bool,
    pub course: Course,
    pub facts: &'static [Fact],
}

const fn fact(name: &'static str, about: &'static str, holds: Holds) -> Fact {
    Fact {
        name,
        about,
        holds,
        required: false,
    }
}

const fn needed(name: &'static str, about: &'static str, holds: Holds) -> Fact {
    Fact {
        name,
        about,
        holds,
        required: true,
    }
}

const HAPPENED: Fact = fact("at", "When it happened", Holds::Time);
const FROM: Fact = fact("valid_from", "From when it holds", Holds::Time);
const TO: Fact = fact("valid_to", "Until when it holds", Holds::Time);
const RESTS_ON: Fact = needed(
    "standing",
    "Whether a source says it, somebody estimates it, or a person decided it",
    Holds::OneOf(&["source", "estimate", "human"]),
);
/// What a link between two things rests on. The first four are shared by strangers every day.
const BASES: &[&str] = &[
    "name",
    "address",
    "country",
    "domain",
    "identifier",
    "document",
];
const WEAK: usize = 4;

pub const KINDS: &[Kind] = &[
    Kind {
        name: "observation",
        about: "What a source says, without a judgement",
        prefix: "o",
        cites: true,
        course: Course::Statement,
        facts: &[HAPPENED, FROM, TO],
    },
    Kind {
        name: "event",
        about: "Something that happened at a time, for the timeline",
        prefix: "t",
        cites: true,
        course: Course::Statement,
        facts: &[
            needed(
                "at",
                "When it happened, as the source writes it",
                Holds::Time,
            ),
            fact(
                "source_id",
                "The id that the source gives the event",
                Holds::Text,
            ),
            fact(
                "actor",
                "The account, device or person the source names",
                Holds::Text,
            ),
            fact(
                "does",
                "What was done, in the words of the source",
                Holds::Text,
            ),
            fact("object", "What it was done to", Holds::Text),
            fact(
                "reach",
                "Whether data could be reached, were opened, or left",
                Holds::OneOf(&["available", "accessed", "transferred"]),
            ),
        ],
    },
    Kind {
        name: "entity",
        about: "A company, person, account, device or another thing the case is about",
        prefix: "e",
        cites: true,
        course: Course::Statement,
        facts: &[
            needed(
                "type",
                "What it is",
                Holds::OneOf(&[
                    "company", "person", "account", "device", "domain", "service", "contract",
                    "backup", "other",
                ]),
            ),
            fact(
                "identifier",
                "Its identifier, such as a company number",
                Holds::Text,
            ),
            fact(
                "scheme",
                "Who gives the identifier, such as a register",
                Holds::Text,
            ),
            fact("jurisdiction", "The country of the identifier", Holds::Text),
            fact("owner", "Who answers for it at the client", Holds::Text),
            FROM,
            TO,
        ],
    },
    Kind {
        name: "relation",
        about: "How two entities of the case belong together",
        prefix: "r",
        cites: true,
        course: Course::Statement,
        facts: &[
            needed("from", "The entity it starts at", Holds::Item),
            needed("to", "The entity it leads to", Holds::Item),
            needed(
                "relation",
                "What it says",
                Holds::OneOf(&[
                    "same_as",
                    "owns",
                    "controls",
                    "acts_for",
                    "supplies",
                    "depends_on",
                    "replaces",
                    "covers",
                ]),
            ),
            needed(
                "standing",
                "Whether a source states it, it was derived, or it is only a candidate",
                Holds::OneOf(&["asserted", "derived", "candidate"]),
            ),
            needed("basis", "What it rests on", Holds::OneOf(BASES)),
            fact("impact", "What stops when it fails", Holds::Text),
            FROM,
            TO,
        ],
    },
    Kind {
        name: "claim",
        about: "A statement the case has to judge",
        prefix: "c",
        cites: true,
        course: Course::Statement,
        facts: &[RESTS_ON, HAPPENED, FROM, TO],
    },
    Kind {
        name: "hypothesis",
        about: "A possible explanation; it may stand without support and says so",
        prefix: "h",
        cites: false,
        course: Course::Statement,
        facts: &[fact(
            "instead_of",
            "The explanation it competes with",
            Holds::Item,
        )],
    },
    Kind {
        name: "requirement",
        about: "What has to be shown, such as a control of a standard",
        prefix: "q",
        cites: false,
        course: Course::Statement,
        facts: &[
            needed("code", "Its number in the catalogue", Holds::Text),
            fact("catalogue", "The catalogue and its version", Holds::Text),
        ],
    },
    Kind {
        name: "assessment",
        about: "What the documents show about a requirement",
        prefix: "s",
        cites: false,
        course: Course::Statement,
        facts: &[
            needed("of", "The requirement", Holds::Item),
            needed(
                "result",
                "What the documents show; only `documented` and `contradicted` need them",
                Holds::OneOf(&["documented", "contradicted", "undocumented", "not_assessed"]),
            ),
        ],
    },
    Kind {
        name: "finding",
        about: "What the client has to know",
        prefix: "f",
        cites: true,
        course: Course::Statement,
        facts: &[
            fact("about", "The entity it concerns", Holds::Item),
            fact("impact", "What it means for the client", Holds::Text),
        ],
    },
    Kind {
        name: "question",
        about: "What is not known yet",
        prefix: "u",
        cites: false,
        course: Course::Statement,
        facts: &[fact("ask", "Who can answer it", Holds::Text)],
    },
    Kind {
        name: "recommendation",
        about: "What the client is advised to do",
        prefix: "n",
        cites: false,
        course: Course::Statement,
        facts: &[needed("because", "The finding it answers", Holds::Item)],
    },
    Kind {
        name: "decision",
        about: "The answer to the question of the case, or that it cannot be given",
        prefix: "d",
        cites: true,
        course: Course::Statement,
        facts: &[needed(
            "result",
            "Whether the material allows an answer",
            Holds::OneOf(&["decided", "cannot_decide"]),
        )],
    },
    Kind {
        name: "action",
        about: "A measure that somebody proposes, permits, carries out and verifies",
        prefix: "m",
        cites: false,
        course: Course::Action,
        facts: &[
            needed("owner", "Who answers for it", Holds::Text),
            fact(
                "because",
                "The finding or recommendation it answers",
                Holds::Item,
            ),
            fact("due", "By when", Holds::Time),
            fact(
                "measure",
                "What weapon is to do to the device. Without it a person carries the action out",
                Holds::OneOf(Does::WORDS),
            ),
            fact(
                "system",
                "The management system, by its name in the configuration",
                Holds::Text,
            ),
            fact("device", "What that system calls the device", Holds::Text),
            fact(
                "device_name",
                "The name that the device has to carry there",
                Holds::Text,
            ),
            fact(
                "keeps",
                "Which connections stay, for `isolate`",
                Holds::OneOf(Keeps::WORDS),
            ),
            fact(
                "pid",
                "The number of the process, for `end_process`",
                Holds::Text,
            ),
            fact(
                "started",
                "When that process started, to the fraction of a second",
                Holds::Time,
            ),
            fact(
                "sha256",
                "The hash of the program that runs in it",
                Holds::Text,
            ),
            fact(
                "before",
                "Whether evidence was collected before the measure",
                Holds::OneOf(Before::WORDS),
            ),
            fact(
                "touches",
                "The material that the measure may change or destroy",
                Holds::Text,
            ),
        ],
    },
];

pub fn kind(name: &str) -> Result<&'static Kind, String> {
    let known = || KINDS.iter().map(|k| k.name).collect::<Vec<_>>().join(", ");
    let found = KINDS.iter().find(|k| k.name == name);
    found.ok_or_else(|| format!("no kind `{name}`; there are {}", known()))
}

/// Whether a text is a date or a time that says its zone.
pub fn is_time(text: &str) -> bool {
    DateTime::parse_from_rfc3339(text).is_ok()
        || NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

/// When a time limit is over. A date alone holds to its end in UTC.
pub fn is_past(limit: &str, now: DateTime<Utc>) -> bool {
    let day = NaiveDate::parse_from_str(limit, "%Y-%m-%d").is_ok();
    let whole = if day {
        chrono::Duration::days(1)
    } else {
        chrono::Duration::zero()
    };
    moment(limit)
        .is_none_or(|at| at + whole.num_microseconds().unwrap_or(0) <= now.timestamp_micros())
}

/// The place of a time among others, in microseconds. A date alone stands at its beginning in UTC.
pub fn moment(text: &str) -> Option<i64> {
    let day = || {
        let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
        Some(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp_micros())
    };
    let exact = DateTime::parse_from_rfc3339(text).ok();
    exact.map(|t| t.timestamp_micros()).or_else(day)
}

impl Kind {
    /// Whether the facts are those of this kind. `known` tells the kind of an item of the case.
    pub fn check<'a>(
        &self,
        facts: &BTreeMap<String, String>,
        known: impl Fn(&str) -> Option<&'a str>,
    ) -> Result<(), String> {
        for (name, value) in facts {
            let Some(fact) = self.facts.iter().find(|f| f.name == name) else {
                let all: Vec<_> = self.facts.iter().map(|f| f.name).collect();
                let (own, all) = (self.name, all.join(", "));
                return Err(format!("a {own} has no fact `{name}`; it has {all}"));
            };
            let fits = match fact.holds {
                Holds::Text => !value.trim().is_empty(),
                Holds::Time => is_time(value),
                Holds::Item => known(value).is_some(),
                Holds::OneOf(all) => all.contains(&value.as_str()),
            };
            if !fits {
                return Err(match fact.holds {
                    Holds::Text => format!("`{name}` is empty"),
                    Holds::Time => {
                        format!("`{name}` is a date such as 2026-12-31 or a time with its zone, not `{value}`")
                    }
                    Holds::Item => format!("`{name}`: this case has no item `{value}`"),
                    Holds::OneOf(all) => {
                        format!("`{name}` is one of {}, not `{value}`", all.join(", "))
                    }
                });
            }
        }
        let missing = self
            .facts
            .iter()
            .find(|f| f.required && !facts.contains_key(f.name));
        if let Some(fact) = missing {
            return Err(format!(
                "a {} needs `{}`: {}",
                self.name, fact.name, fact.about
            ));
        }
        let given = |name: &str| facts.get(name).map(String::as_str);
        let is = |name: &str, wanted: &str| given(name).and_then(&known) == Some(wanted);
        match self.name {
            "relation" if !is("from", "entity") || !is("to", "entity") => {
                Err("`from` and `to` of a relation are entities".into())
            }
            "assessment" if !is("of", "requirement") => Err("`of` is a requirement".into()),
            "entity" if given("identifier").is_some() && given("scheme").is_none() => Err(
                "an identifier needs its `scheme`: the same number means another thing elsewhere"
                    .into(),
            ),
            "action" => Wanted::of(facts).map(drop),
            _ => Ok(()),
        }
    }

    /// Whether it needs a place in an artifact. An assessment does when it says what documents show.
    pub fn needs_support(&self, facts: &BTreeMap<String, String>) -> bool {
        let shows = || {
            matches!(
                facts.get("result").map(String::as_str),
                Some("documented" | "contradicted")
            )
        };
        self.cites || (self.name == "assessment" && shows())
    }

    /// Why a person may not confirm it as it stands, if so. A shared name joins nobody.
    pub fn too_weak(&self, facts: &BTreeMap<String, String>) -> Option<String> {
        let basis = facts.get("basis").filter(|_| self.name == "relation")?;
        let weak = BASES[..WEAK].contains(&basis.as_str());
        weak.then(|| {
            format!("it rests on a shared {basis} alone, which strangers have in common; add one with an identifier or a document")
        })
    }
}

macro_rules! states {
    ($($name:ident = $word:literal, $en:literal, $cs:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum State { $($name,)* }

        impl State {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            pub fn word(self) -> &'static str {
                match self { $(Self::$name => $word,)* }
            }

            pub fn told(self) -> [&'static str; 2] {
                match self { $(Self::$name => [$en, $cs],)* }
            }
        }
    };
}

states! {
    Draft = "draft", "not reviewed", "bez revize";
    Confirmed = "confirmed", "confirmed", "potvrzeno";
    Undecided = "undecided", "cannot be decided", "nelze rozhodnout";
    Rejected = "rejected", "rejected", "odmítnuto";
    Reviewed = "reviewed", "reviewed", "revidováno";
    Authorized = "authorized", "authorized", "autorizováno";
    Performed = "performed", "carried out, not verified yet", "provedeno, zatím neověřeno";
    Verified = "verified", "carried out and verified", "provedeno a ověřeno";
    Unverified = "unverified", "carried out, could not be verified", "provedeno, ověřit se nepodařilo";
    Failed = "failed", "failed", "selhalo";
    Cancelled = "cancelled", "cancelled", "zrušeno";
}

impl State {
    /// Whether a review may lead from here to there. What was confirmed or rejected stays: a correction
    /// is a new item that names the old one. Modelled in `lean/Weapon/Cases.lean`.
    pub fn leads_to(self, to: Self, course: Course) -> bool {
        use State::*;
        match course {
            Course::Statement => matches!(
                (self, to),
                (Draft, Confirmed | Undecided | Rejected) | (Undecided, Confirmed | Rejected)
            ),
            Course::Action => matches!(
                (self, to),
                (Draft, Reviewed | Rejected | Cancelled)
                    | (Reviewed, Authorized | Rejected | Cancelled)
                    | (Authorized, Performed | Failed | Cancelled)
                    | (Performed, Verified | Unverified | Failed)
                    | (Unverified, Verified | Failed)
            ),
        }
    }

    /// Whether a review that says this has to show it: a tick in a list is no proof that something was done.
    pub fn needs_support(self) -> bool {
        matches!(self, Self::Performed | Self::Verified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(all: &[(&str, &str)]) -> BTreeMap<String, String> {
        all.iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect()
    }

    fn check(name: &str, all: &[(&str, &str)]) -> Result<(), String> {
        let known = |id: &str| match id {
            "e1" | "e2" => Some("entity"),
            "q1" => Some("requirement"),
            _ => None,
        };
        kind(name)?.check(&facts(all), known)
    }

    #[test]
    fn every_kind_has_its_own_letter() {
        let of = |make: fn(&'static str, &'static str, Holds) -> Fact| make("n", "a", Holds::Text);
        assert!(of(needed).required && !of(fact).required);
        for one in KINDS {
            let same = KINDS
                .iter()
                .filter(|k| k.prefix == one.prefix || k.name == one.name);
            assert_eq!(same.count(), 1, "{}", one.name);
            // `a` is an artifact, `x` a run.
            assert!(!["a", "x"].contains(&one.prefix), "{}", one.name);
        }
        assert!(kind("rumour")
            .unwrap_err()
            .contains("there are observation, event"));
    }

    #[test]
    fn a_fact_says_what_is_wrong_with_it() {
        let whole = [
            ("from", "e1"),
            ("to", "e2"),
            ("relation", "owns"),
            ("standing", "asserted"),
            ("basis", "document"),
        ];
        assert_eq!(check("relation", &whole), Ok(()));
        for (at, value, why) in [
            (0, "e9", "this case has no item `e9`"),
            (0, "q1", "`from` and `to` of a relation are entities"),
            (1, "q1", "`from` and `to` of a relation are entities"),
            (2, "likes", "`relation` is one of same_as, owns"),
        ] {
            let mut wrong = whole;
            wrong[at].1 = value;
            let told = check("relation", &wrong).unwrap_err();
            assert!(told.contains(why), "{told}");
        }
        assert!(check("relation", &whole[..4])
            .unwrap_err()
            .contains("needs `basis`"));
        assert!(check("claim", &[("colour", "red")])
            .unwrap_err()
            .contains("no fact `colour`; it has standing"));
        assert!(check("question", &[("ask", " ")])
            .unwrap_err()
            .contains("empty"));
        assert!(check("event", &[("at", "yesterday")])
            .unwrap_err()
            .contains("2026-12-31"));
        assert!(
            check("assessment", &[("of", "e1"), ("result", "documented")])
                .unwrap_err()
                .contains("requirement")
        );
        assert_eq!(
            check("assessment", &[("of", "q1"), ("result", "documented")]),
            Ok(())
        );
        let number = [
            ("type", "company"),
            ("identifier", "1"),
            ("scheme", "register"),
        ];
        assert!(check("entity", &number[..2])
            .unwrap_err()
            .contains("scheme"));
        assert_eq!(check("entity", &number), Ok(()));
        // What an action asks of a system is judged as a whole.
        let action = [("owner", "x"), ("measure", "release")];
        assert_eq!(check("action", &action[..1]), Ok(()));
        let lacks = check("action", &action).unwrap_err();
        assert_eq!(lacks, "release needs `system`");
    }

    #[test]
    fn a_time_keeps_its_zone_and_its_place() {
        assert!(is_time("2026-12-31") && is_time("2026-12-31T10:00:00+01:00"));
        assert!(!is_time("2026-12-31T10:00:00") && !is_time("31. 12. 2026"));
        assert_eq!(moment("2026-12-31T01:00:00+01:00"), moment("2026-12-31"));
        assert_eq!(moment("soon"), None);
    }

    #[test]
    fn support_is_asked_for_where_something_is_said_to_be_shown() {
        let needs =
            |name: &str, all: &[(&str, &str)]| kind(name).unwrap().needs_support(&facts(all));
        assert!(needs("claim", &[]) && !needs("question", &[]) && !needs("assessment", &[]));
        assert!(needs("assessment", &[("result", "contradicted")]));
        assert!(!needs("assessment", &[("result", "undocumented")]));
    }

    #[test]
    fn a_shared_name_joins_nobody() {
        let weak =
            |name: &str, basis: &str| kind(name).unwrap().too_weak(&facts(&[("basis", basis)]));
        for basis in &BASES[..WEAK] {
            assert!(weak("relation", basis).unwrap().contains(basis));
        }
        assert_eq!(weak("relation", "identifier"), None);
        assert_eq!(weak("relation", "document"), None);
        assert_eq!(weak("claim", "name"), None);
    }

    /// Whatever the way, something verified was authorized and carried out before.
    #[test]
    fn nothing_is_verified_that_nobody_authorized() {
        fn ways(state: State, been: &mut Vec<State>, verified: &mut usize) {
            been.push(state);
            if state == State::Verified {
                *verified += 1;
                assert!(been.contains(&State::Authorized) && been.contains(&State::Performed));
            }
            for to in State::ALL
                .iter()
                .filter(|to| state.leads_to(**to, Course::Action))
            {
                ways(*to, been, verified);
            }
            been.pop();
        }
        let mut verified = 0;
        ways(State::Draft, &mut Vec::new(), &mut verified);
        // At once, and after a check that said nothing.
        assert_eq!(verified, 2);
    }

    #[test]
    fn what_was_judged_stays() {
        use State::*;
        for end in [Confirmed, Rejected] {
            assert!(State::ALL
                .iter()
                .all(|to| !end.leads_to(*to, Course::Statement)));
        }
        assert!(Undecided.leads_to(Confirmed, Course::Statement));
        assert!(!Draft.leads_to(Performed, Course::Action));
        assert!(Performed.needs_support() && Verified.needs_support() && !Failed.needs_support());
        for state in State::ALL {
            assert_eq!(serde_json::to_value(state).unwrap(), state.word());
            assert!(state.told().iter().all(|t| !t.is_empty()));
        }
    }
}
