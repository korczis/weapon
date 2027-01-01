//! What a program said of an image, in words that keep apart what its exit code does not: `ewfverify` ends with 1
//! for an image that was changed, for one that was cut short and for a file that is no image.
//!
//! An image that agrees with itself is not thereby the one that was made: the hash lies in the same file, and
//! whoever makes the image anew makes that hash too. Only a hash that came another way says more.

use serde::{Deserialize, Serialize};

use crate::acquisition::Reference;
use crate::outcome::Outcome;

/// The judgement, as an artifact that only weapon makes.
pub const MEDIA: &str = "application/vnd.weapon.verification+json";

/// The first bytes of an image that `ewfverify` knows.
pub const EWF: &[u8] = b"EVF\x09\x0d\x0a\xff\x00";

/// The most places of damage that are named one by one.
const MOST_NAMED: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// It was read to its end, and its content has the hash that is stored in it.
    Whole,
    /// It has an end with a hash, and the content is another one.
    Damaged,
    /// Its end, where the hash stands, is not there.
    CutShort,
    /// The program could not open it as an image.
    NoImage,
    /// What the program said fits none of these.
    NotKnown,
}

/// What a hash from elsewhere says of the content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agrees {
    /// None was given, so the image only agrees or disagrees with itself.
    NotGiven,
    Yes,
    No,
    /// It was given, and nothing here could be compared with it.
    NotCompared,
}

/// What was seen in the answer. The judgement is modelled in `lean/Weapon/Images.lean`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// The program said that it could not open the image.
    pub refused: bool,
    /// It read to the end and told the hash of what it read.
    pub read: bool,
    /// The image holds a hash of its content.
    pub stored: bool,
    /// The two are the same.
    pub same: bool,
    /// Some sectors do not agree with their own checksum.
    pub errors: bool,
    /// The program ended with 0 and said that it succeeded.
    pub success: bool,
}

pub fn judge(seen: Seen) -> Verdict {
    match seen {
        Seen {
            refused: true,
            read: false,
            success: false,
            ..
        } => Verdict::NoImage,
        Seen { refused: true, .. } | Seen { read: false, .. } => Verdict::NotKnown,
        Seen {
            stored: false,
            errors: true,
            success: false,
            ..
        } => Verdict::CutShort,
        Seen { stored: false, .. } => Verdict::NotKnown,
        Seen {
            same: true,
            errors: false,
            success: true,
            ..
        } => Verdict::Whole,
        Seen { success: true, .. }
        | Seen {
            same: true,
            errors: false,
            ..
        } => Verdict::NotKnown,
        _ => Verdict::Damaged,
    }
}

/// The sectors from `first` to `last`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sectors {
    pub first: u64,
    pub last: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hashes {
    pub md5: Option<String>,
    pub sha256: Option<String>,
}

/// The judgement of an image, kept as an artifact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Judged {
    pub verdict: Verdict,
    /// The hashes that stand in the image, and those of the content as it was read.
    pub stored: Hashes,
    pub content: Hashes,
    pub damaged_sectors: Vec<Sectors>,
    /// How many places of damage are not named.
    pub more_damage: usize,
    pub reference: Agrees,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_from: Option<String>,
    pub says: String,
}

fn hash(text: &str) -> Option<String> {
    let hex = text.len() >= 32 && text.bytes().all(|b| b.is_ascii_hexdigit());
    hex.then(|| text.to_ascii_lowercase())
}

