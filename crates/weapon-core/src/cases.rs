//! The operations on cases: who may, what the log says of it, and the page of an answer. What a case is and
//! what may be added to it is judged in `weapon-cases`.
//!
//! The log holds the id of a case, the ids and hashes of what was added and never a text of it.

use std::ffi::OsString;

use base64::Engine;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{json, Map, Value};
use weapon_cases::case::{Artifact, Made, Method, Run};
use weapon_cases::document::Beside;
use weapon_cases::item::{self, Course, Holds, State, KINDS};
use weapon_cases::pack::{self, PACKS};
use weapon_cases::report::{clear, Language};
use weapon_cases::{document, read, store, By, Case, Cases, Item, Opened, Outcome, Review};

use crate::audit::{Ending, Start};
use crate::config::Config;
use crate::document::{Answered, Place};
use crate::operations::{hashed, object, text, Desk};

/// The most entries, or lines of a text, of one page.
const PAGE: usize = 200;

/// The folder of the cases, beside the audit log and named after it, like that of the jobs.
pub fn cases(cfg: &Config) -> Cases {
    let mut name: OsString = cfg.audit_log.file_name().unwrap_or_default().into();
    name.push(".cases");
    Cases::new(cfg.audit_log.with_file_name(name))
}

/// A text of a client stands in the log as its hash.
pub(crate) fn hashed_too<S: Serializer>(text: &Option<String>, to: S) -> Result<S::Ok, S::Error> {
    hashed(text.as_deref().unwrap_or_default(), to)
}

pub(crate) fn counted<T, S: Serializer>(all: &[T], to: S) -> Result<S::Ok, S::Error> {
    to.serialize_u64(all.len() as u64)
}

