//! How material came to be: a copy of a whole medium, an export of chosen files, a snapshot, a look at a system
//! that went on running, or an image that somebody hands over. Each says what the person has to tell about it and
//! what it cannot show.
//!
//! The kind is the word of the person. What a file says of itself, such as `Is physical: yes` in an image that a
//! program made from a stream, decides nothing here. weapon vouches for the bytes from the moment it took them over.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::image::Agrees;

/// The form of the record. It is an artifact of the case, like the files it names.
pub const FORM: &str = "weapon-acquisition/1";
pub const MEDIA: &str = "application/vnd.weapon.acquisition+json";

/// What can be told of an acquisition, what it means, and its name in English and in Czech.
pub const FACTS: [(&str, &str, [&str; 2]); 4] = [
    (
        "range",
        "What was copied and what was not: the medium and its sectors, the folders, the interface",
        ["range", "rozsah"],
    ),
    (
        "read_errors",
        "Which parts could not be read, or that there were none",
        ["read errors", "chyby čtení"],
    ),
    (
        "write_protection",
        "How the source was kept from being changed, or that it was not",
        ["write protection", "ochrana proti zápisu"],
    ),
    (
        "consistency",
        "Whether the source changed meanwhile, and whether its parts belong to one moment",
        ["consistency", "konzistence"],
    ),
];

macro_rules! kinds {
    ($($(#[$about:meta])* $name:ident = $word:literal, $told:expr, $needs:expr, $en:literal, $cs:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Kind { $($(#[$about])* $name,)* }

        impl Kind {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            pub fn word(self) -> &'static str {
                match self { $(Self::$name => $word,)* }
            }

            /// Its name in a report, in English and in Czech.
            pub fn told(self) -> [&'static str; 2] {
                match self { $(Self::$name => $told,)* }
            }

            /// The facts without which weapon does not take it over.
            pub fn needs(self) -> &'static [&'static str] {
                match self { $(Self::$name => &$needs,)* }
            }

            /// What it cannot show, in English and in Czech.
            pub fn admits(self) -> [&'static str; 2] {
                match self { $(Self::$name => [$en, $cs],)* }
            }
        }
    };
}

kinds! {
    /// Every sector of a medium, also those that no file uses.
    PhysicalImage = "physical_image", ["image of a whole medium", "obraz celého média"], ["range", "read_errors", "write_protection"],
        "It holds what the medium gave when it was read. What stood in an unreadable sector is not in it, and an encrypted medium stays encrypted.",
        "Obsahuje to, co médium při čtení vydalo. Co stálo v nečitelném sektoru, v něm není, a šifrované médium zůstává zašifrované.";
    /// Files or records that somebody chose.
    LogicalExport = "logical_export", ["export of chosen data", "export vybraných dat"], ["range", "consistency"],
        "It holds what was chosen. Deleted files, free space and what the program that exported left out are not in it.",
        "Obsahuje to, co někdo vybral. Smazané soubory, volné místo a to, co vynechal exportující program, v něm nejsou.";
    /// The state that a system kept of itself at one moment.
    Snapshot = "snapshot", ["snapshot", "snapshot"], ["range", "consistency"],
        "It holds what the system had written by then. What was only in memory is not in it, and a database in it may be unfinished.",
        "Obsahuje to, co měl systém v tu chvíli zapsané. Co bylo jen v paměti, v něm není, a databáze v něm může být nedokončená.";
    /// Taken from a system that went on running.
    LiveCollection = "live_collection", ["collected from a running system", "sběr z běžícího systému"], ["range", "consistency"],
        "The system went on and the collection itself changed it. Its parts come from different moments, and nobody can repeat it.",
        "Systém běžel dál a samotný sběr ho změnil. Jeho části pocházejí z různých okamžiků a nikdo ho nezopakuje.";
    /// An image or a recording that somebody else made.
    HandedOver = "handed_over", ["handed over, made by somebody else", "předáno, pořídil někdo jiný"], [],
        "Nobody in this case saw how it was made. What is told about that is the word of the one who handed it over.",
        "Nikdo v tomto případu neviděl, jak vznikl. Co se o tom říká, je slovo toho, kdo ho předal.";
}

