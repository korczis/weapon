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
use std::sync::OnceLock;

use weapon_core::audit::After;
use weapon_core::config::Config;
use weapon_core::operations::OPERATIONS;
use weapon_core::rhai_engine::FUNCTIONS;

/// The repository of the run. Cargo names it when the test starts: a path from compile time would be
/// another worktree's when two share one target directory.
fn root() -> PathBuf {
    let here = std::env::var("CARGO_MANIFEST_DIR").expect("run by cargo");
    let here = Path::new(&here).join("../..");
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

/// What git tracks, files and submodules, with the folders above them.
fn listed() -> &'static BTreeSet<String> {
    static LISTED: OnceLock<BTreeSet<String>> = OnceLock::new();
    LISTED.get_or_init(|| {
        let all = said("git", &["ls-files", "-z"], "");
        let above = |f: &str| -> Vec<String> {
            let all = Path::new(f).ancestors();
            all.filter_map(|p| p.to_str().map(String::from)).collect()
        };
        all.split('\0').flat_map(above).collect()
    })
}

fn tracked() -> impl Iterator<Item = String> {
    let on_disk = |f: &&String| root().join(f).is_file();
    listed().iter().filter(on_disk).cloned()
}

/// `path`, written in the folder `from`, as a path of the repository. A leading slash is its root.
fn placed(from: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = from.split('/').filter(|p| !p.is_empty()).collect();
    if path.starts_with('/') {
        parts.clear();
    }
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()?),
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

/// Asked of git, letter by letter: a Mac's disk also finds a name in the wrong case.
fn exists(path: &str) -> bool {
    listed().contains(path) && root().join(path).exists()
}

