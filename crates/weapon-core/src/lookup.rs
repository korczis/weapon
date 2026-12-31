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
    match text.len() <= 32 && text.bytes().all(|b| b.is_ascii_alphanumeric()) {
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

/// Who runs the programs, and how many run now. The copies of a configuration share the number.
#[derive(Clone, Default)]
pub struct Programs {
    ask: Option<Ask>,
    running: Arc<AtomicUsize>,
}

/// One of the places, free again when it is dropped.
struct Place<'a>(&'a AtomicUsize);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Programs {
    pub fn new(ask: Ask) -> Self {
        Self {
            ask: Some(ask),
            running: Arc::default(),
        }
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
        let _place = self.place(most).ok_or_else(|| {
            let why = match most {
                0 => "`lookups` is 0 in the configuration, so no program is asked".into(),
                _ => format!("{most} programs run already; ask again later"),
            };
            let detail = json!(question.asked);
            question
                .audit
                .refuse("lookup", question.caller, detail, why)
        })?;
        ask(question)
    }
}

impl fmt::Debug for Programs {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Programs({})", self.ask.is_some())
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
            assert!(
                why.contains("not a URL") && !why.contains("secret"),
                "{why}"
            );
        }
    }

    #[test]
    fn a_request_cannot_fill_the_log() {
        let read = |tool: &str, target: &str| {
            serde_json::from_value::<Lookup>(json!({ "tool": tool, "target": target }))
        };
        assert!(read("whois", &"a".repeat(253)).is_ok());
        assert!(read("whois", &"a".repeat(254)).is_err());
        for tool in ["a".repeat(33), "https://me:secret@example.com".into()] {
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
            cfg.programs.ask(&Question {
                cfg,
                audit: &audit,
                caller: "test",
                asked: &asked,
                gone: &AtomicBool::new(false),
            })
        };
        assert_eq!(ask(&cfg).unwrap_err(), "this weapon runs no programs");
        // The one that runs asks for another, also through a copy of the configuration.
        let again: Ask = Arc::new(|q| match q.cfg.programs.clone().ask(q) {
            Err(why) => Ok(json!(why)),
            Ok(_) => Err("two at once".into()),
        });
        cfg.programs = Programs::new(again);
        for _ in 0..2 {
            let told = ask(&cfg).unwrap();
            assert_eq!(told, "1 programs run already; ask again later");
        }
        cfg.lookups = 0;
        assert!(ask(&cfg).unwrap_err().contains("`lookups` is 0"));
        assert_eq!(format!("{:?}", cfg.programs), "Programs(true)");
        let lines = std::fs::read_to_string(&log).unwrap();
        assert_eq!(lines.lines().count(), 3);
        assert!(lines.lines().all(|l| l.contains("\"refused\"")));
        std::fs::remove_file(log).unwrap();
    }
}