/// A file that belongs to it, in its order, by the id of its artifact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub artifact: String,
    pub name: String,
    pub sha256: String,
    pub bytes: u64,
}

/// A hash of the content that came another way than the files, and which way that was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    pub hash: String,
    pub from: String,
}

/// What a person says of an acquisition.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Given {
    pub kind: Kind,
    /// Who says so. weapon does not verify the name.
    pub by: String,
    /// The facts that were told, by the names in [`FACTS`].
    pub facts: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Reference>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Acquisition {
    pub form: String,
    #[serde(flatten)]
    pub given: Given,
    /// The facts that nobody told.
    pub untold: Vec<String>,
    pub segments: Vec<Segment>,
    /// The segments that belong to it and were not there.
    pub missing: Vec<String>,
    /// From here on weapon vouches that the bytes are the same. It says nothing of the time before.
    pub vouched_from: String,
    /// What the reference says of the file itself. That of an image is for its verification to judge.
    pub compared: Agrees,
}

impl Given {
    /// Whether all is told that its kind has to tell.
    pub fn check(&self) -> Result<(), String> {
        if self.by.trim().is_empty() {
            return Err("`by` is empty".into());
        }
        for (name, text) in &self.facts {
            if !FACTS.iter().any(|(known, ..)| known == name) {
                return Err(format!("an acquisition has no `{name}`"));
            }
            if text.trim().is_empty() {
                return Err(format!("`{name}` is empty"));
            }
        }
        let lacks = self
            .kind
            .needs()
            .iter()
            .find(|n| !self.facts.contains_key(**n));
        if let Some(name) = lacks {
            return Err(format!(
                "a {} has to say `{name}`; write also that it is not known, if so",
                self.kind.word().replace('_', " ")
            ));
        }
        if let Some(reference) = &self.reference {
            let hex = reference.hash.bytes().all(|b| b.is_ascii_hexdigit());
            if !hex || ![32, 64].contains(&reference.hash.len()) {
                return Err("`reference` is an MD5 or a SHA-256 in hex digits".into());
            }
            if reference.from.trim().is_empty() {
                return Err("`reference` needs `reference_from`, the way it came".into());
            }
        }
        Ok(())
    }

    /// The facts that nobody told.
    pub fn untold(&self) -> Vec<String> {
        let all = FACTS.iter().map(|(name, ..)| (*name).to_string());
        all.filter(|name| !self.facts.contains_key(name)).collect()
    }
}

/// Compare the reference with the files as they were taken over. A hash of another kind, or of an image that
/// wraps its content, is not compared here, and that is told.
pub fn compared(reference: Option<&Reference>, segments: &[Segment], image: bool) -> Agrees {
    match (reference, segments) {
        (None, _) => Agrees::NotGiven,
        (Some(r), [one]) if r.hash.eq_ignore_ascii_case(&one.sha256) => Agrees::Yes,
        (Some(r), [_]) if r.hash.len() == 64 && !image => Agrees::No,
        _ => Agrees::NotCompared,
    }
}

/// The record in an artifact, if it is one.
pub fn read(media: &str, bytes: &[u8]) -> Option<Acquisition> {
    let read: Option<Acquisition> = serde_json::from_slice(bytes).ok();
    read.filter(|a| media == MEDIA && a.form == FORM && !a.segments.is_empty())
}

