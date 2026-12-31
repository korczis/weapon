//! One constructed case for each service, from the first document to the report, in both languages. What a
//! case says is data (`crates/weapon-cases/scenarios`), and here it goes through the operations of weapon.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Map, Value};
use weapon_cases::pack::PACKS;
use weapon_core::audit::Audit;
use weapon_core::operations::Desk;
use weapon_core::Config;

const LANGUAGES: [&str; 2] = ["en", "cs"];

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../weapon-cases/scenarios")
}

/// The scenario in one language: a table that holds only `en` and `cs` is a text.
fn told(value: &Value, language: &str) -> Value {
    let inside = |v: &Value| told(v, language);
    match value {
        Value::Object(all) if all.len() == 2 && LANGUAGES.iter().all(|l| all.contains_key(*l)) => {
            all[language].clone()
        }
        Value::Object(all) => {
            let all: Map<_, _> = all.iter().map(|(k, v)| (k.clone(), inside(v))).collect();
            Value::Object(all)
        }
        Value::Array(all) => all.iter().map(inside).collect(),
        other => other.clone(),
    }
}

fn scenario(service: &str, language: &str) -> Value {
    let path = folder().join(format!("{service}.toml"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    told(
        &json!(toml::from_str::<toml::Value>(&text).unwrap()),
        language,
    )
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Do the whole case and give back its id.
fn work(run: &dyn Fn(&str, Value) -> Value, service: &str, language: &str, told: &Value) -> String {
    let who = match language {
        "cs" => ["analytik", "recenzent"],
        _ => ["an analyst", "a reviewer"],
    };
    let opened = run(
        "open_case",
        json!({ "title": told["title"], "question": told["question"], "client": "Example Ltd", "service": service, "synthetic": true }),
    );
    let case = opened["case"].as_str().unwrap().to_string();
    for file in list(&told["file"]) {
        let text = file["text"].as_str().unwrap().trim_start_matches('\n');
        let media = file["media"].as_str().unwrap_or("text/plain");
        let added = run(
            "add_evidence",
            json!({ "case": case, "name": file["name"], "media": media, "source": file["source"], "acquired": file["acquired"].as_str().unwrap_or("2026-05-04"), "text": text }),
        );
        if let Some(reader) = file["reader"].as_str() {
            let events = file["events"].as_u64().unwrap_or(0);
            let read = run(
                "read_evidence",
                json!({ "case": case, "artifact": added["id"], "reader": reader, "events": events }),
            );
            assert_eq!(read["outcome"], "found", "{service}: {read}");
        }
    }
    for asked in list(&told["source"]) {
        let mut input = json!({ "case": case, "source": asked["name"], "asked": asked["asked"], "outcome": asked["outcome"],
            "at": "2026-05-04T10:00:00Z", "by": who[0], "limits": asked["limits"] });
        if asked["answers"].is_array() {
            input["answers"] = asked["answers"].clone();
        }
        run("source", input);
    }
    for one in list(&told["say"]) {
        let mut input =
            json!({ "case": case, "kind": one["kind"], "text": one["text"], "by": who[0] });
        for more in ["facts", "supports", "contradicts"] {
            if !one[more].is_null() {
                input[more] = one[more].clone();
            }
        }
        let id = run("state", input)["id"].clone();
        let mut to: Vec<_> = list(&one["to"]).filter_map(Value::as_str).collect();
        if to.is_empty() {
            to.push("confirmed");
        }
        let why = one["why"].as_str().unwrap_or(match language {
            "cs" => "porovnáno s citovanými místy",
            _ => "read against the cited places",
        });
        for to in to {
            let mut input = json!({ "case": case, "item": id, "to": to, "by": who[1], "why": why });
            if one["shows"].is_array() {
                input["supports"] = one["shows"].clone();
            }
            run("review", input);
        }
    }
    case
}

#[test]
fn every_service_has_a_case_that_goes_to_its_end() {
    let place =
        Place(std::env::temp_dir().join(format!("weapon-scenarios-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&place.0);
    std::fs::create_dir_all(&place.0).unwrap();
    let cfg = Config {
        audit_log: place.0.join("audit.jsonl"),
        ..Default::default()
    };
    let desk = Desk {
        cfg: &cfg,
        audit: Audit::new(&cfg.audit_log),
        caller: "test",
        gone: Arc::default(),
        until: None,
    };
    let run = |name: &str, input: Value| {
        let done = desk.run(name, input.clone());
        done.unwrap_or_else(|why| panic!("{name} {input}: {why}"))
    };
    let mut ends = BTreeSet::new();
    for pack in PACKS.iter() {
        for language in LANGUAGES {
            let (service, told) = (pack.id.as_str(), scenario(&pack.id, language));
            let case = work(&run, service, language, &told);
            let made = run("report", json!({ "case": case, "language": language }));
            let (text, manifest) = (made["text"].as_str().unwrap(), &made["manifest"]);
            assert_eq!(
                manifest["end"], told["end"],
                "{service}: {}",
                manifest["lacks"]
            );
            assert_eq!(manifest["lacks"], json!([]), "{service}");
            // Every step is done, those that may stay open too: the example shows the whole service.
            for step in list(&manifest["steps"]) {
                assert_eq!(step["done"], true, "{service}: {step}");
            }
            let plain: String = text.chars().filter(|c| *c != '\\').collect();
            for one in list(&told["say"]) {
                let said = one["text"].as_str().unwrap();
                assert!(
                    plain.contains(said),
                    "{service}, {language}: the report leaves out: {said}"
                );
            }
            let limits = told_limits(pack, language);
            assert!(plain.contains(limits), "{service}, {language}: {text}");
            ends.insert(manifest["end"].to_string());
            // Reading the same file again finds what is there and states nothing twice.
            for (n, file) in list(&told["file"]).enumerate() {
                if file["reader"].is_string() && n == 0 {
                    let asked = json!({ "case": case, "artifact": "a1", "reader": file["reader"], "events": 10 });
                    let again = run("read_evidence", asked);
                    assert!(list(&again["made"]).all(|m| m["again"] == true), "{again}");
                    assert_eq!(again["stated"], json!([]));
                }
            }
        }
    }
    assert_eq!(
        ends.len(),
        2,
        "some cases have an answer and some cannot have one"
    );
}

fn told_limits<'a>(pack: &'a weapon_cases::pack::Pack, language: &str) -> &'a str {
    match language {
        "cs" => &pack.limits.cs,
        _ => &pack.limits.en,
    }
}

#[test]
fn every_scenario_belongs_to_a_service_and_says_that_it_is_constructed() {
    let mut files: Vec<_> = std::fs::read_dir(folder())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let names: Vec<_> = files
        .iter()
        .map(|p| p.file_stem().unwrap().to_str().unwrap())
        .collect();
    let mut services: Vec<_> = PACKS.iter().map(|p| p.id.as_str()).collect();
    services.sort_unstable();
    assert_eq!(names, services);
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.starts_with("# Constructed."), "{}", file.display());
    }
    // The company shows a source that did not answer and a name that fits two people.
    let company = scenario("company-before-signing", "en");
    assert!(list(&company["source"]).any(|s| s["outcome"] == "unavailable"));
    assert!(list(&company["say"])
        .any(|s| s["facts"]["standing"] == "candidate" && s["to"] == json!(["undecided"])));
}
