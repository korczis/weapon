//! The tests, theorems and experiments of the repository, read from its sources. Those that are scripts
//! are read in `scripts`.
//!
//! What a test is called, what it proves and where it stands comes from here, so a build without
//! results can show it too. How it ended comes from the logs alone (`results`), which must hold
//! the same tests: a test this reading misses stops a build that has results.

use crate::project::REPO;
use crate::topics::{files_of, operations_of, tests_of};
use crate::{read, scripts, told};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The suites in the order a reader meets them. Each has its words under `[tests.suites]`.
pub const SUITES: [&str; 13] = [
    "weapon-core",
    "weapon",
    "weapon-arsenal",
    "weapon-flow",
    "weapon-cases",
    "weapon-verify",
    "neighbours",
    "proofs",
    "experiments",
    "benchmarks",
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
    /// A benchmark ran whole. Its time is of one hosted machine and no promise.
    Timed,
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
            State::Timed => "timed",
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
    for name in folder(&root.join("crates"))? {
        let mut timed = Vec::new();
        files(root, &format!("crates/{name}/benches"), ".rs", &mut timed)?;
        out.extend(timed.iter().flat_map(|(file, text)| benches(file, text)));
    }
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

/// The names a file takes from the tests of another: `use crate::remote::tests::{hello, server}`, or from
/// what the test programs of a crate share, which lies in `common/mod.rs`.
fn borrowed(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let tests = text.match_indices("::tests::").map(|(at, m)| {
        let from = text[..at].rsplit(':').next().unwrap_or_default();
        (from, &text[at + m.len()..])
    });
    let shared = text.match_indices("\nuse common::");
    let shared = shared.map(|(at, m)| ("mod", &text[at + m.len()..]));
    for (from, after) in tests.chain(shared) {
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

/// The files that a library declares for its tests alone, by `#[cfg(test)]` over `mod name;`.
fn whole_for_tests(files: &[(String, String)]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (file, text) in files {
        let Some(folder) = file.strip_suffix("lib.rs") else {
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        for pair in lines.windows(2).filter(|p| p[0] == "#[cfg(test)]") {
            let name = pair[1].strip_prefix("mod ");
            let name = name.and_then(|n| n.strip_suffix(';'));
            out.extend(name.map(|name| format!("{folder}{name}.rs")));
        }
    }
    out
}

/// The part of a file that only tests see.
fn tested(file: &str, text: &str, whole: &BTreeSet<String>) -> usize {
    if file.contains("/tests/") || whole.contains(file) {
        return 0;
    }
    text.lines()
        .position(|l| l == "#[cfg(test)]")
        .unwrap_or(usize::MAX)
}

fn rust_tests(files: &[(String, String)]) -> Vec<Test> {
    let whole = whole_for_tests(files);
    let read: Vec<(Vec<Function>, String)> = files
        .iter()
        .map(|(file, text)| {
            let from = tested(file, text, &whole);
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
    let comment = scripts::heading(text).replace(" See README.md.", "");
    // How to run it stands on its page, which gives the command.
    let comment = comment.split(" Usage: ").next().unwrap_or_default();
    Some(Test {
        suite: "experiments".into(),
        about: said(comment, &name),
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

/// The Czech twins of the documents, by their paths.
pub fn twins(root: &Path) -> Result<BTreeSet<String>, String> {
    let mut held = Vec::new();
    files(root, "docs", ".cs.md", &mut held)?;
    Ok(held.into_iter().map(|(file, _)| file).collect())
}

/// The benchmarks of a file, each with the comment above the function that times it.
fn benches(file: &str, text: &str) -> Vec<Test> {
    let mut out = Vec::new();
    for f in functions(text) {
        for (i, line) in f.body.lines().enumerate() {
            let Some((_, rest)) = line.split_once("bench_function(\"") else {
                continue;
            };
            let name = rest.split('"').next().unwrap_or_default();
            out.push(Test {
                suite: "benchmarks".into(),
                name: name.into(),
                about: said("", name),
                note: Some(said(&f.doc, "")).filter(|n| !n.is_empty()),
                file: file.into(),
                line: f.line + i,
                run: ("bench".into(), name.into()),
                kind: State::Timed,
                state: State::Unknown,
                took: None,
                why: None,
            });
        }
    }
    out
}

/// An operation as the API reference shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    /// How a text names it, `](op:<name>)`.
    pub name: String,
    pub anchor: String,
    /// Its tool over MCP.
    pub tool: String,
}

/// What a paper has to lead to, so that a reader can check it: the kinds, in the order of the page.
pub const CONNECTIONS: [&str; 6] = [
    "documents",
    "tests",
    "theorems",
    "benchmarks",
    "experiments",
    "operations",
];

/// The tests, and the date of their run when this build knows how they ended.
#[derive(Debug, Default)]
pub struct Evidence {
    pub tests: Vec<Test>,
    pub known: Option<String>,
    pub operations: Vec<Operation>,
    /// The documents that have a Czech twin.
    pub twins: BTreeSet<String>,
}

impl Evidence {
    /// The operations that a text names and the program does not have.
    pub fn strange(&self, named: impl Iterator<Item = (String, String)>) -> Vec<String> {
        let lost = named.filter(|(_, name)| !self.operations.iter().any(|o| o.name == *name));
        lost.map(|(at, name)| format!("{at}: weapon has no operation `{name}`"))
            .collect()
    }

    /// The address of a file of the repository; that of its Czech twin for a Czech reader.
    pub(crate) fn file(&self, path: &str, lang: usize, commit: &str) -> String {
        let (bare, at) = path.split_once('#').map_or((path, ""), |(p, at)| (p, at));
        let twin = bare.replace(".md", ".cs.md");
        match lang == 1 && at.is_empty() && self.twins.contains(&twin) {
            true => format!("{REPO}/blob/{commit}/{twin}"),
            false => format!("{REPO}/blob/{commit}/{path}"),
        }
    }

    /// A text with the files it names as links to them.
    pub fn sources(&self, text: &str, lang: usize, commit: &str) -> String {
        let named = files_of(text);
        named.iter().fold(text.to_string(), |text, path| {
            text.replace(
                &format!("](src:{path})"),
                &format!("]({})", self.file(path, lang, commit)),
            )
        })
    }

    /// Everything a paper leads to by which its reader can check it, by kind.
    pub fn connections(
        &self,
        text: &str,
        lang: usize,
        commit: &str,
        url: &dyn Fn(&str) -> String,
    ) -> Value {
        let mut out: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        for kind in CONNECTIONS {
            out.insert(kind, Vec::new());
        }
        let mut add = |kind: &'static str, row: Value| {
            let rows = out.entry(kind).or_default();
            if !rows.contains(&row) {
                rows.push(row);
            }
        };
        for path in files_of(text) {
            if path.starts_with("docs/") && path.split('#').next().unwrap_or("").ends_with(".md") {
                add(
                    "documents",
                    json!({ "name": path, "url": self.file(&path, lang, commit) }),
                );
            }
        }
        for t in self.named(text) {
            let kind = match t.suite.as_str() {
                "proofs" => "theorems",
                "benchmarks" => "benchmarks",
                "experiments" => "experiments",
                _ => "tests",
            };
            let mut row = json!({ "name": t.name, "about": t.about, "state": t.state.key(),
                                  "url": url(&t.path()) });
            if let Some(took) = &t.took {
                row["took"] = json!(took);
            }
            add(kind, row);
        }
        for name in operations_of(text) {
            for o in self.operations.iter().filter(|o| o.name == name) {
                add(
                    "operations",
                    json!({ "name": o.name, "tool": o.tool, "url": url(&format!("api/#{}", o.anchor)) }),
                );
            }
        }
        // The examples in one comment share its sentence, and each link needs a text of its own.
        for rows in out.values_mut() {
            let mut told: BTreeMap<String, usize> = BTreeMap::new();
            for row in rows {
                let about = row["about"].as_str().unwrap_or_default().to_string();
                let times = told.entry(about.clone()).or_default();
                *times += 1;
                if *times > 1 && !about.is_empty() {
                    row["about"] = json!(format!("{about} ({times})"));
                }
            }
        }
        json!(out)
    }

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
        let text = named.iter().fold(text.to_string(), |text, t| {
            text.replace(
                &format!("](test:{})", t.id()),
                &format!("]({})", url(&t.path())),
            )
        });
        self.operations.iter().fold(text, |text, o| {
            let at = url(&format!("api/#{}", o.anchor));
            text.replace(&format!("](op:{})", o.name), &format!("]({at})"))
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

#[cfg(test)]
mod tests {
    use super::code_only;

    /// The text of a raw string can begin one itself; that is text, and it opens nothing.
    #[test]
    fn what_stands_in_a_raw_string_is_left_out_line_by_line() {
        let text = "let a = r#\"\nlet b = r#\"\nfn gone() {}\n\"#;\nfn kept() {}\n";
        assert_eq!(code_only(text), "let a = r#\"\n\n\n\"#;\nfn kept() {}\n");
    }
}
