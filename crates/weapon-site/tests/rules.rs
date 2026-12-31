//! The page of the rules: each rule of this repository with the gates and tests that hold it.

use std::path::Path;
use weapon_site::suites::{found, Evidence};
use weapon_site::{rules, suites};

#[test]
fn every_rule_of_this_repository_is_shown_with_what_holds_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let evidence = Evidence {
        tests: found(&root).unwrap(),
        ..Evidence::default()
    };
    let all = rules::held(&root, &evidence).unwrap();
    let files = std::fs::read_dir(root.join(".ai/repo/rules/project")).unwrap();
    let names = files.flatten().map(|f| f.file_name());
    let names = names.filter(|n| n != "README.md");
    assert_eq!(all.len(), names.count());
    for rule in &all {
        assert!(
            rule["title"].as_str().is_some_and(|t| !t.is_empty()),
            "{rule}"
        );
        assert!(
            rule["about"].as_str().is_some_and(|t| !t.is_empty()),
            "{rule}"
        );
        let gates = rule["gates"].as_array().unwrap();
        assert!(gates.iter().all(|g| g["about"] != ""), "{rule}");
        assert!(!gates.is_empty() && !rule["tests"].as_array().unwrap().is_empty());
    }
    let tests = all.iter().flat_map(|r| r["tests"].as_array().unwrap());
    let rows = tests.filter(|t| {
        t["row"]
            .as_str()
            .is_some_and(|r| r.starts_with("tests/weapon"))
    });
    assert!(
        rows.count() > 10,
        "the tests of the rules lead to their rows"
    );
}

#[test]
fn a_test_is_found_by_its_file_and_name_and_only_when_it_is_the_one() {
    let test = |file: &str, name: &str| suites::Test {
        suite: "weapon".into(),
        name: name.into(),
        about: "It holds.".into(),
        note: None,
        file: file.into(),
        line: 7,
        run: ("weapon".into(), name.into()),
        kind: suites::State::Code,
        state: suites::State::Code,
        took: None,
        why: None,
    };
    let tests = vec![
        test("a.rs", "a::one"),
        test("a.rs", "b::two"),
        test("a.rs", "c::two"),
    ];
    let evidence = Evidence {
        tests,
        ..Evidence::default()
    };
    let one = evidence.at("a.rs", "one").unwrap().unwrap();
    assert_eq!(one.path(), "tests/weapon/#a::one");
    assert_eq!(evidence.at("a.rs", "ne"), Ok(None));
    assert_eq!(evidence.at("a.rs", ""), Ok(None));
    assert!(evidence.at("a.rs", "two").unwrap_err().contains("2 tests"));

    let root = std::env::temp_dir().join(format!("weapon-rules-{}", std::process::id()));
    let folder = root.join(".ai/repo/rules/project");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(root.join(".ai/repo/ci")).unwrap();
    std::fs::write(root.join(".ai/repo/ci/gates.yaml"), "gates:\n").unwrap();
    std::fs::write(folder.join("a.v1.md"), "title: A\n").unwrap();
    assert_eq!(rules::held(&root, &evidence), Ok(vec![]));
    std::fs::write(folder.join("a.v1.md"), "```json\n{\n```\n").unwrap();
    assert!(rules::held(&root, &evidence)
        .unwrap_err()
        .contains("a.v1.md"));
    // A rule that names a test which is gone has no silent gap, and its second version stays.
    std::fs::remove_file(folder.join("a.v1.md")).unwrap();
    std::fs::write(folder.join("README.md"), "```json\n{\n```\n").unwrap();
    let rule = |test: &str| {
        let text = format!("title: A\n```json\n{{ \"tests\": [\"{test}\"] }}\n```\n");
        std::fs::write(folder.join("a.v2.md"), text).unwrap();
        rules::held(&root, &evidence)
    };
    let all = rule("a.rs::one").unwrap();
    assert_eq!((&all[0]["id"], all.len()), (&"a".into(), 1));
    assert_eq!(all[0]["tests"][0]["row"], "tests/weapon/#a::one");
    assert!(rule("a.rs::gone").unwrap_err().contains("no test `gone`"));
    assert_eq!(
        rule("a.mjs").unwrap()[0]["tests"][0]["row"],
        serde_json::Value::Null
    );
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(rules::held(&root, &evidence), Ok(vec![]));
}
