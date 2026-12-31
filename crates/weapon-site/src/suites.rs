//! The tests, theorems and experiments of the repository, read from its sources. Those that are scripts
//! are read in `scripts`.
//!
//! What a test is called, what it proves and where it stands comes from here, so a build without
//! results can show it too. How it ended comes from the logs alone (`results`), which must hold
//! the same tests: a test this reading misses stops a build that has results.

use crate::topics::tests_of;
use crate::{read, scripts, told};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The suites in the order a reader meets them. Each has its words under `[tests.suites]`.
pub const SUITES: [&str; 11] = [
    "weapon-core",
    "weapon",
    "weapon-arsenal",
    "weapon-flow",
    "weapon-cases",
    "neighbours",
    "proofs",
    "experiments",
    "weapon-site",
    "browser",
    "scripts",
];

/// What stands behind a result. A result never says more than this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The code itself ran.
    Code,
    /// The code ran against the real program next to it, and nothing was transmitted.
    Neighbour,
    /// The code ran against something the test wrote in place of a neighbour.
    StandIn,
    /// Lean proved it of a model.
    Model,
    /// An experiment measured it again and got the published result.
    Measured,
    /// It runs on this build itself, after its pages were made. Nobody sees them unless it passed
    /// there (`results::confirm`).
    Published,
    /// It was left out, for the reason the test gives.
    LeftOut,
    /// This build was made without results.
    Unknown,
}

impl State {
    /// The key of its words under `[tests.states]`.
    pub fn key(self) -> &'static str {
        match self {
            State::Code => "code",
            State::Neighbour => "neighbour",
            State::StandIn => "stand_in",
            State::Model => "model",
            State::Measured => "measured",
            State::Published => "published",
            State::LeftOut => "left_out",
            State::Unknown => "unknown",
        }
    }
}

/// One test, theorem or experiment.
#[derive(Debug, Clone, PartialEq)]
pub struct Test {
    pub suite: String,
    /// Its name in the suite, which is also its anchor.
    pub name: String,
    /// What it proves: the name of a Rust test read as a sentence, else the comment above it.
    pub about: String,
    /// What the comment above a Rust test adds to its name.
    pub note: Option<String>,
    pub file: String,
    pub line: usize,
    /// What its log calls it: the program that ran it and its name there.
    pub run: (String, String),
    /// What a pass of it stands for.
    pub kind: State,
    pub state: State,
    /// How long it took, where the log says so.
    pub took: Option<String>,
    /// Why it was left out.
    pub why: Option<String>,
}

impl Test {
    /// How a text names it, `](test:<id>)`.
    pub fn id(&self) -> String {
        format!("{}/{}", self.suite, self.name)
    }

    /// Its row on the site, after the prefix of a language.
    pub fn path(&self) -> String {
        format!("tests/{}/#{}", self.suite, self.name)
    }
}

/// Every test under a repository, by suite and then by its place in the source.
pub fn found(root: &Path) -> Result<Vec<Test>, String> {
    let mut rust = Vec::new();
    for name in folder(&root.join("crates"))? {
        for part in ["src", "tests"] {
            files(root, &format!("crates/{name}/{part}"), ".rs", &mut rust)?;
        }
    }
    for (_, text) in &mut rust {
        *text = code_only(text);
    }
    let mut out = rust_tests(&rust);
    let mut lean = Vec::new();
    files(root, "lean/Weapon", ".lean", &mut lean)?;
    out.extend(lean.iter().flat_map(|(file, text)| theorems(file, text)));
    let mut measured = Vec::new();
    files(root, "docs/experiments", ".mjs", &mut measured)?;
    out.extend(
        measured
            .iter()
            .filter_map(|(file, text)| experiment(file, text)),
    );
    let mut others = Vec::new();
    for (at, end) in [
        ("tests", ".mjs"),
        ("scripts", "neighbours.sh"),
        ("demo/tests", ".sh"),
    ] {
        files(root, at, end, &mut others)?;
    }
    out.extend(scripts::found(&others)?);
    let place = |t: &Test| SUITES.iter().position(|s| *s == t.suite);
    out.sort_by_key(|t| (place(t), t.file.clone(), t.line));
    let mut seen = BTreeSet::new();
    let twice = out
        .iter()
        .find(|t| !seen.insert(t.id()) || place(t).is_none());
    match twice {
        Some(t) => Err(format!(
            "{}: {} is there twice or in no suite",
            t.file,
            t.id()
        )),
        None => Ok(out),
    }
}

