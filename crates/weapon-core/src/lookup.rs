//! How an operation asks a passive program of the arsenal, such as whois. This crate starts no
//! program: `weapon` puts in who does, as with the servers inside weapon ([`crate::transport`]).

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};

use crate::audit::Audit;
use crate::config::Config;
use crate::document::ReadWith;
use crate::providers::Program;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    /// Only a short word, since it stands in the log also when it is refused.
    #[serde(deserialize_with = "word")]
    pub tool: String,
    /// It ends up on a command line, which others on this machine can read, and in the log.
    #[serde(deserialize_with = "bare")]
    pub target: String,
}

fn word<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let text = String::deserialize(from)?;
    // It may hold a hyphen and not begin with one, as an option would.
    let known = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    match text.len() <= 32 && !text.starts_with('-') && text.bytes().all(known) {
        true => Ok(text),
        false => Err(D::Error::custom("`tool` is not the name of a program")),
    }
}

/// The most characters of a host name. Two addresses with a dash are shorter.
const LONGEST: usize = 253;

/// A host name or an address. A URL can hold a password, so it is refused without being repeated.
fn bare<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let text = String::deserialize(from)?;
    let known = |b: u8| b.is_ascii_alphanumeric() || b"._-/".contains(&b);
    match text.len() <= LONGEST && text.bytes().all(known) {
        true => Ok(text),
        false => Err(D::Error::custom(
            "`target` is a host name or an IPv4 address, not a URL",
        )),
    }
}

/// One question and who asks it.
pub struct Question<'a> {
    pub cfg: &'a Config,
    pub audit: &'a Audit,
    pub caller: &'a str,
    pub asked: &'a Lookup,
    /// Set when nobody waits for the answer any more.
    pub gone: &'a AtomicBool,
}

pub type Ask = Arc<dyn Fn(&Question) -> Result<Value, String> + Send + Sync>;

/// Looks for the programs of the arsenal on this machine. It starts none.
pub type Find = Arc<dyn Fn() -> Vec<Program> + Send + Sync>;

/// Who runs the programs, and how many run now. The copies of a configuration share the number.
#[derive(Clone, Default)]
pub struct Lookups {
    ask: Option<Ask>,
    find: Option<Find>,
    read: Option<ReadWith>,
    running: Arc<AtomicUsize>,
}

/// One of the places, free again when it is dropped.
pub(crate) struct Place<'a>(&'a AtomicUsize);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Lookups {
    pub fn new(ask: Ask) -> Self {
        Self {
            ask: Some(ask),
            find: None,
            read: None,
            running: Arc::default(),
        }
    }

    /// The same, with who looks for the programs.
    pub fn finding(self, find: Find) -> Self {
        let find = Some(find);
        Self { find, ..self }
    }

    /// The same, with who starts the programs that read a document.
    pub fn reading(self, read: ReadWith) -> Self {
        let read = Some(read);
        Self { read, ..self }
    }

    /// Who reads a document, and a place that is free again when it is dropped.
    pub(crate) fn reader(&self, most: usize) -> Result<(&ReadWith, Place<'_>), String> {
        let read = self.read.as_ref().ok_or("this weapon runs no programs")?;
        Ok((read, self.room(most)?))
    }

    /// Every program of the arsenal, and whether it is on this machine now.
    pub fn programs(&self) -> Vec<Program> {
        self.find.as_ref().map_or_else(Vec::new, |find| find())
    }

    fn room(&self, most: usize) -> Result<Place<'_>, String> {
        self.place(most).ok_or_else(|| match most {
            0 => "`lookups` is 0 in the configuration, so no program is asked".into(),
            _ => format!("{most} programs run already; ask again later"),
        })
    }

    fn place(&self, most: usize) -> Option<Place<'_>> {
        let next = |now| (now < most).then_some(now + 1);
        let all = Ordering::SeqCst;
        self.running.fetch_update(all, all, next).ok()?;
        Some(Place(&self.running))
    }

    /// Ask, when fewer than `lookups` of the configuration run.
    pub fn ask(&self, question: &Question) -> Result<Value, String> {
        let ask = self.ask.as_ref().ok_or("this weapon runs no programs")?;
        let most = question.cfg.lookups;
        let _place = self.room(most).map_err(|why| {
            let detail = json!(question.asked);
            question
                .audit
                .refuse("lookup", question.caller, detail, why)
        })?;
        ask(question)
    }
}

impl fmt::Debug for Lookups {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Lookups({})", self.ask.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_that_may_hold_a_password_is_refused_and_not_repeated() {
        let read = |target: &str| {
            let asked = json!({ "tool": "whois", "target": target });
            serde_json::from_value::<Lookup>(asked).map_err(|e| e.to_string())
        };
        for good in ["example.com", "192.0.2.7", "192.0.2.0/28", "_a.example"] {
            assert_eq!(read(good).unwrap().target, good);
        }
        for bad in [
            "https://me:secret@example.com/",
            "me:secret",
            "a\0b",
            "a b",
            "é.example",
        ] {
            let why = read(bad).unwrap_err();
            let kept = why.contains("not a URL") && !why.contains("secret");
            assert!(kept, "{why}");
        }
    }

    #[test]
    fn a_request_cannot_fill_the_log() {
        let read = |tool: &str, target: &str| {
            serde_json::from_value::<Lookup>(json!({ "tool": tool, "target": target }))
        };
        assert!(read("whois", &"a".repeat(253)).is_ok());
        assert!(read("whois", &"a".repeat(254)).is_err());
        assert!(read("git-log", "example.com").is_ok());
        let url = "https://me:secret@example.com";
        for tool in [
            "a".repeat(33),
            url.into(),
            "-log".into(),
            "--guarded".into(),
        ] {
            let why = read(&tool, "example.com").unwrap_err().to_string();
            assert!(why.contains("`tool`") && !why.contains("secret"), "{why}");
        }
    }

    #[test]
    fn no_more_programs_run_at_once_than_the_configuration_says() {
        let log = std::env::temp_dir().join(format!("weapon-lookup-{}", std::process::id()));
        let _ = std::fs::remove_file(&log);
        let mut cfg = Config {
            audit_log: log.clone(),
            lookups: 1,
            ..Config::default()
        };
        let audit = Audit::new(&log);
        let asked = Lookup {
            tool: "whois".into(),
            target: "example.com".into(),
        };
        let ask = |cfg: &Config| {
            cfg.asks.ask(&Question {
                cfg,
                audit: &audit,
                caller: "test",
                asked: &asked,
                gone: &AtomicBool::new(false),
            })
        };
        assert_eq!(ask(&cfg).unwrap_err(), "this weapon runs no programs");
        // The one that runs asks for another, also through a copy of the configuration.
        let again: Ask = Arc::new(|q| Ok(json!(q.cfg.asks.clone().ask(q).unwrap_err())));
        cfg.asks = Lookups::new(again);
        for _ in 0..2 {
            let told = ask(&cfg).unwrap();
            assert_eq!(told, "1 programs run already; ask again later");
        }
        cfg.lookups = 0;
        assert!(ask(&cfg).unwrap_err().contains("`lookups` is 0"));
        assert_eq!(format!("{:?}", cfg.asks), "Lookups(true)");
        let lines = std::fs::read_to_string(&log).unwrap();
        assert_eq!(lines.lines().count(), 3);
        assert!(lines.lines().all(|l| l.contains("\"refused\"")));
        std::fs::remove_file(log).unwrap();
    }
}
