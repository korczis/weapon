//! What was tested: the tests as the sources name them, and how they ended as the logs tell it.

use std::path::{Path, PathBuf};
use weapon_site::project::operations;
use weapon_site::results::{join, JOBS, OWN};
use weapon_site::suites::{found, twins, Evidence, State, Test};

const COMMIT: &str = "0123456789012345678901234567890123456789";

/// A repository in small: one thing of each kind that has to be read.
const FILES: [(&str, &str); 18] = [
    (
        "crates/weapon-core/benches/hot.rs",
        "/// What one line costs.\nfn bench_line(c: &mut Criterion) {\n    c.bench_function(\"line\", |b| b.iter(work));\n    \
         c.bench_function(\"a_line_with_a_long_name_1024\", |b| b.iter(work));\n}\n\n\
         fn bench_survey(c: &mut Criterion) {\n    c.bench_function(\"survey\", |b| b.iter(work));\n}\n",
    ),
    (
        "crates/weapon-core/src/lib.rs",
        r#"//! The library.

/// A right that is spent.
///
/// ```no_run
/// use weapon_core::Right;
/// ```
///
/// A copy does not compile:
///
/// ```compile_fail,E0277
/// Right::clone(right)
/// ```
///
/// ```text
/// no code
/// ```
#[derive(Debug)]
pub struct Right {
    reference: String,
}

fn quiet() {}
"#,
    ),
    (
        "crates/weapon-core/src/remote.rs",
        r#"pub fn server() -> u8 {
    1
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Answers with what it was given.
    pub(crate) fn server(replies: u8) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.accept().unwrap();
    }

    fn hub() -> String {
        server(1)
    }

    /// The effect is `read`, as [`Effect`] says.
    /// Nothing is sent.
    #[test]
    fn a_call_is_made() {
        hub();
    }

    #[test]
    fn a_name_is_read() {
        assert!(name.server() == "hub");
    }
}
"#,
    ),
    (
        "crates/weapon-core/src/jobs.rs",
        r#"#[cfg(test)]
mod tests {
    use crate::remote::tests::{hello, server};
    use crate::live::tests::start;

    #[tokio::test]
    async fn it_follows() {
        server(2);
    }

    mod inner {
        #[tokio::test(flavor = "multi_thread")]
        async fn it_ends() {
            let caller = Pages(1);
        }
    }

    struct Pages(u8);

    impl Caller for Pages {
        fn call(&mut self) -> u8 {
            self.0
        }
    }
}
"#,
    ),
    (
        "crates/weapon-core/src/plugin/mod.rs",
        r#"#[cfg(test)]
mod tests {
    /// A stand-in for the library.
    fn library() -> u8 {
        1
    }

    #[test]
    fn it_loads() {
        ask(library);
    }
}
"#,
    ),
    (
        "crates/weapon/tests/scope.rs",
        "mod common;\n\n#[test]\n#[ignore = \"needs masscan\"]\nfn the_real_one_refuses() {\n    \
         common::start();\n}\n\n#[test]\nfn it_is_asked() {}\n",
    ),
    ("crates/weapon/tests/common/mod.rs", "pub fn start() {}\n"),
    (
        "lean/Weapon/Basic.lean",
        "/-\n  The model.\n-/\nnamespace Weapon\nnamespace Gate\n\n/-- Closed at\n    first. -/\n\
         @[simp]\ntheorem closed (t : Nat) :\n    True := by\n  simp\n\nend Gate\n\n\
         theorem open_iff : True := trivial\n\nend Weapon\n",
    ),
    (
        "docs/experiments/gate/run.mjs",
        "#!/usr/bin/env node\n// Every case\n// of the gate. See README.md.\n// Usage: node docs/experiments/gate/run.mjs\nimport 'node:fs';\n",
    ),
    (
        "docs/experiments/log/lines.mjs",
        "// Which calls leave a line.\n// Usage: node lines.mjs\nexport const a = 1;\n",
    ),
    (
        "docs/experiments/log/tree.shared.mjs",
        "// Shared.\nexport const a = 1;\n",
    ),
    (
        "tests/site-suite.mjs",
        "import { first } from './first.mjs';\n\n/** An old address\n    leads on. */\nasync function \
         old(browser) {}\n\n/** The menus open. */\nexport async function menus() {}\n\nconst ONCE = \
         [old, first];\nconst EACH = [menus, ...consoles];\n",
    ),
    (
        "tests/console-suite.mjs",
        "import { scanner } from './scanner.mjs';\n/** A scan ends. */\nasync function scans() {}\n\
         export const consoles = [scans].map((part) => part);\n",
    ),
    (
        "tests/first.mjs",
        "// The guide, as a reader does it.\nexport async function first() {}\n",
    ),
    (
        "tests/gates.test.mjs",
        "test('done: only a \"merged\" one passes', () => {\n  test('not this');\n});\n",
    ),
    (
        "tests/record.mjs",
        "// The record is what the real one says.\nimport 'node:fs';\n",
    ),
    (
        "scripts/neighbours.sh",
        "passed() {\n    echo \"passed: $1\"\n}\nnode tests/record.mjs --check\npassed tests/record.mjs\n",
    ),
    (
        "demo/tests/e2e.test.sh",
        "#!/usr/bin/env bash\n# The demo finds its lab.\n#\n# More.\nset -e\n",
    ),
];