fn named<S: Serializer>(facts: &Map<String, Value>, to: S) -> Result<S::Ok, S::Error> {
    to.collect_seq(facts.keys())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Open {
    #[serde(serialize_with = "hashed")]
    title: String,
    #[serde(serialize_with = "hashed")]
    question: String,
    #[serde(serialize_with = "hashed")]
    client: String,
    #[serde(default, serialize_with = "hashed")]
    scope: String,
    #[serde(default)]
    service: Option<String>,
    #[serde(default)]
    synthetic: bool,
    #[serde(default)]
    keep_days: Option<u32>,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum View {
    #[default]
    Overview,
    Artifacts,
    Statements,
    Runs,
    Timeline,
    /// What happened to the material, from its import to a confirmed receipt.
    Custody,
    /// The measures that were sent, each with what became of it.
    Orders,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Look {
    case: String,
    #[serde(default)]
    view: View,
    #[serde(default)]
    offset: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Hand {
    case: String,
    #[serde(serialize_with = "hashed")]
    name: String,
    media: String,
    #[serde(serialize_with = "hashed")]
    source: String,
    #[serde(default)]
    acquired: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    text: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    base64: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Show {
    case: String,
    artifact: String,
    #[serde(default)]
    offset: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadOut {
    case: String,
    artifact: String,
    reader: String,
    #[serde(default)]
    events: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Asked {
    case: String,
    #[serde(serialize_with = "hashed")]
    source: String,
    #[serde(serialize_with = "hashed")]
    asked: String,
    outcome: Outcome,
    at: String,
    #[serde(serialize_with = "hashed")]
    by: String,
    #[serde(default)]
    answers: Vec<String>,
    #[serde(default, serialize_with = "hashed")]
    limits: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Say {
    case: String,
    kind: String,
    #[serde(serialize_with = "hashed")]
    text: String,
    #[serde(serialize_with = "hashed")]
    by: String,
    #[serde(default, serialize_with = "named")]
    facts: Map<String, Value>,
    #[serde(default, serialize_with = "counted")]
    supports: Vec<String>,
    #[serde(default, serialize_with = "counted")]
    contradicts: Vec<String>,
    #[serde(default)]
    replaces: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Judge {
    case: String,
    item: String,
    to: State,
    #[serde(serialize_with = "hashed")]
    by: String,
    #[serde(serialize_with = "hashed")]
    why: String,
    #[serde(default, serialize_with = "counted")]
    supports: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Tell {
    case: String,
    #[serde(default)]
    language: Language,
    #[serde(default)]
    keep: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Forget {
    case: String,
    #[serde(serialize_with = "hashed")]
    title: String,
}

fn whole(about: &str) -> Value {
    json!({ "type": "integer", "minimum": 0, "description": about })
}

fn places(about: &str) -> Value {
    json!({ "type": "array", "description": about,
        "items": { "type": "string", "pattern": "^a[0-9]+(#(L[0-9]+(-[0-9]+)?|P[0-9]+))?$" } })
}

fn the_case() -> Value {
    text("The id of the case, from `open_case` or `cases`")
}

pub(crate) mod form {
    use super::*;

    pub fn open() -> Value {
        let ids: Vec<_> = PACKS.iter().map(|p| p.id.as_str()).collect();
        object(
            &["title", "question", "client"],
            json!({
                "title": text("A short name of the case"),
                "question": text("The question that the client wants answered"),
                "client": text("Whose case it is"),
                "scope": text("What may be looked at. It is shown in the report and limits nothing by itself"),
                "service": { "type": "string", "enum": ids, "description": "The service whose steps the case follows" },
                "synthetic": { "type": "boolean", "description": "A constructed example; every report says so" },
                "keep_days": { "type": "integer", "minimum": 1, "description": "After how many days the client wants it deleted. weapon says when it is due and deletes nothing by itself" },
            }),
            json!({ "title": "Constructed example", "question": "Did data leave?", "client": "Example Ltd",
                "service": "suspected-leak", "synthetic": true }),
        )
    }

    pub fn look() -> Value {
        object(
            &["case"],
            json!({
                "case": the_case(),
                "view": { "type": "string", "enum": ["overview", "artifacts", "statements", "runs", "timeline", "custody", "orders"],
                    "description": "What to list; the overview says what the case still lacks" },
                "offset": whole("How many entries to leave out, from `next` of the answer before"),
            }),
            json!({ "case": "c-1-1" }),
        )
    }

    pub fn hand() -> Value {
        object(
            &["case", "name", "media", "source"],
            json!({
                "case": the_case(),
                "name": text("The name of the file"),
                "media": text("Its media type, such as text/plain or message/rfc822"),
                "source": text("Who or what it comes from"),
                "acquired": text("When it was taken there, as a date or a time with its zone"),
                "text": { "type": "string", "contentMediaType": "text/plain", "description": "The content, for a text" },
                "base64": { "type": "string", "contentEncoding": "base64",
                    "description": "Instead of the text, the exact bytes in base64" },
            }),
            json!({ "case": "c-1-1", "name": "letter.txt", "media": "text/plain", "source": "the client", "text": "It ends in June." }),
        )
    }

    pub fn show() -> Value {
        object(
            &["case", "artifact"],
            json!({
                "case": the_case(),
                "artifact": text("The id of the artifact, such as a1"),
                "offset": whole("How many lines to leave out, from `next` of the answer before"),
            }),
            json!({ "case": "c-1-1", "artifact": "a1" }),
        )
    }

    pub fn read_out() -> Value {
        object(
            &["case", "artifact", "reader"],
            json!({
                "case": the_case(),
                "artifact": text("The id of the artifact, such as a1"),
                "reader": { "type": "string", "enum": read::readers(), "description":
                    "How to read it. weapon itself reads a mail, a table with a line of names and the audit export of a service; programs on this machine read what a file says of itself (metadata), a PDF, a Word document, an OpenDocument text, a saved web page, the text in a picture (ocr), whether an image in the format of EnCase is whole (image) and what a packet recording covers (recording)" },
                "events": whole("How many of the events it finds also become statements for the timeline, the earliest first"),
            }),
            json!({ "case": "c-1-1", "artifact": "a1", "reader": "mail" }),
        )
    }

    pub fn asked() -> Value {
        let outcomes: Vec<_> = Outcome::ALL.iter().map(|o| o.word()).collect();
        object(
            &["case", "source", "asked", "outcome", "at", "by"],
            json!({
                "case": the_case(),
                "source": text("Who or what was asked, such as a register"),
                "asked": text("What it was asked for, such as the number of a company"),
                "outcome": { "type": "string", "enum": outcomes, "description":
                    "How it answered. Only `found` and `nothing_found` say that the answer was whole, and they need `answers`" },
                "at": text("When it was asked, as a date or a time with its zone"),
                "by": text("Who asked. weapon does not verify the name"),
                "answers": { "type": "array", "items": { "type": "string", "pattern": "^a[0-9]+$" },
                    "description": "The artifacts that hold the answer, such as a2" },
                "limits": text("What the answer leaves out"),
            }),
            json!({ "case": "c-1-1", "source": "a company register", "asked": "company 00000000", "outcome": "unavailable",
                "at": "2026-12-31", "by": "an analyst" }),
        )
    }

    pub fn say() -> Value {
        let kinds: Vec<_> = KINDS.iter().map(|k| k.name).collect();
        let mut facts = Map::new();
        for fact in KINDS.iter().flat_map(|k| k.facts) {
            let owners: Vec<_> = KINDS
                .iter()
                .filter(|k| k.facts.iter().any(|f| f.name == fact.name))
                .collect();
            // One name may hold other words in another kind, so the form offers all of them.
            let mut words = Vec::new();
            for own in owners
                .iter()
                .flat_map(|k| k.facts)
                .filter(|f| f.name == fact.name)
            {
                if let Holds::OneOf(all) = own.holds {
                    words.extend(
                        all.iter()
                            .filter(|w| !words.contains(*w))
                            .copied()
                            .collect::<Vec<_>>(),
                    );
                }
            }
            let owners: Vec<_> = owners.iter().map(|k| k.name).collect();
            let about = format!("{} ({})", fact.about, owners.join(", "));
            let mut one = json!({ "type": "string", "description": about });
            if !words.is_empty() {
                one["enum"] = json!(words);
            }
            facts.insert(fact.name.into(), one);
        }
        let facts = json!({ "type": "object", "additionalProperties": false, "properties": facts,
            "description": "What this kind of statement has to say; the kinds that have a fact stand behind it" });
        object(
            &["case", "kind", "text", "by"],
            json!({
                "case": the_case(),
                "kind": { "type": "string", "enum": kinds, "description": "What is stated" },
                "text": text("The statement in one sentence"),
                "by": text("Who states it. weapon does not verify the name"),
                "facts": facts,
                "supports": places("Places that support it, such as a1, a1#L4-7 or a1#P2; each has to exist"),
                "contradicts": places("Places that speak against it"),
                "replaces": text("The id of a statement of the same kind that this one corrects"),
            }),
            json!({ "case": "c-1-1", "kind": "claim", "text": "The contract ends in June", "by": "an analyst",
                "facts": { "standing": "source" }, "supports": ["a1#L1"] }),
        )
    }

    pub fn judge() -> Value {
        let states: Vec<_> = State::ALL
            .iter()
            .filter(|s| **s != State::Draft)
            .map(|s| s.word())
            .collect();
        object(
            &["case", "item", "to", "by", "why"],
            json!({
                "case": the_case(),
                "item": text("The id of the statement or action, such as c1 or m1"),
                "to": { "type": "string", "enum": states, "description":
                    "The new state. An action goes from reviewed over authorized and performed to verified" },
                "by": text("Who reviews. The name is a claim; whoever shows a token of their own is noted beside it"),
                "why": text("The reason"),
                "supports": places("Places that show it; `performed` and `verified` need one"),
            }),
            json!({ "case": "c-1-1", "item": "c1", "to": "confirmed", "by": "a reviewer", "why": "The letter says so" }),
        )
    }

    pub fn tell() -> Value {
        object(
            &["case"],
            json!({
                "case": the_case(),
                "language": { "type": "string", "enum": ["en", "cs"], "description": "The language of the text around the statements" },
                "keep": { "type": "boolean", "description": "Keep the report and its manifest in the case, so that it can be found later as it was" },
            }),
            json!({ "case": "c-1-1" }),
        )
    }

    pub fn forget() -> Value {
        object(
            &["case", "title"],
            json!({ "case": the_case(), "title": text("The title of the case, so that no wrong one is deleted") }),
            json!({ "case": "c-1-1", "title": "Constructed example" }),
        )
    }
}

fn page<T: Serialize>(all: &[T], offset: usize) -> (Value, Option<usize>) {
    let until = all.len().min(offset.saturating_add(PAGE));
    let shown = all.get(offset..until).unwrap_or_default();
    (json!(shown), (until < all.len()).then_some(until))
}

/// The steps of a service in the way of [`pack::progress`], with the texts of both languages.
fn stands(case: &Case) -> Value {
    json!(pack::progress(case))
}

fn method(run: &Run) -> Value {
    json!({ "id": run.id, "tool": run.tool, "version": run.version, "outcome": run.outcome, "limits": run.limits })
}

impl Desk<'_> {
    /// The door and the verified caller, as a case notes them.
    pub(crate) fn by(&self) -> By<'_> {
        By {
            door: self.caller,
            who: self.audit.who(),
            script: self.audit.is_a_script(),
        }
    }

    pub(crate) fn shelf(&self) -> Result<Cases, String> {
        // The folder lies beside the log, so what is judged of the log holds for it.
        self.cfg.log_stays()?;
        Ok(cases(self.cfg))
    }

    /// Change a case. The log says so before it happens, and nothing happens when it cannot.
    pub(crate) fn change<T: Serialize>(
        &self,
        name: &str,
        asked: &T,
        work: impl FnOnce(&Cases) -> Result<Value, String>,
    ) -> Result<Value, String> {
        let shelf = self.shelf()?;
        let detail = json!({ "asked": name, "request": asked });
        let begun = self.audit.begin(Start::Case, self.caller, detail);
        let unlogged = "nothing was changed, because the audit log cannot be written";
        let begun = begun.map_err(|e| format!("{unlogged}: {e}"))?;
        let done = work(&shelf);
        begun.end(match &done {
            Ok(told) => ["case", "id", "sha256"]
                .iter()
                .fold(Ending::done(), |end, key| match told[key].as_str() {
                    Some(value) => end.with(key, value),
                    None => end,
                }),
            // Why may quote the client.
            Err(_) => Ending::failed("the case did not take it"),
        });
        done
    }

    pub(crate) fn cases(&self, _: crate::operations::Nothing) -> Result<Value, String> {
        let all = self.shelf()?.all()?;
        let now = chrono::Utc::now();
        let told = all.into_iter().map(|(id, case)| match case {
            Ok(case) => {
                let stood = pack::progress(&case);
                json!({ "case": id, "title": case.opened.title, "client": case.opened.client, "since": case.since,
                    "service": case.opened.pack.as_ref().map(|p| &p.id), "synthetic": case.opened.synthetic,
                    "end": stood.end, "lacks": stood.lacks.len(), "due": store::is_due(&case, now) })
            }
            Err(why) => json!({ "case": id, "error": why }),
        });
        let mut told = json!({ "cases": told.collect::<Vec<_>>(), "services": PACKS.iter().collect::<Vec<_>>() });
        clear(&mut told);
        Ok(told)
    }

    pub(crate) fn open_case(&self, asked: Open) -> Result<Value, String> {
        let service = asked.service.as_deref().map(pack::pack).transpose()?;
        self.change("open_case", &asked, |shelf| {
            let opened = Opened {
                title: asked.title.clone(),
                question: asked.question.clone(),
                client: asked.client.clone(),
                scope: asked.scope.clone(),
                pack: service.map(|p| Method {
                    id: p.id.clone(),
                    version: p.version,
                }),
                synthetic: asked.synthetic,
                keep_days: asked.keep_days,
            };
            let case = shelf.open(opened, self.by())?;
            Ok(json!({ "case": case.id, "stands": stands(&case) }))
        })
    }

    pub(crate) fn case(&self, asked: Look) -> Result<Value, String> {
        let shelf = self.shelf()?;
        let case = shelf.read(&asked.case)?;
        let (shown, next) = match asked.view {
            View::Overview => (
                json!({ "opened": case.opened, "since": case.since, "stands": stands(&case),
                "artifacts": case.artifacts.len(), "statements": case.items.len(), "runs": case.runs.len(),
                "sources": { "asked": case.sources().len(), "together": case.together() },
                "lines": case.lines, "head": case.head, "confirmed": crate::evidence::confirmed(&shelf, &case)?, "due": store::is_due(&case, chrono::Utc::now()) }),
                None,
            ),
            View::Artifacts => page(&case.artifacts, asked.offset),
            View::Statements => page(&case.items, asked.offset),
            View::Runs => page(&case.runs, asked.offset),
            View::Timeline => page(&case.timeline(), asked.offset),
            View::Custody => page(&case.custody, asked.offset),
            View::Orders => page(&case.orders, asked.offset),
        };
        let mut told = json!({ "case": case.id, "view": asked.view, "shown": shown, "next": next });
        clear(&mut told);
        Ok(told)
    }

    pub(crate) fn add_evidence(&self, asked: Hand) -> Result<Value, String> {
        let bytes = match (&asked.text, &asked.base64) {
            (Some(text), None) => text.clone().into_bytes(),
            (None, Some(coded)) => {
                let read = base64::engine::general_purpose::STANDARD.decode(coded.trim());
                read.map_err(|e| format!("`base64` cannot be read: {e}"))?
            }
            _ => return Err("give `text` or `base64`, and not both".into()),
        };
        self.change("add_evidence", &asked, |shelf| {
            let new = Artifact {
                id: String::new(),
                sha256: String::new(),
                bytes: 0,
                name: asked.name.clone(),
                media: asked.media.clone(),
                source: asked.source.clone(),
                acquired: asked.acquired.clone(),
                made: None,
            };
            let added = shelf.add(&asked.case, new, &bytes, self.by())?;
            let hash = weapon_cases::journal::hash(&bytes);
            Ok(json!({ "case": asked.case, "id": added.id, "again": added.again, "sha256": hash }))
        })
    }

    /// Lines of a text, each with the place to cite. Of anything else only what is known about it.
    pub(crate) fn evidence(&self, asked: Show) -> Result<Value, String> {
        let shelf = self.shelf()?;
        let case = shelf.read(&asked.case)?;
        let artifact = case.artifact(&asked.artifact)?;
        // An image is no text, and too large to be held.
        let bytes = match artifact.bytes > store::MOST_BYTES {
            true => vec![0xff],
            false => shelf.bytes(&case, &asked.artifact)?,
        };
        // Secrets are looked for in the whole text: a line of a key alone would not be known as one.
        let text = String::from_utf8(bytes)
            .ok()
            .map(|t| weapon_cases::redact::redact(&t));
        let lines: Vec<_> = text.iter().flat_map(|t| t.lines()).enumerate().map(|(n, line)| {
            let short: String = line.chars().take(2000).collect();
            json!({ "place": format!("{}#L{}", artifact.id, n + 1), "untrusted_text": short, "cut": short.len() < line.len() })
        }).collect();
        let (shown, next) = page(&lines, asked.offset);
        let run = artifact
            .made
            .as_ref()
            .and_then(|m| case.run(&m.run).ok())
            .map(method);
        let mut told = json!({ "case": case.id, "artifact": artifact, "made_by": run, "is_text": text.is_some(),
            "lines": lines.len(), "shown": shown, "next": next });
        clear(&mut told);
        Ok(told)
    }

    /// Read one artifact with a reader of weapon. The run, each part and, when asked for, the events are added.
    pub(crate) fn read_evidence(&self, asked: ReadOut) -> Result<Value, String> {
        if !read::readers().contains(&asked.reader.as_str()) {
            return Err(format!(
                "no reader `{}`; there are {}",
                asked.reader,
                read::readers().join(", ")
            ));
        }
        let program = document::get(&asked.reader);
        self.change("read_evidence", &asked, |shelf| {
            let case = shelf.read(&asked.case)?;
            let from = case.artifact(&asked.artifact)?.clone();
            let began = store::now();
            let bytes = || shelf.bytes(&case, &asked.artifact);
            let own = vec![from.id.clone()];
            let place = Place { case: &case.id, artifact: &from.id, folder: None, into: None };
            let (tool, made, inputs) = match program {
                Some(document) if document.file.is_some() => {
                    let (made, inputs) = self.read_copy(shelf, &case, document, &from, None)?;
                    (document.told(), made, inputs)
                }
                Some(document) => (
                    document.told(),
                    self.read_with(document, place, &bytes()?, &Beside::default())?,
                    own,
                ),
                None => (
                    format!("weapon {}", asked.reader),
                    Answered {
                        read: read::read(&asked.reader, &bytes()?)?,
                        version: env!("CARGO_PKG_VERSION").into(),
                        code: None,
                    },
                    own,
                ),
            };
            let found = made.read;
            let run = Run {
                id: String::new(),
                tool,
                version: made.version,
                inputs,
                outcome: found.outcome,
                code: made.code,
                began,
                ended: store::now(),
                scope: from.name.clone(),
                limits: found.limits.clone(),
                by: None,
            };
            let run = shelf.ran(&case.id, run, self.by())?;
            let mut made = Vec::new();
            for part in &found.parts {
                let new = Artifact {
                    id: String::new(),
                    sha256: String::new(),
                    bytes: 0,
                    name: part.name.clone(),
                    media: part.media.clone(),
                    source: from.source.clone(),
                    acquired: from.acquired.clone(),
                    made: Some(Made { from: vec![from.id.clone()], run: run.clone() }),
                };
                let added = shelf.add(&case.id, new, &part.bytes, self.by())?;
                made.push(json!({ "id": added.id, "name": part.name, "media": part.media, "again": added.again }));
            }
            // The events are the only part of an export, and reading it again adds none a second time.
            let again = made.first().is_some_and(|m| m["again"] == true);
            let mut stated = Vec::new();
            for event in found.events.iter().take(if again { 0 } else { asked.events }) {
                let place = format!("{}#L{}", made[0]["id"].as_str().unwrap_or_default(), event.line);
                let facts = [("at", &event.at), ("source_id", &event.id), ("actor", &event.actor), ("does", &event.does), ("object", &event.object)];
                let facts = facts.into_iter().filter(|(_, v)| !v.trim().is_empty());
                let new = Item {
                    id: String::new(),
                    kind: "event".into(),
                    text: format!("{}: {} {}", event.actor, event.does, event.object).trim().into(),
                    facts: facts.map(|(k, v)| (k.into(), v.clone())).collect(),
                    supports: vec![place.try_into()?],
                    contradicts: Vec::new(),
                    replaces: None,
                    by: format!("weapon {}", asked.reader),
                };
                stated.push(shelf.say(&case.id, new, self.by())?);
            }
            Ok(json!({ "case": case.id, "run": run, "outcome": found.outcome, "limits": found.limits,
                "made": made, "events": found.events.len(), "stated": stated }))
        })
    }

    /// Keep that a source was asked and how it answered. weapon asks nobody here.
    pub(crate) fn source(&self, asked: Asked) -> Result<Value, String> {
        self.change("source", &asked, |shelf| {
            let run = Run {
                id: String::new(),
                tool: asked.source.clone(),
                version: String::new(),
                inputs: asked.answers.clone(),
                outcome: asked.outcome,
                code: None,
                began: asked.at.clone(),
                ended: asked.at.clone(),
                scope: asked.asked.clone(),
                limits: asked.limits.clone(),
                by: Some(asked.by.clone()),
            };
            let id = shelf.ran(&asked.case, run, self.by())?;
            let case = shelf.read(&asked.case)?;
            Ok(json!({ "case": case.id, "id": id, "outcome": asked.outcome, "together": case.together() }))
        })
    }

    pub(crate) fn state(&self, asked: Say) -> Result<Value, String> {
        let places = |all: &[String]| {
            all.iter()
                .map(|p| p.clone().try_into())
                .collect::<Result<Vec<_>, String>>()
        };
        let (supports, contradicts) = (places(&asked.supports)?, places(&asked.contradicts)?);
        let told = |(name, value): (&String, &Value)| match value.as_str() {
            Some(text) => Ok((name.clone(), text.to_string())),
            None => Err(format!("the fact `{name}` is a text")),
        };
        let facts = asked.facts.iter().map(told).collect::<Result<_, _>>()?;
        self.change("state", &asked, |shelf| {
            let new = Item {
                id: String::new(),
                kind: asked.kind.clone(),
                text: asked.text.clone(),
                facts,
                supports,
                contradicts,
                replaces: asked.replaces.clone(),
                by: asked.by.clone(),
            };
            let id = shelf.say(&asked.case, new, self.by())?;
            Ok(json!({ "case": asked.case, "id": id, "state": State::Draft }))
        })
    }

    pub(crate) fn review(&self, asked: Judge) -> Result<Value, String> {
        let supports = asked
            .supports
            .iter()
            .map(|p| p.clone().try_into())
            .collect::<Result<_, _>>()?;
        self.change("review", &asked, |shelf| {
            let new = Review { item: asked.item.clone(), to: asked.to, by: asked.by.clone(), why: asked.why.clone(), supports };
            shelf.review(&asked.case, new, self.by())?;
            let case = shelf.read(&asked.case)?;
            let course = item::kind(&case.item(&asked.item)?.item.kind).map_or(Course::Statement, |k| k.course);
            let ways: Vec<_> = State::ALL.iter().filter(|s| asked.to.leads_to(**s, course)).collect();
            Ok(json!({ "case": case.id, "id": asked.item, "state": asked.to, "leads_to": ways, "stands": stands(&case) }))
        })
    }

    pub(crate) fn report(&self, asked: Tell) -> Result<Value, String> {
        let shelf = self.shelf()?;
        let case = shelf.read(&asked.case)?;
        let made = shelf.report(&case, asked.language)?;
        let mut told = json!({ "case": case.id, "text": made.text, "manifest": made.manifest });
        if asked.keep {
            let kept = self.change("report", &asked, |shelf| {
                let now = store::now();
                let run = Run {
                    id: String::new(),
                    tool: "weapon report".into(),
                    version: env!("CARGO_PKG_VERSION").into(),
                    inputs: case.artifacts.iter().map(|a| a.id.clone()).collect(),
                    outcome: Outcome::Found,
                    code: None,
                    began: now.clone(),
                    ended: now,
                    scope: format!("the case at {}", case.head),
                    limits: String::new(),
                    by: None,
                };
                let run = shelf.ran(&case.id, run, self.by())?;
                let mut ids = Vec::new();
                for (name, media, bytes) in [
                    ("report.md", "text/markdown", made.text.clone()),
                    (
                        "manifest.json",
                        "application/json",
                        made.manifest.to_string(),
                    ),
                ] {
                    let new = Artifact {
                        id: String::new(),
                        sha256: String::new(),
                        bytes: 0,
                        name: name.into(),
                        media: media.into(),
                        source: "weapon".into(),
                        acquired: None,
                        made: Some(Made {
                            from: Vec::new(),
                            run: run.clone(),
                        }),
                    };
                    ids.push(shelf.add(&case.id, new, bytes.as_bytes(), self.by())?.id);
                }
                Ok(json!({ "case": case.id, "run": run, "artifacts": ids }))
            });
            told["kept"] = kept?;
        }
        Ok(told)
    }

    pub(crate) fn forget_case(&self, asked: Forget) -> Result<Value, String> {
        self.change("forget_case", &asked, |shelf| {
            // One whose journal is broken has no title to compare, and its folder is for a person to judge.
            if shelf.read(&asked.case)?.opened.title != asked.title {
                return Err("the case has another title, so nothing was deleted".into());
            }
            shelf.forget(&asked.case)?;
            // They lie outside the case, and a program may still work on one.
            let left = crate::images::copies_of(self.cfg, &asked.case);
            Ok(json!({ "case": asked.case, "deleted": true, "copies_left": left }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operations::OPERATIONS;

    #[test]
    fn a_service_needs_only_operations_that_exist() {
        let known = |need: &str| OPERATIONS.iter().any(|o| o.name == need);
        for pack in PACKS.iter() {
            assert!(!pack.needs.is_empty(), "{}", pack.id);
            let gone: Vec<_> = pack.needs.iter().filter(|n| !known(n)).collect();
            assert!(gone.is_empty(), "{}: {gone:?}", pack.id);
        }
    }

    #[test]
    fn what_a_caller_gives_wrong_is_refused_and_a_broken_case_hides_no_other() {
        let dir = std::env::temp_dir().join(format!("weapon-core-cases-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = Config {
            audit_log: dir.join("audit.jsonl"),
            ..Default::default()
        };
        let desk = Desk {
            cfg: &cfg,
            audit: crate::audit::Audit::new(&cfg.audit_log),
            caller: "test",
            gone: Default::default(),
            until: None,
        };
        let open = || {
            let asked = json!({ "title": "t", "question": "q\u{1b}[31m?", "client": "c" });
            let told = desk.run("open_case", asked).unwrap();
            told["case"].as_str().unwrap().to_string()
        };
        let (good, broken) = (open(), open());
        let both = json!({ "case": good, "name": "n", "media": "text/plain", "source": "s", "text": "a", "base64": "YQ==" });
        assert!(desk
            .run("add_evidence", both)
            .unwrap_err()
            .contains("not both"));
        let coded = json!({ "case": good, "name": "n", "media": "text/plain", "source": "s", "base64": "!!" });
        let why = desk.run("add_evidence", coded).unwrap_err();
        assert!(why.starts_with("`base64` cannot be read: "));
        let number = json!({ "case": good, "kind": "hypothesis", "text": "x", "by": "me", "facts": { "instead_of": 1 } });
        let why = desk.run("state", number).unwrap_err();
        assert_eq!(why, "the fact `instead_of` is a text");
        // What would steer a terminal does not leave in a report.
        let report = desk.run("report", json!({ "case": good })).unwrap();
        assert!(!report["text"].as_str().unwrap().contains('\u{1b}'));
        let folder = dir.join("audit.jsonl.cases").join(&broken);
        std::fs::remove_file(folder.join("journal.jsonl")).unwrap();
        let told = desk.run("cases", json!({})).unwrap();
        let failed = |id: &str| {
            let all = told["cases"].as_array().unwrap();
            all.iter()
                .any(|c| c["case"] == id && c["error"].is_string())
        };
        assert!(failed(&broken) && !failed(&good), "{told}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
