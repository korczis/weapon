//! The services as data: the question, what a case for it has to hold, and what is still missing. A pack
//! starts nothing by itself. A step is done when the case holds what it asks for, whoever put it there.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::case::{Case, Method};
use crate::item::State;
use crate::outcome::{self, Outcome};

/// A text in the languages of a report.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub en: String,
    pub cs: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    /// `original`, `derived`, `source` for one that was asked, or a kind of item.
    pub holds: String,
    /// The facts such an item has.
    #[serde(default, rename = "where")]
    pub having: BTreeMap<String, String>,
    #[serde(default = "one")]
    pub least: usize,
    /// Whether somebody has to have judged every one of them.
    #[serde(default)]
    pub judged: bool,
    /// A step that may stay open without holding up the end.
    #[serde(default)]
    pub optional: bool,
    pub about: Text,
}

/// Who gets an answer from a register.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Anyone,
    /// Only the person it is about, who hands the answer over.
    Person,
    /// The people of the case show it to each other, and no case keeps it.
    Shown,
}

/// A register or another source that the service asks. weapon asks none of them by itself.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Register {
    pub id: String,
    pub name: Text,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub href: String,
    pub access: Access,
    /// What an answer needs: a name, a number, a signature.
    pub asked_by: Text,
    pub shows: Text,
    pub hides: Text,
    /// The registers whose answer says what to ask here.
    #[serde(default)]
    pub after: Vec<String>,
    /// For how many people it has to be asked.
    #[serde(default = "one")]
    pub least: usize,
    #[serde(default)]
    pub optional: bool,
}

impl Register {
    /// Whether a source that somebody wrote down is this one, by its id or its name in either language.
    pub fn is(&self, source: &str) -> bool {
        let said = source.trim().to_lowercase();
        [&self.id, &self.name.en, &self.name.cs]
            .iter()
            .any(|name| name.to_lowercase() == said)
    }
}

fn one() -> usize {
    1
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub id: String,
    pub version: u32,
    pub title: Text,
    pub question: Text,
    /// What the client gets.
    pub output: Text,
    /// What the method cannot show, for every report.
    pub limits: Text,
    /// Operations and readers without which there is no such service, and those that only help.
    pub needs: Vec<String>,
    #[serde(default)]
    pub helps: Vec<String>,
    #[serde(rename = "step")]
    pub steps: Vec<Step>,
    /// What is asked, and in which order.
    #[serde(default, rename = "register", skip_serializing_if = "Vec::is_empty")]
    pub registers: Vec<Register>,
}

macro_rules! packs {
    ($($file:literal),* $(,)?) => { &[$(include_str!(concat!("../packs/", $file, ".toml"))),*] };
}

const TEXTS: &[&str] = packs![
    "company-before-signing",
    "own-exposure",
    "compliance-evidence",
    "reputation",
    "critical-supplier",
    "taken-over-account",
    "suspected-leak",
    "extortion",
    "recovery",
    "before-marriage",
];

pub static PACKS: LazyLock<Vec<Pack>> = LazyLock::new(|| {
    let read = |text: &&str| toml::from_str(text).expect("the packs are read by a test");
    TEXTS.iter().map(read).collect()
});

pub fn pack(id: &str) -> Result<&'static Pack, String> {
    let known = || {
        PACKS
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let found = PACKS.iter().find(|p| p.id == id);
    found.ok_or_else(|| format!("no service `{id}`; there are {}", known()))
}

/// Where a case stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Open,
    Answered,
    /// A result and no failure: the material does not allow an answer, and the case says why.
    CannotDecide,
}

#[derive(Debug, Serialize)]
pub struct Stood {
    pub id: &'static str,
    pub about: &'static Text,
    pub done: bool,
    pub optional: bool,
    pub have: usize,
    pub least: usize,
}

/// How far a register of the service was asked. Silence counts as asked: its outcome says what it was.
#[derive(Debug, Serialize)]
pub struct Asked {
    pub id: &'static str,
    pub name: &'static Text,
    pub access: Access,
    pub done: bool,
    pub optional: bool,
    pub have: usize,
    pub least: usize,
    pub outcome: Option<Outcome>,
}

