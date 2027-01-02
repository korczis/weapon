//! The documents say what the program does: the gate of `project.documents-follow-the-code`.
//!
//! Four kinds of statement are compared with their source. A link or a path in code marks must
//! lead somewhere. A command, an option, a recipe or a variable must exist. A list that the program
//! can print stands between `<!-- derived:NAME -->` and `<!-- /derived -->` and is written by
//! `just docs`, which runs this test with `WEAPON_DOCS=write`. A list inside a text stands in
//! `docs/claims.toml` as a `[[list]]`, and its section has to name everything its source holds. No
//! check judges prose: that a name stands there does not say that the sentence about it is true.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{json, Value};
use weapon_core::audit::After;
use weapon_core::capability::Invocation;
use weapon_core::config::{Config, Modes};
use weapon_core::operations::{Operation, OPERATIONS};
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
/// The table of the programs with its words in Czech. A word without a translation is an error.
fn arsenal_in_czech() -> String {
    let words = [
        (
            "| Tool | Mode | What it tells | Command |",
            "| Program | Druh | Co řekne | Příkaz |",
        ),
        ("| passive |", "| pasivní |"),
        ("| active |", "| aktivní |"),
        ("| local |", "| místní |"),
        (
            "What a filter makes of JSON, one value a line",
            "Co filtr udělá z JSON, každá hodnota na svém řádku",
        ),
        (
            "The commits of a repository, one a line: hash, time, author and subject",
            "Commity repozitáře, každý na svém řádku: otisk, čas, autor a předmět",
        ),
        (
            "One commit with its message and the files it changed, or one file as it was",
            "Jeden commit se zprávou a změněnými soubory, nebo jeden soubor, jak tehdy vypadal",
        ),
        (
            "What changed between two commits, with the added and removed lines of each file",
            "Co se změnilo mezi dvěma commity, s počtem přidaných a odebraných řádků v každém souboru",
        ),
        (
            "The files of a commit, one a line: mode, type, hash and path",
            "Soubory commitu, každý na svém řádku: práva, typ, otisk a cesta",
        ),
        (
            "Each line of a file with the commit, author and time that it comes from",
            "Každý řádek souboru s commitem, autorem a časem, ze kterých pochází",
        ),
        (
            "The branches, tags and other refs of a repository, one a line: hash, type and name",
            "Větve, značky a další odkazy repozitáře, každý na svém řádku: otisk, typ a jméno",
        ),
        (
            "What a film or recording holds, as JSON: format, length, pictures and sound",
            "Co je ve filmu nebo nahrávce, jako JSON: formát, délka, obraz a zvuk",
        ),
        (
            "A film as an MP4 that plays nearly everywhere (H.264 and AAC), smaller if you like",
            "Film jako MP4, které přehraje skoro cokoli (H.264 a AAC), na přání menší",
        ),
        (
            "A part of a film or recording as it is, without loss, as Matroska",
            "Část filmu nebo nahrávky tak, jak je, beze ztráty, ve formátu Matroska",
        ),
        (
            "The first sound track alone, as AAC in an M4A file",
            "Samotná první zvuková stopa, jako AAC v souboru M4A",
        ),
        (
            "One still picture of a film, as PNG",
            "Jeden snímek z filmu, jako PNG",
        ),
        (
            "Who registered a domain or an address, from the registry",
            "Kdo si zaregistroval doménu nebo adresu, podle registru",
        ),
        (
            "The addresses of a name, from the configured name server",
            "Adresy jména od nastaveného jmenného serveru",
        ),
        (
            "Subdomains that public sources know",
            "Subdomény, které znají veřejné zdroje",
        ),
        (
            "Addresses of pages that web archives know",
            "Adresy stránek, které znají webové archivy",
        ),
        (
            "Registered domains that look like a name",
            "Registrované domény, které vypadají podobně jako dané jméno",
        ),
        (
            "Open TCP ports, by connecting to them",
            "Otevřené porty TCP tak, že se na ně připojí",
        ),
    ];
    let table = in_czech(weapon_arsenal::catalog::table(), &words);
    for tool in &weapon_arsenal::catalog::TOOLS {
        assert!(!table.contains(tool.about), "not in Czech: {}", tool.about);
    }
    table.trim_end().into()
}

