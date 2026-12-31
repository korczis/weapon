//! What uses a capability, read from a repository in small.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use weapon_site::suites::{found as suites, Evidence};
use weapon_site::uses::{found, way, STATES};

const FILES: [(&str, &str); 11] = [
    ("crates/weapon/notes.txt", "just alone\n"),
    (
        "justfile",
        "# All of it.\nall: \n    bash scripts/part.sh\n\n# One.\nlint option=\"\":\n    cargo clippy\n\nalone:\n    # bash scripts/idle.sh\n    echo\n",
    ),
    (
        ".ai/repo/ci/gates.yaml",
        "gates:\n  - id: clippy\n    job: rust\n    runs: cargo clippy\n    summary: no warning\n",
    ),
    (".githooks/pre-commit", "just all\n"),
    (".github/workflows/ci.yml", "run: cargo run -p tool-site\n"),
    ("scripts/part.sh", "echo part\n"),
    ("scripts/idle.sh", "# just alone\n"),
    ("scripts/gate.mjs", "export const main = 1;\n"),
    (
        "scripts/gates/uses-baseline.json",
        r#"{"entries":[{"finding":"alone","reason":"A person asks."},{"finding":"gone","reason":"x"}]}"#,
    ),
    (
        "tests/gates.test.mjs",
        "import * as gate from '../scripts/gate.mjs';\ntest('the gate refuses', () => {\n  gate.main();\n});\ntest('another', () => {\n  other();\n});\n",
    ),
    (
        "crates/weapon/tests/run.rs",
        "const BIN: &str = env!(\"CARGO_BIN_EXE_tool\");\n\n/// It answers.\n#[test]\nfn it_answers() {\n    ask(\"peer\");\n}\n",
    ),
];

fn repository(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("weapon-uses-{name}-{}", std::process::id()));
    for (path, text) in FILES {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    root
}

fn caps() -> Vec<Value> {
    let one = |(id, kind, name, source): (&str, &str, &str, &str)| json!({ "id": id, "kind": kind, "name": name, "source": source });
    [
        ("all", "just_recipe", "all", "justfile"),
        ("lint", "just_recipe", "lint", "justfile"),
        ("alone", "just_recipe", "alone", "justfile"),
        ("part", "script", "part.sh", "./scripts/part.sh"),
        ("idle", "script", "idle.sh", "./scripts/idle.sh"),
        ("gate", "script", "gate.mjs", "./scripts/gate.mjs"),
        ("tool", "cargo_bin", "tool", "crates/tool/Cargo.toml"),
        (
            "tool-site",
            "cargo_bin",
            "tool-site",
            "crates/tool-site/Cargo.toml",
        ),
        ("peer", "mcp_server", "peer", "http://127.0.0.1:1/"),
    ]
    .map(one)
    .to_vec()
}

fn read(root: &Path) -> std::collections::BTreeMap<String, Value> {
    let tests = suites(root).unwrap();
    let evidence = Evidence {
        tests,
        ..Default::default()
    };
    let rules = [
        json!({ "id": "r", "title": "No warning", "gates": [{ "id": "clippy" }] }),
        json!({ "id": "other", "title": "Else", "gates": [{ "id": "else" }] }),
    ];
    assert!(way(&evidence).is_empty(), "this one proves nothing");
    found(root, &caps(), &rules, &evidence).unwrap()
}

#[test]
fn what_uses_a_capability_is_read_from_the_files_that_name_it() {
    let root = repository("read");
    let uses = read(&root);
    let states: Vec<(&str, &str)> = uses
        .iter()
        .map(|(id, u)| (id.as_str(), u["state"].as_str().unwrap()))
        .collect();
    let wanted = [
        ("all", "in_ci"),
        ("alone", "by_hand"),
        ("gate", "tested"),
        ("idle", "by_hand"), // a comment is no use
        ("lint", "in_ci"),   // a gate runs what the recipe runs
        ("part", "through"),
        ("peer", "tested"),
        ("tool", "tested"),
        ("tool-site", "in_ci"),
    ];
    assert_eq!(states, wanted);
    assert!(states.iter().all(|(_, state)| STATES.contains(state)));
    assert_eq!(uses["lint"]["gates"][0]["id"], "clippy");
    assert_eq!(
        uses["lint"]["rules"],
        json!([{ "id": "r", "title": "No warning" }])
    );
    assert_eq!(uses["part"]["by"], json!([{ "id": "all", "name": "all" }]));
    assert_eq!(uses["all"]["files"][0]["file"], ".githooks/pre-commit");
    assert_eq!(uses["alone"]["reason"], "A person asks.");
    // The one test that calls the gate, not its neighbour; a file where no test of it names the tool.
    let tests = uses["gate"]["tests"].as_array().unwrap();
    assert_eq!(tests.len(), 1, "{tests:?}");
    assert_eq!(
        uses["tool"]["tests"],
        json!([{ "file": "crates/weapon/tests/run.rs" }])
    );
    assert_eq!(uses["peer"]["tests"][0]["about"], "It answers");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_program_names_the_capabilities_that_only_a_hand_runs() {
    let root = repository("told");
    let site = root.join("site");
    std::fs::create_dir_all(&site).unwrap();
    let list = root.join("capabilities.json");
    std::fs::write(&list, json!(caps()).to_string()).unwrap();
    let ask = || weapon_site::run(&["uses", list.to_str().unwrap(), site.to_str().unwrap()]);
    let said: Value = serde_json::from_str(&ask().unwrap()).unwrap();
    let ids: Vec<&str> = said
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["finding"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["alone", "idle"]);
    std::fs::remove_file(root.join(".ai/repo/ci/gates.yaml")).unwrap();
    assert!(ask().unwrap_err().contains("gates.yaml"));
    std::fs::write(&list, "no list").unwrap();
    assert!(ask().unwrap_err().contains("capabilities.json"));
    std::fs::remove_dir_all(root).unwrap();
}
