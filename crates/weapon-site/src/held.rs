//! What holds each operation, as `scripts/gates/operations.mjs` found it: its tests at every door, its
//! benchmark, its theorems, and in both languages the reason where one is missing. From the same list, what
//! each service of a case rests on.

use crate::project::REPO;
use crate::suites::Evidence;
use crate::{read, LANGS};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Beside the texts of the site. The gate writes it and refuses a stale one.
const FILE: &str = "operations.json";
const DOORS: [&str; 4] = ["command", "http", "mcp", "rhai"];

/// The table for one language, with the place of each row that it leads to; empty for a site without one.
/// What is missing is an empty text, because a page carries it as TOML, which has no null.
pub fn operations(site: &Path, evidence: &Evidence, lang: usize) -> Result<Value, String> {
    let path = site.join(FILE);
    if !path.exists() {
        return Ok(json!({}));
    }
    let all: Value = serde_json::from_str(&read(&path)?).map_err(|e| format!("{FILE}: {e}"))?;
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    // A name that leads nowhere is a stale list, or a program of another day.
    let row = |file: &str, name: &str| -> Result<String, String> {
        let found = evidence.at(file, name)?;
        let found = found.ok_or_else(|| format!("{FILE}: {file} holds no test `{name}`"))?;
        Ok(found.path())
    };
    let theorem = |name: &Value| -> Result<Value, String> {
        let name = text(name);
        let found = evidence
            .tests
            .iter()
            .find(|t| t.suite == "proofs" && t.name == name.trim_start_matches("Weapon."));
        let found = found.ok_or_else(|| format!("{FILE}: no theorem `{name}`"))?;
        Ok(json!({ "name": found.name, "about": found.about, "path": found.path() }))
    };
    let theorems = |names: &Value| {
        list(names)
            .iter()
            .map(theorem)
            .collect::<Result<Vec<_>, _>>()
    };
    let mut rows = Vec::new();
    for one in list(&all["operations"]) {
        let name = text(&one["name"]);
        let known = evidence.operations.iter().find(|o| o.name == name);
        let known = known.ok_or_else(|| format!("{FILE}: weapon has no operation `{name}`"))?;
        let why = |cell: &str| text(&all["reasons"][format!("{name}.{cell}")][LANGS[lang].0]);
        let mut doors = Vec::new();
        for door in DOORS {
            let tests = list(&one[door]);
            let first = tests.first();
            let first = first.map(|t| row(&text(&t["file"]), &text(&t["name"])));
            let first = first.transpose()?.unwrap_or_default();
            doors.push(
                json!({ "tests": tests.len(), "path": first, "why": why(door),
                "neighbours": tests.iter().all(|t| t["neighbours"] == true) }),
            );
        }
        let mut benches = Vec::new();
        for bench in list(&one["benchmark"]) {
            let name = text(&bench["name"]);
            benches.push(json!({ "path": row(&text(&bench["file"]), &name)?, "name": name }));
        }
        rows.push(
            json!({ "name": name, "command": one["command"], "path": format!("api/#{}", known.anchor),
            "doors": doors, "benchmark": benches, "no_benchmark": why("benchmark"),
            "theorems": theorems(&one["theorems"])?, "no_theorem": why("theorems") }),
        );
    }
    Ok(json!({ "rows": rows, "every": theorems(&all["every"])? }))
}

/// The packs of the services, and one constructed case for each.
const PACKS: &str = "crates/weapon-cases/packs";
const SCENARIOS: &str = "crates/weapon-cases/scenarios";
/// The test that takes every constructed case to its end.
const PROOF: (&str, &str) = (
    "crates/weapon-core/tests/scenarios.rs",
    "every_service_has_a_case_that_goes_to_its_end",
);

/// What each service rests on, in one language: the operations it cannot do without and those that only
/// help, who gives the answers, its constructed case and how it ends. `table` is what [`operations`] gave.
/// A service with an operation that no test asks for at some door, and that gives no reason, stops the build.
pub fn services(
    root: &Path,
    evidence: &Evidence,
    table: &Value,
    lang: usize,
) -> Result<Value, String> {
    let folder = root.join(PACKS);
    let rows = table["rows"].as_array().cloned().unwrap_or_default();
    // A site without the list of operations, or without services, has nothing to show here.
    if rows.is_empty() || !folder.exists() {
        return Ok(json!({}));
    }
    let held: BTreeMap<&str, &Value> = rows
        .iter()
        .filter_map(|o| Some((o["name"].as_str()?, o)))
        .collect();
    let proof = evidence.at(PROOF.0, PROOF.1)?;
    let proof = proof.ok_or_else(|| format!("{}: no test `{}`", PROOF.0, PROOF.1))?;
    let files = std::fs::read_dir(&folder).map_err(|e| format!("{PACKS}: {e}"))?;
    let mut ids: Vec<String> = files
        .filter_map(|f| f.ok()?.path().file_stem()?.to_str().map(Into::into))
        .collect();
    ids.sort();
    let mut out = Vec::new();
    for id in ids {
        let [pack, case] = [PACKS, SCENARIOS].map(|at| {
            let at = format!("{at}/{id}.toml");
            let text = read(&root.join(&at))?;
            let table: toml::Table = text.parse().map_err(|e| format!("{at}: {e}"))?;
            Ok::<_, String>(json!(table))
        });
        let (pack, case) = (pack?, case?);
        let named = |which: &str| {
            let names = pack[which].as_array().into_iter().flatten();
            let one = |name: &Value| {
                let name = name.as_str().unwrap_or_default();
                let held = held.get(name);
                let held =
                    held.ok_or_else(|| format!("{PACKS}/{id}.toml: no operation `{name}`"))?;
                let doors = held["doors"].as_array().into_iter().flatten();
                match doors
                    .zip(DOORS)
                    .find(|(d, _)| d["path"] == "" && d["why"] == "")
                {
                    Some((_, door)) => Err(format!("{id}: no test asks for `{name}`, {door}")),
                    None => Ok(json!({ "name": name, "path": held["path"] })),
                }
            };
            names.map(one).collect::<Result<Vec<_>, String>>()
        };
        let list = |of: &Value, what: &str| of[what].as_array().cloned().unwrap_or_default();
        let mut readers: Vec<Value> = list(&case, "file")
            .iter()
            .filter(|f| f["reader"].is_string())
            .map(|f| f["reader"].clone())
            .collect();
        readers.sort_by_key(Value::to_string);
        readers.dedup();
        let (needs, registers) = (list(&pack, "needs"), list(&pack, "register").len());
        out.push(json!({
            "id": id, "version": pack["version"], "title": pack["title"][LANGS[lang].0],
            "question": pack["question"][LANGS[lang].0],
            "required": named("needs")?, "optional": named("helps")?, "readers": readers,
            "registers": registers,
            // Asked by a person, and the pack names none of them.
            "sources": registers == 0 && needs.contains(&json!("source")),
            "case": case["title"][LANGS[lang].0], "end": case["end"],
            "case_url": format!("{REPO}/blob/main/{SCENARIOS}/{id}.toml"),
        }));
    }
    Ok(json!({ "rows": out, "proof": proof.path() }))
}