/// The names in a folder, sorted; none when the repository has no such folder.
fn folder(dir: &Path) -> Result<Vec<String>, String> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let entries = told(dir, std::fs::read_dir(dir))?.flatten();
    let mut out: Vec<String> = entries
        .map(|e| e.file_name().to_string_lossy().into())
        .collect();
    out.sort();
    Ok(out)
}

/// Every file under `at` with this ending, its path from the root first.
fn files(root: &Path, at: &str, end: &str, out: &mut Vec<(String, String)>) -> Result<(), String> {
    for name in folder(&root.join(at))? {
        let path = format!("{at}/{name}");
        if root.join(&path).is_dir() {
            files(root, &path, end, out)?;
        } else if name.ends_with(end) {
            out.push((path.clone(), read(&root.join(&path))?));
        }
    }
    Ok(())
}

/// A Rust file without what stands in its raw strings, such as the source a test makes up. The lines
/// stay, so each keeps its number.
fn code_only(text: &str) -> String {
    let mut open = false;
    let mut out = String::new();
    for line in text.lines() {
        let ends = open && line.contains("\"#");
        if !open || ends {
            out.push_str(line);
        }
        let begins = line.rsplit_once("r#\"").filter(|_| !open || ends);
        open = begins.map_or(open && !ends, |(_, after)| !after.contains("\"#"));
        out.push('\n');
    }
    out
}

/// A function of a Rust file.
struct Function {
    module: Vec<String>,
    /// The type of the `impl` it stands in.
    owner: Option<String>,
    name: String,
    doc: String,
    attributes: String,
    line: usize,
    body: String,
}

/// The functions of a file as rustfmt lays them out: a block ends at the indentation it began with.
fn functions(text: &str) -> Vec<Function> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut modules: Vec<(String, String)> = Vec::new();
    let mut owner: Option<(String, String)> = None;
    let (mut doc, mut attributes) = (Vec::new(), String::new());
    for (i, line) in lines.iter().enumerate() {
        let bare = line.trim_start();
        let indent = &line[..line.len() - bare.len()];
        if modules
            .last()
            .is_some_and(|(_, at)| *line == format!("{at}}}"))
        {
            modules.pop();
        }
        if owner
            .as_ref()
            .is_some_and(|(_, at)| *line == format!("{at}}}"))
        {
            owner = None;
        }
        if let Some(said) = bare.strip_prefix("///") {
            doc.push(said.trim());
            continue;
        }
        if bare.starts_with("#[") {
            attributes.push_str(bare);
            continue;
        }
        let words: Vec<&str> = bare.split(' ').collect();
        let after = |key: &str| {
            words
                .iter()
                .position(|w| *w == key)
                .and_then(|at| words.get(at + 1))
        };
        let head = |key: &str| {
            words
                .iter()
                .take_while(|w| **w != key)
                .all(|w| HEAD.contains(w) || w.starts_with("pub("))
        };
        if let Some(head) = bare.strip_prefix("impl").and_then(|b| b.strip_suffix(" {")) {
            let name = head.rsplit(' ').next().and_then(|n| n.split('<').next());
            owner = name.map(|n| (n.to_string(), indent.to_string()));
        } else if let Some(name) = after("mod").filter(|_| head("mod") && bare.ends_with('{')) {
            modules.push((name.to_string(), indent.to_string()));
        } else if let Some(name) = after("fn").filter(|_| head("fn")) {
            let end = format!("{indent}}}");
            let rest = lines[i..]
                .iter()
                .position(|l| *l == end || (l.starts_with(indent) && l.ends_with(" {}")));
            out.push(Function {
                module: modules.iter().map(|(name, _)| name.clone()).collect(),
                owner: owner.as_ref().map(|(name, _)| name.clone()),
                name: name.split(['(', '<']).next().unwrap_or_default().into(),
                doc: doc.join(" "),
                attributes: attributes.clone(),
                line: i + 1,
                body: lines[i..=i + rest.unwrap_or(0)].join("\n"),
            });
        }
        doc.clear();
        attributes.clear();
    }
    out
}

