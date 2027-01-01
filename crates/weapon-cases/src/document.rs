//! The readers that are programs: what each is called with, which bytes it may get, and what is made of its
//! answer. Nothing is started here, `weapon-flow` does that and hands over what the program said.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::acquisition::Reference;
use crate::image::judged;
use crate::outcome::Outcome;
use crate::read::{Part, Read};
use crate::recording::{self, Lost};

/// The most pages that are named one by one.
const MOST_NAMED: usize = 20;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub name: String,
    /// What it is asked with for its version.
    pub version: Vec<String>,
    pub about: String,
    /// Where it is described.
    pub source: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub id: String,
    /// The name of a [`Program`].
    pub program: String,
    pub args: Vec<String>,
    /// The name of the copy that it gets in a folder of its own, instead of the bytes on stdin.
    pub file: Option<String>,
    /// The longest it may run.
    #[serde(default = "minute")]
    pub seconds: u64,
    /// The first bytes, in hexadecimal, of what it may get. Any bytes when there are none.
    #[serde(default)]
    starts: Vec<String>,
    /// What it says on stderr when data it needs are not installed.
    absent: Option<String>,
    gives: Gives,
    name: String,
    media: String,
    pub limits: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Gives {
    Text,
    /// Text whose pages end with a form feed.
    Pages,
    /// A list of one JSON object.
    Metadata,
    /// What it says of an image, whatever its exit code is.
    Image,
    /// The same of a recording.
    Recording,
    /// The content of an image. Nothing of it is read here.
    Copy,
}

/// What is known beside the answer of a program.
#[derive(Debug, Default)]
pub struct Beside {
    pub reference: Option<Reference>,
    /// The hash of the image as a file, when it is one file.
    pub own: Option<String>,
    pub lost: Option<Vec<Lost>>,
}

fn minute() -> u64 {
    60
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct All {
    program: Vec<Program>,
    document: Vec<Document>,
}

static ALL: LazyLock<All> =
    LazyLock::new(|| toml::from_str(include_str!("../documents.toml")).expect("read by a test"));

pub fn documents() -> &'static [Document] {
    &ALL.document
}

pub fn programs() -> &'static [Program] {
    &ALL.program
}

pub fn get(id: &str) -> Option<&'static Document> {
    documents().iter().find(|d| d.id == id)
}

/// How the program went. What it answered is judged by [`Document::read`].
#[derive(Debug, Clone, PartialEq)]
pub enum Went {
    /// With its exit code, or none when a signal ended it.
    Ended(Option<i32>),
    Missing(String),
    NotStarted(String),
    TooLong,
    TooMuch,
    /// What it wrote could not be kept.
    NotKept(String),
    /// Nobody waited for the answer any more.
    Left,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub version: String,
    pub went: Went,
    pub out: Vec<u8>,
    /// The first of what it said on stderr. It may quote the document, so nobody is told it.
    pub err: String,
}

fn starts(bytes: &[u8], hex: &str) -> bool {
    let first = bytes.iter().map(|b| format!("{b:02x}"));
    first.take(hex.len() / 2).collect::<String>() == hex
}

/// The version of a program that did not tell one, or did not run.
pub const UNTOLD: &str = "not told";

/// The version in the first words of a program: the first word that starts with a digit.
pub fn version(said: &str) -> String {
    let mut words = said.split_whitespace();
    let found = words.find(|w| w.starts_with(|c: char| c.is_ascii_digit()));
    found.unwrap_or(UNTOLD).into()
}

