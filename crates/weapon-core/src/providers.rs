//! Who does the work behind weapon, and how far each of them is known to be ready.
//!
//! One word such as "ready" would hide what is not known, so each question has its own answer: whether it
//! is there, configured, held to one content, and allowed now. Whether it works is told only by the audit
//! log: the last time it answered, and the last time it failed. Nobody is asked and nothing is started here.

use std::collections::BTreeMap;
use std::io::{self, BufReader, Read};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::audit::{After, Start};
use crate::chain::{part, Awaited};
use crate::config::{Config, NewTools, RemoteMcp};
use crate::library::{hash, LibraryEntry};
use crate::transport::LOCAL;
use crate::Danger;

/// What every answer says of itself.
pub const LIMIT: &str = "Nobody was asked. `answered` and `failed` are what this weapon wrote into its audit log, so they say how it was then, and a provider that nobody has used has neither.";

/// The most beginnings that are remembered while a log is read.
const MOST_OPEN: usize = 100_000;

/// A program of the arsenal, as the crate that knows them hands it over.
#[derive(Debug, Clone)]
pub struct Program {
    pub name: &'static str,
    pub about: &'static str,
    /// It sends packets to its target, so it needs an engagement.
    pub active: bool,
    /// It works on what the one at the command line gives it, and no caller can ask it.
    pub by_hand: bool,
    /// What leaves weapon when it is asked, and who gets it.
    pub leaves: &'static str,
    pub danger: Danger,
    /// Why it cannot be started here, if it cannot.
    pub missing: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// It runs on this machine when it is asked.
    Program,
    /// It runs inside weapon and reaches nothing.
    Library,
    /// It is asked over MCP.
    Server,
}

/// Yes, no, or not known, with the reason for the last two.
#[derive(Debug, PartialEq, Serialize)]
pub struct Answer {
    pub is: Option<bool>,
    pub why: Option<String>,
}

impl Answer {
    fn unknown(why: &str) -> Self {
        Self {
            is: None,
            why: Some(why.into()),
        }
    }
}

impl From<Result<(), String>> for Answer {
    fn from(told: Result<(), String>) -> Self {
        Self {
            is: Some(told.is_ok()),
            why: told.err(),
        }
    }
}

/// How a run ended, by its place in the log.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ended {
    pub ts: Option<DateTime<Utc>>,
    /// The line of the log that says so, from 1.
    pub line: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// The last ends of the runs of one provider.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub answered: Option<Ended>,
    pub failed: Option<Ended>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Provider {
    pub name: String,
    pub kind: Kind,
    pub about: String,
    /// What leaves weapon when it is asked, and who gets it.
    pub leaves: &'static str,
    pub installed: Answer,
    pub configured: Answer,
    /// Whether weapon refuses another content than the one the operator looked at.
    pub pinned: Answer,
    /// Whether the modes let it be asked now. Each call is judged again.
    pub allowed: Answer,
    pub answered: Option<Ended>,
    pub failed: Option<Ended>,
}

pub type AllSeen = BTreeMap<(Kind, String), Seen>;

#[derive(Debug, Serialize)]
pub struct Told {
    pub providers: Vec<Provider>,
    /// Why nothing is known from the log, if so.
    pub log: Option<String>,
    pub limit: &'static str,
}

/// Every provider of a configuration, with what the log says of it.
pub fn all(cfg: &Config, seen: io::Result<AllSeen>, now: DateTime<Utc>) -> Told {
    let (mut seen, log) = match seen {
        Ok(seen) => (seen, None),
        Err(e) => (
            AllSeen::new(),
            Some(format!("the audit log cannot be read: {e}")),
        ),
    };
    let mut providers: Vec<Provider> = cfg
        .asks
        .programs()
        .into_iter()
        .map(|program| of_program(cfg, program, now))
        .chain(cfg.libraries.iter().map(|entry| of_library(cfg, entry)))
        .chain(cfg.federation.iter().map(|entry| of_server(cfg, entry)))
        .collect();
    for provider in &mut providers {
        let seen = seen
            .remove(&(provider.kind, provider.name.clone()))
            .unwrap_or_default();
        (provider.answered, provider.failed) = (seen.answered, seen.failed);
    }
    Told {
        providers,
        log,
        limit: LIMIT,
    }
}

