//! What uses each capability of the repository, read from the files that name it: the gates, the hooks and
//! the workflows, the other capabilities, the rules and the tests. Nobody types a list for the site.
//!
//! A name in a comment is no use. `scripts/gates/uses.mjs` refuses a capability that nothing runs.

use crate::read;
use crate::suites::{Evidence, Test};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// The proofs and measurements of the way that every capability is found and run.
const WAY: [&str; 4] = [
    "proofs/allowed_iff",
    "proofs/default_exec_off",
    "proofs/empty_token_blocks",
    "benchmarks/discover_50_crates",
];

/// How far a capability is held, the strongest first. The words stand under `[uses.states]`.
pub const STATES: [&str; 4] = ["tested", "in_ci", "through", "by_hand"];

/// A gate of gates.yaml.
struct Gate {
    id: String,
    job: String,
    runs: String,
    summary: String,
}

/// One capability as others name it.
struct Named<'a> {
    id: &'a str,
    kind: &'a str,
    name: &'a str,
    /// Its script, from the root; empty where a capability is no file of its own.
    file: &'a str,
    /// What it runs, without comments.
    body: String,
}

/// Whether `text` holds `name` as a word of its own.
fn holds(text: &str, name: &str) -> bool {
    let inside = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(inside) && !after.is_some_and(inside)
    })
}

/// Whether `name` stands in `text` with nothing more behind it: `-p weapon` is not `-p weapon-site`.
fn ends(text: &str, name: &str) -> bool {
    let more = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    text.match_indices(name)
        .any(|(at, _)| !text[at + name.len()..].chars().next().is_some_and(more))
}

/// The lines that do something: without those that are a comment as a whole.
fn code(text: &str) -> String {
    let says = |l: &&str| !["#", "//"].iter().any(|c| l.trim_start().starts_with(c));
    text.lines()
        .filter(says)
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The lines of a recipe.
fn recipe(justfile: &str, name: &str) -> String {
    let head = |l: &&str| {
        let rest = l.strip_prefix(name);
        rest.is_some_and(|r| r.starts_with(':') || (r.starts_with(' ') && r.contains(':')))
    };
    let mut lines = justfile.lines().skip_while(|l| !head(l)).skip(1);
    let own: Vec<&str> = lines
        .by_ref()
        .take_while(|l| l.is_empty() || l.starts_with(' '))
        .collect();
    code(&own.join("\n"))
}

fn gates(text: &str) -> Vec<Gate> {
    let field = |gate: &str, key: &str| {
        let key = format!("{key}: ");
        let line = gate.lines().find_map(|l| l.trim_start().strip_prefix(&key));
        line.unwrap_or_default().to_string()
    };
    let all = text.split("\n  - id: ").skip(1);
    all.map(|g| Gate {
        id: g.lines().next().unwrap_or_default().to_string(),
        job: field(g, "job"),
        runs: field(g, "runs"),
        summary: field(g, "summary"),
    })
    .collect()
}

impl Named<'_> {
    /// Whether a text that runs something runs this.
    fn run_by(&self, text: &str) -> bool {
        match self.kind {
            "just_recipe" => holds(text, &format!("just {}", self.name)),
            "cargo_bin" => ["--bin ", "-p ", "BIN_EXE_", "debug/", "release/"]
                .iter()
                .any(|by| ends(text, &format!("{by}{}", self.name))),
            "mcp_server" => text.contains(&format!("\"{}\"", self.name)),
            _ => holds(text, self.file.rsplit('/').next().unwrap_or_default()),
        }
    }

    /// Whether a gate runs what this recipe runs.
    fn same_as(&self, gate: &Gate) -> bool {
        let lines = self.body.lines().map(str::trim).filter(|l| !l.is_empty());
        self.kind == "just_recipe" && lines.into_iter().any(|l| gate.runs.contains(l))
    }
}

/// Every file under a folder with one of these endings, as path and code.
fn under(
    root: &Path,
    at: &str,
    ends: &[&str],
    out: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let Ok(entries) = std::fs::read_dir(root.join(at)) else {
        return Ok(());
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in names {
        let path = format!("{at}/{name}");
        if root.join(&path).is_dir() {
            under(root, &path, ends, out)?;
        } else if ends.iter().any(|e| name.ends_with(e)) {
            out.push((path.clone(), code(&read(&root.join(&path))?)));
        }
    }
    Ok(())
}

/// The name that a test script gives a module it imports, as `import * as papers from '…/papers.mjs'`.
fn alias<'a>(text: &'a str, file: &str) -> Option<&'a str> {
    let line = text
        .lines()
        .find(|l| l.starts_with("import * as ") && l.contains(&format!("/{file}'")))?;
    line.split(' ').nth(3)
}

/// The tests of one file that name the capability in their own lines, or none where only the file does.
fn tests<'a>(cap: &Named, file: &str, text: &str, all: &'a [Test]) -> Vec<&'a Test> {
    let name = cap.file.rsplit('/').next().unwrap_or_default();
    let module = alias(text, name).map(|a| format!("{a}."));
    let lines: Vec<&str> = text.lines().collect();
    let own: Vec<&Test> = all.iter().filter(|t| t.file == file).collect();
    let names = |t: &&&Test| {
        let next = own.iter().map(|o| o.line).filter(|l| *l > t.line).min();
        let to = next.map_or(lines.len(), |l| l - 1).min(lines.len());
        let body = lines[(t.line - 1).min(to)..to].join("\n");
        cap.run_by(&body) || module.as_ref().is_some_and(|m| body.contains(m))
    };
    own.iter().filter(names).copied().collect()
}