/// Judge what `ewfverify` answered, with its exit code. `own` is the hash of the file itself, when it is one.
pub fn judged(
    said: &str,
    code: Option<i32>,
    reference: Option<&Reference>,
    own: Option<&str>,
) -> Judged {
    let (mut stored, mut content) = (Hashes::default(), Hashes::default());
    let mut damaged = Vec::new();
    let (mut refused, mut success, mut errors) = (false, false, false);
    for line in said.lines().map(str::trim) {
        let end = || line.split_whitespace().last().and_then(hash);
        refused |= line.starts_with("Unable to open EWF image");
        success |= line == "ewfverify: SUCCESS";
        errors |= line.starts_with("Sector validation errors");
        for (kind, hashes) in [
            ("stored in file:", &mut stored),
            ("calculated over data:", &mut content),
        ] {
            if line.starts_with(&format!("MD5 hash {kind}")) {
                hashes.md5 = end();
            }
            if line.starts_with(&format!("SHA256 hash {kind}")) {
                hashes.sha256 = end();
            }
        }
        let place = line.strip_prefix("at sector(s): ").and_then(|rest| {
            let mut words = rest.split_whitespace();
            let first = words.next()?.parse().ok()?;
            let last = words.nth(1)?.parse().ok()?;
            Some(Sectors { first, last })
        });
        damaged.extend(place);
    }
    // Each stored hash is compared, and one that was not calculated is no agreement.
    let pairs = [
        (&stored.md5, &content.md5),
        (&stored.sha256, &content.sha256),
    ];
    let same = pairs.iter().all(|(s, c)| s.is_none() || s == c);
    let seen = Seen {
        refused,
        read: content.md5.is_some(),
        stored: stored.md5.is_some() || stored.sha256.is_some(),
        same,
        errors: errors || !damaged.is_empty(),
        success: success && code == Some(0),
    };
    let verdict = judge(seen);
    let agrees = reference.map_or(Agrees::NotGiven, |r| {
        let wanted = Some(r.hash.to_ascii_lowercase());
        let own = own.map(str::to_string);
        match wanted == content.md5 || wanted == content.sha256 || wanted == own {
            true => Agrees::Yes,
            false => Agrees::No,
        }
    });
    let more = damaged.len().saturating_sub(MOST_NAMED);
    damaged.truncate(MOST_NAMED);
    Judged {
        says: says(verdict, agrees).into(),
        verdict,
        stored,
        content,
        damaged_sectors: damaged,
        more_damage: more,
        reference: agrees,
        reference_from: reference.map(|r| r.from.clone()),
    }
}

fn says(verdict: Verdict, reference: Agrees) -> &'static str {
    match (verdict, reference) {
        (Verdict::Whole, Agrees::Yes) => "The image is whole, and its content has the hash that came another way.",
        (Verdict::Whole, Agrees::No) => "The image agrees with itself, and its content does not have the hash that came another way. It is not the one that hash was made of.",
        (Verdict::Whole, _) => "The image agrees with itself. Whoever made it anew would have made that hash too, and no hash from elsewhere was given.",
        (Verdict::Damaged | Verdict::NotKnown, Agrees::No) => "The content does not have the hash that came another way. This is not what that hash was made of.",
        (Verdict::Damaged, _) => "The content is not what the image was made with. The sectors that were found damaged are named.",
        (Verdict::CutShort, _) => "The end of the image is not there, so nobody can tell from it what the content was.",
        (Verdict::NoImage, _) => "The program could not open it as an image.",
        (Verdict::NotKnown, _) => "What the program said does not show whether the image is whole.",
    }
}

/// The hash of the content, if the judgement allows a copy to be made of it.
pub fn copied_from(told: &Judged) -> Result<&str, String> {
    match (told.verdict, told.reference, told.content.sha256.as_deref()) {
        (Verdict::Whole, Agrees::Yes | Agrees::NotGiven, Some(hash)) => Ok(hash),
        (Verdict::Whole, _, Some(_)) => {
            Err("its content does not have the hash that came another way".into())
        }
        _ => Err("it was not found whole".into()),
    }
}

impl Judged {
    /// How the run ended. Only a whole image was looked at whole.
    pub fn outcome(&self) -> Outcome {
        match self.verdict {
            Verdict::Whole => Outcome::Found,
            Verdict::Damaged | Verdict::CutShort => Outcome::Partial,
            Verdict::NoImage => Outcome::InvalidInput,
            Verdict::NotKnown => Outcome::Unreadable,
        }
    }
}

/// How the last segment ends: with the end of the image, with the word that another one follows, or otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    Next,
    Other,
}

/// The last section of a segment is 76 bytes long and starts with its type.
pub const LAST: u64 = 76;

