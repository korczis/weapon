//! A measure on a device that a management system keeps: what has to be told before anybody can permit it, and
//! what is known of it once it was sent.
//!
//! What was permitted is the action of the case with its facts, which nobody can change. An [`Order`] is written before
//! anything is sent, so that an answer that got lost leaves a trace. What the system says afterwards is [`Told`]. The
//! rules are modelled in `lean/Weapon/Measures.lean`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::who::Who;

macro_rules! words {
    ($(#[$about:meta])* $name:ident { $($(#[$one:meta])* $variant:ident = $word:literal;)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$one])* $variant,)* }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];
            pub const WORDS: &'static [&'static str] = &[$($word,)*];

            pub fn word(self) -> &'static str {
                match self { $(Self::$variant => $word,)* }
            }

            pub fn of(word: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|one| one.word() == word)
            }
        }
    };
}

words! {
    /// What is done to the device.
    Does {
        Isolate = "isolate";
        Release = "release";
        EndProcess = "end_process";
    }
}

words! {
    /// Which connections stay when a device is cut off.
    Keeps {
        ManagementOnly = "management_only";
        ChosenApps = "chosen_apps";
    }
}

words! {
    /// Whether evidence was taken before the device was changed. The approved procedure decides it, not weapon.
    Before {
        CollectedFirst = "collected_first";
        MeasureFirst = "measure_first";
        NothingToCollect = "nothing_to_collect";
    }
}

words! {
    /// What is known of a measure after it was sent.
    Stage {
        /// No answer that can be used. It may have happened.
        NotKnown = "not_known";
        /// The system was asked later and holds nothing of it.
        Absent = "absent";
        Accepted = "accepted";
        Confirmed = "confirmed";
        Failed = "failed";
    }
}

impl Stage {
    pub fn told(self) -> [&'static str; 2] {
        match self {
            Self::NotKnown => ["not known", "není známo"],
            Self::Absent => ["the system never got it", "systém ho nedostal"],
            Self::Accepted => ["accepted, not confirmed", "přijato, nepotvrzeno"],
            Self::Confirmed => ["confirmed by the system", "potvrzeno systémem"],
            Self::Failed => ["failed", "selhalo"],
        }
    }

    /// What may be told after this. What the system confirmed or refused stays. What it accepted it did
    /// get, though it may lose sight of it.
    pub fn leads_to(self, to: Self) -> bool {
        use Stage::*;
        match self {
            NotKnown => true,
            Accepted => to != Absent,
            Absent | Confirmed | Failed => false,
        }
    }

    /// Whether the same measure may be sent again. Only when it is certain that nothing came of it.
    pub fn may_repeat(self) -> bool {
        matches!(self, Self::Absent | Self::Failed)
    }
}

/// How long a permission for a measure holds.
pub const HOLDS: chrono::Duration = chrono::Duration::hours(24);

/// One process, and not whatever carries its number now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    pub started: String,
    pub sha256: String,
}

impl Process {
    /// Whether both mean one process. The script on the device takes a start that is less than a millisecond away.
    fn is(&self, other: &Self) -> bool {
        let apart = |one, two| (one - two) < chrono::Duration::milliseconds(1);
        let at = |p: &Self| chrono::DateTime::parse_from_rfc3339(&p.started).ok();
        let near = at(self)
            .zip(at(other))
            .is_some_and(|(one, two)| apart(one.max(two), one.min(two)));
        near && (self.pid, &self.sha256) == (other.pid, &other.sha256)
    }
}

/// What was permitted, read from the facts of an action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    pub does: Does,
    /// The name of a `[[manager]]` of the configuration.
    pub system: String,
    /// What the system calls the device, and the name that it has to carry there.
    pub device: String,
    pub device_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps: Option<Keeps>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<Process>,
    pub before: Before,
    /// The material that the measure may change or destroy.
    pub touches: String,
}

/// The facts that only a measure on a device has. An action that a person carries out has none of them.
pub const OWN: [&str; 10] = [
    "measure",
    "system",
    "device",
    "device_name",
    "keeps",
    "pid",
    "started",
    "sha256",
    "before",
    "touches",
];

fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Wanted {
    /// Whether both do the same to the same device, whatever the reasons beside it. The id of a device is its own
    /// under every name that the configuration gives a system.
    pub fn same_as(&self, other: &Self) -> bool {
        let process = match (&self.process, &other.process) {
            (Some(one), Some(two)) => one.is(two),
            (one, two) => one.is_none() && two.is_none(),
        };
        process && (self.does, &self.device) == (other.does, &other.device)
    }

    /// None when the action is carried out by a person outside weapon.
    pub fn of(facts: &BTreeMap<String, String>) -> Result<Option<Self>, String> {
        let given = |name: &str| facts.get(name).map(String::as_str);
        let Some(does) = given("measure").and_then(Does::of) else {
            let stray = OWN.iter().find(|name| facts.contains_key(**name));
            return stray.map_or(Ok(None), |name| {
                Err(format!("`{name}` belongs to an action with a `measure`"))
            });
        };
        let needed = |name: &str| -> Result<String, String> {
            given(name)
                .map(Into::into)
                .ok_or_else(|| format!("{} needs `{name}`", does.word()))
        };
        let only = |for_it: bool, names: &[&str]| {
            let stray = names.iter().find(|n| !for_it && facts.contains_key(**n));
            stray.map_or(Ok(()), |name| {
                Err(format!("`{name}` does not belong to {}", does.word()))
            })
        };
        only(does == Does::Isolate, &["keeps"])?;
        only(does == Does::EndProcess, &["pid", "started", "sha256"])?;
        let keeps = match does {
            Does::Isolate => Keeps::of(&needed("keeps")?),
            _ => None,
        };
        let process = match does {
            Does::EndProcess => {
                let pid = needed("pid")?;
                let pid = pid.parse().ok().filter(|pid| *pid > 0);
                let mut process = Process {
                    pid: pid.ok_or("`pid` is a number above 0")?,
                    started: needed("started")?,
                    sha256: needed("sha256")?,
                };
                let exact = chrono::DateTime::parse_from_rfc3339(&process.started);
                if exact.is_err() || !process.started.contains('.') {
                    return Err("`started` is the time to the millisecond with its zone, because a number is given out again".into());
                }
                // One instant has one form, so that the same process is never taken for another.
                let exact = exact.map(|t| {
                    t.to_utc()
                        .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
                });
                process.started = exact.unwrap_or_default();
                if !is_hash(&process.sha256) {
                    return Err(
                        "`sha256` is the hash of the program, 64 digits of 0-9 and a-f".into(),
                    );
                }
                Some(process)
            }
            _ => None,
        };
        Ok(Some(Self {
            does,
            system: needed("system")?,
            device: needed("device")?,
            device_name: needed("device_name")?,
            keeps,
            process,
            before: Before::of(&needed("before")?).ok_or("`before` is unknown")?,
            touches: needed("touches")?,
        }))
    }
}

/// Written before the measure is sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    #[serde(default)]
    pub id: String,
    /// The action that permits it.
    pub item: String,
    /// Stands in the request, and the system is asked for it when the answer got lost. The case gives it.
    #[serde(default)]
    pub mark: String,
    /// The system that it goes to, and whether that is a simulated one.
    pub system: String,
    pub simulated: bool,
    /// Where the system is and whose. Another one under the same name knows nothing of this order.
    pub address: String,
    pub by: String,
    pub why: String,
}

/// What became known of an order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub order: String,
    pub stage: Stage,
    /// What the system calls it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// The artifact that holds the answer as it came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    pub why: String,
}

/// An order with all that became known of it.
#[derive(Clone, Debug, Serialize)]
pub struct Sent {
    pub at: String,
    /// Who started it, by their own token. The name in `by` is only what they typed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<Who>,
    #[serde(flatten)]
    pub order: Order,
    pub told: Vec<Heard>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Heard {
    pub at: String,
    #[serde(flatten)]
    pub told: Told,
}

impl Sent {
    /// An order without any word is one whose answer was lost: weapon may have ended in between.
    pub fn stage(&self) -> Stage {
        self.told.last().map_or(Stage::NotKnown, |h| h.told.stage)
    }