/// What uses each capability, by its id.
pub fn found(
    root: &Path,
    caps: &[Value],
    rules: &[Value],
    evidence: &Evidence,
) -> Result<BTreeMap<String, Value>, String> {
    let text = |path: &str| read(&root.join(path)).unwrap_or_default();
    let (justfile, gates) = (text("justfile"), gates(&text(".ai/repo/ci/gates.yaml")));
    let part = |c: &'_ Value, key: &str| c[key].as_str().unwrap_or_default().to_string();
    let parts: Vec<[String; 4]> = caps
        .iter()
        .map(|c| ["id", "kind", "name", "source"].map(|k| part(c, k)))
        .collect();
    let all: Vec<Named> = parts
        .iter()
        .map(|[id, kind, name, source]| {
            let file = source.strip_prefix("./").unwrap_or_default();
            let file = if kind == "script" { file } else { "" };
            let body = match kind.as_str() {
                "just_recipe" => recipe(&justfile, name),
                "script" => code(&text(file)),
                _ => String::new(),
            };
            Named {
                id,
                kind,
                name,
                file,
                body,
            }
        })
        .collect();
    let mut automatic = Vec::new();
    under(root, ".githooks", &[""], &mut automatic)?;
    under(root, ".github/workflows", &[".yml"], &mut automatic)?;
    let mut tested = Vec::new();
    for (at, ends) in [("tests", [".mjs"]), ("demo", [".sh"])] {
        under(root, at, &ends, &mut tested)?;
    }
    under(root, "crates", &[".rs"], &mut tested)?;
    tested.retain(|(file, _)| evidence.tests.iter().any(|t| t.file == *file));
    let whole: BTreeMap<&str, String> = tested
        .iter()
        .map(|(file, _)| (file.as_str(), text(file)))
        .collect();

    let mut out = BTreeMap::new();
    for cap in &all {
        let runs = |g: &&Gate| cap.run_by(&g.runs) || cap.same_as(g);
        let mine: Vec<&Gate> = gates.iter().filter(runs).collect();
        let by: Vec<Value> = all
            .iter()
            .filter(|o| o.id != cap.id && cap.run_by(&o.body))
            .map(|o| json!({ "id": o.id, "name": o.name }))
            .collect();
        let files = automatic.iter().filter(|(_, text)| cap.run_by(text));
        let files: Vec<Value> = files.map(|(file, _)| json!({ "file": file })).collect();
        let mut rows = Vec::new();
        for (file, code) in &tested {
            let named = tests(cap, file, &whole[file.as_str()], &evidence.tests);
            rows.extend(named.iter().map(|t| {
                json!({ "name": t.name, "about": t.about, "state": t.state.key(), "path": t.path() })
            }));
            if named.is_empty() && cap.run_by(code) {
                rows.push(json!({ "file": file }));
            }
        }
        let holds = |r: &&Value| {
            let own = r["gates"].as_array().into_iter().flatten();
            own.into_iter()
                .any(|g| mine.iter().any(|m| g["id"] == m.id))
        };
        let state = match (rows.is_empty(), mine.is_empty() && files.is_empty()) {
            (false, _) => "tested",
            (true, false) => "in_ci",
            _ => "by_hand",
        };
        let mine: Vec<Value> = mine
            .iter()
            .map(|g| json!({ "id": g.id, "job": g.job, "about": g.summary }))
            .collect();
        let rules = rules.iter().filter(holds);
        let rules: Vec<Value> = rules
            .map(|r| json!({ "id": r["id"], "title": r["title"] }))
            .collect();
        out.insert(
            cap.id.to_string(),
            json!({ "gates": mine, "files": files, "by": by, "rules": rules, "tests": rows, "state": state }),
        );
    }
    let listed: Value =
        serde_json::from_str(&text("scripts/gates/uses-baseline.json")).unwrap_or_default();
    for one in listed["entries"].as_array().into_iter().flatten() {
        let id = part(one, "finding");
        out.entry(id)
            .and_modify(|u: &mut Value| u["reason"] = one["reason"].clone());
    }
    // What a held one runs is run with it, however long the chain is.
    loop {
        let held = |id: &Value| out[id.as_str().unwrap_or_default()]["state"] != "by_hand";
        let through = |u: &Value| {
            u["by"]
                .as_array()
                .is_some_and(|b| b.iter().any(|b| held(&b["id"])))
        };
        let more: Vec<String> = out
            .iter()
            .filter(|(_, u)| u["state"] == "by_hand" && through(u))
            .map(|(id, _)| id.clone())
            .collect();
        if more.is_empty() {
            return Ok(out);
        }
        for id in more {
            out.entry(id).and_modify(|u| u["state"] = json!("through"));
        }
    }
}

/// The proofs and the measurement of the way that every capability shares.
pub fn way(evidence: &Evidence) -> Vec<&Test> {
    let one = |id: &&str| evidence.tests.iter().find(|t| t.id() == *id);
    WAY.iter().filter_map(one).collect()
}
