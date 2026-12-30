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
        let mut after = line.split("/Users/").skip(1);
        after.any(|rest| rest.starts_with(char::is_lowercase))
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
