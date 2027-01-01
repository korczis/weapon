//! The tests that are scripts, read from their sources: the parts of the browser suite, the tests of
//! `tests/*.test.mjs`, the scripts that `scripts/neighbours.sh` runs, and the test of the demo.
//!
//! Nobody types a list for the site. What this reading misses is in a log and in no source, and that
//! stops the build or the publication (`results`).

use crate::suites::{said, State, Test};

/// The parts of the browser suite, those of the console among them.
const SITE: &str = "tests/site-suite.mjs";
/// The lists that the suite takes from other scripts: how it names one, where it is, how it begins there,
/// and what the suite puts before the name of each part.
const LISTS: [[&str; 4]; 2] = [
    [
        "...consoles",
        "tests/console-suite.mjs",
        "export const consoles = [",
        "console-",
    ],
    [
        "...readers",
        "tests/reader-suite.mjs",
        "export const readers = [",
        "",
    ],
];
const NEIGHBOURS: &str = "scripts/neighbours.sh";
pub(crate) const DEMO: &str = "demo/tests/e2e.test.sh";

type Files = [(String, String)];

/// Every script that is a test, among the files of the repository that may hold one.
pub fn found(files: &Files) -> Result<Vec<Test>, String> {
    let mut out = parts(files)?;
    for (file, text) in files.iter().filter(|(file, _)| file.ends_with(".test.mjs")) {
        out.extend(node(file, text));
    }
    let run = text_of(files, NEIGHBOURS).unwrap_or_default().lines();
    for file in run.filter_map(|l| l.strip_prefix("passed ")?.split(' ').next()) {
        let about = heading(text_of(files, file).ok_or(format!("{NEIGHBOURS}: no {file}"))?);
        let name = file.trim_start_matches("tests/").trim_end_matches(".mjs");
        let run = ("node", file);
        out.push(test(
            "neighbours",
            name,
            &about,
            file,
            1,
            run,
            State::Neighbour,
        ));
    }
    if let Some(text) = text_of(files, DEMO) {
        let run = ("demo", DEMO);
        out.push(test(
            "scripts",
            "demo",
            &heading(text),
            DEMO,
            1,
            run,
            State::Code,
        ));
    }
    Ok(out)
}

fn test(
    suite: &str,
    name: &str,
    about: &str,
    file: &str,
    line: usize,
    (program, run): (&str, &str),
    kind: State,
) -> Test {
    Test {
        suite: suite.into(),
        name: name.replace('.', "-"),
        about: said(about, name),
        note: None,
        file: file.into(),
        line,
        run: (program.into(), run.into()),
        kind,
        state: State::Unknown,
        took: None,
        why: None,
    }
}

fn text_of<'a>(files: &'a Files, name: &str) -> Option<&'a str> {
    let file = files.iter().find(|(file, _)| file == name);
    file.map(|(_, text)| text.as_str())
}

/// The names of a list in a script, which ends at its first bracket.
fn list<'a>(text: &'a str, file: &str, start: &str) -> Result<Vec<&'a str>, String> {
    let list = text.split_once(start).and_then(|(_, l)| l.split_once(']'));
    let (names, _) = list.ok_or(format!("{file}: no list `{start}`"))?;
    Ok(names.split(',').map(str::trim).collect())
}

/// The parts of the browser suite, by the two lists it runs them from.
fn parts(files: &Files) -> Result<Vec<Test>, String> {
    let Some(site) = text_of(files, SITE) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for start in ["const ONCE = [", "const EACH = ["] {
        for name in list(site, SITE, start)? {
            let Some([_, file, start, before]) = LISTS.iter().find(|of| of[0] == name) else {
                out.push(part(files, SITE, "", name)?);
                continue;
            };
            for name in list(text_of(files, file).unwrap_or_default(), file, start)? {
                out.push(part(files, file, before, name)?);
            }
        }
    }
    Ok(out)
}

/// One part: a function of the file that lists it, or of a script that file takes it from.
fn part(files: &Files, home: &str, before: &str, name: &str) -> Result<Test, String> {
    let begins = format!("function {name}(");
    let holds = |text: &str| {
        text.lines().position(|l| {
            l.trim_start_matches("export ")
                .trim_start_matches("async ")
                .starts_with(&begins)
        })
    };
    let own = files.iter().filter(|(file, _)| file == home);
    let mut all = own.chain(files.iter().filter(|(file, _)| file.ends_with(".mjs")));
    let held = all.find_map(|(file, text)| Some((file, text, holds(text)?)));
    let (file, text, at) = held.ok_or(format!("{home}: no script holds its part {name}"))?;
    let above = above(&text.lines().take(at).collect::<Vec<_>>());
    let about = if above.is_empty() {
        heading(text)
    } else {
        above
    };
    if about.is_empty() {
        return Err(format!(
            "{file}:{}: no comment says what {name} shows",
            at + 1
        ));
    }
    let name = format!("{before}{name}");
    let mut out = test(
        "browser",
        &name,
        &about,
        file,
        at + 1,
        ("browser", &name),
        State::Published,
    );
    out.note = text
        .contains("from './scanner.mjs'")
        .then(|| "The scanner is a stand-in, tests/scanner.mjs.".into());
    Ok(out)
}

/// The comment that ends right above a function.
fn above(lines: &[&str]) -> String {
    let begins = lines.iter().rposition(|l| l.starts_with("/**"));
    let closed = lines.last().is_some_and(|l| l.ends_with("*/"));
    let Some(from) = begins.filter(|_| closed) else {
        return String::new();
    };
    let marks = |l: &&str| {
        l.trim()
            .trim_start_matches("/**")
            .trim_end_matches("*/")
            .trim()
            .to_string()
    };
    lines[from..]
        .iter()
        .map(marks)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The comment a script begins with, up to an empty line of it or how to call it.
pub(crate) fn heading(text: &str) -> String {
    let lines = text.lines().skip_while(|l| l.starts_with("#!"));
    let comment = lines
        .map_while(|l| l.strip_prefix("// ").or_else(|| l.strip_prefix("# ")))
        .take_while(|l| !l.starts_with("Usage"));
    comment.collect::<Vec<_>>().join(" ")
}

/// The tests of a file for `node --test`, which its log calls by their whole titles.
fn node(file: &str, text: &str) -> Vec<Test> {
    let stem = file
        .trim_start_matches("tests/")
        .trim_end_matches(".test.mjs");
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let title = line
            .strip_prefix("test('")
            .and_then(|l| l.split_once("', "));
        let Some((title, _)) = title else {
            continue;
        };
        let words = title
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty());
        let words = words.collect::<Vec<_>>().join("-").to_lowercase();
        let name = format!("{stem}::{words}");
        out.push(test(
            "scripts",
            &name,
            title,
            file,
            i + 1,
            ("node", title),
            State::Published,
        ));
    }
    out
}