/// What a local program takes, in either language.
fn values(tool: &str, czech: bool) -> String {
    let tool = weapon_arsenal::catalog::get(tool).expect("the program");
    let head = [
        "| Value | Needed | What it is |",
        "| Hodnota | Nutná | Co to je |",
    ][czech as usize];
    let rows = tool.params().into_iter().map(|p| {
        let help = if czech { p.help.cs } else { p.help.en };
        format!("| `{}` | {} | {help} |", p.name, yes(p.required, czech))
    });
    let rows: Vec<_> = rows.collect();
    format!("{head}\n| --- | --- | --- |\n{}", rows.join("\n"))
}

/// What the reads of git or the jobs of ffmpeg take, each by itself. What all of them take stands first and once.
fn reads(of: &str, czech: bool) -> String {
    let reads = weapon_arsenal::TOOLS.iter();
    let reads: Vec<_> = reads.filter(|t| t.id.starts_with(of)).collect();
    let shared = |name: &str| {
        reads
            .iter()
            .all(|t| t.params().iter().any(|p| p.name == name))
    };
    let row = |whose: &str, p: &weapon_arsenal::Param| {
        let help = if czech { p.help.cs } else { p.help.en };
        let (name, needed) = (p.name, yes(p.required, czech));
        format!("| {whose} | `{name}` | {needed} | {help} |")
    };
    let first = reads[0].params().into_iter().filter(|p| shared(p.name));
    let mut rows: Vec<_> = first
        .map(|p| row(["all", "všechny"][czech as usize], p))
        .collect();
    for tool in &reads {
        let own = tool.params().into_iter().filter(|p| !shared(p.name));
        rows.extend(own.map(|p| row(&format!("`{}`", tool.id), p)));
    }
    let head = [
        "| Program | Value | Needed | What it is |",
        "| Program | Hodnota | Nutná | Co to je |",
    ][czech as usize];
    format!("{head}\n| --- | --- | --- | --- |\n{}", rows.join("\n"))
}

/// A list with its words in Czech.
fn in_czech(mut list: String, words: &[(&str, &str)]) -> String {
    for (english, czech) in words {
        assert!(
            list.contains(english),
            "the program does not say: {english}"
        );
        list = list.replace(english, czech);
    }
    list
}

/// How an operation is typed. Those on a case are the commands of one command, and the words of a command have a hyphen.
fn typed(operation: &str) -> &str {
    match operation {
        "find_tools" => "find-tools",
        "read_tools" => "read-tools",
        "cases" => "case list",
        "open_case" => "case open",
        "case" => "case show",
        "add_evidence" => "case add",
        "evidence" => "case text",
        "read_evidence" => "case read",
        "take_over" => "case take",
        "working_copy" => "case copy",
        "source" => "case source",
        "state" => "case state",
        "review" => "case review",
        "report" => "case report",
        "gather" => "case gather",
        "handle" => "case handle",
        "witness" => "case witness",
        "export_case" => "case export",
        "forget_case" => "case forget",
        other => other,
    }
}

fn yes(is: bool, czech: bool) -> &'static str {
    [["no", "ne"], ["yes", "ano"]][is as usize][czech as usize]
}

