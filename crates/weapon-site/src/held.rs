//! What holds each operation, as `scripts/gates/operations.mjs` found it: its tests at every door, its
//! benchmark, its theorems, and in both languages the reason where one is missing.

use crate::suites::Evidence;
use crate::{read, LANGS};
use serde_json::{json, Value};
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