/// What a case can lack beside a step, as the program says it and in Czech.
pub const LACKS: [[&str; 2]; 3] = [
    [
        "two confirmed decisions contradict each other",
        "dvě potvrzená rozhodnutí si odporují",
    ],
    [
        "a question that says what is not known",
        "otázka, která říká, co se neví",
    ],
    ["a confirmed decision", "potvrzené rozhodnutí"],
];

#[derive(Debug, Serialize)]
pub struct Progress {
    pub pack: Option<Method>,
    pub end: End,
    pub steps: Vec<Stood>,
    pub registers: Vec<Asked>,
    /// Why it is not at its end, or what the end leaves open.
    pub lacks: Vec<String>,
}

impl Step {
    fn count(&self, case: &Case) -> (usize, usize) {
        let made = |derived: bool| {
            case.artifacts
                .iter()
                .filter(|a| a.made.is_some() == derived)
                .count()
        };
        match self.holds.as_str() {
            "original" => (made(false), 0),
            "derived" => (made(true), 0),
            "source" => (case.sources().len(), 0),
            kind => {
                let fits = |facts: &BTreeMap<String, String>| {
                    self.having.iter().all(|(k, v)| facts.get(k) == Some(v))
                };
                let all: Vec<_> = case.of_kind(kind).filter(|i| fits(&i.item.facts)).collect();
                (
                    all.len(),
                    all.iter().filter(|i| i.state == State::Draft).count(),
                )
            }
        }
    }
}

/// What the case holds of its service, and whether it is at its end. Modelled in `lean/Weapon/Cases.lean`.
pub fn progress(case: &Case) -> Progress {
    let pack = case.opened.pack.as_ref().and_then(|m| pack(&m.id).ok());
    let steps: Vec<_> = pack.map_or(Vec::new(), |pack| {
        let stood = |step: &'static Step| {
            let (have, unjudged) = step.count(case);
            Stood {
                id: &step.id,
                about: &step.about,
                done: have >= step.least && !(step.judged && unjudged > 0),
                optional: step.optional,
                have,
                least: step.least,
            }
        };
        pack.steps.iter().map(stood).collect()
    });
    let registers: Vec<_> = pack.map_or(Vec::new(), |pack| {
        let sources = case.sources();
        let asked = |register: &'static Register| {
            let of = sources.iter().filter(|run| register.is(&run.tool));
            let all: Vec<_> = of.map(|run| run.outcome).collect();
            Asked {
                id: &register.id,
                name: &register.name,
                access: register.access,
                done: all.len() >= register.least,
                optional: register.optional,
                have: all.len(),
                least: register.least,
                // The same answer about everyone is told as it was: two silences are no partial answer.
                outcome: all
                    .first()
                    .map(|first| match all.iter().all(|one| one == first) {
                        true => *first,
                        false => outcome::together(&all),
                    }),
            }
        };
        pack.registers.iter().map(asked).collect()
    });
    let answer = |result: &str| {
        let is = |i: &&crate::case::Judged| i.item.facts.get("result").is_some_and(|r| r == result);
        case.of_kind("decision")
            .filter(is)
            .any(|i| i.state == State::Confirmed)
    };
    let open = steps.iter().filter(|s| !s.done && !s.optional);
    let mut lacks: Vec<_> = open.map(|s| format!("step `{}`", s.id)).collect();
    let silent = registers.iter().filter(|r| !r.done && !r.optional);
    lacks.extend(silent.map(|r| format!("register `{}`", r.id)));
    let end = match (answer("cannot_decide"), answer("decided")) {
        (true, true) => {
            lacks.push(LACKS[0][0].into());
            End::Open
        }
        (true, false) if case.of_kind("question").next().is_some() => End::CannotDecide,
        (true, false) => {
            lacks.push(LACKS[1][0].into());
            End::Open
        }
        (false, true) if lacks.is_empty() => End::Answered,
        (false, true) => End::Open,
        (false, false) => {
            lacks.push(LACKS[2][0].into());
            End::Open
        }
    };
    Progress {
        pack: case.opened.pack.clone(),
        end,
        steps,
        registers,
        lacks,
    }
}
