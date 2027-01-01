//! The table of the operations: what the gate found leads to a row of this site, or the build stops.

use std::path::Path;

use serde_json::{json, Value};
use weapon_site::held::{operations, services};
use weapon_site::suites::{found, Evidence, Operation};

fn evidence(root: &Path, names: &[&str]) -> Evidence {
    let one = |name: &&str| Operation {
        name: name.to_string(),
        anchor: format!("post-{name}"),
        tool: format!("weapon_{name}"),
    };
    Evidence {
        tests: found(root).unwrap(),
        operations: names.iter().map(one).collect(),
        ..Evidence::default()
    }
}

#[test]
fn every_operation_of_this_repository_leads_to_what_holds_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kept = std::fs::read_to_string(root.join("site/operations.json")).unwrap();
    let kept: Value = serde_json::from_str(&kept).unwrap();
    let all = kept["operations"].as_array().unwrap().iter();
    let names: Vec<_> = all.map(|o| o["name"].as_str().unwrap()).collect();
    let evidence = evidence(&root, &names);
    let [en, cs] = [0, 1].map(|lang| operations(&root.join("site"), &evidence, lang).unwrap());
    assert_eq!(en["rows"].as_array().unwrap().len(), names.len());
    assert!(!en["every"].as_array().unwrap().is_empty());
    for (one, other) in en["rows"]
        .as_array()
        .unwrap()
        .iter()
        .zip(cs["rows"].as_array().unwrap())
    {
        assert!(
            one["path"].as_str().unwrap().starts_with("api/#post-"),
            "{one}"
        );
        for (cell, why) in [("benchmark", "no_benchmark"), ("theorems", "no_theorem")] {
            // Either something stands there, or its reason, and that in the language of the reader.
            assert_eq!(one[cell] == json!([]), one[why] != "", "{one}");
            assert!(one[why] == "" || one[why] != other[why], "{one}");
        }
        for door in one["doors"].as_array().unwrap() {
            let leads = door["path"]
                .as_str()
                .is_some_and(|p| p.starts_with("tests/"));
            assert!(leads || door["why"] != "", "{one}");
        }
    }
}