/// The kinds of statements of a case, with the facts that each has to say.
fn kinds(czech: bool) -> String {
    let head = [
        "| Kind | First id | Has to cite | Has to say | May say |",
        "| Druh | První id | Musí citovat | Musí říct | Může říct |",
    ][czech as usize];
    let row = |k: &weapon_cases::item::Kind| {
        let facts = |required: bool| {
            let all = k.facts.iter().filter(|f| f.required == required);
            all.map(|f| format!("`{}`", f.name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "| `{}` | `{}1` | {} | {} | {} |",
            k.name,
            k.prefix,
            yes(k.cites, czech),
            facts(true),
            facts(false)
        )
    };
    let rows: Vec<String> = weapon_cases::item::KINDS.iter().map(row).collect();
    format!(
        "{head}\n| --- | --- | --- | --- | --- |\n{}",
        rows.join("\n")
    )
}

fn outcomes(czech: bool) -> String {
    let head = [
        "| Outcome | Whole | What it says |",
        "| Výsledek | Úplný | Co říká |",
    ][czech as usize];
    let row = |o: &weapon_cases::Outcome| {
        format!(
            "| `{}` | {} | {} |",
            o.word(),
            yes(o.is_whole(), czech),
            o.told()[czech as usize]
        )
    };
    let rows: Vec<String> = weapon_cases::Outcome::ALL.iter().map(row).collect();
    format!("{head}\n| --- | --- | --- |\n{}", rows.join("\n"))
}

/// How material can have come to be, with what somebody has to say of each.
fn acquisitions(czech: bool) -> String {
    use weapon_cases::acquisition::Kind;
    let head = [
        "| Kind | What it is | Has to say | What it cannot show |",
        "| Druh | Co to je | Musí uvést | Co neukáže |",
    ][czech as usize];
    let row = |k: &Kind| {
        let needs: Vec<_> = k.needs().iter().map(|n| format!("`{n}`")).collect();
        let (told, admits) = (k.told()[czech as usize], k.admits()[czech as usize]);
        format!(
            "| `{}` | {told} | {} | {admits} |",
            k.word(),
            needs.join(", ")
        )
    };
    let rows: Vec<String> = Kind::ALL.iter().map(row).collect();
    format!("{head}\n| --- | --- | --- | --- |\n{}", rows.join("\n"))
}

fn programs_that_read(czech: bool) -> String {
    let head = [
        "| Reader | Program | How it is called |",
        "| Čtečka | Program | Jak se volá |",
    ][czech as usize];
    let row = |d: &weapon_cases::document::Document| {
        let program = weapon_cases::document::programs()
            .iter()
            .find(|p| p.name == d.program)
            .expect("the table names it");
        format!(
            "| `{}` | [{}]({}) | `{}` |",
            d.id,
            d.program,
            program.source,
            d.told()
        )
    };
    let rows: Vec<String> = weapon_cases::document::documents()
        .iter()
        .map(row)
        .collect();
    format!("{head}\n| --- | --- | --- |\n{}", rows.join("\n"))
}

fn services(czech: bool) -> String {
    let head = [
        "| Service | The question | What the client gets | Limits |",
        "| Služba | Otázka | Co klient dostane | Meze |",
    ][czech as usize];
    let said = |t: &weapon_cases::pack::Text| if czech { t.cs.clone() } else { t.en.clone() };
    let row = |p: &weapon_cases::pack::Pack| {
        format!(
            "| `{}` | {} | {} | {} |",
            p.id,
            said(&p.question),
            said(&p.output),
            said(&p.limits)
        )
    };
    let rows: Vec<String> = weapon_cases::pack::PACKS.iter().map(row).collect();
    format!("{head}\n| --- | --- | --- | --- |\n{}", rows.join("\n"))
}

/// What the services ask, and what each register leaves out.
fn registers(czech: bool) -> String {
    let (head, access) = match czech {
        true => (
            "| Registr | Kdo dostane odpověď | Ukazuje | Neukazuje | Navazuje na |",
            ["kdokoli", "jen dotyčný", "ukážou si ho navzájem"],
        ),
        false => (
            "| Register | Who gets an answer | Shows | Does not show | Follows from |",
            ["anyone", "only the person", "shown to each other"],
        ),
    };
    let said = |t: &weapon_cases::pack::Text| if czech { t.cs.clone() } else { t.en.clone() };
    let all = weapon_cases::pack::PACKS.iter().flat_map(|p| &p.registers);
    let row = |r: &weapon_cases::pack::Register| {
        let name = match r.href.as_str() {
            "" => said(&r.name),
            href => format!("[{}]({href})", said(&r.name)),
        };
        let after: Vec<_> = r.after.iter().map(|a| format!("`{a}`")).collect();
        format!(
            "| `{}` {name} | {} | {} | {} | {} |",
            r.id,
            access[r.access as usize],
            said(&r.shows),
            said(&r.hides),
            after.join(", ")
        )
    };
    let rows: Vec<String> = all.map(row).collect();
    format!(
        "{head}\n| --- | --- | --- | --- | --- |\n{}",
        rows.join("\n")
    )
}

fn surfaces_in_czech() -> String {
    let words = [
        ("| Surface | How | Entry points |", "| Rozhraní | Jak | Vstupní body |"),
        ("| CLI |", "| Příkazová řádka |"),
        ("| HTTP + Swagger |", "| HTTP a Swagger |"),
        (
            "; the page is `/swagger`, and `weapon openapi` prints the document |",
            "; stránka je `/swagger` a dokument vypíše `weapon openapi` |",
        ),
        ("| Browser |", "| Prohlížeč |"),
        (
            "Operations as forms, scans planned and followed, two scans compared, cases with their evidence and report; a page over the operations and /live",
            "Operace jako formuláře, plánování a sledování skenů, porovnání dvou skenů, případy s důkazy a zprávou; stránka nad operacemi a /live",
        ),
        (
            "The Rhai editor, a page that talks to /live",
            "Editor Rhai, stránka, která mluví s /live",
        ),
        (
            "| `/console` in a browser that has it |",
            "| `/console` v prohlížeči, který ho má |",
        ),
    ];
    in_czech(derived("surfaces"), &words)
}

/// The words are those of the console on the site, which a gate of its own holds to the English.
fn operations_in_czech() -> String {
    let site = std::fs::read_to_string(root().join("site/i18n/site.toml")).expect("the site");
    let site: toml::Value = toml::from_str(&site).expect("TOML");
    let asks = &site["labs"]["console"]["asks"];
    let word = |o: &weapon_core::operations::Operation| (o.about, asks[o.name]["cs"].as_str());
    let words = OPERATIONS.iter().map(word);
    let mut words: Vec<_> = words.map(|(en, cs)| (en, cs.expect("a text"))).collect();
    words.push((
        "| Operation | Command line | HTTP | MCP | Rhai | Modes |",
        "| Operace | Příkazová řádka | HTTP | MCP | Rhai | Režimy |",
    ));
    in_czech(derived("operations"), &words)
}

fn functions_in_czech() -> String {
    let words = [
        ("| Function | Does |", "| Funkce | Co dělá |"),
        (
            "The ids of all capabilities; introspect mode only",
            "Id všech schopností; jen v režimu introspect",
        ),
        (
            "The number of capabilities; introspect mode only",
            "Počet schopností; jen v režimu introspect",
        ),
        (
            "Run a capability; answers its result as JSON text. With `expect`, the sha256 that manifest told of it, another definition is not run",
            "Spustí schopnost; výsledek vrátí jako text JSON. S `expect`, tedy s otiskem sha256, který o ní řekl manifest, se jiná definice nespustí",
        ),
        (
            "Run a shell command; exec mode only",
            "Spustí příkaz v shellu; jen v režimu exec",
        ),
        ("Run an operation of weapon: ", "Provede operaci weaponu: "),
        (
            "Write a line to the audit log",
            "Zapíše řádek do auditního logu",
        ),
        ("Show a value in the output", "Ukáže hodnotu ve výstupu"),
    ];
    let list = in_czech(derived("functions"), &words);
    for function in &FUNCTIONS {
        let about = function.about;
        assert!(!list.contains(about), "not in Czech: {about}");
        // A text that is translated up to its first sentence is not translated.
        let whole =
            |(en, _): &(&str, &str)| *en == about || en.ends_with(": ") && about.starts_with(en);
        assert!(words.iter().any(whole), "not whole in Czech: {about}");
    }
    list
}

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
                let typed = typed(n);
                format!("| {} | `weapon {typed}` | `POST /{n}` | `weapon_{n}` | `operate(\"{n}\", #{{…}})` | {} |", o.about, o.needs.modes().join(", "))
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
        "surfaces-cs" => surfaces_in_czech(),
        "operations-cs" => operations_in_czech(),
        "functions-cs" => functions_in_czech(),
        "arsenal-cs" => arsenal_in_czech(),
        "arsenal" => weapon_arsenal::catalog::table().trim_end().into(),
        "jq" | "jq-cs" => values("jq", name == "jq-cs"),
        "git" | "git-cs" => reads("git-", name == "git-cs"),
        "ffmpeg" | "ffmpeg-cs" => reads("ffmpeg-", name == "ffmpeg-cs"),
        "kinds" | "kinds-cs" => kinds(name == "kinds-cs"),
        "acquisitions" | "acquisitions-cs" => acquisitions(name == "acquisitions-cs"),
        "outcomes" | "outcomes-cs" => outcomes(name == "outcomes-cs"),
        "services" | "services-cs" => services(name == "services-cs"),
        "registers" | "registers-cs" => registers(name == "registers-cs"),
        "documents" | "documents-cs" => programs_that_read(name == "documents-cs"),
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

/// What a document holds that is no list of names: the marks of a derived list, and the limits of a
/// neighbour, which stand in one file. `read` gives a file, so that a test can change one.
fn complete(read: &dyn Fn(&str) -> String) -> Vec<String> {
    let marks = |names: &[&str]| {
        let mark = |n: &&str| format!("\n<!-- derived:{n} -->");
        names.iter().map(mark).collect::<Vec<_>>()
    };
    let table = read("federation/algoglyph.toml");
    let limits: toml::Table = table.parse().expect("TOML");
    let limits = limits.values().filter_map(|v| v.as_integer());
    let limits: Vec<String> = limits.map(|n| format!(" {n} ")).collect();
    // The table itself, line by line, where a document shows it.
    let table = table
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let table = table.map(|l| format!("\n{l}\n")).collect();
    let wanted = [
        ("site/i18n/topics/mcp-federation.toml", limits.clone()),
        ("docs/adr/0006-findings-are-computed-in-weapon.md", limits),
        ("README.md", marks(&["surfaces", "functions"])),
        ("README.cs.md", marks(&["surfaces-cs", "functions-cs"])),
        ("docs/federation.md", marks(&["operations"])),
        ("docs/federation.cs.md", marks(&["operations-cs"])),
        ("docs/federation.md", table),
        ("docs/arsenal.md", marks(&["arsenal"])),
        ("docs/arsenal.cs.md", marks(&["arsenal-cs"])),
        (
            "docs/cases.md",
            marks(&[
                "kinds",
                "outcomes",
                "services",
                "registers",
                "documents",
                "acquisitions",
            ]),
        ),
        (
            "docs/cases.cs.md",
            marks(&[
                "kinds-cs",
                "outcomes-cs",
                "services-cs",
                "registers-cs",
                "documents-cs",
                "acquisitions-cs",
            ]),
        ),
    ];
    let mut faults = Vec::new();
    for (file, names) in wanted {
        let text = read(file);
        let missing = names.iter().filter(|n| !text.contains(*n));
        faults.extend(missing.map(|n| format!("{file}: does not hold `{}`", n.trim())));
    }
    faults
}

/// A list in a text, as `docs/claims.toml` declares it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    file: String,
    /// A heading, the `id` of a section, or the keys down to a text of the site, parted by dots.
    #[serde(rename = "in")]
    place: String,
    /// What [`source`] is asked for.
    of: String,
    /// The words that name a thing in prose; every other name stands in code marks.
    #[serde(default)]
    names: BTreeMap<String, toml::Value>,
    /// What the text leaves out, and why.
    #[serde(default)]
    but: BTreeMap<String, String>,
}

/// Everything a list has to name, read from where it is made.
fn source(of: &str, known: &Known) -> Vec<String> {
    let api = || -> Value { serde_json::from_str(&weapon(&["openapi"])).expect("JSON") };
    let words = |of: &Value| -> Vec<String> {
        let all = of.as_array().expect("a list").iter();
        all.map(|w| w.as_str().expect("a word").into()).collect()
    };
    let keys = |of: &Value| -> Vec<String> {
        let all = of.as_object().expect("keys");
        all.keys().cloned().collect()
    };
    // The files, submodules and folders right in a folder; its README lists the others.
    let inside = |folder: &str| -> Vec<String> {
        let listed = listed().iter().filter(|p| !p.is_empty());
        let direct = listed.filter(|p| folder_of(p) == folder);
        let names = direct.map(|p| p.rsplit('/').next().expect("a name"));
        names
            .filter(|n| *n != "README.md")
            .map(String::from)
            .collect()
    };
    let stems = |names: Vec<String>, end: &str| -> Vec<String> {
        let stem = |n: &String| n.strip_suffix(end).map(String::from);
        names.iter().filter_map(stem).collect()
    };
    let after = |file: &str, before: &str| -> Vec<String> {
        let text = read(file);
        let rest = text.lines().filter_map(|l| l.trim().strip_prefix(before));
        let end = |c: char| !(c.is_alphanumeric() || c == '_');
        let name = |r: &str| r.split(end).next().expect("a name").to_string();
        rest.map(name).collect()
    };
    match of {
        "commands" => known.commands.keys().cloned().collect(),
        "operations" => OPERATIONS.iter().map(|o| o.name.into()).collect(),
        "operations/orchestrate" => {
            let asks = |o: &&Operation| o.needs.modes().contains(&"orchestrate");
            let needs = OPERATIONS.iter().filter(asks);
            needs.map(|o| o.name.into()).collect()
        }
        "log/after" => After::ALL.iter().map(|a| a.action().into()).collect(),
        "functions" => FUNCTIONS.iter().map(|f| f.name.into()).collect(),
        "routes" => keys(&api()["paths"]),
        "live/requests" => words(&api()["paths"]["/live"]["get"]["x-requests"]),
        "mcp/tools" => words(&api()["x-mcp-tools"]),
        "mcp/tools without weapon_" => {
            let tools = words(&api()["x-mcp-tools"]);
            tools.iter().map(|t| t.replace("weapon_", "")).collect()
        }
        "modes" => keys(&json!(Modes::default())),
        "invocation" => keys(&json!(Invocation {
            program: String::new(),
            args: Vec::new(),
            cwd: PathBuf::new(),
            max_extra: Some(0),
        })),
        "variables" => {
            let config = read("crates/weapon-core/src/config.rs");
            let (_, reads) = config.split_once("fn apply_env").expect("the function");
            let reads = reads.split("\n    }\n").next().expect("its body");
            variables(reads).into_iter().collect()
        }
        "arsenal" => {
            let tools = weapon_arsenal::catalog::TOOLS.iter();
            tools.map(|t| t.id.into()).collect()
        }
        "crates" => inside("crates"),
        "submodules" => inside("external"),
        "folders" => {
            let top = inside("").into_iter();
            top.filter(|n| root().join(n).is_dir()).collect()
        }
        "sections" => inside(".ai/repo"),
        "workflows" => stems(inside(".ai/repo/workflows"), ".md"),
        "proofs" => stems(inside("lean/Weapon"), ".lean"),
        "gates of verify" => {
            let recipes = read("justfile");
            let gates = recipes.lines().find_map(|l| l.strip_prefix("verify:"));
            let gates = gates.expect("the recipe").split_whitespace();
            gates.map(String::from).collect()
        }
        "benchmarks" => {
            let of = [
                "weapon-core/benches/discovery",
                "weapon-core/benches/operations/mod",
                "weapon-arsenal/benches/arsenal",
                "weapon-cases/benches/cases",
            ];
            let all = of.iter().map(|f| format!("crates/{f}.rs"));
            let all = all.flat_map(|f| after(&f, "c.bench_function(\""));
            // Those of the operations are held one by one by scripts/gates/operations.mjs, so a
            // text names them together.
            let (held, mut all): (Vec<_>, Vec<_>) = all.partition(|n| n.starts_with("operation_"));
            all.extend(held.first().map(|_| "operations".to_string()));
            all
        }
        _ => {
            let proof = of.strip_prefix("theorems of ").unwrap_or_else(|| {
                panic!("docs/claims.toml: nothing is known as `{of}`");
            });
            after(&format!("lean/Weapon/{proof}.lean"), "theorem ")
        }
    }
}

/// The part of a document under a heading, up to the next one that is no deeper.
fn under(text: &str, heading: &str) -> Option<String> {
    let (mut open, mut fenced, mut found) = (None, false, String::new());
    for line in text.lines() {
        fenced ^= line.trim_start().starts_with("```");
        let name = line.trim_start_matches('#');
        let depth = line.len() - name.len();
        if depth > 0 && !fenced {
            match open {
                None if name.trim() == heading => open = Some(depth),
                Some(from) if depth <= from => break,
                _ => {}
            }
        }
        if open.is_some() {
            found.extend([line, "\n"]);
        }
    }
    open.map(|_| found)
}

/// The section or the text of a file of the site.
fn part<'a>(all: &'a toml::Value, place: &str) -> Option<&'a toml::Value> {
    let mut sections = all.get("sections").and_then(|s| s.as_array())?.iter();
    sections.find(|s| s.get("id").and_then(|id| id.as_str()) == Some(place))
}