const RUST: &str = "warning: a line of cargo
\u{1b}[1m\u{1b}[32m     Running\u{1b}[0m unittests src/lib.rs (target/debug/deps/weapon_core-9496b87d)

running 5 tests
test remote::tests::a_call_is_made ... ok
test remote::tests::a_name_is_read ... ok
2026-12-30T02:22:33Z  INFO weapon: a program that a test started
test jobs::tests::it_follows has been running for over 60 seconds
test jobs::tests::it_follows ... ok
test jobs::tests::inner::it_ends - should panic ... ok
test plugin::tests::it_loads ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 61.05s

     Running tests/scope.rs (target/debug/deps/scope-0a)

running 2 tests
test the_real_one_refuses ... ignored, needs masscan
test it_is_asked ... ok

test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests weapon_core

running 2 tests
test crates/weapon-core/src/lib.rs - Right (line 5) - compile ... ok
test crates/weapon-core/src/lib.rs - Right (line 11) - compile fail ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
";
const BENCH: &str = "Benchmarking line: Analyzing
line                    time:   [21.673 µs 21.695 µs 21.726 µs]
a_line_with_a_long_name_1024
                        time:   [1.0 ms 1.5 ms 2.0 ms]
survey: SKIPPED, no survey
half                    time:   [1.0 ms
";
const NEIGHBOURS: &str = "     Running tests/scope.rs (target/debug/deps/scope-0b)

running 1 test
test the_real_one_refuses ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 2.50s
survey                  time:   [3.0 ms 3.5 ms 4.0 ms]
passed: tests/record.mjs in 4s
";
const LEAN: &str = "Build completed\n2 theorems, all from Lean's own axioms\nrefused: a sorry\n";
const EXPERIMENTS: &str = "== docs/experiments/gate/run.mjs\nfine\npassed: docs/experiments/gate/run.mjs in 3s
== docs/experiments/log/lines.mjs\npassed: docs/experiments/log/lines.mjs in 0s\n2 experiments, 0 failed\n";

const DEMO: &str = "weapon demo e2e test\n  ok   found\n  ok   listed\nweapon demo e2e test: 2 assertions passed\n";
const BUILD: &str =
    "compiled\n✔ done: only a \"merged\" one passes (3.1ms)\nℹ tests 1\nℹ pass 1\nℹ fail 0\n";
/// No file of the fixture is tested by the second run, so it holds none.
const GATES: &str = "✔ a second one (0.1ms)\nℹ tests 1\nℹ pass 1\n";
const BROWSER: &str = "  ok    old (1.0 s)
  ok    cs menus, 3 pages (1.0 s)
  ok    first (0.1 s)
  ok    en menus (1.0 s)
  ok    en console-scans (1.0 s)
  ok    cs console-scans (1.0 s)
site e2e: OK, both languages, every line of app.js ran
";

fn repository(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("weapon-evidence-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (file, text) in FILES {
        write(&root.join(file), text);
    }
    for (job, said) in JOBS
        .iter()
        .zip([RUST, BENCH, NEIGHBOURS, LEAN, EXPERIMENTS, DEMO])
    {
        write(&root.join(format!("evidence/{job}.log")), &log(job, said));
    }
    root
}

fn log(job: &str, said: &str) -> String {
    format!(
        "evidence: {job} of {COMMIT}\n{said}evidence: {job} is whole on 2026-12-3{}\n",
        (job == "lean") as u8
    )
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn named<'a>(tests: &'a [Test], id: &str) -> &'a Test {
    let test = tests.iter().find(|t| t.id() == id);
    test.unwrap_or_else(|| {
        panic!(
            "no {id} in {:?}",
            tests.iter().map(Test::id).collect::<Vec<_>>()
        )
    })
}

#[test]
fn every_kind_of_test_is_found_with_what_it_proves() {
    let root = repository("found");
    let tests = found(&root).unwrap();
    let about = |id: &str| {
        let t = named(&tests, id);
        (t.about.clone(), t.line, t.kind)
    };
    for (id, wanted, line, kind) in [
        (
            "weapon-core/remote::tests::a_call_is_made",
            "A call is made",
            22,
            State::StandIn,
        ),
        (
            "weapon-core/remote::tests::a_name_is_read",
            "A name is read",
            27,
            State::Code,
        ),
        (
            "weapon-core/jobs::tests::it_follows",
            "It follows",
            7,
            State::StandIn,
        ),
        (
            "weapon-core/jobs::tests::inner::it_ends",
            "It ends",
            13,
            State::StandIn,
        ),
        (
            "weapon-core/plugin::tests::it_loads",
            "It loads",
            9,
            State::StandIn,
        ),
        (
            "weapon-core/doc::Right::1",
            "A right that is spent.",
            5,
            State::Code,
        ),
        (
            "weapon-core/doc::Right::2",
            "A copy does not compile",
            11,
            State::Code,
        ),
        ("weapon/scope::it_is_asked", "It is asked", 10, State::Code),
        (
            "neighbours/scope::the_real_one_refuses",
            "The real one refuses",
            5,
            State::Neighbour,
        ),
        ("proofs/Gate.closed", "Closed at first.", 10, State::Model),
        ("proofs/open_iff", "Open iff", 16, State::Model),
        (
            "experiments/gate",
            "Every case of the gate.",
            1,
            State::Measured,
        ),
        (
            "experiments/log-lines",
            "Which calls leave a line.",
            1,
            State::Measured,
        ),
        (
            "browser/old",
            "An old address leads on.",
            5,
            State::Published,
        ),
        (
            "browser/first",
            "The guide, as a reader does it.",
            2,
            State::Published,
        ),
        ("browser/menus", "The menus open.", 8, State::Published),
        ("browser/console-scans", "A scan ends.", 3, State::Published),
        (
            "scripts/gates::done-only-a-merged-one-passes",
            "done: only a \"merged\" one passes",
            1,
            State::Published,
        ),
        ("scripts/demo", "The demo finds its lab.", 1, State::Code),
        (
            "neighbours/record",
            "The record is what the real one says.",
            1,
            State::Neighbour,
        ),
    ] {
        assert_eq!(about(id), (wanted.to_string(), line, kind), "{id}");
    }
    assert_eq!(tests.len(), 23);
    // A part says when something stands in for the scanner.
    assert!(named(&tests, "browser/console-scans").note.is_some());
    assert_eq!(named(&tests, "browser/menus").note, None);
    let note = named(&tests, "weapon-core/remote::tests::a_call_is_made")
        .note
        .clone();
    assert_eq!(
        note.unwrap(),
        "The effect is read, as Effect says. Nothing is sent."
    );
    assert_eq!(named(&tests, "weapon/scope::it_is_asked").note, None);
    // The suites follow each other as a reader meets them.
    let mut suites: Vec<&str> = tests.iter().map(|t| t.suite.as_str()).collect();
    suites.dedup();
    assert_eq!(
        suites,
        [
            "weapon-core",
            "weapon",
            "neighbours",
            "proofs",
            "experiments",
            "benchmarks",
            "browser",
            "scripts"
        ]
    );

    assert_eq!(found(&root.join("nowhere")).unwrap(), []);
    write(
        &root.join("crates/other/src/lib.rs"),
        "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {}\n}\n",
    );
    let said = found(&root).unwrap_err();
    assert!(
        said.contains("other/tests::a is there twice or in no suite"),
        "{said}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_result_comes_from_the_log_and_from_nowhere_else() {
    let root = repository("joined");
    let mut tests = found(&root).unwrap();
    // A workstation without logs says so. Where they are demanded, it is refused.
    let none = root.join("none");
    assert_eq!(join(&mut tests, &none, COMMIT, false), Ok(None));
    assert!(tests.iter().all(|t| t.state == State::Unknown));
    let said = join(&mut tests, &none, COMMIT, true).unwrap_err();
    for job in JOBS {
        assert!(said.contains(&format!("the results of {job}")), "{said}");
    }
    assert_eq!(
        join(&mut tests, &root.join("evidence"), COMMIT, true),
        Ok(Some("2026-12-31".into())),
        "the day the last of them ended"
    );
    assert!(tests.iter().all(|t| t.state == t.kind), "{tests:?}");
    let took = |id: &str| named(&tests, id).took.clone();
    assert_eq!(
        took("neighbours/scope::the_real_one_refuses").unwrap(),
        "2.50s"
    );
    assert_eq!(took("experiments/gate").unwrap(), "3s");
    // A benchmark has its middle time; the one that needs a neighbour was timed beside it.
    assert_eq!(took("benchmarks/line").unwrap(), "21.695 µs");
    assert_eq!(
        took("benchmarks/a_line_with_a_long_name_1024").unwrap(),
        "1.5 ms"
    );
    assert_eq!(took("benchmarks/survey").unwrap(), "3.5 ms");
    let line = named(&tests, "benchmarks/line");
    assert_eq!(
        (line.line, line.note.as_deref()),
        (3, Some("What one line costs."))
    );
    assert_eq!(
        took("weapon-core/doc::Right::1"),
        None,
        "the time is of two tests"
    );
    assert_eq!(took("neighbours/record").unwrap(), "4s");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_log_that_does_not_hold_is_refused() {
    let root = repository("refused");
    let tests = found(&root).unwrap();
    let dir = root.join("evidence");
    let commit = format!("of {COMMIT}");
    for (job, from, to, wanted) in [
        // The log as a whole.
        (
            "rust",
            commit.as_str(),
            "of 9",
            "the log begins with `evidence: rust of 9`",
        ),
        (
            "rust",
            "evidence: rust of",
            "evidence: lean of",
            "not with this job",
        ),
        (
            "lean",
            "evidence: lean is whole on 2026-12-31\n",
            "",
            "cut short",
        ),
        (
            "lean",
            "whole on 2026-12-31",
            "whole on 2026-12-",
            "cut short",
        ),
        // The counts.
        (
            "rust",
            "running 5 tests",
            "running 6 tests",
            "6 announced, 5 found",
        ),
        (
            "rust",
            "test plugin::tests::it_loads ... ok\n",
            "",
            "5 announced, 4 found",
        ),
        ("rust", "ok. 5 passed", "ok. 4 passed", "5 found, and then"),
        (
            "rust",
            "5 passed; 0 failed",
            "5 passed; 1 failed",
            "and then",
        ),
        (
            "rust",
            "it_loads ... ok",
            "it_loads ... FAILED",
            "ended with `FAILED`",
        ),
        (
            "rust",
            "running 5 tests",
            "running all tests",
            "invalid digit",
        ),
        ("rust", "running 5 tests\n", "", "a total without a run"),
        (
            "rust",
            "test result: ok. 5 passed",
            "result: ok. 5 passed",
            "before the one above it ended",
        ),
        (
            "neighbours",
            "test result: ok.",
            "result:",
            "the run has no total",
        ),
        ("neighbours", NEIGHBOURS, "", "it holds no test"),
        ("bench", BENCH, "", "it timed no benchmark"),
        (
            "neighbours",
            "passed: tests/record.mjs in 4s\n",
            "",
            "no log mentions neighbours/record",
        ),
        ("demo", "  ok   listed\n", "", "1 assertions held"),
        (
            "demo",
            "2 assertions passed",
            "3 assertions passed",
            "2 assertions held",
        ),
        (
            "lean",
            "2 theorems",
            "3 theorems",
            "the files hold 2 theorems",
        ),
        (
            "experiments",
            "passed: docs/experiments/log/lines.mjs in 0s\n",
            "",
            "2 began, 1 passed",
        ),
        (
            "experiments",
            "2 experiments, 0 failed",
            "2 experiments, 1 failed",
            "2 began, 2 passed",
        ),
        // The tests by their names.
        (
            "rust",
            "a_name_is_read ...",
            "a_name_is_lost ...",
            "no source holds remote::tests::a_name_is_lost",
        ),
        (
            "rust",
            "a_name_is_read ...",
            "a_name_is_lost ...",
            "no log mentions weapon-core/remote::tests::a_name_is_read",
        ),
        (
            "rust",
            "a_name_is_read ...",
            "a_call_is_made ...",
            "is in the logs twice",
        ),
        ("rust", "ignored, needs masscan\n", "ok\n", "and then"),
        (
            "neighbours",
            "the_real_one_refuses",
            "it_is_asked",
            "it_is_asked of scope is in the logs twice",
        ),
    ] {
        let file = dir.join(format!("{job}.log"));
        let whole = std::fs::read_to_string(&file).unwrap();
        assert!(whole.contains(from), "{from}");
        std::fs::write(&file, whole.replacen(from, to, 1)).unwrap();
        // Also a workstation refuses logs that do not hold.
        let said = join(&mut tests.clone(), &dir, COMMIT, false).unwrap_err();
        assert!(said.contains(wanted), "{to}: {said}");
        std::fs::write(&file, whole).unwrap();
    }
    // A test that no job ran is shown as left out, with its reason.
    let line = "test the_real_one_refuses ... ok\n";
    let other = NEIGHBOURS.replace(
        line,
        "test the_real_one_refuses ... ignored, needs masscan\n",
    );
    let other = other.replace(
        "1 passed; 0 failed; 0 ignored",
        "0 passed; 0 failed; 1 ignored",
    );
    write(&dir.join("neighbours.log"), &log("neighbours", &other));
    let mut tests = tests;
    assert_eq!(
        join(&mut tests, &dir, COMMIT, true),
        Ok(Some("2026-12-31".into()))
    );
    let test = named(&tests, "neighbours/scope::the_real_one_refuses");
    assert_eq!(
        (test.state, test.why.as_deref()),
        (State::LeftOut, Some("needs masscan"))
    );
    assert_eq!(test.took, None);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_paper_shows_everything_it_can_be_checked_by() {
    let root = repository("connected");
    write(&root.join("docs/log.md"), "# The log\n");
    write(&root.join("docs/log.cs.md"), "# Log\n");
    write(&root.join("docs/alone.md"), "# Alone\n");
    let spec = serde_json::json!({ "x-mcp-tools": ["weapon_lookup", "weapon_list"], "paths": {
        "/lookup": { "post": {} }, "/live": { "get": {} } } });
    let mut tests = found(&root).unwrap();
    join(&mut tests, &root.join("evidence"), COMMIT, true).unwrap();
    let mut evidence = Evidence {
        tests,
        operations: operations(&spec).unwrap(),
        twins: twins(&root).unwrap(),
        ..Evidence::default()
    };
    let url = |path: &str| format!("/w/{path}");
    let text = "[Log](src:docs/log.md), [again](src:docs/log.md), [part](src:docs/log.md#a), \
                [alone](src:docs/alone.md), [code](src:a.rs), [line](test:benchmarks/line), \
                [asked](test:weapon/scope::it_is_asked), [closed](test:proofs/Gate.closed), \
                [gate](test:experiments/gate) and [whois](op:lookup).";
    let shown = evidence.connections(text, 1, COMMIT, &url);
    let names = |kind: &str| -> Vec<&str> {
        let rows = shown[kind].as_array().unwrap().iter();
        rows.map(|r| r["name"].as_str().unwrap()).collect()
    };
    assert_eq!(
        names("documents"),
        ["docs/log.md", "docs/log.md#a", "docs/alone.md"]
    );
    assert_eq!(names("tests"), ["scope::it_is_asked"]);
    assert_eq!(names("theorems"), ["Gate.closed"]);
    assert_eq!(names("experiments"), ["gate"]);
    // Two examples of one comment say the same, so the second is numbered.
    for t in evidence
        .tests
        .iter_mut()
        .filter(|t| t.name.starts_with("doc::Right::"))
    {
        t.about = "One right".into();
    }
    let twice = "[a](test:weapon-core/doc::Right::1) [b](test:weapon-core/doc::Right::2)";
    let twice = evidence.connections(twice, 0, COMMIT, &url);
    let about = |i: usize| twice["tests"][i]["about"].as_str().unwrap();
    assert_eq!((about(0), about(1)), ("One right", "One right (2)"));
    // A benchmark shows the time of this build and what kind of claim that is.
    let line = &shown["benchmarks"][0];
    assert_eq!(
        (&line["state"], &line["took"]),
        (&"timed".into(), &"21.695 µs".into())
    );
    // An operation leads to its row on the API page and names its tool over MCP.
    let lookup = &shown["operations"][0];
    assert_eq!(lookup["tool"], "weapon_lookup");
    assert_eq!(lookup["url"], "/w/api/#post--lookup");
    assert!(evidence
        .linked(text, &url)
        .contains("[whois](/w/api/#post--lookup)"));
    // A Czech reader gets the Czech twin, where the document has one and no part of it is named.
    let sources = evidence.sources(text, 1, COMMIT);
    for file in [
        "docs/log.cs.md)",
        "docs/log.md#a)",
        "docs/alone.md)",
        "a.rs)",
    ] {
        assert!(
            sources.contains(&format!("/blob/{COMMIT}/{file}")),
            "{file}: {sources}"
        );
    }
    assert!(!evidence.sources(text, 0, COMMIT).contains(".cs.md"));
    let named = ["lookup", "live"].map(|name| ("vet".to_string(), name.to_string()));
    assert_eq!(
        evidence.strange(named.into_iter()),
        ["vet: weapon has no operation `live`"]
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_text_leads_to_the_tests_it_names() {
    let root = repository("linked");
    let evidence = Evidence {
        tests: found(&root).unwrap(),
        ..Evidence::default()
    };
    let url = |path: &str| format!("/w/{path}");
    let text = "It is [closed](test:proofs/Gate.closed), [asked](test:weapon/scope::it_is_asked), \
                and [closed](test:proofs/Gate.closed) [again](test:proofs/none).";
    let linked = evidence.linked(text, &url);
    assert!(
        linked.contains("[asked](/w/tests/weapon/#scope::it_is_asked)"),
        "{linked}"
    );
    assert_eq!(linked.matches("](/w/tests/proofs/#Gate.closed)").count(), 2);
    let rests = evidence.rests(text, &url);
    assert_eq!(rests.as_array().unwrap().len(), 2, "each test once");
    assert_eq!(rests[0]["about"], "Closed at first.");
    assert_eq!(rests[0]["state"], "unknown");
    let named =
        ["proofs/Gate.closed", "proofs/none"].map(|id| ("topics/a".to_string(), id.to_string()));
    let missing = evidence.missing(named.into_iter());
    assert_eq!(missing, ["topics/a: no suite holds the test `proofs/none`"]);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_script_that_cannot_be_read_as_a_test_is_refused() {
    let root = repository("scripts");
    for (file, from, to, wanted) in [
        (
            "tests/site-suite.mjs",
            "const EACH",
            "const ALL",
            "no list `const EACH = [`",
        ),
        (
            "tests/site-suite.mjs",
            "[old, first]",
            "[old, second]",
            "no script holds its part second",
        ),
        (
            "tests/site-suite.mjs",
            "/** The menus open. */\n",
            "",
            "tests/site-suite.mjs:7: no comment says what menus shows",
        ),
        (
            "tests/console-suite.mjs",
            "consoles = [",
            "consoles = all([",
            "no list `export const consoles = [`",
        ),
        (
            "scripts/neighbours.sh",
            "passed tests/record.mjs",
            "passed tests/lost.mjs",
            "no tests/lost.mjs",
        ),
    ] {
        let path = root.join(file);
        let whole = std::fs::read_to_string(&path).unwrap();
        assert!(whole.contains(from), "{from}");
        write(&path, &whole.replacen(from, to, 1));
        let said = found(&root).unwrap_err();
        assert!(said.contains(wanted), "{said}");
        write(&path, &whole);
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// The site says of the tests of its own build that they passed, before they ran. So the last look
/// before the publication has to find each of them in a log of this build, and no other.
#[test]
fn what_the_site_says_of_its_own_tests_has_to_come_true() {
    let root = repository("own");
    let (site, evidence) = (root.join("site"), root.join("evidence"));
    let public = site.join("public/data/tests.json");
    let logs = [BUILD, "ran no test of its own\n", BROWSER];
    let ask = || weapon_site::run(&["passed", site.to_str().unwrap(), evidence.to_str().unwrap()]);
    assert!(
        ask().unwrap_err().contains("tests.json"),
        "nothing is built"
    );
    write(&public, "no");
    assert!(ask().unwrap_err().contains("tests.json: expected"));

    let mut tests = found(&root).unwrap();
    join(&mut tests, &evidence, COMMIT, true).unwrap();
    let own = |t: &&Test| t.suite == "browser" || t.name.starts_with("gates");
    assert!(tests
        .iter()
        .filter(own)
        .all(|t| t.state == State::Published));
    let rows = tests
        .iter()
        .map(|t| serde_json::json!({ "suite": t.suite, "name": t.name, "state": t.state.key() }));
    let shown =
        serde_json::json!({ "commit": COMMIT, "suites": [{ "tests": rows.collect::<Vec<_>>() }] });
    write(&public, &shown.to_string());
    let missing = ask().unwrap_err();
    for job in OWN {
        assert!(
            missing.contains(&format!("the results of {job}")),
            "{missing}"
        );
    }
    // Both runs of `node --test` have a log, and each has to hold tests.
    let split = "test('a second one', () => {});\n";
    let gates = std::fs::read_to_string(root.join("tests/gates.test.mjs")).unwrap();
    let whole = |job: usize, said: &str| {
        write(
            &evidence.join(format!("{}.log", OWN[job])),
            &log(OWN[job], said),
        );
    };
    (0..3).for_each(|i| whole(i, logs[i]));
    assert!(ask()
        .unwrap_err()
        .contains("the results of gates: a run has no total"));
    write(
        &root.join("tests/gates.test.mjs"),
        &format!("{gates}{split}"),
    );
    whole(1, GATES);
    let said = ask().unwrap_err();
    assert!(
        said.contains("scripts/gates::a-second-one: the site and the sources do not agree on it"),
        "{said}"
    );
    let row = r#"{"name":"gates::a-second-one","state":"published","suite":"scripts"},"#;
    let all = shown
        .to_string()
        .replacen("\"tests\":[", &format!("\"tests\":[{row}"), 1);
    write(&public, &all);
    assert_eq!(
        ask().unwrap(),
        "site results: 6 tests ran on this build, all passed"
    );
    write(&public, &all.replacen("console-scans", "console-other", 1));
    assert!(ask()
        .unwrap_err()
        .contains("browser/console-other: the site"));
    write(&public, &all.replacen(COMMIT, "another", 1));
    assert!(ask().unwrap_err().contains("not with this job of another"));
    write(&public, &all);

    let said = [BUILD, GATES, BROWSER];
    for (job, from, to, wanted) in [
        (
            2,
            "site e2e: OK, both",
            "site e2e: the chosen",
            "did not run whole",
        ),
        (
            2,
            "  ok    cs menus, 3 pages (1.0 s)\n",
            "",
            "menus ran in [\"en\"]",
        ),
        (
            2,
            "  ok    old (1.0 s)\n",
            "",
            "no log mentions browser/old",
        ),
        (
            2,
            "  ok    old",
            "  ok    older",
            "no source holds older of browser",
        ),
        (0, "✔ done", "✖ done", "not every test passed"),
        (0, "✔ done", "﹣ done", "not every test passed"),
        (
            0,
            "ℹ tests 1",
            "ℹ tests 2",
            "1 tests found, and then `ℹ tests 2`",
        ),
        (
            0,
            "ℹ pass 1",
            "ℹ pass 0",
            "1 tests found, and then `ℹ pass 0`",
        ),
        (0, "ℹ pass 1\n", "", "a run has no total"),
        (
            1,
            "✔ a second",
            "✔ a third",
            "no source holds a third one of node",
        ),
    ] {
        assert!(said[job].contains(from), "{from}");
        whole(job, &said[job].replacen(from, to, 1));
        let told = ask().unwrap_err();
        assert!(told.contains(wanted), "{to}: {told}");
        whole(job, said[job]);
    }
    assert!(ask().is_ok());
    std::fs::remove_dir_all(root).unwrap();
}

/// The sources of this repository are read whole: nothing in them looks like a test and is none.
#[test]
fn the_tests_of_this_repository_are_all_found() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tests = found(&root).unwrap();
    let count = |kind: State| tests.iter().filter(|t| t.kind == kind).count();
    let listed = std::fs::read_to_string(root.join("lean/theorems.txt")).unwrap();
    let names = listed.lines().filter(|l| !l.starts_with(' '));
    let names = names.filter_map(|l| l.split_once(": "));
    let mut names: Vec<&str> = names.map(|(name, _)| name).collect();
    let mut models: Vec<&str> = tests
        .iter()
        .filter(|t| t.kind == State::Model)
        .map(|t| t.run.1.as_str())
        .collect();
    names.sort_unstable();
    models.sort_unstable();
    assert_eq!(models, names);
    assert!(count(State::Neighbour) > 0 && count(State::Measured) > 0);
    // Each script beside them that is started as a test has its row, and a text leads to that row.
    assert!(count(State::Published) > 70);
    for id in [
        "browser/console-scans",
        "browser/firstScan",
        "scripts/demo",
        "neighbours/console-neighbours",
    ] {
        named(&tests, id);
    }
    let evidence = Evidence {
        tests,
        ..Evidence::default()
    };
    let files = [
        "tests/console-suite.mjs",
        "tests/scanner.mjs",
        "crates/weapon/src/live.rs",
    ];
    let files = files.map(|file| ("topics/a".to_string(), file.to_string()));
    assert_eq!(
        evidence.whole_files(files.into_iter()),
        ["topics/a: `src:tests/console-suite.mjs` names no test of it, `test:` does"]
    );
    let tests = evidence.tests;
    // The source this file makes up, in its raw strings, holds none.
    assert!(!tests.iter().any(|t| t.name.ends_with("a_call_is_made")));
    // A stand-in is seen through the helpers of its own file and of another.
    for (id, kind) in [
        (
            "weapon-core/remote::tests::connects_lists_and_calls",
            State::StandIn,
        ),
        (
            "weapon-core/operations::tests::a_scan_is_planned_run_and_told",
            State::StandIn,
        ),
        (
            "weapon-core/reactor::tests::a_loop_of_events_ends",
            State::StandIn,
        ),
        (
            "weapon/react::the_command_follows_a_job_and_says_what_it_did",
            State::StandIn,
        ),
        ("weapon/arsenal::a_run_has_one_end", State::StandIn),
        (
            "weapon/passive::every_door_asks_a_lookup_that_the_operator_named",
            State::StandIn,
        ),
        (
            "weapon-arsenal/gate::tests::every_refusal_says_why_and_is_logged",
            State::Code,
        ),
        (
            "weapon-core/egress::tests::rejects_malformed_targets",
            State::Code,
        ),
        (
            "weapon/live::tests::a_script_is_run_or_saved_only_with_the_local_token",
            State::Code,
        ),
    ] {
        assert_eq!(named(&tests, id).kind, kind, "{id}");
    }
}

/// A file that the library declares for its tests alone has no line that says so itself.
#[test]
fn a_file_that_only_tests_see_is_read_whole() {
    let root = repository("whole");
    let library = root.join("crates/weapon-core/src/lib.rs");
    let text = std::fs::read_to_string(&library).unwrap();
    write(
        &library,
        &format!("{text}\n#[cfg(test)]\nmod table;\nmod open;\n"),
    );
    for file in ["table", "open"] {
        let test = "#[test]\nfn every_row_holds() {}\n";
        write(
            &root.join(format!("crates/weapon-core/src/{file}.rs")),
            test,
        );
    }
    let tests = found(&root).unwrap();
    let rows = tests.iter().filter(|t| t.name.ends_with("every_row_holds"));
    let rows: Vec<String> = rows.map(Test::id).collect();
    assert_eq!(rows, ["weapon-core/table::every_row_holds"]);
    std::fs::remove_dir_all(root).unwrap();
}