#[test]
fn a_list_that_names_what_is_gone_stops_the_build() {
    let root = std::env::temp_dir().join(format!("weapon-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("crates/weapon-core/tests")).unwrap();
    let file = "crates/weapon-core/tests/a.rs";
    std::fs::write(root.join(file), "#[test]\nfn there() {}\n").unwrap();
    let evidence = evidence(&root, &["look"]);
    let told = |all: Value| {
        std::fs::write(root.join("operations.json"), all.to_string()).unwrap();
        operations(&root, &evidence, 0)
    };
    // A site without the list has no table.
    assert_eq!(operations(&root, &evidence, 0), Ok(json!({})));
    let door = |name: &str| json!([{ "file": file, "name": name, "neighbours": false }]);
    let good = told(json!({ "operations": [{ "name": "look", "http": door("there") }] })).unwrap();
    assert_eq!(
        good["rows"][0]["doors"][1]["path"],
        "tests/weapon-core/#a::there"
    );
    assert_eq!(good["rows"][0]["doors"][0]["path"], "");
    for (all, wanted) in [
        (
            json!({ "operations": [{ "name": "gone" }] }),
            "no operation `gone`",
        ),
        (
            json!({ "operations": [{ "name": "look", "mcp": door("lost") }] }),
            "no test `lost`",
        ),
        (
            json!({ "operations": [{ "name": "look", "benchmark": door("slow") }] }),
            "no test `slow`",
        ),
        (
            json!({ "operations": [{ "name": "look", "theorems": ["Weapon.x"] }] }),
            "no theorem `Weapon.x`",
        ),
        (json!({ "every": ["Weapon.y"] }), "no theorem `Weapon.y`"),
    ] {
        let why = told(all).unwrap_err();
        assert!(why.contains(wanted), "{why}");
    }
    std::fs::write(root.join("operations.json"), "{").unwrap();
    assert!(operations(&root, &evidence, 0)
        .unwrap_err()
        .starts_with("operations.json: "));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn every_service_rests_on_operations_that_every_door_has() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kept = std::fs::read_to_string(root.join("site/operations.json")).unwrap();
    let kept: Value = serde_json::from_str(&kept).unwrap();
    let all = kept["operations"].as_array().unwrap().iter();
    let names: Vec<_> = all.map(|o| o["name"].as_str().unwrap()).collect();
    let evidence = evidence(&root, &names);
    let told = [0, 1].map(|lang| {
        let table = operations(&root.join("site"), &evidence, lang).unwrap();
        services(&root, &evidence, &table, lang).unwrap()
    });
    let [en, cs] = told.each_ref().map(|t| t["rows"].as_array().unwrap());
    let packs = std::fs::read_dir(root.join("crates/weapon-cases/packs")).unwrap();
    assert_eq!(en.len(), packs.count());
    assert!(told[0]["proof"]
        .as_str()
        .unwrap()
        .starts_with("tests/weapon-core/#"));
    for (one, other) in en.iter().zip(cs) {
        assert_eq!(one["id"], other["id"]);
        assert!(
            one["question"] != other["question"] && one["case"] != other["case"],
            "{one}"
        );
        assert!(one["required"].as_array().unwrap().len() > 5, "{one}");
        assert!(
            ["answered", "cannot_decide"].contains(&one["end"].as_str().unwrap()),
            "{one}"
        );
        assert!(
            one["case_url"].as_str().unwrap().ends_with(".toml"),
            "{one}"
        );
    }
    let of = |id: &str| en.iter().find(|s| s["id"] == id).unwrap();
    assert_eq!(of("taken-over-account")["readers"], json!(["okta"]));
    assert_eq!(of("critical-supplier")["optional"][0]["name"], "call");
    assert_eq!(of("before-marriage")["registers"], 20);
    assert_eq!(of("before-marriage")["sources"], false);
    assert_eq!(of("company-before-signing")["sources"], true);
}

#[test]
fn a_service_that_rests_on_nothing_stops_the_build() {
    let root = std::env::temp_dir().join(format!("weapon-rests-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let write = |file: &str, text: &str| {
        let file = root.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    let proof = "crates/weapon-core/tests/scenarios.rs";
    write(proof, "#[test]\nfn another() {}\n");
    let door = |path: &str, why: &str| json!({ "path": path, "why": why });
    let table = |mcp: Value| {
        let doors = json!([door("a", ""), door("b", ""), mcp, door("", "a reason")]);
        json!({ "rows": [{ "name": "look", "path": "api/#look", "doors": doors }] })
    };
    let told = |mcp: Value| services(&root, &evidence(&root, &[]), &table(mcp), 0);
    // A site without services has no such list.
    assert_eq!(told(door("c", "")), Ok(json!({})));
    let pack = |needs: &str| {
        let text = format!(
            "version = 1\nneeds = ['{needs}']\ntitle = {{ en = 'T' }}\nquestion = {{ en = 'Q' }}"
        );
        write("crates/weapon-cases/packs/one.toml", &text);
    };
    pack("look");
    assert!(told(door("c", ""))
        .unwrap_err()
        .contains("no test `every_service"));
    write(
        proof,
        "#[test]\nfn every_service_has_a_case_that_goes_to_its_end() {}\n",
    );
    assert!(told(door("c", ""))
        .unwrap_err()
        .contains("scenarios/one.toml"));
    write("crates/weapon-cases/scenarios/one.toml", "title = ");
    assert!(told(door("c", ""))
        .unwrap_err()
        .contains("scenarios/one.toml: "));
    write(
        "crates/weapon-cases/scenarios/one.toml",
        "end = 'answered'\ntitle = { en = 'C' }",
    );
    let good = told(door("c", "")).unwrap();
    assert_eq!(good["rows"][0]["required"][0]["path"], "api/#look");
    assert_eq!(good["rows"][0]["optional"], json!([]));
    assert_eq!(
        told(door("", "")).unwrap_err(),
        "one: no test asks for `look`, mcp"
    );
    pack("gone");
    assert!(told(door("c", ""))
        .unwrap_err()
        .contains("no operation `gone`"));
    // A folder that cannot be read is told, and not shown as a site without services.
    std::fs::remove_dir_all(root.join("crates/weapon-cases/packs")).unwrap();
    write("crates/weapon-cases/packs", "");
    assert!(told(door("c", "")).unwrap_err().contains("packs: "));
    std::fs::remove_dir_all(root).unwrap();
}
