//! How the tests ended, read from the logs of the jobs that ran them.
//!
//! `scripts/evidence.sh` writes each log. Everything here fails closed: a log that is missing, cut
//! short or of another commit, a count that does not agree with the lines above it, a test that
//! the sources do not hold and one that no log mentions all stop the build.

use crate::scripts::DEMO;
use crate::suites::{State, Test};
use crate::{read, LANGS};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The logs the site is built from. The demo runs in the job `rust`, each of the others in its own.
pub const JOBS: [&str; 6] = ["rust", "bench", "neighbours", "lean", "experiments", "demo"];
/// The logs of what runs on the built site: while it is built, on its gates and in the browser.
pub const OWN: [&str; 3] = ["build", "gates", "browser"];

/// One test in a log.
#[derive(Debug, Clone, PartialEq)]
struct Ran {
    run: (String, String),
    /// `None` when it passed, else why it was left out.
    left_out: Option<String>,
    took: Option<String>,
}

/// Fill in how each test ended. Without a folder of logs nothing is known, which only a workstation
/// may say: `demanded` refuses it.
pub fn join(
    tests: &mut [Test],
    dir: &Path,
    commit: &str,
    demanded: bool,
) -> Result<Option<String>, String> {
    if !dir.is_dir() && !demanded {
        return Ok(None);
    }
    let last = ends(tests, &JOBS, dir, commit)
        .map_err(|faults| format!("no site without its results:\n  {}", faults.join("\n  ")))?;
    // These run on this very build, which stays unpublished unless they passed (`confirm`).
    for test in tests.iter_mut().filter(|t| t.kind == State::Published) {
        test.state = State::Published;
    }
    Ok(last)
}

/// Is what the built site shows of its own tests true? `shown` is its data/tests.json. Each test it
/// calls passed has to be in the logs of this build, and nothing else may be.
pub fn confirm(tests: &[Test], shown: &Value, dir: &Path) -> Result<usize, String> {
    let key = State::Published.key();
    let suites = shown["suites"].as_array().into_iter().flatten();
    let rows = suites.flat_map(|s| s["tests"].as_array().into_iter().flatten());
    let rows = rows.filter(|t| t["state"] == key);
    let id = |t: &Value| {
        [&t["suite"], &t["name"]]
            .map(|v| v.as_str().unwrap_or(""))
            .join("/")
    };
    let told: BTreeSet<String> = rows.map(id).collect();
    let mut own: Vec<Test> = tests.to_vec();
    own.retain(|t| t.kind == State::Published);
    let commit = shown["commit"].as_str().unwrap_or_default();
    let mut faults = ends(&mut own, &OWN, dir, commit).err().unwrap_or_default();
    let held: BTreeSet<String> = own.iter().map(Test::id).collect();
    let other = told.symmetric_difference(&held);
    faults.extend(other.map(|id| format!("{id}: the site and the sources do not agree on it")));
    if faults.is_empty() {
        Ok(own.len())
    } else {
        let faults = faults.join("\n  ");
        Err(format!("the site says what its tests did not:\n  {faults}"))
    }
}

/// Read these logs and give each test they are about its end. The answer is the day of the last one.
fn ends(
    tests: &mut [Test],
    jobs: &[&str],
    dir: &Path,
    commit: &str,
) -> Result<Option<String>, Vec<String>> {
    let mut faults = Vec::new();
    let mut ran = Vec::new();
    let mut last = None;
    for &job in jobs {
        let log = read(&dir.join(format!("{job}.log")));
        let log = log.and_then(|text| whole(&plain(&text), job, commit));
        let told = log.and_then(|(date, lines)| {
            let ran = match job {
                "lean" => lean(&lines, tests),
                "experiments" => experiments(&lines),
                "bench" => some(timed(&lines)),
                "neighbours" => {
                    cargo(&lines).map(|ran| [ran, asked(&lines), timed(&lines)].concat())
                }
                "demo" => demo(&lines),
                "build" | "gates" => node(&lines),
                "browser" => browser(&lines),
                _ => cargo(&lines),
            };
            Ok((date, ran?))
        });
        match told {
            Ok((date, list)) => {
                last = last.max(Some(date));
                ran.push(list);
            }
            Err(why) => faults.push(format!("the results of {job}: {why}")),
        }
    }
    if faults.is_empty() {
        let own = |t: &&mut Test| jobs == OWN || t.kind != State::Published;
        settle(tests.iter_mut().filter(own), &ran, &mut faults);
    }
    if faults.is_empty() {
        Ok(last)
    } else {
        Err(faults)
    }
}