/// What a part of the site says in one language, all its texts together, each a paragraph of its own.
fn told_in(topic: &toml::Value, lang: &str) -> String {
    match topic {
        toml::Value::Table(all) => {
            let own = all.get(lang).and_then(|text| text.as_str());
            let own = own.map(|text| format!("{text}\n\n"));
            let below = all.values().map(|v| told_in(v, lang));
            own.into_iter().chain(below).collect()
        }
        toml::Value::Array(all) => all.iter().map(|v| told_in(v, lang)).collect(),
        _ => String::new(),
    }
}

/// What a capability of this repository says of itself.
fn of_itself(id: &str) -> Option<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let all = weapon_core::discovery::discover(&Config {
        root,
        ..Config::default()
    });
    all.into_iter().find(|c| c.id == id)?.says
}

/// A word of code is a name: alone, with its arguments, or as the end of a path.
fn is(word: &str, name: &str) -> bool {
    let word = word.split('(').next().expect("a start");
    let word = word.trim_end_matches([',', ';', ':', '/']);
    let last = word.rsplit('/').next().expect("an end");
    let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
    !name.is_empty() && [word, last, stem].contains(&name)
}

/// One line in small letters.
fn flat(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// What a list lacks, in each language of its text.
fn left_out(list: &List, text: &str, names: &[String]) -> Vec<String> {
    let place = format!("{}, {}", list.file, list.place);
    if names.len() < 2 {
        return vec![format!("{place}: `{}` gives only {names:?}", list.of)];
    }
    let told: Vec<(&str, Option<String>)> = if list.file.starts_with("site/") {
        let all: toml::Value = text.parse().expect("TOML");
        let mut keys = list.place.split('.');
        let part = part(&all, &list.place).or_else(|| keys.try_fold(&all, |v, key| v.get(key)));
        // The English of a recipe is the comment above it, and the site holds only the Czech.
        let of = |lang| {
            let told = part.map(|p| told_in(p, lang)).filter(|t| !t.is_empty());
            let id = list.place.strip_prefix("about.").filter(|_| lang == "en");
            (lang, told.or_else(|| of_itself(id?)))
        };
        ["en", "cs"].map(of).into()
    } else {
        vec![("", under(text, &list.place))]
    };
    let named = list.names.keys().chain(list.but.keys());
    let gone = named.filter(|n| !names.contains(n));
    let mut faults: Vec<String> = gone
        .map(|n| format!("{place}: `{}` does not hold `{n}`", list.of))
        .collect();
    for (lang, told) in told {
        let there = match lang {
            "" => String::new(),
            lang => format!(" in {lang}"),
        };
        let Some(told) = told.filter(|t| !t.is_empty()) else {
            faults.push(format!("{place}: there is no such text{there}"));
            continue;
        };
        let (code, prose) = (spans(&told), flat(&told));
        let says = |name: &String| match list.names.get(name) {
            Some(words) => {
                let words = words.get(lang).unwrap_or(words).as_str();
                prose.contains(&flat(words.expect("words, in each language of the text")))
            }
            None => code
                .iter()
                .flat_map(|s| s.split_whitespace())
                .any(|w| is(w, name)),
        };
        let missing = names
            .iter()
            .filter(|n| !list.but.contains_key(*n) && !says(n));
        faults.extend(missing.map(|n| format!("{place}: `{n}` is not named{there}")));
    }
    faults
}

/// Every list of `docs/claims.toml` against its source.
fn lists_are_whole(known: &Known) -> Vec<String> {
    #[derive(Deserialize)]
    struct Claims {
        list: Vec<List>,
    }
    let claims: Claims = toml::from_str(&read("docs/claims.toml")).expect("the lists");
    let judge = |list: &List| left_out(list, &read(&list.file), &source(&list.of, known));
    claims.list.iter().flat_map(judge).collect()
}

#[test]
fn a_list_that_leaves_a_name_out_is_refused() {
    let faults = |list: &str, text: &str, names: &[&str]| {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        left_out(&toml::from_str(list).expect("a list"), text, &names)
    };
    let page = "# All\n## One\nSee `/a`, `just b` and `x/C.lean`.\n```sh\n# Two\nd(1), e/\n```\n### In it\n`f`\n## Two\n`g`";
    let one = "file = 'a.md'\nin = 'One'\nof = 'x'\n";
    let nothing: [&str; 0] = [];
    assert_eq!(faults(one, page, &["/a", "b", "C", "d", "e", "f"]), nothing);
    // It stands in another section, as a part of a word, or outside code marks.
    let told = "a.md, One: `g` is not named";
    assert_eq!(faults(one, page, &["/a", "g"]), [told]);
    assert_eq!(faults(one, page, &["/", "see", "lean"]).len(), 3);
    assert_eq!(faults(one, "## One\n`/a/b` `/ab`", &["/a", "b"]).len(), 1);
    // Prose names it in words of its own, and what is left out has a reason.
    let words = format!("{one}names = {{ g = 'not it' }}\nbut = {{ h = 'why' }}\n");
    assert_eq!(faults(&words, page, &["g", "h"]).len(), 1);
    let words = words.replace("not it", "SEE");
    assert_eq!(faults(&words, page, &["g", "h"]), nothing);
    // The source no longer holds what the entry speaks of.
    let gone = faults(&words, page, &["/a", "b"]);
    let why = |n| format!("a.md, One: `x` does not hold `{n}`");
    assert_eq!(gone, [why("g"), why("h")]);
    let none = faults(&one.replace("One", "None"), page, &["/a", "b"]);
    assert_eq!(none, ["a.md, None: there is no such text"]);
    // A source that gives next to nothing is itself broken.
    assert_eq!(faults(one, page, &["/a"]).len(), 1);

    let site = "[[sections]]\nid = 's'\ntitle = { en = '`/c`', cs = '`/c`' }\n[sections.text]\nen = '`GET /a` or `/b`'\ncs = '`/a` nebo /b'\n[x.y]\nen = 'the gate'\ncs = 'brána'";
    let list = "file = 'site/a.toml'\nin = 's'\nof = 'x'\n";
    let told = ["site/a.toml, s: `/b` is not named in cs"];
    assert_eq!(faults(list, site, &["/a", "/b", "/c"]), told);
    let key = "file = 'site/a.toml'\nin = 'x.y'\nof = 'x'\n[names]\na = { en = 'gate', cs = 'brána' }\nb = { en = 'the', cs = 'věta' }";
    assert_eq!(
        faults(key, site, &["a", "b"]),
        ["site/a.toml, x.y: `b` is not named in cs"]
    );
    let none = faults(&list.replace("'s'", "'z'"), site, &["/a", "/b"]);
    assert_eq!(none.len(), 2);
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
    faults.extend(lists_are_whole(&known));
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

/// The site plays a recorded console, and the record is made with the real scanner. This needs no scanner, so
/// a record that is older than an operation is found before the CI runs the neighbours. The examples are left
/// out: the record makes the scan of its own offline.
#[test]
fn the_recorded_console_shows_the_operations_of_today() {
    let plain = |operations: &Value| -> Vec<Value> {
        let mut all = operations.as_array().expect("a list").clone();
        for one in &mut all {
            one["input"]["examples"].take();
        }
        all
    };
    let kept: Value = serde_json::from_str(&read("site/scan-recording.json")).expect("the record");
    assert!(
        plain(&kept["hello"]["operations"]) == plain(&json!(OPERATIONS)),
        "the recorded console is stale: node tests/console-record.mjs"
    );
}