impl Document {
    /// What it is asked with for its version. The table names the program, which a test holds.
    pub fn version(&self) -> &'static [String] {
        let own = programs().iter().find(|p| p.name == self.program);
        own.map_or(&[], |p| &p.version)
    }

    /// The command line, for the run.
    pub fn told(&self) -> String {
        let args = self.args.iter().map(|a| match a.is_empty() {
            true => "''",
            false => a,
        });
        let all: Vec<_> = std::iter::once(self.program.as_str()).chain(args).collect();
        all.join(" ")
    }

    /// Why the program does not get these bytes.
    pub fn refuses(&self, bytes: &[u8]) -> Option<Read> {
        let known = self.starts.is_empty() || self.starts.iter().any(|hex| starts(bytes, hex));
        let why = "The artifact does not start as a file that this reader takes, so the program was not started.";
        (!known).then(|| self.nothing(Outcome::InvalidInput, why.into()))
    }

    /// An answer that holds nothing, and why.
    pub fn nothing(&self, outcome: Outcome, why: String) -> Read {
        Read {
            outcome,
            limits: why,
            parts: Vec::new(),
            events: Vec::new(),
        }
    }

    /// Whether a caller may choose it as a reader.
    pub fn reads(&self) -> bool {
        !matches!(self.gives, Gives::Copy)
    }

    pub fn read(&self, said: &Said, beside: &Beside) -> Read {
        let program = &self.program;
        if let Went::Ended(Some(code)) = said.went {
            match self.gives {
                Gives::Image => return self.image(said, code, beside),
                Gives::Recording => return self.recording(said, code, beside),
                _ => {}
            }
        }
        let absent = |text: &String| said.err.contains(text.as_str());
        let (outcome, why) = match &said.went {
            Went::Ended(Some(0)) => {
                return self.made(&said.out).unwrap_or_else(|why| {
                    let why = format!("What `{program}` answered cannot be read: {why}");
                    self.nothing(Outcome::Unreadable, why)
                })
            }
            Went::Ended(_) if self.absent.as_ref().is_some_and(absent) => (
                Outcome::Missing,
                format!("`{program}` is here, but not the data of the language it was asked for."),
            ),
            Went::Ended(Some(code)) => (
                Outcome::Unreadable,
                format!("`{program}` could not read it and ended with code {code}."),
            ),
            Went::Ended(None) => (
                Outcome::Unreadable,
                format!("`{program}` was ended by a signal while it read."),
            ),
            Went::Missing(why) => (Outcome::Missing, why.clone()),
            Went::NotStarted(why) => (
                Outcome::Unavailable,
                format!("`{program}` did not run: {why}"),
            ),
            Went::TooLong => (
                Outcome::OverLimit,
                format!(
                    "`{program}` was stopped, because it took too long. Nothing of it was kept."
                ),
            ),
            Went::TooMuch => (
                Outcome::OverLimit,
                format!(
                    "`{program}` was stopped, because it said too much. Nothing of it was kept."
                ),
            ),
            Went::NotKept(why) => (
                Outcome::OverLimit,
                format!("`{program}` was stopped, because what it wrote could not be kept: {why}"),
            ),
            Went::Left => (
                Outcome::Cancelled,
                format!("`{program}` was stopped, because nobody waited for it any more."),
            ),
        };
        self.nothing(outcome, why)
    }

    /// The judgement and the words it was made of.
    fn image(&self, said: &Said, code: i32, beside: &Beside) -> Read {
        let words = words(said);
        let told = judged(
            &words,
            Some(code),
            beside.reference.as_ref(),
            beside.own.as_deref(),
        );
        let (outcome, limits) = (told.outcome(), format!("{} {}", told.says, self.limits));
        self.with_words(outcome, limits, &told, words)
    }

    fn recording(&self, said: &Said, code: i32, beside: &Beside) -> Read {
        let words = words(said);
        match recording::told(&words, &said.err, beside.lost.clone()) {
            Some(told) => {
                let (outcome, limits) = told.outcome();
                self.with_words(outcome, format!("{limits} {}", self.limits), &told, words)
            }
            None => {
                let why = format!(
                    "`{}` found no recording in it and ended with code {code}.",
                    self.program
                );
                self.nothing(Outcome::InvalidInput, why)
            }
        }
    }

    fn with_words(
        &self,
        outcome: Outcome,
        limits: String,
        told: &impl Serialize,
        words: String,
    ) -> Read {
        let told = serde_json::to_string_pretty(told).expect("it holds only texts and numbers");
        let part = |name: &str, media: &str, text: String| Part {
            name: name.into(),
            media: media.into(),
            bytes: text.into(),
        };
        let said = format!("{}.txt", self.program);
        Read {
            outcome,
            limits,
            parts: vec![
                part(&self.name, &self.media, told + "\n"),
                part(&said, "text/plain", words),
            ],
            events: Vec::new(),
        }
    }

    fn made(&self, out: &[u8]) -> Result<Read, String> {
        let (bytes, lacks) = match self.gives {
            Gives::Metadata => metadata(out)?,
            Gives::Text => (text(out)?.into(), blank(&[text(out)?])),
            Gives::Pages => {
                let text = text(out)?;
                let pages: Vec<_> = text
                    .strip_suffix('\u{c}')
                    .unwrap_or(text)
                    .split('\u{c}')
                    .collect();
                (text.into(), blank(&pages))
            }
            _ => return Ok(self.nothing(Outcome::Found, self.limits.clone())),
        };
        let (outcome, limits) = match lacks {
            None => (Outcome::Found, self.limits.clone()),
            Some(why) => (Outcome::Partial, format!("{why} {}", self.limits)),
        };
        Ok(Read {
            outcome,
            limits,
            parts: vec![Part {
                name: self.name.clone(),
                media: self.media.clone(),
                bytes,
            }],
            events: Vec::new(),
        })
    }
}