/// A log without the colours of a terminal.
fn plain(text: &str) -> String {
    let mut parts = text.split('\u{1b}');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let end = part.find(|c: char| c.is_ascii_alphabetic());
        out.push_str(end.map_or("", |at| &part[at + 1..]));
    }
    out
}

/// The lines between the first, which names the job and the commit, and the last, which is written
/// only when everything before it passed and says the date.
fn whole(text: &str, job: &str, commit: &str) -> Result<(String, Vec<String>), String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let first = lines.first().copied().unwrap_or_default();
    if first != format!("evidence: {job} of {commit}") {
        return Err(format!(
            "the log begins with `{first}`, not with this job of {commit}"
        ));
    }
    let end = format!("evidence: {job} is whole on ");
    let date = lines.last().and_then(|l| l.strip_prefix(&end));
    let is_date = |d: &&str| {
        let shape = d.chars().map(|c| if c.is_ascii_digit() { '0' } else { c });
        shape.eq("0000-00-00".chars())
    };
    let Some(date) = date.filter(is_date) else {
        return Err("the log is cut short, or something in it failed".into());
    };
    let between = lines[1..lines.len() - 1].iter();
    Ok((date.into(), between.map(|l| l.to_string()).collect()))
}

/// What `cargo test` says: for each program a count, a line per test and a total, which must agree.
fn cargo(lines: &[String]) -> Result<Vec<Ran>, String> {
    let mut out: Vec<Ran> = Vec::new();
    let (mut program, mut open) = (String::new(), None);
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["Running", .., path] if path.starts_with('(') => program = binary(path),
            ["Doc-tests", _] => program = "doc".into(),
            ["running", n, "test" | "tests"] => {
                if open.is_some() {
                    return Err(format!(
                        "{program}: a run began before the one above it ended"
                    ));
                }
                open = Some((
                    n.parse::<usize>().map_err(|e| format!("{line}: {e}"))?,
                    out.len(),
                ));
            }
            ["test", "result:", ..] => {
                let Some((said, from)) = open.take() else {
                    return Err(format!("{program}: a total without a run"));
                };
                let left = out[from..].iter().filter(|r| r.left_out.is_some()).count();
                let found = out.len() - from;
                let total = format!(
                    "test result: ok. {} passed; 0 failed; {left} ignored;",
                    found - left
                );
                if said != found || !line.starts_with(&total) {
                    return Err(format!(
                        "{program}: {said} announced, {found} found, and then `{line}`"
                    ));
                }
                // A run of one test took as long as the test.
                if let ([one], Some((_, took))) = (&mut out[from..], line.rsplit_once(" in ")) {
                    one.took = Some(took.into()).filter(|_| one.left_out.is_none());
                }
            }
            ["test", ..] if open.is_some() => out.extend(one(line, &program)?),
            _ => {}
        }
    }
    match open {
        Some(_) => Err(format!("{program}: the run has no total")),
        None if out.is_empty() => Err("it holds no test".into()),
        None => Ok(out),
    }
}

/// `(target/debug/deps/weapon_core-9496b87d)` is `weapon_core`.
fn binary(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or_default();
    file.rsplit_once('-').map_or(file, |(name, _)| name).into()
}

