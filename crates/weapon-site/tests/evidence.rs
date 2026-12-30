//! What was tested: the tests as the sources name them, and how they ended as the logs tell it.

use std::path::{Path, PathBuf};
use weapon_site::results::{join, JOBS};
use weapon_site::suites::{found, Evidence, State, Test};

const COMMIT: &str = "0123456789012345678901234567890123456789";

/// A repository in small: one thing of each kind that has to be read.
const FILES: [(&str, &str); 10] = [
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
        "#!/usr/bin/env node\n// Every case\n// of the gate. See README.md.\nimport 'node:fs';\n",
    ),
    (
        "docs/experiments/log/lines.mjs",
        "// Which calls leave a line.\n// Usage: node lines.mjs\nexport const a = 1;\n",
    ),
    (
        "docs/experiments/log/tree.shared.mjs",
        "// Shared.\nexport const a = 1;\n",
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
const NEIGHBOURS: &str = "     Running tests/scope.rs (target/debug/deps/scope-0b)

running 1 test
test the_real_one_refuses ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 2.50s
";
const LEAN: &str = "Build completed\n2 theorems, all from Lean's own axioms\nrefused: a sorry\n";
const EXPERIMENTS: &str = "== docs/experiments/gate/run.mjs\nfine\npassed: docs/experiments/gate/run.mjs in 3s
== docs/experiments/log/lines.mjs\npassed: docs/experiments/log/lines.mjs in 0s\n2 experiments, 0 failed\n";

fn repository(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("weapon-evidence-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (file, text) in FILES {
        write(&root.join(file), text);
    }
    for (job, said) in JOBS.iter().zip([RUST, NEIGHBOURS, LEAN, EXPERIMENTS]) {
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
    ] {
        assert_eq!(about(id), (wanted.to_string(), line, kind), "{id}");
    }
    assert_eq!(tests.len(), 13);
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
            "experiments"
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
    assert_eq!(
        took("weapon-core/doc::Right::1"),
        None,
        "the time is of two tests"
    );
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
fn a_text_leads_to_the_tests_it_names() {
    let root = repository("linked");
    let evidence = Evidence {
        tests: found(&root).unwrap(),
        known: None,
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
