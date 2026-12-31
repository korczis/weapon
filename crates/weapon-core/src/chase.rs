//! Follows the files of the workspace that a text runs, and runs none of them.
//!
//! A recipe that runs `scripts/deploy.sh` does what that file says, so it has its signs, and its
//! definition holds the hash of the file. One more step would else be a way around a refusal. A file
//! that is not there or lies elsewhere is a sign as well. One in a language that weapon does not read is
//! named as unread code, whether it is run from here or called by itself.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use crate::definition::{bytes_of, hash, Definition, MOST_BYTES};
use crate::shell::mark;
use crate::signs::{
    feeds, follow, judge, of_other, starts_own, strangers, Before, Found, Known, BUILT,
};
use crate::trace::{known, place, speaks, Code, Ground, Place, Run, Traced, SHELLS};

/// The most files that one capability is followed into, and the most that are followed for all the
/// recipes of one justfile, with the bytes and the steps of all of them.
const FILES: usize = 64;
const ALL: usize = 1024;
const BYTES: usize = 32 << 20;
const STEPS: usize = 100_000;

const FULL: &str = "more files that it runs than weapon follows";
const GONE: &str = "a file that it runs and that is not there";
const AWAY: &str = "a file outside the workspace that it runs";
const OPEN: &str = "a file that it runs, whose place the text does not tell,";
const BINARY: &str = "a file that it runs and that is no text";
const HEAD: &str = "a first line that weapon does not know";
const MADE: &str = "what a build leaves and it runs";

/// One file as it runs from one place: its text, or what is told of one that is not followed.
struct Part {
    traced: Traced,
    found: Vec<Found>,
    /// Whether it is code that is not read.
    code: bool,
}

/// What a file holds and its hash, or why it was not read.
type Loaded = Result<(Rc<Vec<u8>>, String), &'static str>;

/// The files that were read so far.
pub struct Chase<'a> {
    root: Option<&'a Path>,
    files: HashMap<String, Loaded>,
    parts: HashMap<Start, Rc<Part>>,
    bytes: usize,
    steps: usize,
}

/// How a file is run: by a shell, and which, by another language, or by its own first line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum How {
    Shell(bool),
    Other,
    Itself,
    /// By a first line that says more than weapon knows.
    Odd,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Start {
    path: String,
    folder: String,
    zero: String,
    how: How,
    open: bool,
    /// The words that it is given, up to the first one that may be more, and whether there is one.
    args: Option<(Vec<String>, bool)>,
}

/// What a command gives to the script that it runs. None: it cannot be told.
fn args(run: &Run, file: &str, how: How) -> Option<(Vec<String>, bool)> {
    let words = &run.words[..];
    let rest = match how {
        How::Itself => words,
        _ => {
            let at = words.iter().position(|w| w == file)?;
            let options = words[..at]
                .iter()
                .all(|w| w.starts_with('-') && !w.contains('o'));
            options.then(|| &words[at + 1..])?
        }
    };
    let many = |w: &String| w.contains([mark::MANY, mark::WORDS, mark::GLOB]);
    let end = rest.iter().position(many);
    Some((rest[..end.unwrap_or(rest.len())].to_vec(), end.is_some()))
}

/// The files that a path with a pattern may mean, by name. A `?` is taken for a `*`, so there may be
/// more of them than the shell finds and never fewer. None: weapon does not follow the pattern.
fn matching(root: &Path, folder: &str, file: &str) -> Option<Vec<String>> {
    let odd = |part: &str| part.contains([']', '[']) || part.contains("\u{E004}\u{E004}");
    let parts: Vec<&str> = file
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if file.starts_with('/') || parts.iter().any(|p| odd(p)) {
        return None;
    }
    let mut found = vec![String::new()];
    for part in parts {
        let mut next = Vec::new();
        for before in &found {
            if !part.contains(mark::GLOB) {
                next.push(format!("{before}{part}/"));
                continue;
            }
            let Place::Work(names) = place(Some(root), folder, &format!("{before}."), true) else {
                return None;
            };
            let entries = std::fs::read_dir(root.join(names.join("/")))
                .into_iter()
                .flatten();
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if like(&name, part) {
                    next.push(format!("{before}{name}/"));
                }
            }
            if next.len() > FILES {
                return None;
            }
        }
        found = next;
    }
    let mut found: Vec<_> = found
        .iter()
        .map(|f| f.trim_end_matches('/').to_string())
        .collect();
    found.sort();
    Some(found)
}

