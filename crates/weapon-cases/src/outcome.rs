//! How a run ended. The exit code of a program is kept beside it and never stands for it.

use serde::{Deserialize, Serialize};

macro_rules! outcomes {
    ($($(#[$about:meta])* $name:ident = $word:literal, $whole:literal, $en:literal, $cs:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum Outcome { $($(#[$about])* #[serde(rename = $word)] $name,)* }

        impl Outcome {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            pub fn word(self) -> &'static str {
                match self { $(Self::$name => $word,)* }
            }

            /// Whether the run looked at all it was asked to look at. Only then does "nothing" mean that
            /// nothing is there. Modelled in `lean/Weapon/Cases.lean`.
            pub fn is_whole(self) -> bool {
                match self { $(Self::$name => $whole,)* }
            }

            /// In the languages of a report: English, Czech.
            pub fn told(self) -> [&'static str; 2] {
                match self { $(Self::$name => [$en, $cs],)* }
            }
        }
    };
}

outcomes! {
    Found = "found", true, "finished with results", "dokončeno s výsledky";
    /// Nothing matched in the scope that the run names.
    Nothing = "nothing_found", true, "finished, no matching record in the named scope",
        "dokončeno, v uvedeném rozsahu není odpovídající záznam";
    Partial = "partial", false, "a part of the result only", "jen část výsledku";
    Unavailable = "unavailable", false, "the source did not answer", "zdroj neodpověděl";
    Denied = "denied", false, "the source refused access", "zdroj odmítl přístup";
    InvalidInput = "invalid_input", false, "the input was refused", "vstup byl odmítnut";
    OverLimit = "limit_exceeded", false, "a limit was exceeded", "byl překročen limit";
    Cancelled = "cancelled", false, "cancelled", "zrušeno";
    Unreadable = "contract_failed", false, "the answer could not be read", "odpověď se nepodařilo přečíst";
    Missing = "dependency_missing", false, "a program it needs is not there", "chybí program, který potřebuje";
    NotLive = "not_verified_live", false, "nobody verified it on the live source",
        "nikdo to neověřil na živém zdroji";
}

/// The outcome of several runs that answer one question: whole only when each of them is.
pub fn together(all: &[Outcome]) -> Outcome {
    match all.iter().find(|o| !o.is_whole()) {
        Some(one) if all.len() == 1 => *one,
        Some(_) => Outcome::Partial,
        None if all.contains(&Outcome::Found) => Outcome::Found,
        None if all.is_empty() => Outcome::NotLive,
        None => Outcome::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_is_the_same_word_everywhere() {
        for outcome in Outcome::ALL {
            let word = serde_json::to_value(outcome).unwrap();
            assert_eq!(word, outcome.word());
            assert_eq!(serde_json::from_value::<Outcome>(word).unwrap(), *outcome);
            assert!(outcome.told().iter().all(|t| !t.is_empty()));
        }
        assert_eq!(Outcome::ALL.iter().filter(|o| o.is_whole()).count(), 2);
    }

    #[test]
    fn a_part_never_becomes_the_whole() {
        use Outcome::*;
        for one in Outcome::ALL {
            assert_eq!(together(&[*one]), *one);
            for other in Outcome::ALL {
                let both = together(&[*one, *other]);
                assert_eq!(both.is_whole(), one.is_whole() && other.is_whole());
                assert_eq!(both, together(&[*other, *one]));
            }
        }
        assert_eq!(together(&[Nothing, Found]), Found);
        assert_eq!(together(&[Nothing, Nothing]), Nothing);
        assert_eq!(together(&[]), NotLive);
    }
}