fn of_program(cfg: &Config, program: Program, now: DateTime<Utc>) -> Provider {
    let room = || match cfg.lookups {
        0 if !program.active && !program.by_hand => {
            Err("`lookups` is 0 in the configuration, so no program is asked".into())
        }
        _ => Ok(()),
    };
    let allowed = cfg
        .may_run()
        .and_then(|()| cfg.modes.permit(program.name, program.danger))
        .and_then(|()| room());
    let configured = match program.active {
        true => crate::engagement::Engagement::usable(&cfg.engagement, now),
        false => Ok(()),
    };
    Provider {
        name: program.name.into(),
        kind: Kind::Program,
        about: program.about.into(),
        leaves: program.leaves,
        installed: program.missing.map_or(Ok(()), Err).into(),
        configured: configured.into(),
        pinned: Err("weapon starts the program that PATH finds, whatever its version".into())
            .into(),
        allowed: allowed.into(),
        answered: None,
        failed: None,
    }
}

fn of_library(cfg: &Config, entry: &LibraryEntry) -> Provider {
    Provider {
        name: entry.name.clone(),
        kind: Kind::Library,
        about: entry.description.clone(),
        leaves: "nothing; it runs inside weapon and may ask for nothing",
        installed: entry.there().map_err(String::from).into(),
        configured: entry.convention().map(drop).into(),
        pinned: Ok(()).into(),
        allowed: cfg.may_run().into(),
        answered: None,
        failed: None,
    }
}

fn of_server(cfg: &Config, entry: &RemoteMcp) -> Provider {
    let local = entry.url.strip_prefix(LOCAL);
    let (leaves, installed) = match local {
        _ if !entry.command.is_empty() => (
            "the arguments, to a program on this machine that may send them on",
            crate::program::ready(entry, &cfg.examined()).into(),
        ),
        Some(name) => (
            "the arguments, to a server inside weapon; a scan sends packets to its targets",
            match cfg.locals.knows(name) {
                true => Ok(()),
                false => Err("this weapon has no such server inside".into()),
            }
            .into(),
        ),
        None => (
            "the arguments, to the server at its `url`",
            Answer::unknown("it runs by itself; only a question shows whether it is there"),
        ),
    };
    // A server inside weapon changes only with weapon.
    let waits = entry.new_tools == NewTools::Wait;
    let pinned = match waits || !entry.contract.is_empty() || entry.url.starts_with("local:") {
        true => Ok(()),
        false => Err("`new_tools` is `run`, so a tool that nobody approved runs as well".into()),
    };
    Provider {
        name: entry.name.clone(),
        kind: Kind::Server,
        about: entry.description.clone(),
        leaves,
        installed,
        configured: entry.one_way(&cfg.federation).into(),
        pinned: pinned.into(),
        allowed: cfg.may_run().into(),
        answered: None,
        failed: None,
    }
}

/// What is needed of a line of the log.
#[derive(Deserialize)]
struct Line {
    action: String,
    #[serde(default)]
    detail: Value,
    of: Option<String>,
    ts: Option<DateTime<Utc>>,
}

impl Line {
    /// Whom the run that begins here asks.
    fn asks(&self) -> Option<(Kind, String)> {
        let (kind, place) = match Start::named(&self.action)? {
            Start::Arsenal => (Kind::Program, "/plan/tool"),
            Start::Library => (Kind::Library, "/library"),
            Start::Tools | Start::Call | Start::Scan => (Kind::Server, "/remote"),
            _ => return None,
        };
        Some((kind, self.detail.pointer(place)?.as_str()?.into()))
    }

    /// Why the run that ends here failed, if it did.
    fn failed(&self) -> Option<String> {
        if let Some(why) = self.detail["error"].as_str() {
            return Some(why.into());
        }
        if self.detail["cut"] == true {
            return Some("a part of its answer is missing".into());
        }
        let exit = self.detail["exit"].as_i64().filter(|code| *code != 0);
        exit.map(|code| format!("exit code {code}"))
    }
}