/// Whether a name fits a pattern.
pub fn like(name: &str, pattern: &str) -> bool {
    let mut parts = pattern.split(mark::GLOB);
    let Some(mut rest) = name.strip_prefix(parts.next().unwrap_or_default()) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let last = parts.pop().unwrap_or_default();
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

/// All that some commands lead to.
#[derive(Default)]
pub struct Reached {
    /// Each file with the hash of its bytes.
    pub files: BTreeMap<String, String>,
    /// What was not read, so that no hash holds it.
    pub unread: BTreeSet<String>,
    /// The code of the workspace that it starts and that weapon does not read: a file, or a call that
    /// finds it there.
    pub code: BTreeSet<String>,
    parts: Vec<(String, Rc<Part>)>,
    /// What is told of a file that was not opened, with the file that names it.
    found: Vec<Found>,
}

/// How a program reads the file that it is given.
fn how(name: &str) -> How {
    match name {
        name if SHELLS.contains(&name) => How::Shell(name == "zsh" || name == "ksh"),
        "source" | "." => How::Shell(false),
        _ => How::Other,
    }
}

/// Where a system keeps its programs.
const SYSTEM: [&str; 10] = [
    "/bin/",
    "/sbin/",
    "/usr/",
    "/opt/homebrew/",
    "/opt/local/",
    "/nix/store/",
    "/snap/bin/",
    "/System/",
    "/Library/",
    "/Applications/",
];

/// Whether a program at this path is one of the system.
fn system(path: &str) -> bool {
    SYSTEM.iter().any(|s| path.starts_with(s)) && known(path) && !path.contains("..")
}

/// What the first line of a file says of the program that reads it.
fn first(bytes: &[u8]) -> How {
    // A program that was built. The system runs it by these bytes, and no shell takes it for a text.
    let built = [&b"\x7fELF"[..], b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe"];
    if built.iter().any(|b| bytes.starts_with(b)) && bytes.iter().take(16).any(|b| *b == 0) {
        return How::Other;
    }
    let line = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
    let line = String::from_utf8_lossy(line);
    let Some(line) = line.strip_prefix("#!") else {
        // Without one the shell reads it.
        return How::Shell(false);
    };
    let mut words: Vec<String> = line.split_whitespace().map(String::from).collect();
    let env = words
        .first()
        .is_some_and(|w| crate::shell::base(w) == "env");
    words.drain(..usize::from(env));
    let split = env && words.first().is_some_and(|w| w == "-S");
    words.drain(..usize::from(split));
    let name = words.first().map(|w| crate::shell::base(w));
    // The letters behind a shell, as `-eu`, are read with the text.
    let plain = words
        .iter()
        .skip(1)
        .all(|w| w.starts_with('-') && !w.contains(['c', 's', 'o']));
    match name.as_deref() {
        Some("sh" | "bash" | "dash" | "ash") if plain => How::Shell(false),
        Some("zsh" | "ksh") if plain => How::Shell(true),
        _ if speaks(&words) => How::Other,
        _ => How::Odd,
    }
}

impl<'a> Chase<'a> {
    pub fn new(root: Option<&'a Path>) -> Self {
        Self {
            root,
            files: HashMap::new(),
            parts: HashMap::new(),
            bytes: 0,
            steps: 0,
        }
    }

    /// Read a file of the workspace once.
    fn file(&mut self, root: &Path, path: &str) -> Result<(Rc<Vec<u8>>, String), &'static str> {
        if let Some(read) = self.files.get(path) {
            return read.clone();
        }
        if self.files.len() == ALL || self.bytes > BYTES {
            return Err(FULL);
        }
        let read = bytes_of(&root.join(path), MOST_BYTES).map_err(|_| GONE);
        let read = read.map(|bytes| {
            self.bytes += bytes.len();
            let sum = hash(&bytes);
            (Rc::new(bytes), sum)
        });
        self.files.insert(path.into(), read.clone());
        read
    }

    fn part(&mut self, start: &Start, bytes: &[u8]) -> Rc<Part> {
        if let Some(part) = self.parts.get(start) {
            return part.clone();
        }
        let mut part = Part {
            traced: Traced::default(),
            found: Vec::new(),
            code: false,
        };
        let how = match start.how {
            How::Itself => first(bytes),
            how => how,
        };
        let text = std::str::from_utf8(bytes).ok();
        match (how, text.filter(|t| !t.contains('\0'))) {
            _ if self.steps > STEPS => part.found.push(Found::unread(1, FULL)),
            (How::Odd, _) => part.found.push(Found::unread(1, HEAD)),
            (How::Other, None) => part.code = true,
            (_, None) => part.found.push(Found::unread(1, BINARY)),
            (How::Shell(other), Some(text)) => {
                let ground = Ground {
                    root: self.root,
                    folder: &start.folder,
                    zero: Some(&start.zero),
                    args: start.args.as_ref().map(|(known, more)| (&known[..], *more)),
                    open: start.open,
                    other,
                    ..Ground::default()
                };
                part.traced = follow(text, 1, &ground);
                self.steps += part.traced.work;
            }
            (_, Some(text)) => (part.code, part.found) = (true, of_other(text, 1)),
        }
        let part = Rc::new(part);
        self.parts.insert(start.clone(), part.clone());
        part
    }

    /// Follow commands into the files that they run.
    pub fn reach<'r>(&mut self, runs: impl IntoIterator<Item = &'r Run>) -> Reached {
        let mut out = Reached::default();
        let mut seen: HashSet<Start> = HashSet::new();
        let mut waiting: Vec<(Option<String>, Run)> =
            runs.into_iter().map(|run| (None, run.clone())).collect();
        while let Some((through, run)) = waiting.pop() {
            if let Some(what) = starts_own(&run) {
                out.unread
                    .insert(format!("what `{what}` starts in the workspace"));
                out.code.insert(what);
            }
            if let Some(Code::Text(_)) = &run.code {
                out.code
                    .insert(format!("code for `{}` in a text", run.name));
            }
            // The path of the program and the file that it is given are two files, and both run.
            if let Some(itself) = run.itself.clone().filter(|_| run.file.is_some()) {
                let mut alone = run.clone();
                (alone.file, alone.code) = (None, None);
                alone.itself = Some(itself);
                waiting.push((through.clone(), alone));
            }
            let named = run.file.as_ref().map(|file| (file, how(&run.name)));
            let named = named.or(run.itself.as_ref().map(|file| (file, How::Itself)));
            let Some((file, how)) = named else { continue };
            if let Some(root) = self.root.filter(|_| file.contains(mark::GLOB)) {
                // Each file that the pattern may mean is run in its turn.
                let folders = run.folder.iter().map(|folder| matching(root, folder, file));
                if let Some(all) = folders.collect::<Option<Vec<_>>>() {
                    let all: BTreeSet<String> = all.into_iter().flatten().collect();
                    // Without a file that fits, the program gets the pattern as its name.
                    if all.is_empty() {
                        let mut found = Found::unread(run.line, GONE);
                        found.through.clone_from(&through);
                        out.found.push(found);
                        out.unread.insert(GONE.into());
                    }
                    for one in all.into_iter().rev() {
                        let mut run = run.clone();
                        run.words
                            .iter_mut()
                            .filter(|w| *w == file)
                            .for_each(|w| w.clone_from(&one));
                        (run.file, run.code) = (Some(one), None);
                        waiting.push((through.clone(), run));
                    }
                    continue;
                }
            }
            for folder in run.folder.iter() {
                let mut miss = |what: &str| {
                    let mut found = Found::unread(run.line, what);
                    found.through.clone_from(&through);
                    out.found.push(found);
                    out.unread.insert(what.trim_end_matches(',').into());
                };
                let path = match place(self.root, folder, file, true) {
                    Place::Work(names) => names.join("/"),
                    // A program that the system has is one like any other.
                    Place::Outside if how == How::Itself && system(file) => continue,
                    // The input of a shell is a sign already.
                    Place::Stream | Place::Nothing => continue,
                    Place::Outside | Place::Temp(_) | Place::Fresh(_) => {
                        miss(AWAY);
                        continue;
                    }
                    Place::Unsure => {
                        miss(OPEN);
                        continue;
                    }
                };
                // Whether a build was run before must not decide what is told.
                let made = |path: &str| path.split('/').any(|n| BUILT.contains(&n));
                let script = |root: &Path| {
                    let head = bytes_of(&root.join(&path), MOST_BYTES).ok();
                    head.is_some_and(|bytes| first(&bytes) != How::Other)
                };
                if how == How::Itself && made(&path) && !self.root.is_some_and(script) {
                    out.unread.insert(MADE.into());
                    out.code.insert(path);
                    continue;
                }
                let read = match self.root {
                    Some(root) if out.files.len() < FILES => self.file(root, &path),
                    Some(_) => Err(FULL),
                    None => Err(OPEN),
                };
                let (bytes, sum) = match read {
                    Ok(read) => read,
                    Err(what) => {
                        miss(what);
                        continue;
                    }
                };
                out.files.insert(path.clone(), sum);
                if run.taken {
                    continue;
                }
                let start = Start {
                    path: path.clone(),
                    folder: folder.clone(),
                    zero: file.clone(),
                    how,
                    open: run.open,
                    args: args(&run, file, how),
                };
                if !seen.insert(start.clone()) {
                    continue;
                }
                if seen.len() > 4 * FILES {
                    miss(FULL);
                    return out;
                }
                let part = self.part(&start, &bytes);
                let next = part.traced.runs.iter().filter(|r| {
                    let named = r.file.is_some() || r.itself.is_some();
                    named || r.code.is_some() || starts_own(r).is_some()
                });
                waiting.extend(next.map(|r| (Some(path.clone()), r.clone())));
                if part.code {
                    out.code.insert(path.clone());
                }
                out.parts.push((path, part));
            }
        }
        out
    }
}