/// The number of a segment from its ending: E01 to E99, then EAA to ZZZ, as the format counts them. Other files
/// have such endings too, `.exe` and `.raw` among them, so whoever asks looks at the first bytes as well.
pub fn number(ending: &str) -> Option<usize> {
    let upper = ending.to_ascii_uppercase();
    let b: [u8; 3] = upper.as_bytes().try_into().ok()?;
    let letter = |b: u8| b.is_ascii_uppercase().then(|| usize::from(b - b'A'));
    let first = letter(b[0])?.checked_sub(4)?;
    match (b[1].is_ascii_digit(), b[2].is_ascii_digit()) {
        (true, true) if first == 0 => {
            let n = usize::from(b[1] - b'0') * 10 + usize::from(b[2] - b'0');
            (n > 0).then_some(n)
        }
        (false, false) => Some(100 + first * 676 + letter(b[1])? * 26 + letter(b[2])?),
        _ => None,
    }
}

/// The ending of a segment with this number.
pub fn ending(n: usize) -> String {
    let letter = |n: usize| char::from(b'A' + u8::try_from(n % 26).unwrap_or(0));
    match n.checked_sub(100) {
        None => format!("E{n:02}"),
        Some(n) => [4 + n / 676, n / 26, n].map(letter).iter().collect(),
    }
}

/// The name without its ending, and the number of the segment, if it is named as one.
pub fn segment(name: &str) -> Option<(&str, usize)> {
    let (stem, end) = name.rsplit_once('.')?;
    Some((stem, number(end)?))
}

/// The files that belong to `name` among `there`, in their order, and the names of those that are missing between
/// them. A name that is no first segment stands for itself.
pub fn belonging(name: &str, there: &[String]) -> (Vec<String>, Vec<String>) {
    let Some((stem, 1)) = segment(name) else {
        return (vec![name.into()], Vec::new());
    };
    let mut all: Vec<(usize, &String)> = there
        .iter()
        .filter_map(|other| {
            let (own, n) = segment(other)?;
            // On a disk that tells the letters apart, another case is another image.
            let same = own == stem
                && other.as_bytes()[own.len() + 1].is_ascii_uppercase()
                    == name.as_bytes()[own.len() + 1].is_ascii_uppercase();
            same.then_some((n, other))
        })
        .collect();
    all.sort();
    let last = all.last().map_or(1, |(n, _)| *n);
    let has = |n: usize| all.iter().any(|(m, _)| *m == n);
    let gone = (1..=last).filter(|n| !has(*n));
    (
        all.iter().map(|(_, name)| (*name).clone()).collect(),
        gone.map(|n| named(name, stem, n)).collect(),
    )
}

