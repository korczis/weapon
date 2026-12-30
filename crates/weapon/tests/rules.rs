//! The gates of two project rules: `a-stand-in-answers-to-the-real-one` and
//! `nothing-private-is-published`. Both read the files that git tracks.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    here.canonicalize().expect("the repository")
}

/// Every tracked text file that is on disk, with its text.
fn tracked() -> Vec<(String, String)> {
    let listed = Command::new("git")
        .arg("ls-files")
        .current_dir(root())
        .output()
        .expect("git");
    let listed = String::from_utf8(listed.stdout).expect("text");
    let text = |f: &str| Some((f.to_string(), std::fs::read_to_string(root().join(f)).ok()?));
    listed.lines().filter_map(text).collect()
}

/// What in a text names a machine or a person of somebody's own network. In code the field
/// of a struct may be called local, so there a host has to begin where a string or an address does.
fn private(text: &str, code: bool) -> Vec<String> {
    let mut found = Vec::new();
    let part = |c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-');
    for (at, word) in text.split(part).scan(0, |next, word| {
        let at = *next;
        *next += word.len()
            + text[at + word.len()..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        Some((at, word))
    }) {
        let name = word.trim_matches('.');
        let inside = |word: &str| {
            word.parse::<Ipv4Addr>().is_ok_and(|ip| {
                let [a, b, ..] = ip.octets();
                ip.is_private() || (a == 100 && (64..128).contains(&b))
            })
        };
        let quoted = !code || text[..at].ends_with(['"', '\'', '`', '/', '@']);
        let host = [".ts.net", ".local"].iter().any(|end| name.ends_with(end));
        if name.split('-').any(inside) || (host && quoted) {
            found.push(name.to_string());
        }
    }
    let home = |line: &&str| {
        ["/Users/", "/home/"].iter().any(|folder| {
            let mut after = line.split(folder).skip(1);
            after.any(|rest| rest.starts_with(char::is_lowercase))
        })
    };
    found.extend(text.lines().filter(home).map(String::from));
    found
}

#[test]
fn nothing_private_is_published() {
    // The words are put together here, so that this file holds none of them.
    for bad in [
        ["10.", "1.2.3"],
        ["192.168.", "7.0/24"],
        ["100.", "100.1.1"],
        ["192.0.2.1-172.", "16.0.9"],
        ["nas", ".local"],
        ["box.tail", ".ts.net"],
        ["/Users", "/somebody/x"],
        ["/home", "/somebody/x"],
    ] {
        let bad = bad.concat();
        assert_eq!(private(&format!("see {bad}."), false).len(), 1, "{bad}");
        assert_eq!(
            private(&format!("let a = \"{bad}\";"), true).len(),
            1,
            "{bad}"
        );
    }
    for good in [
        "192.0.2.7 198.51.100.0/24",
        "127.0.0.1:8787",
        "version 1.2.3",
        "`.local`",
    ] {
        assert!(private(good, false).is_empty(), "{good}");
    }
    assert!(private("if token == self.local {", true).is_empty());
    // The file is named and the word is not: a public log would publish it again.
    let code = |file: &str| [".rs", ".js", ".mjs"].iter().any(|end| file.ends_with(end));
    let mut all = tracked();
    let read = all.len();
    all.retain(|(file, text)| !private(text, code(file)).is_empty());
    let bad: Vec<_> = all.iter().map(|(file, _)| file).collect();
    assert!(read > 100 && bad.is_empty(), "something private in {bad:?}");
}

/// The tests marked `#[ignore]` in a file that the script does not run.
fn left_out(tests: &[(String, String)], script: &str) -> Vec<String> {
    let ignored = tests
        .iter()
        .filter(|(_, text)| text.lines().any(|l| l.starts_with("#[ignore")));
    let stem = |file: &str| {
        Path::new(file)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    let run = |name: &String| {
        script.lines().any(|l| {
            l.starts_with("cargo test")
                && l.contains(&format!("--test {name} "))
                && l.contains("--ignored")
        })
    };
    ignored
        .map(|(file, _)| stem(file))
        .filter(|name| !run(name))
        .collect()
}

#[test]
fn every_ignored_test_runs_against_the_real_program() {
    let made_up = [(
        "a/tests/other.rs".to_string(),
        "#[ignore = \"x\"]\nfn t() {}".to_string(),
    )];
    let command = "cargo test -p weapon --test other -- --ignored";
    assert_eq!(left_out(&made_up, ""), ["other"]);
    assert_eq!(left_out(&made_up, &format!("# {command}")), ["other"]);
    assert!(left_out(&made_up, command).is_empty());

    let read = |file: &str| std::fs::read_to_string(root().join(file)).unwrap();
    let rust = tracked()
        .into_iter()
        .filter(|(file, _)| file.ends_with(".rs"));
    let rust: Vec<_> = rust.collect();
    assert_eq!(
        left_out(&rust, &read("scripts/neighbours.sh")),
        Vec::<String>::new()
    );
    assert!(read(".github/workflows/ci.yml").contains("run: bash scripts/neighbours.sh"));
}

/// The jobs of a workflow, each with its lines.
fn jobs(workflow: &str) -> Vec<(&str, Vec<&str>)> {
    let mut all: Vec<(&str, Vec<&str>)> = Vec::new();
    let body = workflow.split("\njobs:\n").nth(1).unwrap_or("");
    for line in body.lines() {
        let name = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'));
        match name.filter(|n| !n.starts_with([' ', '#'])) {
            Some(name) => all.push((name, Vec::new())),
            None => all.iter_mut().last().unwrap().1.push(line),
        }
    }
    all
}

/// Where a workflow could publish what was not tested, or cancel a run of main.
fn ways_around(workflow: &str) -> Vec<&'static str> {
    let jobs = jobs(workflow);
    let job = |name: &str| jobs.iter().find(|(n, _)| *n == name).map(|(_, l)| &l[..]);
    let has = |name: &str, line: &str| job(name).is_some_and(|lines| lines.contains(&line));
    let head = workflow.split("\njobs:\n").next().unwrap();
    let place = |name: &str, what: &str| {
        let lines = job(name).unwrap_or_default();
        lines.iter().position(|l| l.contains(what))
    };
    let guard = place("deploy", "run: node scripts/gates/served.mjs may-publish");
    let publish = place("deploy", "uses: actions/deploy-pages@");
    let tests = ["rust", "neighbours", "lean", "experiments"];
    let always = |name: &&str| {
        let skipped = |l: &&str| l.starts_with("    if:") || l.contains("continue-on-error");
        job(name).is_some_and(|lines| !lines.iter().any(skipped))
    };
    let writes = |(_, lines): &&(&str, Vec<&str>)| lines.iter().any(|l| l.ends_with(": write"));
    let writers: Vec<_> = jobs.iter().filter(writes).map(|(name, _)| *name).collect();
    // The site is built from what each of these jobs said, in this run.
    let kept = |name: &&str| {
        let (shell, artifact) = (
            format!("scripts/evidence.sh {name} {{0}}"),
            format!("name: evidence-{name}"),
        );
        place(name, &shell).is_some() && place(name, &artifact).is_some()
    };
    let taken = place("site", "pattern: evidence-*");
    let rules = [
        (
            tests.iter().all(kept)
                && taken.is_some()
                && taken < place("site", "uses: ./.github/actions/site"),
            "the site is built without what a job said",
        ),
        (
            head.contains("\nname: ci\n"),
            "the workflow is not called ci",
        ),
        (
            head.contains("  push:\n    branches: [main]\n  pull_request:\n  workflow_dispatch:\n"),
            "it does not run for main, for a pull request and by hand",
        ),
        (
            head.contains("  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\n")
                && head.contains("== 'pull_request' && github.ref || github.run_id }}\n"),
            "a merge can cancel a run of main",
        ),
        (
            has("site", "    needs: [rust, neighbours, lean, experiments]"),
            "the site does not wait for the tests",
        ),
        (
            tests.iter().chain(&["site", "verify"]).all(always),
            "a job that has to pass may be skipped or may fail",
        ),
        (
            has("deploy", "    needs: site"),
            "the deploy does not wait for the site",
        ),
        (
            has(
                "deploy",
                "    if: github.ref == 'refs/heads/main' && github.event_name != 'pull_request'",
            ),
            "something else than main can be deployed",
        ),
        (
            guard.is_some() && guard < publish,
            "an older commit can replace a newer site",
        ),
        (
            head.contains("\npermissions:\n  contents: read\n\n") && writers == ["deploy"],
            "another job than the deploy may write",
        ),
        (
            has("verify", "    name: Verify production") && has("verify", "    needs: deploy"),
            "production is not verified after the deploy",
        ),
    ];
    let broken = rules.iter().filter(|(holds, _)| !holds);
    broken.map(|(_, why)| *why).collect()
}

#[test]
fn only_what_passed_the_tests_is_published() {
    let ci = std::fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    assert_eq!(ways_around(&ci), Vec::<&str>::new());
    // Nothing publishes beside it.
    let publishes = |(file, text): &(String, String)| {
        file.starts_with(".github/") && text.contains("uses: actions/deploy-pages@")
    };
    let all: Vec<_> = tracked().into_iter().filter(publishes).collect();
    assert_eq!(all.len(), 1);

    // And the build in CI stops without the results (crates/weapon-site/src/results.rs).
    let build = std::fs::read_to_string(root().join("scripts/site-build.sh")).unwrap();
    assert!(build.contains("    evidence ${CI:+demanded}\n"));

    let needs = "    needs: [rust, neighbours, lean, experiments]\n";
    let only_main =
        "    if: github.ref == 'refs/heads/main' && github.event_name != 'pull_request'\n";
    let guard = "        run: node scripts/gates/served.mjs may-publish\n";
    let limit = "    timeout-minutes: 50\n";
    for (from, to, why) in [
        ("\nname: ci\n", "\nname: checks\n", "called ci"),
        ("  pull_request:\n", "", "for a pull request"),
        (
            "cancel-in-progress: ${{ github.event_name == 'pull_request' }}",
            "cancel-in-progress: true",
            "cancel a run",
        ),
        (
            "github.event_name == 'pull_request' && github.ref || github.run_id",
            "github.ref",
            "cancel a run",
        ),
        (
            "scripts/evidence.sh lean {0}",
            "{0}",
            "without what a job said",
        ),
        (
            "name: evidence-experiments",
            "name: experiments",
            "without what a job said",
        ),
        (
            "          pattern: evidence-*\n",
            "",
            "without what a job said",
        ),
        (needs, "", "wait for the tests"),
        (
            needs,
            "    needs: [rust, neighbours, lean]\n",
            "wait for the tests",
        ),
        (
            "    name: lean4 proofs\n",
            "    if: false\n",
            "may be skipped",
        ),
        (
            limit,
            "    timeout-minutes: 50\n    continue-on-error: true\n",
            "may fail",
        ),
        ("    needs: site\n", "", "wait for the site"),
        (only_main, "", "than main"),
        (guard, "", "older commit"),
        (
            "\npermissions:\n  contents: read\n",
            "\npermissions:\n  contents: write\n",
            "may write",
        ),
        (limit, "    permissions:\n      pages: write\n", "may write"),
        ("name: Verify production", "name: check", "not verified"),
        ("    needs: deploy\n", "", "not verified"),
    ] {
        assert!(ci.contains(from), "{from}");
        let told = ways_around(&ci.replacen(from, to, 1));
        assert!(told.iter().any(|t| t.contains(why)), "{to}: {told:?}");
    }
}