impl Reached {
    /// Every command in the files.
    pub fn runs(&self) -> impl Iterator<Item = &Run> {
        self.parts.iter().flat_map(|(_, part)| &part.traced.runs)
    }

    /// The signs of a text and of all it leads to. `known` was made of the commands of both.
    pub fn signs(&self, traced: &Traced, known: &Known) -> Vec<Found> {
        // One of the files may load something before the text goes on.
        let before = Before {
            loads: self.runs().any(|run| known.loads(run)),
            feeds: self.runs().flat_map(feeds).collect(),
        };
        let mut all = judge(traced, known, &before);
        all.extend(self.found.iter().cloned());
        for (path, part) in &self.parts {
            let own = judge(&part.traced, known, &before);
            for mut found in own.into_iter().chain(part.found.iter().cloned()) {
                found.through = Some(path.clone());
                all.push(found);
            }
        }
        let mut seen = HashSet::new();
        all.retain(|f| seen.insert(f.clone()));
        // Its own lines first, then each file.
        all.sort_by(|a, b| (&a.through, a.line).cmp(&(&b.through, b.line)));
        all
    }

    /// The programs of a text and of all it leads to that stand in no list.
    pub fn strangers(&self, traced: &Traced) -> BTreeSet<String> {
        let runs = traced.runs.iter().chain(self.runs());
        // A file of the workspace was followed under its place.
        let near = |run: &&Run| {
            let named = run
                .itself
                .iter()
                .any(|f| f.contains('/') && !f.starts_with(['/', mark::HOME]));
            !named
        };
        strangers(runs.filter(near))
    }