/// The name that segment `n` would have beside `first`.
pub fn named(first: &str, stem: &str, n: usize) -> String {
    let own = ending(n);
    let small = first.ends_with("e01");
    let own = if small { own.to_ascii_lowercase() } else { own };
    format!("{stem}.{own}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(kind: Kind, facts: &[&str]) -> Given {
        let facts = facts.iter().map(|f| ((*f).into(), "told".into())).collect();
        Given {
            kind,
            by: "ann".into(),
            facts,
            reference: None,
        }
    }

    #[test]
    fn each_kind_has_to_say_what_it_cannot_show() {
        for kind in Kind::ALL {
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.word());
            assert!(kind.admits().iter().all(|t| t.ends_with('.')));
            let all = given(*kind, kind.needs());
            all.check().unwrap();
            assert_eq!(all.untold().len(), 4 - kind.needs().len());
            for left in kind.needs() {
                let mut less = all.clone();
                less.facts.remove(*left);
                let why = less.check().unwrap_err();
                assert!(why.contains(&format!("has to say `{left}`")), "{why}");
            }
        }
        // Somebody else's image says nothing by itself, and that is told.
        assert_eq!(given(Kind::HandedOver, &[]).untold().len(), 4);
    }

    #[test]
    fn a_fact_that_is_empty_or_unknown_is_refused() {
        let mut bad = given(Kind::HandedOver, &["colour"]);
        assert!(bad.check().unwrap_err().contains("no `colour`"));
        bad.facts = [("range".to_string(), " ".to_string())].into();
        assert_eq!(bad.check().unwrap_err(), "`range` is empty");
        let mut one = given(Kind::HandedOver, &[]);
        one.by = " ".into();
        assert_eq!(one.check().unwrap_err(), "`by` is empty");
        one.by = "ann".into();
        for (hash, from, why) in [
            ("abc", "a letter", Some("MD5 or a SHA-256")),
            (&"g".repeat(64)[..], "a letter", Some("MD5 or a SHA-256")),
            (&"a".repeat(32), " ", Some("the way it came")),
            (&"a".repeat(64), "a letter", None),
        ] {
            one.reference = Some(Reference {
                hash: hash.into(),
                from: from.into(),
            });
            assert_eq!(one.check().is_ok(), why.is_none());
            assert!(why.is_none_or(|w| one.check().unwrap_err().contains(w)));
        }
    }

    #[test]
    fn segments_are_counted_as_the_format_counts_them() {
        for (end, n) in [
            ("E01", 1),
            ("e99", 99),
            ("EAA", 100),
            ("EAB", 101),
            ("EZZ", 775),
            ("FAA", 776),
            ("ZZZ", 14971),
        ] {
            assert_eq!(number(end), Some(n), "{end}");
            assert_eq!(ending(n), end.to_ascii_uppercase());
        }
        for end in ["E00", "DAA", "F01", "E1A", "E1", "pcap", "č0"] {
            assert_eq!(number(end), None, "{end}");
        }
    }

    #[test]
    fn what_belongs_together_is_found_and_what_is_missing_is_named() {
        let there = [
            "b.E01", "a.E03", "a.E01", "a.e02", "a.E05", "a.txt", "aa.E02",
        ];
        let there = there.map(String::from);
        let (all, gone) = belonging("a.E01", &there);
        assert_eq!(all, ["a.E01", "a.E03", "a.E05"]);
        assert_eq!(gone, ["a.E02", "a.E04"]);
        let (all, gone) = belonging("a.e01", &["a.e01".into(), "a.e03".into()]);
        assert_eq!((all.len(), gone), (2, vec!["a.e02".to_string()]));
        for alone in ["a.E03", "a.raw", "none"] {
            assert_eq!(belonging(alone, &there), (vec![alone.to_string()], vec![]));
        }
    }

    #[test]
    fn a_reference_is_compared_with_the_file_it_can_be_of() {
        let segment = |sha256: &str| Segment {
            artifact: "a1".into(),
            name: "x".into(),
            sha256: sha256.into(),
            bytes: 1,
        };
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let of = |hash: &str| {
            Some(Reference {
                hash: hash.into(),
                from: "a letter".into(),
            })
        };
        for (reference, files, image, told) in [
            (None, vec![segment(&a)], false, Agrees::NotGiven),
            (of(&a.to_uppercase()), vec![segment(&a)], true, Agrees::Yes),
            (of(&b), vec![segment(&a)], false, Agrees::No),
            (of(&b), vec![segment(&a)], true, Agrees::NotCompared),
            (
                of(&"a".repeat(32)),
                vec![segment(&a)],
                false,
                Agrees::NotCompared,
            ),
            (
                of(&a),
                vec![segment(&a), segment(&b)],
                true,
                Agrees::NotCompared,
            ),
        ] {
            assert_eq!(compared(reference.as_ref(), &files, image), told);
        }
    }

    #[test]
    fn only_a_whole_record_is_read() {
        let record = Acquisition {
            form: FORM.into(),
            given: given(Kind::HandedOver, &[]),
            untold: vec![],
            segments: vec![Segment {
                artifact: "a1".into(),
                name: "x".into(),
                sha256: "0".into(),
                bytes: 1,
            }],
            missing: vec![],
            vouched_from: "now".into(),
            compared: Agrees::NotGiven,
        };
        let bytes = serde_json::to_vec(&record).unwrap();
        assert_eq!(read(MEDIA, &bytes).unwrap().segments, record.segments);
        assert!(read("text/plain", &bytes).is_none() && read(MEDIA, b"{}").is_none());
        let empty = Acquisition {
            segments: vec![],
            ..record
        };
        assert!(read(MEDIA, &serde_json::to_vec(&empty).unwrap()).is_none());
    }
}
