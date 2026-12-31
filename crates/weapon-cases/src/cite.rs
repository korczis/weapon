//! Where in an artifact a statement has its support. A place that is not there is refused, so a reader who
//! follows a citation always finds something. That it says what the statement says is for the reviewer.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::redact::{redact, GONE};

/// The most characters of an excerpt.
const MOST: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// The artifact as a whole, for one that is no text.
    Whole,
    /// Lines of a text, from 1, both ends included. A record of a list is a line of it.
    Lines(usize, usize),
    /// A page of a text whose pages end with a form feed, as the readers of a PDF write it.
    Page(usize),
}

/// One citation, written `a3`, `a3#L4`, `a3#L4-7` or `a3#P2`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Cite {
    pub artifact: String,
    pub place: Place,
}

impl TryFrom<String> for Cite {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let wrong = || format!("`{text}` is no place; write a3, a3#L4, a3#L4-7 or a3#P2");
        let (artifact, place) = match text.split_once('#') {
            None => (text.as_str(), Place::Whole),
            Some((artifact, place)) => {
                let number = |t: &str| t.parse().ok().filter(|n| *n > 0).ok_or_else(wrong);
                let place = match (place.strip_prefix('L'), place.strip_prefix('P')) {
                    (Some(lines), _) => {
                        let (from, to) = lines.split_once('-').unwrap_or((lines, lines));
                        Place::Lines(number(from)?, number(to)?)
                    }
                    (_, Some(page)) => Place::Page(number(page)?),
                    _ => return Err(wrong()),
                };
                (artifact, place)
            }
        };
        let digits = artifact.strip_prefix('a').unwrap_or_default();
        let named = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        let forward = !matches!(place, Place::Lines(from, to) if from > to);
        match named && forward {
            true => Ok(Self {
                artifact: artifact.into(),
                place,
            }),
            false => Err(wrong()),
        }
    }
}

impl From<Cite> for String {
    fn from(cite: Cite) -> Self {
        cite.to_string()
    }
}

impl fmt::Display for Cite {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        write!(to, "{}", self.artifact)?;
        match self.place {
            Place::Whole => Ok(()),
            Place::Lines(from, until) if from == until => write!(to, "#L{from}"),
            Place::Lines(from, until) => write!(to, "#L{from}-{until}"),
            Place::Page(page) => write!(to, "#P{page}"),
        }
    }
}

impl Cite {
    /// What stands there without known secrets, cut to a length that a report can hold. Nothing for the whole of an artifact.
    pub fn excerpt(&self, bytes: &[u8]) -> Result<Option<String>, String> {
        if self.place == Place::Whole {
            return Ok(None);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| {
            format!("`{self}`: the artifact is no text; cite what was read out of it")
        })?;
        if self.find(text)?.trim().is_empty() {
            return Err(format!("`{self}`: nothing stands there"));
        }
        // The secrets go first: one that is cut would not be known any more.
        let found = self.find(&redact(text))?;
        let found = match found.trim() {
            "" => GONE,
            found => found,
        };
        let mut short: String = found.chars().take(MOST).collect();
        if short.len() < found.len() {
            short.push('…');
        }
        Ok(Some(short))
    }

    fn find(&self, text: &str) -> Result<String, String> {
        let nothing = |what: &str, all: usize| format!("`{self}`: the artifact has {all} {what}");
        match self.place {
            Place::Page(page) => {
                let pages: Vec<_> = text.trim_end_matches('\u{c}').split('\u{c}').collect();
                pages
                    .get(page - 1)
                    .map(|p| p.to_string())
                    .ok_or_else(|| nothing("pages", pages.len()))
            }
            Place::Lines(from, to) => {
                let lines: Vec<_> = text.lines().collect();
                let there = lines
                    .get(from - 1..to)
                    .ok_or_else(|| nothing("lines", lines.len()))?;
                Ok(there.join("\n"))
            }
            Place::Whole => Ok(text.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cite(text: &str) -> Result<Cite, String> {
        text.to_string().try_into()
    }

    #[test]
    fn the_whole_of_a_text_is_the_text() {
        let whole: Cite = "a1".to_string().try_into().unwrap();
        assert_eq!(whole.find("one\ntwo"), Ok("one\ntwo".into()));
    }

    #[test]
    fn a_place_is_written_one_way() {
        for text in ["a3", "a3#L4", "a3#L4-7", "a3#P2"] {
            let read = cite(text).unwrap();
            assert_eq!(String::from(read.clone()), text);
            assert_eq!(
                serde_json::from_str::<Cite>(&format!("\"{text}\"")).unwrap(),
                read
            );
        }
        assert_eq!(cite("a3#L4-4").unwrap().to_string(), "a3#L4");
        for wrong in [
            "", "3", "a", "ax", "a1#", "a1#L0", "a1#L7-4", "a1#P0", "a1#Lx", "a1#Q3", "../a1",
            "a1#L1-",
        ] {
            assert!(cite(wrong).unwrap_err().contains("is no place"), "{wrong}");
        }
    }

    #[test]
    fn a_place_that_is_not_there_is_refused() {
        let text = "one\ntwo\n\nfour\u{c}second page\u{c}".as_bytes();
        let at = |place: &str| cite(place).unwrap().excerpt(text);
        assert_eq!(at("a1"), Ok(None));
        assert_eq!(at("a1#L2").unwrap().unwrap(), "two");
        assert_eq!(at("a1#L1-2").unwrap().unwrap(), "one\ntwo");
        assert_eq!(at("a1#P2").unwrap().unwrap(), "second page");
        assert!(at("a1#L3").unwrap_err().contains("nothing stands there"));
        assert!(at("a1#L2-9").unwrap_err().contains("has 4 lines"));
        assert!(at("a1#P3").unwrap_err().contains("has 2 pages"));
        assert!(cite("a1#L1")
            .unwrap()
            .excerpt(&[0xff])
            .unwrap_err()
            .contains("no text"));
        let long = "ž".repeat(MOST + 1);
        let short = cite("a1#L1")
            .unwrap()
            .excerpt(long.as_bytes())
            .unwrap()
            .unwrap();
        assert_eq!(short.chars().count(), MOST + 1);
        assert!(short.ends_with('…'));
    }
}
