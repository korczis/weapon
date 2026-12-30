//! What holds each rule of the project, read from the rules themselves: a rule ends with one JSON
//! block of the gates and tests that hold it. `scripts/gates/rules.mjs` judges the blocks.

use crate::read;
use crate::suites::Evidence;
use serde_json::{json, Value};
use std::path::Path;

const RULES: &str = ".ai/repo/rules/project";

/// What stands after `key: ` in a line of a front matter.
fn field(text: &str, key: &str) -> String {
    let key = format!("{key}: ");
    let line = text.lines().find_map(|l| l.trim_start().strip_prefix(&key));
    line.unwrap_or_default().to_string()
}

/// What each gate of gates.yaml holds, in its own words.
fn summary(model: &str, gate: &str) -> String {
    let own = model
        .split("\n  - id: ")
        .find(|g| g.lines().next() == Some(gate));
    field(own.unwrap_or_default(), "summary")
}

/// The end of a path that no other of the paths has: its last part, or as many as it takes.
fn short<'a>(path: &'a str, all: &[String]) -> &'a str {
    let ends = path.rmatch_indices('/').map(|(at, _)| &path[at + 1..]);
    let own = |end: &&str| {
        let same = |p: &&String| p.ends_with(&format!("/{end}")) || p == end;
        all.iter().filter(same).count() < 2
    };
    ends.into_iter().find(own).unwrap_or(path)
}

/// Every rule that says what holds it, by name; none where the repository has no rules.
pub fn held(root: &Path, evidence: &Evidence) -> Result<Vec<Value>, String> {
    let folder = root.join(RULES);
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Ok(Vec::new());
    };
    let names = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned());
    // Any version of a rule: its second one must not leave the page.
    let mut names: Vec<String> = names
        .filter(|n| n.ends_with(".md") && n != "README.md")
        .collect();
    names.sort();
    let model = read(&root.join(".ai/repo/ci/gates.yaml"))?;
    let mut out = Vec::new();
    for name in names {
        let text = read(&folder.join(&name))?;
        let Some((_, block)) = text.rsplit_once("```json\n") else {
            continue;
        };
        let block = block.split("```").next().unwrap_or_default();
        let block: Value =
            serde_json::from_str(block).map_err(|e| format!("{RULES}/{name}: {e}"))?;
        let list = |key: &str| {
            let all = block[key].as_array().into_iter().flatten();
            all.filter_map(Value::as_str)
                .map(String::from)
                .collect::<Vec<_>>()
        };
        let gates = list("gates").into_iter();
        let gates: Vec<Value> = gates
            .map(|g| json!({ "id": g, "about": summary(&model, &g) }))
            .collect();
        let mut tests = Vec::new();
        let named = list("tests");
        for test in &named {
            let (file, one) = test.split_once("::").unwrap_or((test, ""));
            let row = evidence.at(file, one)?.map(|t| t.path());
            if row.is_none() && !one.is_empty() {
                return Err(format!("{RULES}/{name}: {file} holds no test `{one}`"));
            }
            let short = short(test, &named);
            tests.push(json!({ "name": short, "file": file, "row": row }));
        }
        out.push(
            json!({ "id": name.split('.').next(), "title": field(&text, "title"),
            "about": field(&text, "statement"), "file": format!("{RULES}/{name}"),
            "gates": gates, "tests": tests }),
        );
    }
    Ok(out)
}