    pub fn remote(&self) -> Option<&str> {
        self.told
            .iter()
            .rev()
            .find_map(|h| h.told.remote.as_deref())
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

    const DEVICE: [(&str, &str); 5] = [
        ("system", "edr"),
        ("device", "d1"),
        ("device_name", "desk-1"),
        ("before", "collected_first"),
        ("touches", "open connections"),
    ];

    fn with(more: &[(&str, &str)]) -> Result<Option<Wanted>, String> {
        let mut all = facts(&DEVICE);
        all.extend(facts(more));
        Wanted::of(&all)
    }

    #[test]
    fn a_measure_says_all_that_somebody_permits() {
        assert_eq!(Wanted::of(&facts(&[("owner", "x")])), Ok(None));
        assert!(Wanted::of(&facts(&DEVICE))
            .unwrap_err()
            .contains("`system`"));
        let cut = with(&[("measure", "isolate"), ("keeps", "management_only")]);
        assert_eq!(cut.unwrap().unwrap().keeps, Some(Keeps::ManagementOnly));
        assert!(with(&[("measure", "isolate")])
            .unwrap_err()
            .contains("needs `keeps`"));
        let odd = with(&[("measure", "release"), ("keeps", "chosen_apps")]);
        assert!(odd.unwrap_err().contains("does not belong to release"));
        let odd = with(&[("measure", "release"), ("pid", "7")]);
        assert!(odd.unwrap_err().contains("`pid` does not belong"));
        let bare = Wanted::of(&facts(&[("measure", "release")]));
        assert_eq!(bare.unwrap_err(), "release needs `system`");
    }

    #[test]
    fn a_process_is_one_instance_and_not_a_name() {
        let hash = "a".repeat(64);
        let end = |pid: &str, started: &str, sha256: &str| {
            with(&[
                ("measure", "end_process"),
                ("pid", pid),
                ("started", started),
                ("sha256", sha256),
            ])
        };
        let at = "2027-01-01T10:00:00.123Z";
        let one = end("7", at, &hash).unwrap().unwrap();
        let again = end("7", "2027-01-01 12:00:00.1230+02:00", &hash)
            .unwrap()
            .unwrap();
        assert_eq!(again.process.as_ref().unwrap().started, at);
        assert!(one.same_as(&again));
        let other = |at| end("7", at, &hash).unwrap().unwrap();
        assert!(one.same_as(&other("2027-01-01T10:00:00.1234Z")));
        assert!(!one.same_as(&other("2027-01-01T10:00:00.124Z")));
        let free = with(&[("measure", "release")]).unwrap().unwrap();
        assert!(free.same_as(&free) && !one.same_as(&free) && !free.same_as(&one));
        assert_eq!(one.process.unwrap().pid, 7);
        assert!(end("0", at, &hash).unwrap_err().contains("above 0"));
        assert!(end("sh", at, &hash).unwrap_err().contains("above 0"));
        assert!(end("7", "2027-01-01", &hash)
            .unwrap_err()
            .contains("to the millisecond"));
        assert!(end("7", at, "A").unwrap_err().contains("64 digits"));
    }

    #[test]
    fn only_what_certainly_did_not_happen_may_be_sent_again() {
        let may: Vec<_> = Stage::ALL.iter().filter(|s| s.may_repeat()).collect();
        assert_eq!(may, [&Stage::Absent, &Stage::Failed]);
        assert!(
            !Stage::Accepted.leads_to(Stage::Absent) && Stage::Accepted.leads_to(Stage::NotKnown)
        );
        for end in [Stage::Absent, Stage::Confirmed, Stage::Failed] {
            assert!(Stage::ALL.iter().all(|to| !end.leads_to(*to)));
        }
        for (i, stage) in Stage::ALL.iter().enumerate() {
            assert!(Stage::NotKnown.leads_to(*stage));
            assert_eq!(Stage::of(Stage::WORDS[i]), Some(*stage));
            assert!(stage.told().iter().all(|word| !word.is_empty()));
        }
    }
}