/// The words that may stand before `fn` and `mod`.
const HEAD: [&str; 4] = ["pub", "async", "unsafe", "const"];

/// The words of a body that name something on their own: no field, no method, no text in quotes.
fn words(body: &str) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    for (i, part) in body.split('"').enumerate() {
        for word in part.split(|c: char| !c.is_alphanumeric() && c != '_') {
            let at = word.as_ptr() as usize - part.as_ptr() as usize;
            let before = part[..at].chars().next_back();
            if i % 2 == 0 && !matches!(before, Some('.' | ':')) {
                out.insert(word);
            }
        }
    }
    out
}

/// The names a file takes from the tests of another: `use crate::remote::tests::{hello, server}`.
fn borrowed(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (before, after) in text
        .match_indices("::tests::")
        .map(|(at, m)| (&text[..at], &text[at + m.len()..]))
    {
        let from = before.rsplit(':').next().unwrap_or_default();
        let names = match after.strip_prefix('{') {
            Some(list) => list.split('}').next().unwrap_or_default(),
            None => after
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or_default(),
        };
        out.extend(
            names
                .split(',')
                .map(|n| (from.to_string(), n.trim().to_string())),
        );
    }
    out
}

/// What a file of tests puts in place of a neighbour: a type that answers calls, a function that
/// listens and answers with its own words, or one that says of itself that it is a stand-in. Then
/// every function that uses one of these.
fn stand_ins(text: &str, functions: &[Function], mut known: BTreeSet<String>) -> BTreeSet<String> {
    let types = text.split("impl Caller for ").skip(1);
    known.extend(types.map(|t| t.split([' ', '<']).next().unwrap_or_default().to_string()));
    // A method is used through its type.
    let named = |f: &Function| f.owner.clone().unwrap_or_else(|| f.name.clone());
    let answers = |f: &&Function| {
        let own = ["accept()", "incoming()", "axum::serve("]
            .iter()
            .any(|w| f.body.contains(w));
        (own && f.body.contains("TcpListener::bind")) || f.doc.contains("stand-in")
    };
    known.extend(functions.iter().filter(answers).map(named));
    loop {
        let uses = |f: &&Function| {
            !known.contains(&named(f)) && words(&f.body).iter().any(|w| known.contains(*w))
        };
        let more: Vec<String> = functions.iter().filter(uses).map(named).collect();
        if more.is_empty() {
            return known;
        }
        known.extend(more);
    }
}

/// The part of a file that only tests see.
fn tested(file: &str, text: &str) -> usize {
    if file.contains("/tests/") {
        return 0;
    }
    text.lines()
        .position(|l| l == "#[cfg(test)]")
        .unwrap_or(usize::MAX)
}

fn rust_tests(files: &[(String, String)]) -> Vec<Test> {
    let read: Vec<(Vec<Function>, String)> = files
        .iter()
        .map(|(file, text)| {
            let from = tested(file, text);
            let own = functions(text)
                .into_iter()
                .filter(|f| f.line > from)
                .collect();
            (own, text.lines().skip(from).collect::<Vec<_>>().join("\n"))
        })
        .collect();
    // What stands in, by the module that has it; the second round sees what the first one found.
    let mut standing: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for _ in 0..2 {
        for ((file, _), (functions, text)) in files.iter().zip(&read) {
            let lent = borrowed(text)
                .into_iter()
                .filter(|(from, name)| standing.get(from).is_some_and(|s| s.contains(name)));
            let lent = lent.map(|(_, name)| name).collect();
            standing.insert(stem(file), stand_ins(text, functions, lent));
        }
    }
    let mut out = Vec::new();
    for ((file, text), (functions, _)) in files.iter().zip(&read) {
        let mut parts = file.split('/').skip(1);
        let (package, place) = (
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        );
        let modules: Vec<&str> = parts.map(|p| p.trim_end_matches(".rs")).collect();
        let modules: Vec<&str> = modules
            .into_iter()
            .filter(|m| !["lib", "main", "mod"].contains(m))
            .collect();
        for f in functions
            .iter()
            .filter(|f| f.attributes.contains("test]") || f.attributes.contains("::test("))
        {
            let inside = f.module.iter().map(String::as_str).chain([f.name.as_str()]);
            let whole = modules
                .iter()
                .copied()
                .chain(inside.clone())
                .collect::<Vec<_>>()
                .join("::");
            let ignored = f.attributes.contains("#[ignore");
            let run = if place == "tests" {
                (modules.join("::"), inside.collect::<Vec<_>>().join("::"))
            } else {
                (package.replace('-', "_"), whole.clone())
            };
            let kind = match standing[&stem(file)].contains(&f.name) {
                _ if ignored => State::Neighbour,
                true => State::StandIn,
                false => State::Code,
            };
            out.push(Test {
                suite: if ignored { "neighbours" } else { package }.into(),
                about: said("", &f.name),
                note: Some(said(&f.doc, "")).filter(|n| !n.is_empty()),
                name: whole,
                file: file.clone(),
                line: f.line,
                run,
                kind,
                state: State::Unknown,
                took: None,
                why: None,
            });
        }
        if place == "src" {
            out.extend(examples(package, &modules, file, text));
        }
    }
    out
}