    /// A definition with the files that it starts, and with what was not read of them.
    pub fn defines(&self, mut made: Definition) -> Definition {
        if !self.files.is_empty() {
            let lines: String = self
                .files
                .iter()
                .map(|(p, h)| format!("{p} {h}\n"))
                .collect();
            made = made.with("started", &hash(lines));
        }
        made.unread.extend(self.unread.iter().cloned());
        made.unread.sort();
        made.unread.dedup();
        made
    }

    /// Take over what another one reached.
    pub fn join(&mut self, other: &Self) {
        self.files.extend(other.files.clone());
        self.unread.extend(other.unread.clone());
        self.code.extend(other.code.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signs::{Found, UNREAD};
    use std::fs;
    use std::path::PathBuf;

    fn tree(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("weapon-chase-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for (file, text) in files {
            let file = root.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        root.canonicalize().unwrap()
    }

    fn told(root: &Path, text: &str) -> (Vec<String>, Reached) {
        let ground = Ground {
            root: Some(root),
            ..Ground::default()
        };
        let traced = follow(text, 1, &ground);
        let reached = Chase::new(Some(root)).reach(&traced.runs);
        let known = Known::of(traced.runs.iter().chain(reached.runs()), &ground);
        let found = reached.signs(&traced, &known);
        (found.iter().map(Found::told).collect(), reached)
    }

    #[test]
    fn a_file_that_is_run_gives_its_signs() {
        let root = tree(
            "signs",
            &[
                ("scripts/deploy.sh", b"echo a\ngit push\n"),
                ("scripts/a.sh", b"cd \"$(dirname \"$0\")\" && ./b.sh\n"),
                (
                    "scripts/b.sh",
                    b"#!/usr/bin/env bash\n./a.sh; ./deploy.sh\n",
                ),
                ("fine.sh", b"echo a; foo\n"),
                ("clean.sh", b"rm -rf \"${1:-target/x}\" \"$@\"\n"),
                ("x.mjs", b"a()\n"),
                ("push.mjs", b"exec('git push')\n"),
                ("head", b"#!/usr/bin/env -S node -r ./x\na()\n"),
                ("target/x.sh", b"ls\ngit push\n"),
                ("built", b"\x7fELF\x02\x01\x01\0"),
                ("odd.mjs", b"\0"),
                ("run", b"#!/usr/bin/env node\na()\n"),
                ("odd", b"#!/bin/zsh\na=(b)\n"),
                ("bin", b"\0\x01"),
                ("temp.sh", b"rm -rf \"$TMPDIR/x\"\n"),
                ("strict.sh", b"set -u; rm -rf \"$TMPDIR/x\"\n"),
            ],
        );
        let push = "line 2: `git push` changes something on another machine";
        for (text, wanted) in [
            ("bash scripts/deploy.sh", format!("through scripts/deploy.sh, {push}")),
            ("./scripts/deploy.sh", format!("through scripts/deploy.sh, {push}")),
            ("sh < scripts/deploy.sh", format!("through scripts/deploy.sh, {push}")),
            ("cd scripts; sh ./deploy.sh x", format!("through scripts/deploy.sh, {push}")),
            // Two that run each other end.
            ("nice bash scripts/a.sh", format!("through scripts/deploy.sh, {push}")),
            ("node push.mjs", "through push.mjs, line 1: `git push` changes something on another machine".into()),
            ("./head", format!("through head, line 1: {HEAD} {UNREAD}")),
            ("./target/x.sh", format!("through target/x.sh, {push}")),
            ("./target/none; ./none", format!("line 1: {GONE} {UNREAD}")),
            ("node none.mjs", format!("line 1: {GONE} {UNREAD}")),
            ("./bin", format!("through bin, line 1: {BINARY} {UNREAD}")),
            ("./odd", "through odd, line 1: a construct that `zsh` and `ksh` take in their own way is not read".into()),
            ("ls\nbash ./none.sh", format!("line 2: {GONE} {UNREAD}")),
            ("bash /etc/x.sh", format!("line 1: {AWAY} {UNREAD}")),
            ("export TMPDIR=src; bash strict.sh", "through strict.sh, line 1: `rm` deletes something that is not seen to lie in a build or a temporary folder".into()),
        ] {
            let (found, _) = told(&root, text);
            assert!(found.contains(&wanted), "{text}: {found:?}");
        }
        for text in [
            "bash fine.sh",
            "./fine.sh x",
            "bash strict.sh",
            "/usr/bin/foo",
            "node --check x.mjs",
        ] {
            assert_eq!(told(&root, text).0, [""; 0], "{text}");
        }
        // Code of another language has no sign, and is named wherever it is started from.
        for (text, code, unread) in [
            ("node x.mjs", "x.mjs", 0),
            ("./run", "run", 0),
            ("./built", "built", 0),
            ("node odd.mjs", "odd.mjs", 0),
            ("node --test x.mjs", "x.mjs", 1),
            ("node < x.mjs", "x.mjs", 0),
            ("./target/debug/none", "target/debug/none", 1),
        ] {
            let (found, reached) = told(&root, text);
            assert_eq!(found, [""; 0], "{text}");
            assert!(reached.code.contains(code), "{text}: {:?}", reached.code);
            assert_eq!(reached.unread.len(), unread, "{text}");
        }
        assert!(told(&root, "node --test push.mjs").0[0].contains("git push"));
        // A pattern means each file that fits it. One that fits none names a file that is not there.
        for (text, sign) in [
            ("for f in x*.m*s none*; do node $f; done", "is not read"),
            ("for f in scr*/*ploy.sh; do bash \"$f\"; done", push),
            ("bash ./pu?h.mjs", "is not read"),
            ("node pu*.mjs", "git push"),
            ("node [p]ush.mjs", "is not read"),
            ("node **/a.mjs", "is not read"),
            ("node ../x*.mjs", "is not read"),
            ("node --test pu*.mjs", "git push"),
            ("node --test 'x*' \"$X\"", "is not read"),
        ] {
            let (found, _) = told(&root, text);
            assert!(found.iter().any(|f| f.contains(sign)), "{text}: {found:?}");
        }
        let (found, reached) = told(&root, "for f in x*.m*s; do node $f; done");
        assert_eq!(found, [""; 0]);
        assert!(reached.files.contains_key("x.mjs") && reached.files.len() == 1);
        // A script is followed with the words that it is given.
        for (text, clean) in [
            ("bash clean.sh", true),
            ("bash clean.sh target/a", true),
            ("./clean.sh src", false),
            ("bash -eu clean.sh src", false),
            ("bash clean.sh \"$X\"", false),
            ("bash clean.sh $X", false),
            ("bash clean.sh *", false),
            ("bash -o pipefail clean.sh", false),
            ("ls | xargs bash clean.sh", false),
        ] {
            assert_eq!(told(&root, text).0.is_empty(), clean, "{text}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_definition_holds_the_files_that_are_started() {
        let files: [(&str, &[u8]); 2] = [("a.sh", b"bash b.sh"), ("b.sh", b"ls")];
        let root = tree("hash", &files);
        let made = || told(&root, "bash a.sh").1.defines(Definition::file(b"x"));
        let before = made();
        assert!(before.parts.contains_key("started") && before.unread.is_empty());
        assert_eq!(before, made());
        fs::write(root.join("b.sh"), "ls -l").unwrap();
        assert_ne!(before.sha256, made().sha256);
        fs::remove_file(root.join("b.sh")).unwrap();
        assert_eq!(made().unread, [GONE]);
        assert_eq!(
            told(&root, "ls").1.defines(Definition::file(b"x")),
            Definition::file(b"x")
        );
        let own = told(&root, "make x").1.defines(Definition::file(b"x"));
        assert_eq!(own.unread, ["what `make` starts in the workspace"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_files_that_are_followed_have_a_bound() {
        let root = tree("many", &[]);
        for n in 0..FILES + 2 {
            fs::write(root.join(format!("{n}.sh")), format!("bash {}.sh", n + 1)).unwrap();
        }
        let (found, reached) = told(&root, "bash 0.sh");
        assert_eq!(reached.files.len(), FILES);
        assert!(found.iter().any(|f| f.contains(FULL)), "{found:?}");
        fs::write(root.join("0.sh"), "cd a; bash ../0.sh").unwrap();
        let folders: String = (0..5 * FILES)
            .map(|n| format!("(cd x{n}; bash ../1.sh)\n"))
            .collect();
        fs::write(root.join("1.sh"), "ls").unwrap();
        let (found, _) = told(&root, &folders);
        assert!(found.iter().any(|f| f.contains(FULL)), "{found:?}");
        // A row of folders that has no end is one that is not told.
        let (found, _) = told(&root, &folders.replace(['(', ')'], ""));
        assert!(found.iter().any(|f| f.contains(OPEN)), "{found:?}");
        let mut chase = Chase::new(Some(&root));
        chase.steps = STEPS + 1;
        let traced = follow(
            "bash 1.sh",
            1,
            &Ground {
                root: Some(&root),
                ..Ground::default()
            },
        );
        assert!(chase.reach(&traced.runs).parts[0].1.found[0].what == FULL);
        chase.bytes = BYTES + 1;
        let traced = follow(
            "bash 2.sh",
            1,
            &Ground {
                root: Some(&root),
                ..Ground::default()
            },
        );
        assert!(chase.reach(&traced.runs).unread.contains(FULL));
        fs::remove_dir_all(root).unwrap();
    }
}