/// What it said on both ways.
fn words(said: &Said) -> String {
    format!("{}{}", String::from_utf8_lossy(&said.out), said.err)
}

fn text(out: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(out).map_err(|_| "it is no UTF-8 text".into())
}

/// Which pages have no text. That is never "nothing is there": a page can be a picture.
fn blank(pages: &[&str]) -> Option<String> {
    let blank = pages
        .iter()
        .enumerate()
        .filter(|(_, p)| p.trim().is_empty());
    let blank: Vec<_> = blank.map(|(n, _)| (n + 1).to_string()).collect();
    if blank.is_empty() {
        return None;
    }
    if blank.len() == pages.len() {
        return Some(
            "No text was found. A scan or a picture needs a reader that recognises text.".into(),
        );
    }
    let named = blank[..blank.len().min(MOST_NAMED)].join(", ");
    let more = match blank.len().saturating_sub(MOST_NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Some(format!(
        "{} of {} pages have no text ({named}{more}); they may be scans.",
        blank.len(),
        pages.len()
    ))
}

/// One line for each fact, so that each can be cited.
fn metadata(out: &[u8]) -> Result<(Vec<u8>, Option<String>), String> {
    let all: Vec<Map<String, Value>> =
        serde_json::from_slice(out).map_err(|_| "it is no list of facts")?;
    let mut facts = all.into_iter().next().ok_or("it holds no facts")?;
    // Always `-`, the name of the pipe.
    facts.remove("SourceFile");
    let warned = facts
        .keys()
        .any(|k| k.ends_with(":Warning") || k.ends_with(":Error"));
    let why = "The program warns that the file is damaged or unusual; see the facts named Warning and Error.";
    let text = Value::Object(facts);
    Ok((format!("{text:#}\n").into(), warned.then(|| why.into())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(went: Went, out: &str) -> Said {
        Said {
            version: "1".into(),
            went,
            out: out.into(),
            err: "Error: Failed loading language 'ces'".into(),
        }
    }

    fn read(id: &str, out: &str) -> Read {
        get(id)
            .unwrap()
            .read(&said(Went::Ended(Some(0)), out), &Beside::default())
    }

    #[test]
    fn a_reader_gets_no_path_and_says_what_it_leaves_out() {
        for d in documents() {
            assert!(!d.args.iter().any(|a| a.contains('/')), "{}", d.id);
            assert!(!d.version().is_empty() && d.limits.ends_with('.'));
            assert!(d.told().starts_with(&d.program));
        }
        for p in programs() {
            assert!(p.source.starts_with("https://") && !p.about.is_empty());
            assert!(documents().iter().any(|d| d.program == p.name));
        }
        let told = get("metadata").unwrap().told();
        assert_eq!(told, "exiftool -config '' -json -G1 --System:all -");
        assert!(get("mail").is_none());
    }

    #[test]
    fn a_list_of_files_is_no_picture() {
        for id in ["ocr", "ocr_czech"] {
            let ocr = get(id).unwrap();
            for bad in [
                &b"/etc/passwd\n"[..],
                b"",
                b"\x89PN",
                b"https://example.com/a.png",
            ] {
                let why = ocr.refuses(bad).unwrap();
                assert_eq!(why.outcome, Outcome::InvalidInput);
                assert!(why.parts.is_empty() && why.limits.contains("not started"));
            }
            for good in [
                &b"\x89PNG\r\n\x1a\n.."[..],
                b"\xff\xd8\xff\xe0",
                b"II*\0",
                b"MM\0*",
            ] {
                assert!(ocr.refuses(good).is_none());
            }
        }
        assert!(get("metadata").unwrap().refuses(b"anything").is_none());
    }

    #[test]
    fn a_page_without_text_is_told_and_is_not_nothing() {
        let all = read("pdf", "one\u{c}two\u{c}");
        assert_eq!((all.outcome, all.parts[0].bytes.len()), (Outcome::Found, 8));
        let some = read("pdf", "one\u{c} \n\u{c}three\u{c}");
        assert_eq!(some.outcome, Outcome::Partial);
        assert!(
            some.limits.starts_with("1 of 3 pages have no text (2);"),
            "{}",
            some.limits
        );
        let most = read("pdf", &format!("one{}", "\u{c}".repeat(26)));
        assert!(most.limits.contains("25 of 26") && most.limits.contains("21 and 5 more"));
        for empty in [read("pdf", "\u{c}"), read("ocr", ""), read("docx", "\n")] {
            assert_eq!(empty.outcome, Outcome::Partial);
            assert!(empty.limits.starts_with("No text was found."));
        }
    }

    #[test]
    fn what_a_file_says_of_itself_stands_on_lines() {
        let one = read(
            "metadata",
            r#"[{"SourceFile":"-","PDF:Producer":"x","PDF:PageCount":2}]"#,
        );
        let text = String::from_utf8(one.parts[0].bytes.clone()).unwrap();
        assert!(!text.contains("SourceFile"));
        assert_eq!(text.lines().count(), 4);
        assert_eq!(one.outcome, Outcome::Found);
        for word in ["Warning", "Error"] {
            let odd = format!(r#"[{{"ExifTool:{word}":"cut"}}]"#);
            assert_eq!(read("metadata", &odd).outcome, Outcome::Partial);
        }
        for bad in ["[]", "x"] {
            let bad = read("metadata", bad);
            assert_eq!(bad.outcome, Outcome::Unreadable);
            assert!(bad.limits.contains("cannot be read"), "{}", bad.limits);
        }
        for id in ["pdf", "docx"] {
            let mut odd = said(Went::Ended(Some(0)), "");
            odd.out = vec![0xff, 0xfe];
            assert_eq!(
                get(id).unwrap().read(&odd, &Beside::default()).outcome,
                Outcome::Unreadable
            );
        }
    }

    #[test]
    fn an_image_and_a_recording_are_judged_by_what_was_said() {
        let image = get("image").unwrap();
        assert!(image.reads() && !get("copy").unwrap().reads());
        let told = |id: &str, code, out: &str, err: &str| {
            let said = Said {
                err: err.into(),
                ..said(Went::Ended(Some(code)), out)
            };
            get(id).unwrap().read(&said, &Beside::default())
        };
        let damaged = include_str!("../tests/images/damaged.txt");
        let read = told("image", 1, damaged, "");
        assert_eq!((read.outcome, read.parts.len()), (Outcome::Partial, 2));
        assert_eq!(
            (read.parts[0].media.as_str(), read.parts[1].name.as_str()),
            (crate::image::MEDIA, "ewfverify.txt")
        );
        assert_eq!(read.parts[1].bytes, damaged.as_bytes());
        let none = include_str!("../tests/images/none.txt");
        assert_eq!(
            told("image", 1, "ewfverify 20140817", none).outcome,
            Outcome::InvalidInput
        );

        let cut = include_str!("../tests/images/recording-cut.txt");
        let read = told(
            "recording",
            1,
            cut,
            include_str!("../tests/images/recording-cut.err.txt"),
        );
        assert_eq!((read.outcome, read.parts.len()), (Outcome::Partial, 2));
        let odd = told("recording", 2, "", "capinfos: it isn't a capture file");
        assert_eq!((odd.outcome, odd.parts.len()), (Outcome::InvalidInput, 0));
        let copy = told("copy", 0, "", "");
        assert_eq!((copy.outcome, copy.parts.len()), (Outcome::Found, 0));
    }

    #[test]
    fn how_it_went_is_never_told_as_an_answer() {
        for (went, outcome) in [
            (Went::Ended(Some(1)), Outcome::Unreadable),
            (Went::Ended(None), Outcome::Unreadable),
            (Went::Missing("no pdftotext".into()), Outcome::Missing),
            (Went::NotStarted("no room".into()), Outcome::Unavailable),
            (Went::TooLong, Outcome::OverLimit),
            (Went::TooMuch, Outcome::OverLimit),
            (Went::NotKept("the disk is full".into()), Outcome::OverLimit),
            (Went::Left, Outcome::Cancelled),
        ] {
            let read = get("pdf")
                .unwrap()
                .read(&said(went, "half of it"), &Beside::default());
            assert_eq!((read.outcome, read.parts.len()), (outcome, 0));
            assert!(!read.outcome.is_whole() && !read.limits.is_empty());
        }
        let no_czech = get("ocr_czech")
            .unwrap()
            .read(&said(Went::Ended(Some(1)), ""), &Beside::default());
        assert_eq!(no_czech.outcome, Outcome::Missing);
    }

    #[test]
    fn a_version_is_found_in_what_a_program_says_first() {
        for (said, told) in [
            ("13.68\n", "13.68"),
            ("tesseract 5.5.5\n leptonica-1.87", "5.5.5"),
            ("pdftotext version 26.12.0\nCopyright 2005", "26.12.0"),
            ("", UNTOLD),
        ] {
            assert_eq!(version(said), told);
        }
    }
}