pub fn end(last: &[u8]) -> End {
    match last {
        [b'd', b'o', b'n', b'e', 0, ..] => End::Done,
        [b'n', b'e', b'x', b't', 0, ..] => End::Next,
        _ => End::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: &str = include_str!("../tests/images/whole.txt");
    const DAMAGED: &str = include_str!("../tests/images/damaged.txt");
    const CUT: &str = include_str!("../tests/images/cut.txt");
    const NONE: &str = include_str!("../tests/images/none.txt");
    const MD5: &str = "5d2f5d5e32582cc578f2390d83d9f4e0";
    const SHA256: &str = "19d75d38ba5e7ede94346c85de25785ac0f00d1ea743a5ed22699a43f9841354";

    fn by(hash: &str) -> Option<Reference> {
        Some(Reference {
            hash: hash.into(),
            from: "the protocol on paper".into(),
        })
    }

    #[test]
    fn what_the_program_printed_tells_apart_what_its_code_does_not() {
        for (said, code, verdict, outcome) in [
            (WHOLE, 0, Verdict::Whole, Outcome::Found),
            (DAMAGED, 1, Verdict::Damaged, Outcome::Partial),
            (CUT, 1, Verdict::CutShort, Outcome::Partial),
            (NONE, 1, Verdict::NoImage, Outcome::InvalidInput),
            (
                "ewfverify 20140817",
                1,
                Verdict::NotKnown,
                Outcome::Unreadable,
            ),
            ("", 0, Verdict::NotKnown, Outcome::Unreadable),
            // The words of success with another code, or the code without the words.
            (WHOLE, 1, Verdict::NotKnown, Outcome::Unreadable),
            (
                &WHOLE.replace("SUCCESS", "?"),
                0,
                Verdict::NotKnown,
                Outcome::Unreadable,
            ),
        ] {
            let told = judged(said, Some(code), None, None);
            assert_eq!((told.verdict, told.outcome()), (verdict, outcome), "{said}");
            assert_eq!(told.reference, Agrees::NotGiven);
        }
        let damaged = judged(DAMAGED, Some(1), None, None);
        assert_eq!(
            damaged.damaged_sectors,
            [Sectors {
                first: 3840,
                last: 3903
            }]
        );
        assert_eq!(damaged.stored.md5.as_deref(), Some(MD5));
        assert_ne!(damaged.content.md5, damaged.stored.md5);
        assert_eq!(judged(CUT, Some(1), None, None).stored, Hashes::default());
        assert_eq!(judged(WHOLE, None, None, None).verdict, Verdict::NotKnown);
    }

    #[test]
    fn an_image_that_agrees_with_itself_is_confirmed_by_nobody() {
        let alone = judged(WHOLE, Some(0), None, None);
        assert!(alone.says.contains("agrees with itself"));
        for hash in [MD5, SHA256, &SHA256.to_uppercase()] {
            let told = judged(WHOLE, Some(0), by(hash).as_ref(), None);
            assert_eq!(
                (told.verdict, told.reference),
                (Verdict::Whole, Agrees::Yes)
            );
            assert_eq!(
                told.reference_from.as_deref(),
                Some("the protocol on paper")
            );
        }
        let own = "a".repeat(64);
        assert_eq!(
            judged(WHOLE, Some(0), by(&own).as_ref(), Some(&own)).reference,
            Agrees::Yes
        );
        let other = judged(WHOLE, Some(0), by(&own).as_ref(), None);
        assert_eq!(
            (other.verdict, other.reference),
            (Verdict::Whole, Agrees::No)
        );
        assert!(other.says.contains("is not the one"));
    }

    #[test]
    fn every_verdict_has_its_words() {
        let all = [
            Verdict::Whole,
            Verdict::Damaged,
            Verdict::CutShort,
            Verdict::NoImage,
            Verdict::NotKnown,
        ];
        for verdict in all {
            for agrees in [
                Agrees::NotGiven,
                Agrees::Yes,
                Agrees::No,
                Agrees::NotCompared,
            ] {
                assert!(says(verdict, agrees).ends_with('.'));
            }
        }
    }

    #[test]
    fn a_copy_is_made_of_a_whole_image_only() {
        assert_eq!(copied_from(&judged(WHOLE, Some(0), None, None)), Ok(SHA256));
        assert_eq!(
            copied_from(&judged(WHOLE, Some(0), by(MD5).as_ref(), None)),
            Ok(SHA256)
        );
        let other = by(&"a".repeat(64));
        assert!(copied_from(&judged(WHOLE, Some(0), other.as_ref(), None))
            .unwrap_err()
            .contains("another way"));
        for (said, code) in [(DAMAGED, 1), (CUT, 1), (NONE, 1)] {
            assert!(copied_from(&judged(said, Some(code), None, None)).is_err());
        }
    }

    #[test]
    fn damage_in_many_places_is_counted() {
        let many: String = (0..1005)
            .map(|n| format!("\tat sector(s): {n} - {n} (number: 1) in segment file(s):\n"))
            .collect();
        let told = judged(&format!("{many}at sector(s): odd"), Some(1), None, None);
        assert_eq!(
            (told.damaged_sectors.len(), told.more_damage),
            (MOST_NAMED, 5)
        );
    }

    #[test]
    fn a_segment_says_whether_another_one_follows() {
        assert_eq!(end(b"done\0\0"), End::Done);
        assert_eq!(end(b"next\0\0"), End::Next);
        assert_eq!(end(b"doneness"), End::Other);
        assert_eq!(end(b""), End::Other);
    }
}