/// Reads a log to its end and keeps the last ends of each provider. A line that cannot be read tells
/// nothing. Whether the log is whole is the question of [`crate::chain::check`].
pub(crate) fn seen(from: impl Read, waited: &dyn Fn() -> bool) -> io::Result<AllSeen> {
    let (mut from, mut text) = (BufReader::new(Awaited(from, waited)), Vec::new());
    let (mut open, mut all, mut at) = (BTreeMap::new(), AllSeen::new(), 0);
    loop {
        text.clear();
        if part(&mut from, &mut text)? == 0 {
            return Ok(all);
        }
        at += u64::from(text.ends_with(b"\n"));
        let Ok(line) = serde_json::from_slice::<Line>(&text) else {
            continue;
        };
        let ends = After::end(&line.action).and(line.of.as_ref());
        if let Some(whom) = line.asks().filter(|_| open.len() < MOST_OPEN) {
            open.insert(hash(&text), whom);
        } else if let Some(whom) = ends.and_then(|of| open.remove(of)) {
            let why = line.failed();
            let seen = all.entry(whom).or_default();
            let last = match why {
                Some(_) => &mut seen.failed,
                None => &mut seen.answered,
            };
            *last = Some(Ended {
                ts: line.ts,
                line: at,
                why,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::{Audit, Ending};
    use crate::lookup::Lookups;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::Arc;

    const NOW: &str = "2030-01-01T00:00:00Z";

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("weapon-prov-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn arsenal(cfg: &mut Config) {
        let find = || {
            let one = |name, active, missing: Option<&str>| Program {
                name,
                about: "a program",
                active,
                by_hand: false,
                leaves: "a name",
                danger: if active { Danger::High } else { Danger::Medium },
                missing: missing.map(String::from),
            };
            vec![
                one("whois", false, None),
                one("dig", false, Some("`dig` is in no absolute folder of PATH")),
                one("nmap", true, None),
            ]
        };
        cfg.asks = Lookups::default().finding(Arc::new(find));
    }

    fn told(cfg: &Config) -> BTreeMap<String, Provider> {
        let seen = Audit::new(&cfg.audit_log).seen(&|| true);
        let told = all(cfg, seen, NOW.parse().unwrap());
        assert_eq!(told.log, None);
        let named = |p: Provider| (p.name.clone(), p);
        told.providers.into_iter().map(named).collect()
    }

    fn yes(answer: &Answer) -> bool {
        answer.is == Some(true) && answer.why.is_none()
    }

    fn no(answer: &Answer, why: &str) -> bool {
        answer.is == Some(false) && answer.why.as_ref().is_some_and(|w| w.contains(why))
    }

    #[test]
    fn each_question_has_its_own_answer() {
        let dir = dir("states");
        std::fs::write(dir.join("good.wasm"), "bytes").unwrap();
        let library = |name: &str, sha256: &str, file: &str| {
            json!({ "name": name, "path": dir.join(file), "sha256": sha256,
                "input": "i", "run": "r", "output": "o" })
        };
        let good = hash(b"bytes");
        let mut cfg: Config = serde_json::from_value(json!({
            "root": dir, "audit_log": dir.join("audit.jsonl"),
            "library": [library("good", &good.to_uppercase(), "good.wasm"),
                library("changed", &hash(b"x"), "good.wasm"), library("lost", &good, "none.wasm"),
                { "name": "vague", "path": dir.join("good.wasm"), "sha256": good }],
            "federation": [{ "name": "far", "url": "http://127.0.0.1:9/mcp" },
                { "name": "fixed", "url": "http://127.0.0.1:9/mcp", "contract": "ab", "new_tools": "run" },
                { "name": "open", "url": "http://127.0.0.1:9/mcp", "new_tools": "run" },
                { "name": "a/b", "url": "http://127.0.0.1:9/mcp" },
                { "name": "inside", "url": "local:nobody" },
                { "name": "here", "url": "local:here" },
                { "name": "program", "command": ["/bin/sh"], "folder": "/" },
                { "name": "none", "command": ["/no/such/program"] },
                { "name": "both", "url": "http://127.0.0.1:9/mcp", "command": ["/bin/sh"] }],
        }))
        .unwrap();
        let here = |_: &RemoteMcp, _: &str, _: &Audit| Err("not opened here".into());
        assert!(here(&cfg.federation[5], "test", &Audit::new(&cfg.audit_log)).is_err());
        cfg.locals.add("here", Arc::new(here));
        cfg.modes.orchestrate = false;
        arsenal(&mut cfg);

        let all = told(&cfg);
        assert!(yes(&all["whois"].installed) && yes(&all["whois"].configured));
        assert!(no(&all["whois"].pinned, "whatever its version"));
        assert!(no(&all["dig"].installed, "PATH"));
        assert!(no(&all["nmap"].configured, "no engagement"));
        assert!(yes(&all["good"].installed) && yes(&all["good"].pinned));
        assert!(no(&all["changed"].installed, "not the one"));
        assert!(no(&all["lost"].installed, "cannot be read"));
        assert!(no(&all["vague"].configured, "names no exports"));
        assert_eq!(all["far"].installed.is, None);
        assert!(yes(&all["far"].pinned) && yes(&all["fixed"].pinned) && yes(&all["here"].pinned));
        assert!(no(&all["open"].pinned, "nobody approved"));
        assert!(yes(&all["here"].installed) && no(&all["inside"].installed, "no such server"));
        assert!(yes(&all["program"].installed));
        assert!(no(&all["none"].installed, "missing"));
        assert!(!format!("{:?}", all["none"]).contains("/no/such"));
        assert!(no(&all["both"].configured, "both"));
        assert!(no(&all["a/b"].configured, "slash"));
        for provider in all.values() {
            assert!(no(&provider.allowed, "orchestrate"), "{}", provider.name);
            assert_eq!((&provider.answered, &provider.failed), (&None, &None));
        }

        cfg.modes.orchestrate = true;
        cfg.lookups = 0;
        let all = told(&cfg);
        assert!(no(&all["whois"].allowed, "`lookups` is 0"));
        assert!(no(&all["nmap"].allowed, "elevated"));
        assert!(yes(&all["good"].allowed) && yes(&all["far"].allowed));

        // An engagement counts as long as it is not over.
        let grant = |expires: &str| {
            let text = format!(
                "reference = 'letter 7'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 1\n\
                 seconds = 1\nexpires = '{expires}'"
            );
            std::fs::write(dir.join("engagement.toml"), text).unwrap();
        };
        (cfg.engagement, cfg.lookups) = (dir.join("engagement.toml"), 1);
        cfg.modes.elevated = true;
        grant("2030-01-02T00:00:00Z");
        let all = told(&cfg);
        assert!(yes(&all["nmap"].configured) && yes(&all["nmap"].allowed));
        assert!(yes(&all["whois"].allowed));
        grant(NOW);
        assert!(no(&told(&cfg)["nmap"].configured, "it ended"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_log_tells_who_answered_last_and_who_failed() {
        let dir = dir("log");
        let mut cfg = Config {
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        arsenal(&mut cfg);
        cfg.federation = vec![RemoteMcp {
            name: "whois".into(),
            url: "http://127.0.0.1:9/mcp".into(),
            ..RemoteMcp::default()
        }];
        let audit = Audit::new(&cfg.audit_log);
        let run = |what: Start, detail: Value, how: Ending| {
            audit.begin(what, "test", detail).unwrap().end(how);
        };
        let exited = |code: i64| Ending::told(&json!({ "event": "exited", "code": code }));
        let whois = json!({ "plan": { "tool": "whois" } });
        run(Start::Arsenal, whois.clone(), exited(0));
        let dig = json!({ "plan": { "tool": "dig" } });
        run(Start::Arsenal, dig, exited(0).cut(true));
        run(Start::Arsenal, whois.clone(), exited(2));
        // A server of the same name is another provider.
        run(Start::Tools, json!({ "remote": "whois" }), Ending::done());
        run(
            Start::Call,
            json!({ "remote": "whois" }),
            Ending::failed("no answer"),
        );
        // Neither a run of weapon's own nor one without a name tells of a provider.
        run(Start::Exec, json!({ "command": "ls" }), Ending::done());
        run(Start::Library, json!({}), Ending::done());
        let open = audit.begin(Start::Arsenal, "test", whois).unwrap();

        let seen = audit.seen(&|| true).unwrap();
        let place = |ended: &Option<Ended>| {
            let ended = ended.as_ref().unwrap();
            assert!(ended.ts.is_some());
            (ended.line, ended.why.clone())
        };
        assert_eq!(seen.len(), 3);
        let dig = &seen[&(Kind::Program, "dig".into())];
        assert_eq!((&dig.answered, place(&dig.failed).0), (&None, 4));
        let program = &seen[&(Kind::Program, "whois".into())];
        assert_eq!(place(&program.answered), (2, None));
        assert_eq!(place(&program.failed), (6, Some("exit code 2".into())));
        let server = &seen[&(Kind::Server, "whois".into())];
        assert_eq!(place(&server.answered), (8, None));
        assert_eq!(place(&server.failed), (10, Some("no answer".into())));
        let told = all(&cfg, Ok(seen), NOW.parse().unwrap());
        let whois: Vec<_> = told
            .providers
            .iter()
            .filter(|p| p.name == "whois")
            .collect();
        let lines: Vec<_> = whois.iter().map(|p| place(&p.answered).0).collect();
        assert_eq!(lines, [2, 8]);
        open.end(Ending::done());

        // Nobody waits: the providers are told all the same, and why the log was not read.
        let gone = all(&cfg, audit.seen(&|| false), NOW.parse().unwrap());
        assert_eq!(gone.providers.len(), told.providers.len());
        assert!(gone.log.unwrap().contains("cannot be read"));
        assert!(gone.providers.iter().all(|p| p.answered.is_none()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_line_that_cannot_be_read_tells_nothing() {
        let end = json!({ "action": "arsenal.end", "of": "00", "detail": {} });
        let text = format!("half a li\n{end}\n{{\"action\":\"note\"}}\ncut");
        let dir = dir("broken");
        std::fs::write(dir.join("audit.jsonl"), text).unwrap();
        let seen = Audit::new(dir.join("audit.jsonl")).seen(&|| true);
        assert_eq!(seen.unwrap(), AllSeen::new());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
