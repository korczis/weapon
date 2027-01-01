//! Is an exported case what it was when somebody else noted its hash?
//!
//! The export holds the journal of the case, its artifacts and the signed statements of witnesses. All of them
//! come from the one who hands them over, so agreeing with each other proves nothing: whoever changes one can
//! make the others anew. What proves something is a reference that came another way, such as the hash of a line
//! that the recipient was told, or the public keys of the witnesses. Without one the answer is
//! [`Verdict::Unknown`], however well the parts fit.
//!
//! No check says that a document is genuine or a statement true, nor what happened before the first line.

pub mod statement;
pub mod witness;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;
use sha2::{Digest, Sha256};

use statement::{is_hash, Statement, NAMESPACE};

/// What the first line of a journal names as the one before it.
const START: &str = "start";

/// The most bytes of a journal, a manifest or a statement. An artifact is read in pieces and has no such bound.
const MOST: u64 = 256 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// It holds, and an independent reference says so where one is needed.
    Holds,
    /// It cannot be told from what is here.
    Unknown,
    /// It is not what it says it is.
    Broken,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Self::Holds => "holds",
            Self::Unknown => "cannot tell",
            Self::Broken => "BROKEN",
        }
    }

    /// The exit code of the program.
    pub fn code(self) -> u8 {
        match self {
            Self::Holds => 0,
            Self::Unknown => 12,
            Self::Broken => 10,
        }
    }
}

/// One thing that was looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub of: &'static str,
    pub verdict: Verdict,
    pub why: String,
}

/// What the recipient knows from somewhere else.
#[derive(Clone, Debug, Default)]
pub struct Reference<'a> {
    /// The hash of a line of the journal.
    pub head: Option<&'a str>,
    /// A list of allowed signers, as `ssh-keygen` reads it, with the keys of the witnesses.
    pub signers: Option<&'a Path>,
}

#[derive(Debug, Default)]
pub struct Told {
    pub checks: Vec<Check>,
    /// How many lines the journal has, and up to which one a reference confirms it.
    pub lines: usize,
    pub confirmed: usize,
}

impl Told {
    fn say(&mut self, of: &'static str, verdict: Verdict, why: impl Into<String>) {
        // A part of it comes from the export, and a terminal obeys control characters.
        let clean = |c: char| if c.is_control() { '\u{fffd}' } else { c };
        let why = why.into().chars().map(clean).collect();
        self.checks.push(Check { of, verdict, why });
    }

    /// The worst of all checks.
    pub fn verdict(&self) -> Verdict {
        let all = self.checks.iter().map(|c| c.verdict);
        all.max().unwrap_or(Verdict::Unknown)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Open a file of the export. A link could lead out of it, so none is followed.
fn open(path: &Path) -> io::Result<File> {
    match std::fs::symlink_metadata(path)?.is_file() {
        true => File::open(path),
        false => Err(io::Error::other("it is not a file")),
    }
}

fn text(path: &Path) -> Result<String, String> {
    let read = || {
        let mut text = String::new();
        let read = open(path)?.take(MOST + 1).read_to_string(&mut text)?;
        match read as u64 > MOST {
            true => Err(io::Error::other("it is too long")),
            false => Ok(text),
        }
    };
    read().map_err(|e| e.to_string())
}

fn hash_of(path: &Path) -> io::Result<String> {
    let (mut file, mut hash) = (open(path)?, Sha256::new());
    let mut piece = [0; 1 << 16];
    loop {
        match file.read(&mut piece)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&piece[..n]),
        }
    }
}

/// The journal: the hash of every line, in order, and what each says.
struct Journal {
    hashes: Vec<String>,
    entries: Vec<Value>,
}

impl Journal {
    fn read(text: &str) -> Result<Self, String> {
        if !text.ends_with('\n') {
            return Err("its last line is not whole".into());
        }
        let (mut hashes, mut entries) = (Vec::<String>::new(), Vec::new());
        for (at, line) in text.split_inclusive('\n').enumerate() {
            let n = at + 1;
            let told: Value =
                serde_json::from_str(line).map_err(|_| format!("line {n} is not readable"))?;
            let before = hashes.last().map_or(START, String::as_str);
            if told["prev"] != before || told["n"] != n {
                return Err(format!("line {n} does not follow the line before it"));
            }
            hashes.push(hex(&Sha256::digest(line)));
            entries.push(told["entry"].clone());
        }
        Ok(Self { hashes, entries })
    }

    /// The entries of one kind.
    fn all<'a>(&'a self, what: &'a str) -> impl Iterator<Item = (usize, &'a Value)> {
        let lines = self.entries.iter().enumerate();
        lines
            .filter(move |(_, e)| e["what"] == what)
            .map(|(at, e)| (at + 1, &e["of"]))
    }
}