fn stem(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or_default();
    name.trim_end_matches(".rs").to_string()
}

/// A comment as plain text, or a name read as a sentence.
pub(crate) fn said(doc: &str, name: &str) -> String {
    let text = doc.replace(['`', '[', ']'], "");
    if !text.trim().is_empty() {
        // The colon led to the example below it.
        return text.trim().trim_end_matches(':').into();
    }
    let words = name.replace('_', " ");
    let mut letters = words.chars();
    letters
        .next()
        .map(|c| c.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// The examples in the documentation that the compiler reads, among them those it must refuse.
/// Several stand above one item, so each has its number after the name of the item.
fn examples(package: &str, modules: &[&str], file: &str, text: &str) -> Vec<Test> {
    let mut out: Vec<Test> = Vec::new();
    let (mut waiting, mut prose, mut fenced) = (0, String::new(), false);
    for (i, line) in text.lines().enumerate() {
        let bare = line.trim_start();
        let Some(doc) = bare.strip_prefix("///") else {
            if bare.starts_with("#[") {
                continue;
            }
            // The item below the comment gives the examples their name.
            let name = bare.split(['{', '(', '<', ';']).next().unwrap_or_default();
            let name = name.split_whitespace().last().unwrap_or_default();
            let first = out.len() - waiting;
            for (n, test) in out[first..].iter_mut().enumerate() {
                let whole = [modules, &[name]].concat().join("::");
                test.name = format!("doc::{whole}::{}", n + 1);
            }
            (waiting, fenced) = (0, false);
            prose.clear();
            continue;
        };
        let doc = doc.trim();
        if let Some(kind) = doc.strip_prefix("```") {
            let rust = kind.is_empty()
                || ["no_run", "compile_fail", "rust"]
                    .iter()
                    .any(|k| kind.starts_with(k));
            if !fenced && rust {
                waiting += 1;
                out.push(Test {
                    suite: package.into(),
                    name: String::new(),
                    about: said(&prose, ""),
                    note: None,
                    file: file.into(),
                    line: i + 1,
                    run: ("doc".into(), format!("{file}:{}", i + 1)),
                    kind: State::Code,
                    state: State::Unknown,
                    took: None,
                    why: None,
                });
            }
            fenced = !fenced;
        } else if !fenced && !doc.is_empty() {
            prose = doc.into();
        }
    }
    out
}

/// The theorems of a Lean file, each with the comment above it.
fn theorems(file: &str, text: &str) -> Vec<Test> {
    let mut out = Vec::new();
    let mut spaces: Vec<&str> = Vec::new();
    let (mut comment, mut open) = (String::new(), false);
    for (i, line) in text.lines().enumerate() {
        if line.starts_with("/--") {
            comment.clear();
        }
        open |= line.starts_with("/-");
        if open {
            let part = line
                .trim_start_matches("/--")
                .trim_end()
                .trim_end_matches("-/")
                .trim();
            comment = format!("{comment} {part}");
            open = !line.contains("-/");
            continue;
        }
        if let Some(space) = line.strip_prefix("namespace ") {
            spaces.push(space.trim());
        } else if line.starts_with("end ") {
            spaces.pop();
        } else if let Some(rest) = line.strip_prefix("theorem ") {
            let name = rest.split([' ', ':', '(']).next().unwrap_or_default();
            let whole = [spaces.as_slice(), &[name]].concat().join(".");
            let name = whole.trim_start_matches("Weapon.").to_string();
            out.push(Test {
                suite: "proofs".into(),
                about: said(&comment, &name),
                note: None,
                name,
                file: file.into(),
                line: i + 1,
                run: ("lean".into(), whole),
                kind: State::Model,
                state: State::Unknown,
                took: None,
                why: None,
            });
        }
        if !line.starts_with("@[") {
            comment.clear();
        }
    }
    out
}

/// An experiment, by its folder and, where the folder has more than one, its script. A module that
/// experiments share says so in its name and is none, as in scripts/experiments.sh.
fn experiment(file: &str, text: &str) -> Option<Test> {
    if file.ends_with(".shared.mjs") {
        return None;
    }
    let path = file.strip_prefix("docs/experiments/")?;
    let name = path
        .trim_end_matches(".mjs")
        .trim_end_matches("/run")
        .replace('/', "-");
    let comment = scripts::heading(text);
    Some(Test {
        suite: "experiments".into(),
        about: said(&comment.replace(" See README.md.", ""), &name),
        note: None,
        name,
        file: file.into(),
        line: 1,
        run: ("experiments".into(), file.into()),
        kind: State::Measured,
        state: State::Unknown,
        took: None,
        why: None,
    })
}

/// The tests, and the date of their run when this build knows how they ended.
#[derive(Debug, Default)]
pub struct Evidence {
    pub tests: Vec<Test>,
    pub known: Option<String>,
}

impl Evidence {
    /// The tests that a text names and no suite holds.
    pub fn missing(&self, named: impl Iterator<Item = (String, String)>) -> Vec<String> {
        let held: BTreeSet<String> = self.tests.iter().map(Test::id).collect();
        let lost = named.filter(|(_, id)| !held.contains(id));
        lost.map(|(at, id)| format!("{at}: no suite holds the test `{id}`"))
            .collect()
    }

    /// The files of tests that a text names as files: a claim that rests on a test says on which.
    pub fn whole_files(&self, named: impl Iterator<Item = (String, String)>) -> Vec<String> {
        let tests = |file: &str| {
            let kept = file.starts_with("tests/") || file.contains("/tests/");
            kept && self.tests.iter().any(|t| t.file == file)
        };
        let loose = named.filter(|(_, file)| tests(file));
        loose
            .map(|(at, file)| format!("{at}: `src:{file}` names no test of it, `test:` does"))
            .collect()
    }

    /// The one test of a file under a name, with or without its module.
    pub fn at(&self, file: &str, name: &str) -> Result<Option<&Test>, String> {
        let same = |t: &&Test| {
            t.file == file && (t.name == name || t.name.ends_with(&format!("::{name}")))
        };
        let all: Vec<&Test> = self.tests.iter().filter(same).collect();
        match all[..] {
            [] => Ok(None),
            [one] => Ok(Some(one)),
            _ => Err(format!("{file} holds {} tests called {name}", all.len())),
        }
    }

    /// A text with the tests it names as links to their rows.
    pub fn linked(&self, text: &str, url: &dyn Fn(&str) -> String) -> String {
        let named = self.named(text);
        named.iter().fold(text.to_string(), |text, t| {
            text.replace(
                &format!("](test:{})", t.id()),
                &format!("]({})", url(&t.path())),
            )
        })
    }

    /// What a text rests on: each test it names, once, in the order of the text.
    pub fn rests(&self, text: &str, url: &dyn Fn(&str) -> String) -> Value {
        let named = self.named(text);
        // Two that say the same are told apart by their names.
        let twin = |t: &Test| named.iter().filter(|o| o.about == t.about).count() > 1;
        let row = |t: &&Test| {
            json!({ "id": t.id(), "name": t.name, "about": t.about, "state": t.state.key(),
                    "twin": twin(t), "url": url(&t.path()) })
        };
        named.iter().map(row).collect()
    }

    fn named(&self, text: &str) -> Vec<&Test> {
        let mut out: Vec<&Test> = Vec::new();
        for id in tests_of(text) {
            let test = self.tests.iter().find(|t| t.id() == id);
            out.extend(test.filter(|t| !out.contains(t)));
        }
        out
    }
}
