//! Images and recordings of a case: a file is taken over from the intake folder, a program reads a copy of it, and
//! a working copy is made of what was found whole.
//!
//! No program ever gets what the case keeps. It gets a copy whose hash was compared, in a folder of its own.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::Display;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use weapon_cases::acquisition::{
    self, compared, ending, Acquisition, Given, Kind, Reference, FACTS,
};
use weapon_cases::case::{Artifact, Run};
use weapon_cases::document::{self, Beside, Document};
use weapon_cases::image::{self, copied_from, End, EWF, LAST};
use weapon_cases::intake::{plain, Aside, Folder, Raw};
use weapon_cases::read::Read;
use weapon_cases::{recording, store, Act, Case, Cases, Handling, Outcome};

use crate::cases::hashed_too;
use crate::config::Config;
use crate::document::{Answered, Place};
use crate::operations::{hashed, object, text, Desk};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TakeOver {
    case: String,
    #[serde(serialize_with = "hashed")]
    name: String,
    kind: Kind,
    #[serde(serialize_with = "hashed")]
    source: String,
    #[serde(serialize_with = "hashed")]
    by: String,
    #[serde(default)]
    acquired: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    range: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    read_errors: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    write_protection: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    consistency: Option<String>,
    #[serde(default)]
    reference: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    reference_from: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorkOn {
    case: String,
    artifact: String,
    #[serde(serialize_with = "hashed")]
    by: String,
    #[serde(serialize_with = "hashed")]
    why: String,
}

pub(crate) mod form {
    use super::*;

    pub fn take_over() -> Value {
        let kinds: Vec<_> = Kind::ALL.iter().map(|k| k.word()).collect();
        let mut fields = json!({
            "case": text("The id of the case, from `open_case` or `cases`"),
            "name": text("The plain name of the file in the folder that `intake` of the configuration names. Of an image in parts, the first"),
            "kind": { "type": "string", "enum": kinds, "description":
                "How it came to be, as you know it. weapon does not read this out of the file. Each kind has to say what it admits" },
            "source": text("Who or what it comes from"),
            "by": text("Who says all this. weapon does not verify the name"),
            "acquired": text("When it was made there, as a date or a time with its zone"),
            "reference": { "type": "string", "pattern": "^([0-9A-Fa-f]{32}|[0-9A-Fa-f]{64})$", "description":
                "The MD5 or SHA-256 of the content, if it came another way than the file" },
            "reference_from": text("Which way it came, such as a signed protocol"),
        });
        for (name, about, _) in FACTS {
            let needs = Kind::ALL.iter().filter(|k| k.needs().contains(&name));
            let needs: Vec<_> = needs.map(|k| k.word()).collect();
            fields[name] = text(&format!("{about}. Needed for {}", needs.join(", ")));
        }
        object(
            &["case", "name", "kind", "source", "by"],
            fields,
            json!({ "case": "c-1-1", "name": "disk.E01", "kind": "handed_over", "source": "the client", "by": "an analyst" }),
        )
    }

    pub fn work_on() -> Value {
        object(
            &["case", "artifact", "by", "why"],
            json!({
                "case": text("The id of the case, from `open_case` or `cases`"),
                "artifact": text("The id of the artifact, such as a1. Of an image, that of its acquisition"),
                "by": text("Who wants the copy. The name is a claim; whoever shows a token of their own is noted beside it"),
                "why": text("The reason"),
            }),
            json!({ "case": "c-1-1", "artifact": "a2", "by": "an analyst", "why": "The mail of June is to be found" }),
        )
    }
}

/// An error with what it is about.
fn because<E: Display>(what: &str) -> impl FnOnce(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// The folder of the working copies, beside the audit log and named after it.
pub(crate) fn copies(cfg: &Config) -> PathBuf {
    let mut name: OsString = cfg.audit_log.file_name().unwrap_or_default().into();
    name.push(".copies");
    cfg.audit_log.with_file_name(name)
}

/// The working copies of a case that are still there.
pub(crate) fn copies_of(cfg: &Config, case: &str) -> Vec<PathBuf> {
    let all = std::fs::read_dir(copies(cfg))
        .into_iter()
        .flatten()
        .flatten();
    let own = format!("{case}-");
    let named = all.filter(|e| e.file_name().to_string_lossy().starts_with(&own));
    let mut all: Vec<_> = named.map(|e| e.path()).collect();
    all.sort();
    all
}

/// The files behind an artifact, and what is known of them.
struct Material {
    /// The ids and the names, in their order.
    files: Vec<(String, String)>,
    missing: Vec<String>,
    first: Vec<u8>,
    reference: Option<Reference>,
    own: Option<String>,
}

fn material(shelf: &Cases, case: &Case, from: &Artifact) -> Result<Material, String> {
    let record: Option<Acquisition> = match from.media == acquisition::MEDIA {
        true => acquisition::read(&from.media, &shelf.bytes(case, &from.id)?),
        false => None,
    };
    let (files, mut missing, reference) = match record {
        Some(record) => {
            let files = record.segments.into_iter().map(|s| (s.artifact, s.name));
            (files.collect(), record.missing, record.given.reference)
        }
        None => (vec![(from.id.clone(), from.name.clone())], Vec::new(), None),
    };
    let own = case.artifact(&files[0].0)?.sha256.clone();
    let (first, last) = shelf.edges(case, &files[0].0, EWF.len(), LAST)?;
    // An image that was handed over in one piece may be the first of several.
    if files.len() == 1 && missing.is_empty() && first == EWF && image::end(&last) == End::Next {
        missing.push(format!("the segment after `{}`", files[0].1));
    }
    Ok(Material {
        own: (files.len() == 1).then_some(own),
        files,
        missing,
        first,
        reference,
    })
}

impl Material {
    fn ids(&self) -> impl Iterator<Item = String> + '_ {
        self.files.iter().map(|(id, _)| id.clone())
    }

    fn lacks(&self) -> Option<String> {
        let all = self.missing.join(", ");
        (!all.is_empty()).then(|| {
            format!("The image is not complete: {all} is missing. Take it over again once the folder holds all of it.")
        })
    }
}

/// The content that the last verification of an artifact found whole.
fn verified(shelf: &Cases, case: &Case, from: &Artifact) -> Result<String, String> {
    let made_of = |a: &&Artifact| {
        let of = a.made.as_ref().is_some_and(|m| m.from.contains(&from.id));
        of && a.media == image::MEDIA
    };
    let last = case.artifacts.iter().rev().find(made_of);
    let last = last.ok_or("verify the image first, with the reader `image`")?;
    let told = serde_json::from_slice(&shelf.bytes(case, &last.id)?);
    let told = told.map_err(because(&format!("the verification `{}`", last.id)))?;
    let hash = copied_from(&told);
    hash.map(Into::into)
        .map_err(|why| format!("no working copy is made of this image: {why}"))
}

/// What the program says at the end of the content, when that goes to its standard output.
const SUCCEEDED: &str = "ewfexport: SUCCESS\n";

impl Desk<'_> {
    /// Take a file of the intake folder over, with all its segments, as the acquisition that a person says it is.
    pub(crate) fn take_over(&self, asked: TakeOver) -> Result<Value, String> {
        let facts = [
            ("range", &asked.range),
            ("read_errors", &asked.read_errors),
            ("write_protection", &asked.write_protection),
            ("consistency", &asked.consistency),
        ];
        let told = |(name, text): (&str, &Option<String>)| Some((name.to_string(), text.clone()?));
        let facts: BTreeMap<_, _> = facts.into_iter().filter_map(told).collect();
        let reference = match (&asked.reference, &asked.reference_from) {
            (None, Some(_)) => return Err("`reference_from` belongs to a `reference`".into()),
            (None, None) => None,
            (Some(hash), from) => Some(Reference {
                hash: hash.clone(),
                from: from.clone().unwrap_or_default(),
            }),
        };
        let given = Given {
            kind: asked.kind,
            by: asked.by.clone(),
            facts,
            reference,
        };
        given.check()?;
        let folder = self.cfg.taken_from()?;
        self.change("take_over", &asked, |shelf| {
            let inside = Folder::open(&folder)?;
            let read = |name: &str| {
                let file = inside.file(name)?;
                let edges = file.edges(EWF.len(), LAST);
                let (first, last) = edges.map_err(because(&format!("`{name}` in the intake folder")))?;
                Ok::<_, String>((file, first == EWF, image::end(&last)))
            };
            let (first, image, end) = read(&asked.name)?;
            let (mut files, mut missing, mut end) = (vec![first], Vec::new(), end);
            if let Some((stem, n)) = acquisition::segment(&asked.name).filter(|_| image) {
                if n > 1 {
                    let first = acquisition::named(&asked.name, stem, 1);
                    return Err(format!("this is segment {n} of an image; name its first, `{first}`"));
                }
                let of_it = |name: &String| {
                    let same = acquisition::segment(name).is_some_and(|(own, _)| own == stem);
                    same && read(name).is_ok_and(|(_, image, _)| image)
                };
                let there: Vec<_> = inside.names()?.into_iter().filter(of_it).collect();
                let (names, gone) = acquisition::belonging(&asked.name, &there);
                missing = gone;
                for name in &names[1..] {
                    let (file, _, its) = read(name)?;
                    files.push(file);
                    end = its;
                }
                let last = acquisition::segment(&files[files.len() - 1].name).map_or(1, |(_, n)| n);
                if end == End::Next {
                    missing.push(acquisition::named(&asked.name, stem, last + 1));
                }
            }
            let untold = given.untold();
            let record = |segments: Vec<_>| Acquisition {
                form: acquisition::FORM.into(),
                untold,
                missing,
                vouched_from: store::now(),
                compared: compared(given.reference.as_ref(), &segments, image),
                given,
                segments,
            };
            let from = (asked.source.as_str(), asked.acquired.clone());
            let taken = shelf.take(&asked.case, &files, from, record, self.by(), &|| !self.waited())?;
            let of = taken.record;
            let [en, cs] = of.given.kind.admits();
            Ok(json!({ "case": asked.case, "id": taken.id, "sha256": taken.sha256, "kind": of.given.kind,
                "complete": of.missing.is_empty(), "missing": of.missing, "segments": of.segments, "untold": of.untold,
                "reference": of.compared, "vouched_from": of.vouched_from, "admits": { "en": en, "cs": cs } }))
        })
    }

    /// Give a program copies of the files under the names that it knows, and hear what it says. `into` gets what it
    /// writes, when that is not an answer but a content.
    pub(crate) fn read_copy(
        &self,
        shelf: &Cases,
        case: &Case,
        document: &'static Document,
        from: &Artifact,
        into: Option<&Mutex<Raw>>,
    ) -> Result<(Answered, Vec<String>), String> {
        let of = material(shelf, case, from)?;
        let mut inputs = vec![from.id.clone()];
        inputs.extend(of.ids().filter(|id| *id != from.id));
        let refused = |read: Read| Answered {
            read,
            version: "not started".into(),
            code: None,
        };
        if let Some(read) = document.refuses(&of.first) {
            return Ok((refused(read), inputs));
        }
        if let Some(why) = of.lacks() {
            let why = format!("{why} The program was not started.");
            return Ok((
                refused(document.nothing(Outcome::InvalidInput, why)),
                inputs,
            ));
        }
        let aside = Aside::new(&copies(self.cfg))?;
        let name = document.file.as_deref().unwrap_or_default();
        for (n, (id, _)) in of.files.iter().enumerate() {
            let to = match n {
                0 => aside.path().join(name),
                n => aside.path().join(name).with_extension(ending(n + 1)),
            };
            shelf.copy(case, id, &to, &|| !self.waited())?;
        }
        let file = File::open(aside.path().join(name));
        let beside = Beside {
            lost: file.ok().and_then(|f| recording::lost(BufReader::new(f))),
            reference: of.reference,
            own: of.own,
        };
        let place = Place {
            case: &case.id,
            artifact: &from.id,
            folder: Some(aside.path()),
            into,
        };
        Ok((self.read_with(document, place, &[], &beside)?, inputs))
    }

    /// Copy the content of an image that was found whole, or a file as it is, into a folder outside the case.
    pub(crate) fn working_copy(&self, asked: WorkOn) -> Result<Value, String> {
        for (name, text) in [("by", &asked.by), ("why", &asked.why)] {
            if text.trim().is_empty() {
                return Err(format!("`{name}` is empty"));
            }
        }
        self.change("working_copy", &asked, |shelf| {
            let case = shelf.read(&asked.case)?;
            let from = case.artifact(&asked.artifact)?.clone();
            let began = store::now();
            let of = material(shelf, &case, &from)?;
            if let Some(why) = of.lacks() {
                return Err(why);
            }
            let out = Aside::new(&copies(self.cfg))?;
            let mut files = Vec::new();
            let (tool, made, inputs) = if of.first == EWF {
                let wanted = verified(shelf, &case, &from)?;
                let document = document::get("copy").expect("the table of the programs has it");
                let name = of.files[0].1.rsplit_once('.').map_or("image", |(stem, _)| stem);
                let name = format!("{}.raw", if plain(name) { name } else { "image" });
                let raw = Raw::new(&out.path().join(&name), SUCCEEDED);
                let raw = raw.map_err(because("the working copy"))?;
                let raw = Mutex::new(raw);
                let (mut made, inputs) = self.read_copy(shelf, &case, document, &from, Some(&raw))?;
                let raw = raw.into_inner().map_err(|_| "the working copy was not written")?;
                if made.read.outcome == Outcome::Found {
                    match raw.end().map_err(because("the working copy"))? {
                        (sha256, bytes) if sha256 == wanted => {
                            files.push(json!({ "name": name, "sha256": sha256, "bytes": bytes }));
                        }
                        _ => {
                            let why = "What the program wrote is not the content that was verified, so nothing of it was kept.";
                            made.read = document.nothing(Outcome::Unreadable, why.into());
                        }
                    }
                }
                (document.told(), made, inputs)
            } else {
                let mut inputs = vec![from.id.clone()];
                for (id, name) in &of.files {
                    let own = case.artifact(id)?;
                    let name = if plain(name) { name.clone() } else { format!("{id}.bin") };
                    shelf.copy(&case, id, &out.path().join(&name), &|| !self.waited())?;
                    files.push(json!({ "name": name, "sha256": own.sha256, "bytes": own.bytes }));
                    inputs.extend((*id != from.id).then(|| id.clone()));
                }
                let read = Read {
                    outcome: Outcome::Found,
                    limits: "A copy of the bytes as the case keeps them.".into(),
                    parts: Vec::new(),
                    events: Vec::new(),
                };
                let version = env!("CARGO_PKG_VERSION").into();
                let made = Answered { read, version, code: None };
                ("weapon working_copy".into(), made, inputs)
            };
            let whole = made.read.outcome == Outcome::Found;
            let name = format!("{}-{}-{}", case.id, from.id, chrono::Utc::now().timestamp_micros());
            // Only what is whole gets a name. All else goes with `out`.
            let folder = match whole {
                true => Some(out.named(&name)?),
                false => None,
            };
            let run = Run {
                id: String::new(),
                tool,
                version: made.version,
                inputs,
                outcome: made.read.outcome,
                code: made.code,
                began,
                ended: store::now(),
                scope: format!("a working copy of {}", from.name),
                limits: made.read.limits.clone(),
                by: None,
            };
            let run = shelf.ran(&case.id, run, self.by())?;
            let mut told = Map::new();
            if folder.is_some() {
                let new = Handling {
                    id: String::new(),
                    act: Act::Copied,
                    artifacts: vec![from.id.clone()],
                    by: asked.by.clone(),
                    to: None,
                    at: None,
                    why: asked.why.clone(),
                    of: None,
                    keep_days: None,
                };
                told.insert("id".into(), shelf.handle(&case.id, new, self.by())?.into());
            }
            told.extend([
                ("case".into(), json!(case.id)),
                ("run".into(), json!(run)),
                ("outcome".into(), json!(made.read.outcome)),
                ("limits".into(), json!(made.read.limits)),
                ("folder".into(), json!(folder)),
                ("files".into(), json!(files)),
            ]);
            Ok(Value::Object(told))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Arc;

    use weapon_cases::document::{Said, Went};

    use super::*;
    use crate::lookup::Lookups;

    const CONTENT: &[u8] = b"the content of a constructed image";

    /// It answers as the real programs were recorded saying.
    fn answers(asked: &crate::document::Reading) -> Said {
        let known = "19d75d38ba5e7ede94346c85de25785ac0f00d1ea743a5ed22699a43f9841354";
        let whole = include_str!("../../weapon-cases/tests/images/whole.txt");
        let whole = whole.replace(known, &weapon_cases::journal::hash(CONTENT));
        let folder = asked.folder.expect("an image is read in a folder");
        let out = match asked.into {
            None => format!("{}/image.E01\n{whole}", folder.display()),
            Some(into) => {
                let all = [CONTENT, SUCCEEDED.as_bytes()].concat();
                into.lock().unwrap().write_all(&all).unwrap();
                String::new()
            }
        };
        Said {
            version: "9".into(),
            went: Went::Ended(Some(0)),
            out: out.into(),
            err: String::new(),
        }
    }

    #[test]
    fn a_copy_that_cannot_be_written_says_why_and_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("weapon-core-images-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("intake")).unwrap();
        std::fs::create_dir_all(dir.join("tree")).unwrap();
        let cfg = Config {
            audit_log: dir.join("audit.jsonl"),
            root: dir.join("tree"),
            intake: dir.join("intake"),
            asks: Lookups::default().reading(Arc::new(answers)),
            ..Config::default()
        };
        let desk = Desk {
            cfg: &cfg,
            audit: crate::audit::Audit::new(&cfg.audit_log),
            caller: "test",
            gone: Arc::default(),
            until: None,
        };
        let new = json!({ "title": "Constructed", "question": "?", "client": "Nobody", "synthetic": true });
        let case = desk.run("open_case", new).unwrap()["case"].clone();
        let image = [EWF, &[0; LAST as usize]].concat();
        // The name of the second one fits, and with `.raw` at its end it does not.
        let long = format!("{}.x", "a".repeat(253));
        for (name, fits) in [("disk.x", true), (long.as_str(), false)] {
            std::fs::write(dir.join("intake").join(name), &image).unwrap();
            let asked = json!({ "case": case, "name": name, "kind": "handed_over", "source": "s", "by": "ann" });
            let taken = desk.run("take_over", asked).unwrap();
            let asked = json!({ "case": case, "artifact": taken["id"], "reader": "image" });
            let read = desk.run("read_evidence", asked).unwrap();
            assert_eq!(read["outcome"], "found", "{read}");
            let asked = json!({ "case": case, "artifact": taken["id"], "by": "ann", "why": "w" });
            let copy = desk.run("working_copy", asked);
            match fits {
                true => assert_eq!(copy.unwrap()["files"][0]["name"], "disk.raw"),
                false => assert!(copy.unwrap_err().starts_with("the working copy: ")),
            }
            assert_eq!(std::fs::read_dir(copies(&cfg)).unwrap().count(), 1);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