/// Look at an export.
pub fn verify(folder: &Path, reference: &Reference) -> Told {
    let mut told = Told::default();
    let journal = text(&folder.join("journal.jsonl")).and_then(|t| Journal::read(&t));
    let journal = match journal {
        Ok(journal) => journal,
        Err(why) => {
            told.say("journal", Verdict::Broken, why);
            return told;
        }
    };
    told.lines = journal.hashes.len();
    let whole = format!("each of its {} lines follows the one before", told.lines);
    told.say("journal", Verdict::Holds, whole);
    let manifest = text(&folder.join("manifest.json"));
    let manifest: Result<Value, String> =
        manifest.and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()));
    let manifest = match manifest {
        Ok(manifest) => manifest,
        Err(why) => {
            told.say("manifest", Verdict::Broken, why);
            return told;
        }
    };
    overview(&mut told, &journal, &manifest);
    artifacts(&mut told, folder, &journal, &manifest);
    origins(&mut told, &journal);
    confirmed(&mut told, folder, &journal, &manifest, reference);
    told
}

fn overview(told: &mut Told, journal: &Journal, manifest: &Value) {
    let head = journal.hashes.last().map(String::as_str);
    match manifest["form"] == "weapon-evidence/1" {
        false => told.say(
            "manifest",
            Verdict::Unknown,
            "it has a form that this program does not know",
        ),
        true if manifest["head"].as_str() == head && manifest["lines"] == told.lines => {
            told.say(
                "manifest",
                Verdict::Holds,
                "it names the last line of this journal",
            );
        }
        true => told.say(
            "manifest",
            Verdict::Broken,
            "it belongs to another state of the journal",
        ),
    }
}

/// Every artifact that the journal names is here as it was put in, or the manifest says that it was left out.
fn artifacts(told: &mut Told, folder: &Path, journal: &Journal, manifest: &Value) {
    let left_out: BTreeMap<_, _> = manifest["left_out"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| Some((one["id"].as_str()?, one["why"].as_str().unwrap_or_default())))
        .collect();
    let mut here = 0;
    for (line, artifact) in journal.all("artifact") {
        let id = artifact["id"].as_str().unwrap_or("?");
        let Some(hash) = artifact["sha256"].as_str().filter(|h| is_hash(h)) else {
            told.say(
                "artifact",
                Verdict::Broken,
                format!("line {line} names no hash"),
            );
            continue;
        };
        let (verdict, why) = match hash_of(&folder.join("objects").join(hash)) {
            Ok(seen) if seen == hash => {
                here += 1;
                continue;
            }
            Ok(_) => (Verdict::Broken, format!("{id} is not what was put in")),
            Err(e) => match left_out.get(id) {
                Some(why) => (Verdict::Unknown, format!("{id} was left out: {why}")),
                None => (Verdict::Broken, format!("{id} is missing: {e}")),
            },
        };
        told.say("artifact", verdict, why);
    }
    told.say(
        "artifacts",
        Verdict::Holds,
        format!("{here} are here, each with the hash the journal names"),
    );
}

/// What was made from something names artifacts and a run that stand before it.
fn origins(told: &mut Told, journal: &Journal) {
    let mut wrong = Vec::new();
    for (line, artifact) in journal.all("artifact") {
        let made = &artifact["made"];
        if made.is_null() {
            continue;
        }
        let known = |what: &str, id: &Value| {
            journal
                .all(what)
                .any(|(at, one)| at < line && one["id"] == *id)
        };
        let from = made["from"].as_array().map_or(&[][..], Vec::as_slice);
        // An answer of a program was made from no artifact, and its run says from what.
        let whole = made["from"].is_array() && from.iter().all(|id| known("artifact", id));
        if !whole || !known("run", &made["run"]) {
            wrong.push(artifact["id"].as_str().unwrap_or("?"));
        }
    }
    match wrong.is_empty() {
        true => told.say(
            "origins",
            Verdict::Holds,
            "each derived artifact names its source and its run",
        ),
        false => {
            let why = format!(
                "it is not said what these were made from: {}",
                wrong.join(", ")
            );
            told.say("origins", Verdict::Broken, why);
        }
    }
}