/// One line of a run: `test <name> ... <how it ended>`.
fn one(line: &str, program: &str) -> Result<Option<Ran>, String> {
    let Some((name, end)) = line["test ".len()..].split_once(" ... ") else {
        // `test x has been running for over 60 seconds` is followed by its own line.
        return Ok(None);
    };
    let left_out = match end.strip_prefix("ignored") {
        Some(why) => Some(why.trim_start_matches([',', ' ']).to_string()),
        None if end == "ok" => None,
        None => return Err(format!("{name} ended with `{end}`")),
    };
    // An example in the documentation is known by its file and line.
    let example = name.split_once(" - ").zip(name.split_once("(line "));
    let name = match example.filter(|_| program == "doc") {
        Some(((file, _), (_, line))) => {
            format!("{file}:{}", line.split(')').next().unwrap_or_default())
        }
        // `#[should_panic]` is said after the name.
        None => name.trim_end_matches(" - should panic").into(),
    };
    let run = (program.to_string(), name);
    Ok(Some(Ran {
        run,
        left_out,
        took: None,
    }))
}

/// `scripts/lean.sh` compares the list of theorems with what Lean says of each, so its total is
/// enough: it has to be the number the files hold.
fn lean(lines: &[String], tests: &[Test]) -> Result<Vec<Ran>, String> {
    let names = tests
        .iter()
        .filter(|t| t.kind == State::Model)
        .map(|t| t.run.clone());
    let ran: Vec<Ran> = names
        .map(|run| Ran {
            run,
            left_out: None,
            took: None,
        })
        .collect();
    let total = format!("{} theorems, all from Lean's own axioms", ran.len());
    let said = lines.iter().find(|l| l.contains(" theorems, "));
    if said == Some(&total) {
        Ok(ran)
    } else {
        Err(format!(
            "the files hold {} theorems, and the log says {said:?}",
            ran.len()
        ))
    }
}

fn passed(program: &str, name: &str, took: Option<&str>) -> Ran {
    Ran {
        run: (program.into(), name.into()),
        left_out: None,
        took: took.map(String::from),
    }
}

/// `scripts/neighbours.sh` stops at an error, so it names a script only when that passed.
fn asked(lines: &[String]) -> Vec<Ran> {
    let ends = lines
        .iter()
        .filter_map(|l| l.strip_prefix("passed: ")?.split_once(" in "));
    ends.map(|(script, took)| passed("node", script, Some(took)))
        .collect()
}

/// What criterion says of each benchmark: its name, on a line of its own when it is long, and the
/// lowest, the middle and the highest time. One that lacks what it needs says so and is left out.
fn timed(lines: &[String]) -> Vec<Ran> {
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some((name, why)) = line.split_once(": SKIPPED, ") {
            out.push(Ran {
                left_out: Some(why.into()),
                ..passed("bench", name, None)
            });
        }
        let Some((name, times)) = line.split_once(" time:   [") else {
            continue;
        };
        let above = i.checked_sub(1).map_or("", |i| lines[i].as_str());
        let name = [name.trim(), above].into_iter().find(|n| !n.is_empty());
        let parts: Vec<&str> = times.trim_end_matches(']').split(' ').collect();
        if let [_, _, middle, unit, _, _] = parts[..] {
            let took = format!("{middle} {unit}");
            out.push(passed("bench", name.unwrap_or_default(), Some(&took)));
        }
    }
    out
}

/// A job of benchmarks that timed none did not do its work.
fn some(ran: Vec<Ran>) -> Result<Vec<Ran>, String> {
    if ran.iter().any(|r| r.left_out.is_none()) {
        Ok(ran)
    } else {
        Err("it timed no benchmark".into())
    }
}

/// The demo counts its assertions.
fn demo(lines: &[String]) -> Result<Vec<Ran>, String> {
    let held = lines.iter().filter(|l| l.starts_with("  ok ")).count();
    let total = format!("weapon demo e2e test: {held} assertions passed");
    match lines.last() {
        Some(last) if held > 0 && *last == total => Ok(vec![passed("demo", DEMO, None)]),
        last => Err(format!(
            "{held} assertions held, and the log ends with {last:?}"
        )),
    }
}

