//! The documents say what the program does: the gate of `project.documents-follow-the-code`.
//!
//! Three kinds of statement are compared with their source. A link or a path in code marks must
//! lead somewhere. A command, an option, a recipe or a variable must exist. A list that the program
//! can print stands between `<!-- derived:NAME -->` and `<!-- /derived -->` and is written by
//! `just docs`, which runs this test with `WEAPON_DOCS=write`. No check judges prose.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use weapon_core::config::Config;
use weapon_core::operations::OPERATIONS;
use weapon_core::rhai_engine::FUNCTIONS;

/// Folders of this repository. A path in code marks that starts with one has to exist.
const FOLDERS: [&str; 13] = [
    ".ai/",
    ".github/",
    ".githooks/",
    "crates/",
    "demo/",
    "docs/",
    "examples/",
    "external/",
    "federation/",
    "lean/",
    "scripts/",
    "site/",
    "tests/",
];
/// Words that end a command inside a line of shell.
const SHELL: [&str; 6] = ["|", "&&", ";", "||", "\\", "#"];

fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    here.canonicalize().expect("the repository")
}

fn read(file: &str) -> String {
    std::fs::read_to_string(root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn said(program: &str, args: &[&str], stdin: &str) -> String {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{program}: {e}"));
    let mut pipe = child.stdin.take().expect("stdin");
    pipe.write_all(stdin.as_bytes()).expect("written");
    drop(pipe);
    let out = child.wait_with_output().expect("an answer");
    String::from_utf8(out.stdout).expect("text")
}

fn weapon(args: &[&str]) -> String {
    let all = [&["--config", "site/weapon.site.toml", "--root", "."], args].concat();
    said(env!("CARGO_BIN_EXE_weapon"), &all, "")
}

fn tracked() -> Vec<String> {
    let all = said("git", &["ls-files"], "");
    let on_disk = |f: &&str| root().join(f).is_file();
    all.lines().filter(on_disk).map(String::from).collect()
}

/// This repository's own documents. What a Majordomus pack installs is judged by its pack.
fn documents() -> Vec<String> {
    let foreign = [".ai/repo/rules/vendor/", ".ai/repo/skills/fleet-"];
    let own = |f: &String| f.ends_with(".md") && !foreign.iter().any(|p| f.starts_with(p));
    tracked().into_iter().filter(own).collect()
}

/// What exists: the commands with their options, the recipes, the variables.
struct Known {
    /// The commands of a command, such as `arsenal run`.
    below: BTreeMap<String, String>,
    commands: BTreeMap<String, String>,
    recipes: BTreeSet<String>,
    variables: BTreeSet<String>,
}

fn variables(text: &str) -> BTreeSet<String> {
    let word = |c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    let named = |w: &&str| w.starts_with("WEAPON_") && w.len() > 7 && !w.ends_with('_');
    text.split(word).filter(named).map(String::from).collect()
}

/// The commands that a help text lists, each with its own help.
fn listed(before: &[&str]) -> BTreeMap<String, String> {
    let help = |more: &[&str]| weapon(&[before, more, &["--help"]].concat());
    let all = help(&[]);
    let listed = all.split("Commands:").nth(1).unwrap_or("");
    let listed = listed.split("Options:").next().expect("their end");
    let first = |l: &str| l.strip_prefix("  ")?.split(' ').next().map(String::from);
    let names = listed.lines().filter_map(first);
    let names = names.filter(|n| !n.is_empty() && n != "help");
    names.map(|n| (n.clone(), help(&[&n]))).collect()
}

fn known() -> Known {
    let commands = listed(&[]);
    let below = commands.keys().flat_map(|c| {
        let named = move |(n, help)| (format!("{c} {n}"), help);
        listed(&[c]).into_iter().map(named)
    });
    let recipe = |l: &str| {
        let head = l.split(':').next()?.split(' ').next()?.to_string();
        let plain = head.starts_with(|c: char| c.is_ascii_lowercase());
        (plain && l.contains(':') && !l.contains(":=")).then_some(head)
    };
    let source = |f: &&String| !f.ends_with(".md");
    let text = |f: &String| std::fs::read(root().join(f)).unwrap_or_default();
    let sources = tracked();
    Known {
        below: below.collect(),
        commands,
        recipes: read("justfile").lines().filter_map(recipe).collect(),
        variables: sources
            .iter()
            .filter(source)
            .flat_map(|f| variables(&String::from_utf8_lossy(&text(f))))
            .collect(),
    }
}

/// The code of a document: every span in code marks, and every line of a shell block.
fn code(text: &str) -> Vec<String> {
    let (mut found, mut block, mut prose) = (Vec::new(), None, String::new());
    for line in text.lines() {
        let trimmed = line.trim_start();
        match (trimmed.strip_prefix("```"), &block) {
            (Some(kind), None) => block = Some(kind.to_string()),
            (Some(_), Some(_)) => block = None,
            (None, Some(kind)) if ["sh", "bash"].contains(&kind.as_str()) => {
                found.push(line.to_string())
            }
            (None, Some(_)) => {}
            (None, None) => prose.extend([line, "\n"]),
        }
    }
    // A blank line ends a paragraph, and with it a mark that was never closed.
    for part in prose.split("\n\n") {
        found.extend(part.split('`').skip(1).step_by(2).map(String::from));
    }
    found
}

fn slug(heading: &str) -> String {
    let kept = |c: &char| c.is_alphanumeric() || [' ', '-', '_'].contains(c);
    let text: String = heading.trim().to_lowercase().chars().filter(kept).collect();
    text.replace(' ', "-")
}

fn anchors(text: &str) -> BTreeSet<String> {
    let heading = |l: &str| l.starts_with('#').then(|| slug(l.trim_start_matches('#')));
    text.lines().filter_map(heading).collect()
}

/// Links that lead nowhere.
fn dead_links(file: &str, text: &str) -> Vec<String> {
    let folder = root().join(file).parent().expect("a folder").to_path_buf();
    let mut faults = Vec::new();
    for target in text.split("](").skip(1).filter_map(|t| t.split(')').next()) {
        let outside = target.contains("://") || target.starts_with("mailto:");
        if outside || target.contains(char::is_whitespace) {
            continue;
        }
        let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
        let to = if path.is_empty() {
            root().join(file)
        } else {
            folder.join(path)
        };
        if !to.exists() {
            faults.push(format!("{file}: the link `{target}` leads nowhere"));
        } else if !anchor.is_empty() && to.extension().is_some_and(|e| e == "md") {
            let there = if path.is_empty() {
                text.into()
            } else {
                std::fs::read_to_string(&to).unwrap()
            };
            if !anchors(&there).contains(anchor) {
                faults.push(format!("{file}: `{target}` names no heading"));
            }
        }
    }
    faults
}

/// A file of a submodule, which not every checkout has. The submodule itself is a folder here.
fn inside_submodule(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    parts[0] == "external" && parts.len() > 2
}

/// Paths of this repository, in code marks, that do not exist and that no build makes.
fn dead_paths(file: &str, code: &[String]) -> Vec<String> {
    let folder = root().join(file).parent().expect("a folder").to_path_buf();
    let mut faults = Vec::new();
    for word in code.iter().flat_map(|c| c.split_whitespace()) {
        let path = word.trim_matches(|c| "\"',;()".contains(c));
        let path = path.split([':', '#']).next().expect("a path");
        let ours = FOLDERS.iter().any(|f| path.starts_with(f));
        let example = path.contains(['*', '<', '{', '$', '…', '?']) || path.contains("/my-");
        if !ours || example || path.contains("...") || inside_submodule(path) {
            continue;
        }
        // A folder that is ignored is known to git only with its slash.
        let folder_too = format!("{path}/");
        let ignored = ["check-ignore", "--no-index", path, &folder_too];
        let made = || !said("git", &ignored, "").is_empty();
        if !root().join(path).exists() && !folder.join(path).exists() && !made() {
            faults.push(format!("{file}: `{path}` does not exist"));
        }
    }
    faults
}

/// Commands, options, recipes and variables that do not exist.
fn unknown_names(file: &str, text: &str, code: &[String], known: &Known) -> Vec<String> {
    let mut faults = Vec::new();
    for line in code {
        let words: Vec<&str> = line.split_whitespace().collect();
        for (at, word) in words.iter().enumerate() {
            let starts = at == 0 || SHELL.contains(&words[at - 1]);
            let end = |w: &&&str| !SHELL.contains(*w);
            let mut rest = words[at + 1..].iter().take_while(end).copied().peekable();
            if !starts {
                continue;
            }
            if *word == "just" {
                let name = rest.next().unwrap_or("");
                let plain = name.starts_with(|c: char| c.is_ascii_lowercase());
                if plain && !known.recipes.contains(name) {
                    faults.push(format!("{file}: there is no recipe `just {name}`"));
                }
            }
            if *word == "weapon" {
                while rest
                    .next_if(|w| ["--config", "--root"].contains(w))
                    .is_some()
                {
                    rest.next();
                }
                let name = rest.next().unwrap_or("");
                if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
                    continue;
                }
                let Some(mut help) = known.commands.get(name) else {
                    faults.push(format!("{file}: there is no command `weapon {name}`"));
                    continue;
                };
                if let Some(more) = rest
                    .peek()
                    .and_then(|w| known.below.get(&format!("{name} {w}")))
                {
                    help = more;
                }
                let options = rest.filter(|w| w.starts_with("--"));
                for option in options.filter(|o| !help.contains(*o)) {
                    faults.push(format!("{file}: `weapon {name}` has no option `{option}`"));
                }
            }
        }
    }
    let missing = variables(text)
        .into_iter()
        .filter(|v| !known.variables.contains(v));
    faults.extend(missing.map(|v| format!("{file}: nothing reads the variable `{v}`")));
    faults
}

/// TOML examples that the program would refuse.
fn bad_examples(file: &str, text: &str) -> Vec<String> {
    let blocks = text
        .split("```toml\n")
        .skip(1)
        .filter_map(|b| b.split("```").next());
    let refused = |b| toml::from_str::<Config>(b).err();
    let fault = |e| format!("{file}: a configuration example is refused: {e}");
    blocks.filter_map(refused).map(fault).collect()
}

/// The lists the program itself can print.
fn derived(name: &str) -> String {
    let marked = |names: Vec<String>| {
        let each: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        each.join(", ")
    };
    match name {
        "surfaces" => {
            let help = weapon(&["--help"]);
            let place = |n: &String| {
                help.find(&format!("\n  {n} "))
                    .or(help.find(&format!("\n  {n}\n")))
            };
            let mut commands: Vec<String> = known().commands.into_keys().collect();
            commands.sort_by_key(place);
            let ask = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
            let args = ["--config", "site/weapon.site.toml", "--root", ".", "mcp"];
            let answer = said(env!("CARGO_BIN_EXE_weapon"), &args, &format!("{ask}\n"));
            let answer: serde_json::Value = serde_json::from_str(answer.trim()).expect("JSON");
            let tools = answer["result"]["tools"].as_array().expect("tools");
            let tools = tools
                .iter()
                .map(|t| t["name"].as_str().expect("a name").into());
            let api: serde_json::Value = serde_json::from_str(&weapon(&["openapi"])).expect("JSON");
            let routes = api["paths"].as_object().expect("paths").keys().cloned();
            [
                "| Surface | How | Entry points |".into(),
                "| --- | --- | --- |".into(),
                format!("| CLI | `weapon <cmd>` | {} |", marked(commands)),
                format!("| MCP (stdio) | `weapon mcp` | {} |", marked(tools.collect())),
                format!(
                    "| HTTP + Swagger | `weapon serve` | {}; the page is `/swagger`, and `weapon openapi` prints the document |",
                    marked(routes.collect())
                ),
                "| Rhai editor | `weapon serve` | `/editor` in a browser, `/live` as its WebSocket |".into(),
            ]
            .join("\n")
        }
        "operations" => {
            let row = |o: &weapon_core::operations::Operation| {
                let n = o.name;
                format!("| {} | `weapon {n}` | `POST /{n}` | `weapon_{n}` | `operate(\"{n}\", #{{…}})` |", o.about)
            };
            let head = "| Operation | Command line | HTTP | MCP | Rhai |\n| --- | --- | --- | --- | --- |\n";
            let rows: Vec<String> = OPERATIONS.iter().map(row).collect();
            format!("{head}{}", rows.join("\n"))
        }
        "functions" => {
            let row = |f: &weapon_core::rhai_engine::Function| {
                format!("| `{}` | {} |", f.signature, f.about)
            };
            let head = "| Function | Does |\n| --- | --- |\n";
            let rows: Vec<String> = FUNCTIONS.iter().map(row).collect();
            format!("{head}{}", rows.join("\n"))
        }
        other => panic!("nothing derives `{other}`"),
    }
}

/// The document with every derived list written anew.
fn renewed(text: &str, derive: impl Fn(&str) -> String) -> String {
    let mut parts = text.split("<!-- derived:");
    let mut out = parts.next().expect("a start").to_string();
    for part in parts {
        let (name, rest) = part.split_once(" -->").expect("the mark ends");
        let (_, after) = rest.split_once("<!-- /derived -->").expect("the list ends");
        out += &format!(
            "<!-- derived:{name} -->\n{}\n<!-- /derived -->{after}",
            derive(name)
        );
    }
    out
}

/// Names a document has to hold, all of them, each with the place it comes from.
fn complete() -> Vec<String> {
    let names = |folder: &str, end: &str| -> Vec<String> {
        let entries = std::fs::read_dir(root().join(folder)).expect(folder);
        let name =
            |e: std::io::Result<std::fs::DirEntry>| e.unwrap().file_name().into_string().unwrap();
        entries.map(name).filter(|n| n.ends_with(end)).collect()
    };
    let modules = read(".gitmodules");
    let modules = modules
        .lines()
        .filter_map(|l| l.trim().strip_prefix("path = ").map(String::from));
    let functions = FUNCTIONS.iter().map(|f| format!("`{}(", f.name)).collect();
    let lists = |names: &[&str]| {
        names
            .iter()
            .map(|n| format!("\n<!-- derived:{n} -->"))
            .collect()
    };
    let wanted: [(&str, Vec<String>); 7] = [
        ("README.md", lists(&["surfaces", "functions"])),
        ("docs/federation.md", lists(&["operations"])),
        ("PAPER.md", names("lean/Weapon", ".lean")),
        ("PAPER.md", functions),
        ("README.md", names("crates", "")),
        ("README.md", modules.collect()),
        (
            ".ai/repo/workflows/README.md",
            names(".ai/repo/workflows", ".md"),
        ),
    ];
    let mut faults = Vec::new();
    for (file, names) in wanted {
        let text = read(file);
        let missing = names
            .iter()
            .filter(|n| *n != "README.md" && !text.contains(*n));
        faults.extend(missing.map(|n| format!("{file}: does not hold `{}`", n.trim())));
    }
    faults
}

#[test]
fn the_documents_follow_the_code() {
    let known = known();
    let write = std::env::var("WEAPON_DOCS").is_ok_and(|v| v == "write");
    let mut faults = complete();
    let documents = documents();
    assert!(
        documents.len() > 20,
        "only {} documents found",
        documents.len()
    );
    for file in &documents {
        let mut text = read(file);
        // The text about these marks shows them; a real one starts its line.
        if text.contains("\n<!-- derived:") {
            let fresh = renewed(&text, derived);
            if write {
                std::fs::write(root().join(file), &fresh).expect("written");
                text = fresh;
            } else if fresh != text {
                faults.push(format!("{file}: a derived list is stale; run `just docs`"));
            }
        }
        faults.extend(dead_links(file, &text));
        // A decision record tells what was planned on its day, so its paths and names may be gone.
        if file.starts_with("docs/adr/") {
            continue;
        }
        let code = code(&text);
        faults.extend(dead_paths(file, &code));
        faults.extend(unknown_names(file, &text, &code, &known));
        faults.extend(bad_examples(file, &text));
    }
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

#[test]
fn what_is_wrong_is_refused() {
    let known = known();
    let names = |text: &str| unknown_names("README.md", text, &code(text), &known);
    let paths = |text: &str| dead_paths("README.md", &code(text));
    assert!(
        inside_submodule("external/masscan/rust/a.rs") && !inside_submodule("external/masscan")
    );

    assert_eq!(names("`weapon conquer`").len(), 1);
    assert_eq!(names("```sh\nweapon --root . conquer x\n```").len(), 1);
    assert_eq!(names("`weapon scan masscan --plam`").len(), 1);
    assert_eq!(names("`weapon arsenal run nmap --plam`").len(), 1);
    assert_eq!(names("`weapon arsenal tools --plan`").len(), 1);
    assert_eq!(names("`weapon arsenal run nmap 192.0.2.1 --plan`").len(), 0);
    assert_eq!(names("`just conquer`").len(), 1);
    assert_eq!(names(concat!("Set WEAPON_", "CONQUER to one.")).len(), 1);
    assert_eq!(
        names("`weapon scan masscan '{}' --plan` and `just demo`, or just try").len(),
        0
    );
    assert_eq!(
        names("`weapon --root . serve | cat`, WEAPON_ROOT and `weapon.toml`").len(),
        0
    );

    assert_eq!(paths("`docs/KNOWLEDGE.md`").len(), 1);
    assert_eq!(
        paths("```sh\nbash scripts/generate-site-data\n```").len(),
        1
    );
    assert_eq!(
        paths("`docs/ARCHITECTURE.md`, `site/public/`, `crates/<name>/`").len(),
        0
    );

    assert_eq!(
        dead_links("README.md", "[a](docs/none.md) [b](#none)").len(),
        2
    );
    let good = "# One thing\n[a](docs/federation.md#a-scanner) [b](#one-thing) [c](https://a.b/c)";
    assert_eq!(dead_links("README.md", good).len(), 0);

    assert_eq!(
        bad_examples("README.md", "```toml\nroot = 1\n```\n").len(),
        1
    );
    assert_eq!(
        bad_examples("README.md", "```toml\nroot = \"a\"\n```\n").len(),
        0
    );

    let old = "a\n<!-- derived:x -->\nold\n<!-- /derived -->\nb";
    let new = "a\n<!-- derived:x -->\nnew x\n<!-- /derived -->\nb";
    assert_eq!(renewed(old, |n| format!("new {n}")), new);
}