/// How far a reference that came another way confirms the journal.
fn confirmed(
    told: &mut Told,
    folder: &Path,
    journal: &Journal,
    manifest: &Value,
    reference: &Reference,
) {
    if let Some(head) = reference.head {
        let head = head.trim().to_ascii_lowercase();
        match journal.hashes.iter().position(|h| *h == head) {
            Some(at) => {
                told.confirmed = at + 1;
                told.say(
                    "reference",
                    Verdict::Holds,
                    format!("the hash you gave is that of line {}", at + 1),
                );
            }
            None => told.say(
                "reference",
                Verdict::Broken,
                "no line has the hash you gave",
            ),
        }
    }
    if let Some(signers) = reference.signers {
        for statement in manifest["statements"].as_array().into_iter().flatten() {
            let (verdict, why, upto) = signed(folder, journal, manifest, statement, signers);
            told.confirmed = told.confirmed.max(upto);
            told.say("statement", verdict, why);
        }
    }
    let after = told.lines - told.confirmed;
    match (told.confirmed, after) {
        (0, _) => told.say("confirmed", Verdict::Unknown,
            "nothing from outside confirms this journal; the parts of an export that somebody made anew would fit each other as well"),
        (_, 0) => told.say("confirmed", Verdict::Holds, "a reference from outside confirms every line"),
        (upto, _) => told.say("confirmed", Verdict::Unknown,
            format!("a reference from outside confirms the lines up to {upto}, and not the last {after}")),
    }
}

/// One signed statement: its verdict, the reason and the last line it confirms.
fn signed(
    folder: &Path,
    journal: &Journal,
    manifest: &Value,
    name: &Value,
    signers: &Path,
) -> (Verdict, String, usize) {
    // The manifest comes from whoever made the export, so it may name nothing but a number.
    let Some(n) = name.as_u64() else {
        return (
            Verdict::Broken,
            "the manifest names a statement without a number".into(),
            0,
        );
    };
    let path = folder.join("statements").join(format!("{n}.txt"));
    let words = match text(&path) {
        Ok(words) => words,
        Err(why) => {
            return (
                Verdict::Broken,
                format!("statement {n} is missing: {why}"),
                0,
            )
        }
    };
    let Some(statement) = Statement::read(&words) else {
        return (
            Verdict::Broken,
            format!("statement {n} is not a statement"),
            0,
        );
    };
    let by = &statement.by;
    if manifest["case"] != statement.case.as_str() {
        return (
            Verdict::Broken,
            format!("statement {n} of {by} is about another case"),
            0,
        );
    }
    match checked(&path.with_extension("txt.sig"), &words, by, signers) {
        Err(why) => (
            Verdict::Unknown,
            format!("statement {n} of {by} was not checked: {why}"),
            0,
        ),
        Ok(false) => (
            Verdict::Broken,
            format!("statement {n} is not signed with the key you have for {by}"),
            0,
        ),
        Ok(true) => {
            let line = statement
                .lines
                .checked_sub(1)
                .and_then(|at| journal.hashes.get(at));
            match line == Some(&statement.head) {
                true => (
                    Verdict::Holds,
                    format!(
                        "{by} signed at {} that line {} was the last",
                        statement.at, statement.lines
                    ),
                    statement.lines,
                ),
                false => (
                    Verdict::Broken,
                    format!("{by} signed another line {}", statement.lines),
                    0,
                ),
            }
        }
    }
}

/// The line of an allowed signer who may sign statements and nothing else.
pub fn signer(name: &str, key: &str) -> String {
    format!("{name} namespaces=\"{NAMESPACE}\" {key}\n")
}

/// The statement that a recipient signs to confirm what they hold. It is made from the folder itself.
pub fn receipt(folder: &Path, by: &str, at: &str) -> Result<String, String> {
    let journal = text(&folder.join("journal.jsonl")).and_then(|t| Journal::read(&t))?;
    let manifest: Value = text(&folder.join("manifest.json"))
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))?;
    let statement = Statement {
        by: by.into(),
        case: manifest["case"].as_str().unwrap_or_default().into(),
        lines: journal.hashes.len(),
        head: journal.hashes.last().cloned().unwrap_or_default(),
        at: at.into(),
    };
    let told = Statement::read(&statement.text());
    told.map(|s| s.text())
        .ok_or_else(|| "the name or the case is not fit to be signed".into())
}

/// Ask `ssh-keygen` whether the signature is that of `by`. An error says that it could not be asked.
pub fn checked(signature: &Path, words: &str, by: &str, signers: &Path) -> Result<bool, String> {
    let told = |e: io::Error| format!("ssh-keygen: {e}");
    // A list that cannot be read would look like a wrong signature.
    File::open(signers).map_err(|e| format!("the list of signers: {e}"))?;
    let mut asked = Command::new("ssh-keygen")
        .args(["-Y", "verify", "-n", NAMESPACE, "-I", by, "-f"])
        .arg(signers)
        .arg("-s")
        .arg(signature)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(told)?;
    // It may refuse before it has read the words; its answer is what counts.
    let _ = asked
        .stdin
        .take()
        .map(|mut to| to.write_all(words.as_bytes()));
    asked.wait().map(|end| end.success()).map_err(told)
}