/// What `node --test` says in its form `spec`: a line for each test, then the totals of the run.
fn node(lines: &[String]) -> Result<Vec<Ran>, String> {
    let mut out: Vec<Ran> = Vec::new();
    let mut from = 0;
    for line in lines {
        if let Some((title, _)) = line.strip_prefix("✔ ").and_then(|l| l.rsplit_once(" (")) {
            out.push(passed("node", title, None));
        } else if line.starts_with("✖ ") || line.starts_with("﹣ ") {
            return Err(format!("not every test passed: `{line}`"));
        }
        let found = (out.len() - from).to_string();
        if line.strip_prefix("ℹ tests ").is_some_and(|n| n != found) {
            return Err(format!("{found} tests found, and then `{line}`"));
        }
        if let Some(n) = line.strip_prefix("ℹ pass ") {
            if n != found {
                return Err(format!("{found} tests found, and then `{line}`"));
            }
            from = out.len();
        }
    }
    if out.is_empty() || from != out.len() {
        return Err("a run has no total, or there is none".into());
    }
    Ok(out)
}

/// The browser suite names a part in each language it ran in; one of two is not a pass.
fn browser(lines: &[String]) -> Result<Vec<Ran>, String> {
    let mut parts: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for line in lines {
        let Some(said) = line.strip_prefix("  ok    ") else {
            continue;
        };
        let name = said.split([',', '(']).next().unwrap_or_default().trim();
        let (lang, name) = name.split_once(' ').unwrap_or(("", name));
        parts.entry(name).or_default().push(lang);
    }
    let both = LANGS.map(|(lang, _)| lang);
    let half = parts.iter_mut().find_map(|(name, langs)| {
        langs.sort_by_key(|l| both.iter().position(|b| b == l));
        (*langs != both && *langs != [""]).then(|| format!("{name} ran in {langs:?}"))
    });
    let whole = lines
        .last()
        .is_some_and(|l| l.starts_with("site e2e: OK, both languages"));
    match half {
        Some(why) => Err(why),
        None if !whole => Err("the browser suite did not run whole".into()),
        None => Ok(parts
            .keys()
            .map(|name| passed("browser", name, None))
            .collect()),
    }
}

/// `scripts/experiments.sh` names each script, says how long it took, and counts them at the end.
fn experiments(lines: &[String]) -> Result<Vec<Ran>, String> {
    let mut out = Vec::new();
    for line in lines {
        if let Some((script, took)) = line
            .strip_prefix("passed: ")
            .and_then(|l| l.split_once(" in "))
        {
            out.push(passed("experiments", script, Some(took)));
        }
    }
    let begun = lines
        .iter()
        .filter(|l| l.starts_with("== docs/experiments/"))
        .count();
    let total = format!("{} experiments, 0 failed", out.len());
    if begun == out.len() && lines.last() == Some(&total) {
        Ok(out)
    } else {
        Err(format!(
            "{begun} began, {} passed, and the log ends with {:?}",
            out.len(),
            lines.last()
        ))
    }
}

/// Give every test its end. One that `rust` left out counts when `neighbours` ran it.
fn settle<'a>(
    tests: impl Iterator<Item = &'a mut Test>,
    logs: &[Vec<Ran>],
    faults: &mut Vec<String>,
) {
    let mut ends: BTreeMap<&(String, String), &Ran> = BTreeMap::new();
    for (job, ran) in logs.iter().enumerate() {
        for r in ran {
            let before = ends.insert(&r.run, r);
            if before.is_some_and(|b| job == 0 || b.left_out.is_none()) {
                faults.push(format!("{} of {} is in the logs twice", r.run.1, r.run.0));
            }
        }
    }
    for test in tests {
        let Some(ran) = ends.remove(&test.run) else {
            faults.push(format!("{}: no log mentions {}", test.file, test.id()));
            continue;
        };
        test.state = if ran.left_out.is_some() {
            State::LeftOut
        } else {
            test.kind
        };
        test.why = ran.left_out.clone();
        test.took = ran.took.clone();
    }
    let strange = ends
        .keys()
        .map(|(program, name)| format!("no source holds {name} of {program}"));
    faults.extend(strange);
}