fn folder_of(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// This repository's own documents. What a Majordomus pack installs is judged by its pack.
fn documents() -> Vec<String> {
    let foreign = [".ai/repo/rules/vendor/", ".ai/repo/skills/fleet-"];
    let own = |f: &String| f.ends_with(".md") && !foreign.iter().any(|p| f.starts_with(p));
    tracked().filter(own).collect()
}

/// What exists: the commands with their options, the recipes, the variables.
struct Known {
    /// The commands of a command, such as `arsenal run`.
    below: BTreeMap<String, String>,
    help: String,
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
fn helps(before: &[&str]) -> BTreeMap<String, String> {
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
    let help = weapon(&["--help"]);
    let commands = helps(&[]);
    let below = commands.keys().flat_map(|c| {
        let named = move |(n, help)| (format!("{c} {n}"), help);
        helps(&[c]).into_iter().map(named)
    });
    let recipe = |l: &str| {
        let head = l.split(':').next()?.split(' ').next()?.to_string();
        let plain = head.starts_with(|c: char| c.is_ascii_lowercase());
        (plain && l.contains(':') && !l.contains(":=")).then_some(head)
    };
    // Where weapon and its scripts read their variables. A test that sets one, or an example that
    // shows it, does not make it exist.
    let source = |f: &String| {
        let code = f.starts_with("crates/") && f.contains("/src/");
        code || f.starts_with("scripts/") || f == "crates/weapon/tests/docs.rs"
    };
    let text = |f: &String| std::fs::read(root().join(f)).unwrap_or_default();
    Known {
        below: below.collect(),
        commands,
        recipes: read("justfile").lines().filter_map(recipe).collect(),
        variables: tracked()
            .filter(source)
            .flat_map(|f| variables(&String::from_utf8_lossy(&text(&f))))
            .collect(),
        help,
    }
}

/// A document in its parts: the fenced blocks, each with its language, and the prose around them.
fn parts(text: &str) -> (Vec<(String, Vec<String>)>, String) {
    let (mut blocks, mut open, mut prose) = (Vec::new(), None::<String>, String::new());
    for line in text.lines() {
        let bare = line.trim_start_matches(['>', ' ', '\t']);
        let mark = bare.chars().next().filter(|c| "`~".contains(*c));
        let fence: String = bare.chars().take_while(|c| Some(*c) == mark).collect();
        let rest = &bare[fence.len()..];
        match &open {
            None if fence.len() > 2 && !rest.contains('`') => {
                let word = rest.trim().split([' ', ',', '{']).next();
                blocks.push((word.unwrap_or("").to_lowercase(), Vec::new()));
                open = Some(fence);
            }
            None => prose.extend([line, "\n"]),
            Some(by) if fence.starts_with(by.as_str()) && rest.trim().is_empty() => open = None,
            Some(_) => {
                let (_, lines) = blocks.last_mut().expect("an open block");
                lines.push(line.trim_start_matches(['>', ' ']).to_string());
            }
        }
    }
    (blocks, prose)
}

/// The spans in code marks. A span ends with as many marks as it starts with.
fn spans(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('`') {
        rest = &rest[at..];
        let marks = rest.len() - rest.trim_start_matches('`').len();
        let (mark, after) = rest.split_at(marks);
        let ends = |(i, _): &(usize, &str)| {
            !after[..*i].ends_with('`') && !after[i + marks..].starts_with('`')
        };
        let end = after.match_indices(mark).find(ends).map(|(i, _)| i);
        found.extend(end.map(|i| after[..i].to_string()));
        rest = end.map_or(after, |i| &after[i + marks..]);
    }
    found
}

/// The code of a document: every span in code marks, and every line of a shell block.
fn code(text: &str) -> Vec<String> {
    let (blocks, prose) = parts(text);
    let mut found = Vec::new();
    for (kind, lines) in blocks {
        let joined = lines.join("\n").replace("\\\n", " ");
        // A console block shows answers too; only its prompt marks a command.
        let typed = |l: &&str| kind != "console" || l.starts_with("$ ");
        if ["", "sh", "bash", "zsh", "shell", "console"].contains(&kind.as_str()) {
            found.extend(joined.lines().filter(typed).map(String::from));
        }
    }
    // A blank line ends a paragraph, and with it a mark that was never closed.
    found.extend(prose.split("\n\n").flat_map(spans));
    found
}

/// The commands of a line of shell, without what stands before them. `cargo run -p weapon --` is
/// `weapon`.
fn commands(line: &str) -> Vec<Vec<String>> {
    let line = line.replace(['|', '&', ';'], " ; ");
    let words: Vec<&str> = line.split_whitespace().take_while(|w| *w != "#").collect();
    let before = |w: &&&str| {
        let named = w.split_once('=').map_or("", |(name, _)| name);
        let set = !named.is_empty() && !named.contains(|c: char| !c.is_alphanumeric() && c != '_');
        set || ["$", "sudo", "env", "time", "exec"].contains(*w)
    };
    let mut found = Vec::new();
    for part in words.split(|w| *w == ";") {
        let part = &part[part.iter().take_while(before).count()..];
        let mut part: Vec<String> = part.iter().map(|w| w.to_string()).collect();
        let cargo = part.join(" ");
        if cargo.starts_with("cargo run") && cargo.contains(" -p weapon ") {
            let own = part
                .iter()
                .position(|w| w == "--")
                .unwrap_or(part.len() - 1);
            part.splice(..=own, ["weapon".to_string()]);
        }
        found.push(part);
    }
    found
}

fn slug(heading: &str) -> String {
    // Of a link only its words count.
    let mut parts = heading.split("](");
    let mut text = parts.next().expect("a start").to_string();
    parts.for_each(|p| text += p.split_once(')').map_or("", |(_, after)| after));
    let kept = |c: &char| c.is_alphanumeric() || [' ', '-', '_'].contains(c);
    let text: String = text.trim().to_lowercase().chars().filter(kept).collect();
    text.replace(' ', "-")
}

/// The headings a link can name, and the marks set by hand. A second equal heading gets a number.
fn anchors(text: &str) -> BTreeSet<String> {
    let prose = parts(text).1;
    let mut found: BTreeSet<String> = quoted(&prose, "id=\"").map(String::from).collect();
    let mut last = "";
    for line in prose.lines() {
        let under = line.len() > 2 && ["=", "-"].iter().any(|m| line.replace(m, "").is_empty());
        let heading = if under {
            last
        } else {
            line.trim_start_matches('#')
        };
        if (under && !last.is_empty()) || line.starts_with('#') {
            let name = slug(heading);
            let numbered = (1..).map(|n| format!("{name}-{n}"));
            let mut names = std::iter::once(name.clone()).chain(numbered);
            found.insert(names.find(|n| !found.contains(n)).expect("a free name"));
        }
        last = line;
    }
    found
}

/// What stands between `before` and the next quotation mark.
fn quoted<'a>(text: &'a str, before: &'a str) -> impl Iterator<Item = &'a str> {
    text.split(before)
        .skip(1)
        .filter_map(|t| t.split('"').next())
}

/// Where a document links to: in line, by reference, and in HTML.
fn targets(text: &str) -> Vec<String> {
    let prose = parts(text).1;
    let inline = prose
        .split("](")
        .skip(1)
        .filter_map(|t| match t.strip_prefix('<') {
            Some(t) => t.split('>').next(),
            None => t.split([')', ' ', '\n']).next(),
        });
    let reference = prose.lines().filter_map(|l| {
        let (name, to) = l.strip_prefix('[')?.split_once("]: ")?;
        to.split_whitespace()
            .next()
            .filter(|_| !name.starts_with('^'))
    });
    let html = quoted(&prose, "href=\"").chain(quoted(&prose, "src=\""));
    inline
        .chain(reference)
        .chain(html)
        .map(String::from)
        .collect()
}

/// Links that lead nowhere.
fn dead_links(file: &str, text: &str) -> Vec<String> {
    let mut faults = Vec::new();
    for target in targets(text) {
        if target.contains("://") || target.starts_with("mailto:") {
            continue;
        }
        let (path, anchor) = target.split_once('#').unwrap_or((&target, ""));
        let to = if path.is_empty() {
            Some(file.to_string())
        } else {
            placed(folder_of(file), path)
        };
        let to = to.filter(|t| exists(t) || inside_submodule(t));
        let Some(to) = to else {
            faults.push(format!(
                "{file}: the link `{target}` leads to nothing git tracks"
            ));
            continue;
        };
        if !anchor.is_empty() && to.ends_with(".md") && !inside_submodule(&to) {
            let there = if path.is_empty() {
                text.into()
            } else {
                read(&to)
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
    parts.first() == Some(&"external") && parts.len() > 2
}

/// Paths of this repository, in code marks, that do not exist and that no build makes.
fn dead_paths(file: &str, code: &[String]) -> Vec<String> {
    let mut faults = Vec::new();
    for word in code.iter().flat_map(|c| c.split_whitespace()) {
        let path = word.trim_matches(|c| "\"',;()".contains(c));
        let path = path.split([':', '#']).next().expect("a path");
        let path = path.strip_prefix("./").unwrap_or(path);
        let ours = path
            .split_once('/')
            .is_some_and(|(top, _)| !top.is_empty() && exists(top));
        let example = path.contains(['*', '<', '{', '$', '…', '?']) || path.contains("/my-");
        if !ours || example || path.contains("...") || inside_submodule(path) {
            continue;
        }
        // A folder that is ignored is known to git only with its slash.
        let folder_too = format!("{path}/");
        let ignored = ["check-ignore", "--no-index", path, &folder_too];
        let made = || !said("git", &ignored, "").is_empty();
        let known = |from: &str| placed(from, path).is_some_and(|p| exists(&p));
        if !known("") && !known(folder_of(file)) && !made() {
            faults.push(format!("{file}: `{path}` does not exist"));
        }
    }
    faults
}

/// An option of a help text, as a whole word.
fn offers(help: &str, option: &str) -> bool {
    let other = |c: char| !(c.is_ascii_alphanumeric() || c == '-');
    help.split(other).any(|w| w == option)
}

/// A word as it was meant, without the marks of the sentence or the brackets around it.
fn plain(word: &str) -> &str {
    word.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || "-_<$".contains(c)))
}

/// What a line of code asks of weapon or just that does not exist.
fn unknown_words(line: &str, known: &Known) -> Vec<String> {
    let mut faults = Vec::new();
    for words in commands(line) {
        let mut rest = words.iter().skip(1).map(String::as_str).peekable();
        let program = words.first().map_or("", String::as_str);
        let is_name = |w: &str| w.starts_with(|c: char| c.is_ascii_lowercase());
        if program == "just" {
            let name = plain(rest.next().unwrap_or(""));
            if is_name(name) && !known.recipes.contains(name) {
                faults.push(format!("there is no recipe `just {name}`"));
            }
        }
        if program != "weapon" && !program.ends_with("release/weapon") {
            continue;
        }
        while let Some(option) = rest.next_if(|w| w.starts_with("--")) {
            let name = plain(option.split('=').next().expect("a name"));
            if !offers(&known.help, name) {
                faults.push(format!("`weapon` has no option `{name}`"));
            }
            if ["--config", "--root"].contains(&option) {
                rest.next();
            }
        }
        let name = plain(rest.next().unwrap_or(""));
        if !is_name(name) || name == "help" {
            continue;
        }
        let Some(mut help) = known.commands.get(name) else {
            faults.push(format!("there is no command `weapon {name}`"));
            continue;
        };
        let nested = rest.peek().map(|w| format!("{name} {}", plain(w)));
        if let Some(more) = nested.and_then(|n| known.below.get(&n)) {
            help = more;
        }
        let options = rest.take_while(|w| *w != "--").map(plain);
        for option in options.filter(|w| w.starts_with("--")) {
            let option = option.split('=').next().expect("a name");
            if !offers(help, option) {
                faults.push(format!("`weapon {name}` has no option `{option}`"));
            }
        }
    }
    faults
}

/// Variables that nothing reads.
fn unknown_variables(text: &str, known: &Known) -> Vec<String> {
    let named = variables(text).into_iter();
    let missing = named.filter(|v| !known.variables.contains(v));
    missing
        .map(|v| format!("nothing reads the variable `{v}`"))
        .collect()
}

/// Commands, options, recipes and variables that do not exist.
fn unknown_names(file: &str, text: &str, code: &[String], known: &Known) -> Vec<String> {
    let words = code.iter().flat_map(|line| unknown_words(line, known));
    let all = words.chain(unknown_variables(text, known));
    all.map(|fault| format!("{file}: {fault}")).collect()
}

/// TOML examples that the program would refuse.
fn bad_examples(file: &str, text: &str) -> Vec<String> {
    let blocks = parts(text).0.into_iter().filter(|(kind, _)| kind == "toml");
    let refused = |(_, lines): (_, Vec<String>)| toml::from_str::<Config>(&lines.join("\n")).err();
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
            let page = tools.iter().filter(|t| t["_meta"].is_object());
            let page = page.map(|t| t["name"].as_str().expect("a name").into());
            let page = marked(page.collect());
            let tools = tools
                .iter()
                .map(|t| t["name"].as_str().expect("a name").into());
            let api: serde_json::Value = serde_json::from_str(&weapon(&["openapi"])).expect("JSON");
            let paths = api["paths"].as_object().expect("paths");
            let page_of = |(path, how): (&String, &serde_json::Value)| {
                let page = how["get"]["x-page"].is_boolean();
                page.then(|| {
                    format!(
                        "`{path}` ({})",
                        how["get"]["summary"].as_str().expect("words")
                    )
                })
            };
            let pages: Vec<String> = paths.iter().filter_map(page_of).collect();
            let routes = paths.keys().cloned();
            [
                "| Surface | How | Entry points |".into(),
                "| --- | --- | --- |".into(),
                format!("| CLI | `weapon <cmd>` | {} |", marked(commands)),
                format!("| MCP (stdio) | `weapon mcp` | {} |", marked(tools.collect())),
                format!(
                    "| HTTP + Swagger | `weapon serve` | {}; the page is `/swagger`, and `weapon openapi` prints the document |",
                    marked(routes.collect())
                ),
                format!("| Browser | `weapon serve` | {} |", pages.join("; ")),
                format!("| WebMCP | `/console` in a browser that has it | {page} |"),
            ]
            .join("\n")
        }
        "operations" => {
            let row = |o: &weapon_core::operations::Operation| {
                let n = o.name;
                format!("| {} | `weapon {n}` | `POST /{n}` | `weapon_{n}` | `operate(\"{n}\", #{{…}})` | {} |", o.about, o.needs.modes().join(", "))
            };
            let head = "| Operation | Command line | HTTP | MCP | Rhai | Modes |\n| --- | --- | --- | --- | --- | --- |\n";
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
        "arsenal" => weapon_arsenal::catalog::table().trim_end().into(),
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

/// Names a document has to hold, all of them, each with the place it comes from. `read` gives a
/// file, so that a test can change one.
fn complete(read: &dyn Fn(&str) -> String) -> Vec<String> {
    let names = |folder: &str, end: &str| -> Vec<String> {
        let below = listed()
            .iter()
            .filter_map(|p| p.strip_prefix(folder)?.strip_prefix('/'));
        let direct = below.filter(|p| !p.contains('/') && p.ends_with(end));
        direct.map(String::from).collect()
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
    // What a neighbour takes stands in one file; a text that states it states the same.
    let limits = || -> Vec<String> {
        let by: toml::Table = read("federation/algoglyph.toml").parse().expect("TOML");
        let limits = by.values().filter_map(|v| v.as_integer());
        limits.map(|n| format!(" {n} ")).collect()
    };
    // The table itself, line by line, where a document shows it.
    let table = read("federation/algoglyph.toml");
    let table = table
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let table = table.map(|l| format!("\n{l}\n"));
    let operations = OPERATIONS.iter().map(|o| format!("weapon {}`", o.name));
    let wanted: Vec<(&str, Vec<String>)> = vec![
        ("PAPER.md", operations.collect()),
        ("site/i18n/topics/mcp-federation.toml", limits()),
        ("docs/adr/0006-findings-are-computed-in-weapon.md", limits()),
        ("README.md", lists(&["surfaces", "functions"])),
        ("docs/federation.md", lists(&["operations"])),
        ("docs/federation.md", table.collect()),
        ("docs/arsenal.md", lists(&["arsenal"])),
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

/// What a topic of the site says in one language, all its texts together.
fn told_in(topic: &toml::Value, lang: &str) -> String {
    match topic {
        toml::Value::Table(all) => {
            let own = all.get(lang).and_then(|text| text.as_str());
            let below = all.values().map(|v| told_in(v, lang));
            own.map(String::from).into_iter().chain(below).collect()
        }
        toml::Value::Array(all) => all.iter().map(|v| told_in(v, lang)).collect(),
        _ => String::new(),
    }
}

/// Names that one language of a topic leaves out. A name ends its code mark or an argument follows.
fn left_out(file: &str, topic: &toml::Value, names: &[String]) -> Vec<String> {
    let of = |lang: &str| {
        let spans: Vec<String> = spans(&told_in(topic, lang));
        let says = |name: &str| spans.iter().any(|s| s.split(' ').any(|word| word == name));
        let missing = names.iter().filter(|n| !says(n));
        missing
            .map(|n| format!("{file}: `{n}` is not named in {lang}"))
            .collect::<Vec<_>>()
    };
    ["en", "cs"].into_iter().flat_map(of).collect()
}

/// The topics that list a surface name every part of it, in both languages.
fn topics_are_whole(known: &Known) -> Vec<String> {
    let api: serde_json::Value = serde_json::from_str(&weapon(&["openapi"])).expect("JSON");
    let keys = |of: &serde_json::Value| -> Vec<String> {
        let paths = of.as_object().expect("paths");
        paths.keys().cloned().collect()
    };
    let words = |of: &serde_json::Value| -> Vec<String> {
        let all = of.as_array().expect("a list").iter();
        all.map(|w| w.as_str().expect("a word").into()).collect()
    };
    let lists = [
        ("command-line", known.commands.keys().cloned().collect()),
        ("http-openapi", keys(&api["paths"])),
        ("mcp-server", words(&api["x-mcp-tools"])),
        (
            "audit-log",
            After::ALL.iter().map(|a| a.action().into()).collect(),
        ),
        (
            "rhai-editor",
            words(&api["paths"]["/live"]["get"]["x-requests"]),
        ),
    ];
    let judge = |(topic, names): (&str, Vec<String>)| {
        let file = format!("site/i18n/topics/{topic}.toml");
        assert!(names.len() > 5, "{file}: only {names:?}");
        left_out(&file, &read(&file).parse().expect("TOML"), &names)
    };
    lists.into_iter().flat_map(judge).collect()
}

#[test]
fn a_name_left_out_of_a_topic_is_told_with_its_language() {
    let topic = "a = [{ en = 'see `GET /a` and `/bc`', cs = 'viz `/a`' }]\n[s.text]\nen = 'x `/b`'\ncs = '/b'";
    let topic = topic.parse().unwrap();
    let names = ["/a", "/b"].map(String::from);
    assert_eq!(
        left_out("t", &topic, &names),
        ["t: `/b` is not named in cs"]
    );
}

/// The plants of the review of 2026-12-30: each passed when only some of the documents were asked.
#[test]
fn a_changed_limit_and_a_list_without_its_marks_are_refused() {
    let with = |file: &str, from: &str, to: &str| {
        let planted = read(file).replacen(from, to, 1);
        assert_ne!(planted, read(file), "{file} holds {from}");
        complete(&|asked| match asked == file {
            true => planted.clone(),
            false => read(asked),
        })
    };
    let limit = with(
        "docs/federation.md",
        "most_vertices = 400",
        "most_vertices = 300",
    );
    assert_eq!(
        limit,
        ["docs/federation.md: does not hold `most_vertices = 400`"]
    );
    let marks = with("docs/arsenal.md", "<!-- derived:arsenal -->\n", "");
    assert_eq!(
        marks,
        ["docs/arsenal.md: does not hold `<!-- derived:arsenal -->`"]
    );
}

#[test]
fn the_documents_follow_the_code() {
    let known = known();
    let write = std::env::var("WEAPON_DOCS").is_ok_and(|v| v == "write");
    let mut faults = complete(&read);
    faults.extend(topics_are_whole(&known));
    let example = unknown_variables(&read("weapon.example.toml"), &known);
    faults.extend(example.iter().map(|f| format!("weapon.example.toml: {f}")));
    let documents = documents();
    assert!(
        documents.len() > 20,
        "only {} documents found",
        documents.len()
    );
    for file in &documents {
        let mut text = read(file);
        // The text about these marks shows them; a real one starts its line.
        if text
            .lines()
            .any(|l| l.trim_start().starts_with("<!-- derived:"))
        {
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

    // The forms a reader copies: other fences, a prompt, a variable before it, cargo, a long line.
    for text in [
        "~~~sh\nweapon conquer\n~~~",
        "```console\n$ weapon conquer\nweapon is not found\n```",
        "```\nweapon conquer\n```",
        "> ```bash\n> weapon conquer\n> ```",
        "```sh\nA_NAME=127.0.0.1:1 weapon conquer\n```",
        "```sh\ncargo run --release -p weapon -- conquer\n```",
        "```sh\nweapon scan masscan \\\n  --plam\n```",
        "``weapon conquer``",
        "`weapon --root=. conquer`",
        "`weapon --bogus list`",
        "`weapon scan masscan --p`",
        "`weapon list; weapon conquer`",
        "`target/release/weapon conquer`",
    ] {
        assert_eq!(names(text).len(), 1, "{text}");
    }
    for text in [
        "`weapon discover; ls`, `weapon list&`, `weapon help scan`, `weapon scan masscan --plan=x`",
        "```sh\ncargo run -p weapon\nweapon list # weapon conquer\n```",
        "```rust\nweapon conquer\n```\nA mark ` never closed\n\nweapon conquer",
    ] {
        assert_eq!(names(text), Vec::<String>::new());
    }
    // A name in the wrong case, a file git does not track, a folder above the repository.
    assert_eq!(paths("`docs/Federation.md` `./scripts/gone.sh`").len(), 2);
    let dead =
        "[a](docs/Federation.md) [b][g] [c](gone.md \"title\") [d](../gone.md) [e](/gone.md)\n\n\
        [g]: gone.md\n<a href=\"gone.md\"><img src=\"gone.png\"></a>";
    assert_eq!(dead_links("README.md", dead).len(), 7);
    let good = "# One\n## One\n## [Fed](docs/federation.md) now\nTwo\n---\n<a id=\"own\"></a>\n\
        [a](#one-1) [b](#fed-now) [c](#two) [d](#own) [e](<docs/federation.md>) [f](/docs)\n\
        [g](external/masscan/README.md)\n\n[^1]: a note\n```rhai\nf[\"a\"](x)\n```";
    assert_eq!(dead_links("README.md", good), Vec::<String>::new());
    assert_eq!(
        dead_links("README.md", "```sh\n# Once\n```\n[a](#once)").len(),
        1
    );
    for key in ["plugins_dri = \"a\"", "[modes]\norchestarte = false"] {
        let text = format!("```toml title=\"x\"\n{key}\n```");
        assert_eq!(bad_examples("README.md", &text).len(), 1, "{key}");
    }

    let old = "a\n<!-- derived:x -->\nold\n<!-- /derived -->\nb";
    let new = "a\n<!-- derived:x -->\nnew x\n<!-- /derived -->\nb";
    assert_eq!(renewed(old, |n| format!("new {n}")), new);
}
