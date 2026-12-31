//! Read-only discovery of capabilities under a workspace tree.
//!
//! Discovery parses files and executes nothing of the tree it reads. `justfile` recipes,
//! Cargo binary targets, standalone scripts and vendored submodules all become
//! [`Capability`] records. The one source that runs code, native plugins, is off unless the
//! operator names a folder outside the tree ([`crate::plugin::trusted`]).

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use walkdir::WalkDir;

use crate::capability::{slug, Capability, CapabilityKind, Danger, Invocation};
use crate::config::Config;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "_build",
    "node_modules",
    ".direnv",
    ".venv",
    "dist",
    ".next",
    ".cache",
    "vendor",
    ".weapon",
    "deps",
    "osint-stack",
];

/// The attributes that name a system. A recipe with one runs only there.
const SYSTEMS: [&str; 9] = [
    "android",
    "dragonfly",
    "freebsd",
    "linux",
    "macos",
    "netbsd",
    "openbsd",
    "unix",
    "windows",
];

/// Whether `just` runs a recipe for this system here.
fn here(system: &str) -> bool {
    system == std::env::consts::OS || (cfg!(unix) && system == "unix")
}

fn header_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // A just recipe header after `fold`: optional `@`, a name, parameters, then `:` not
    // followed by `=` (which would be an assignment).
    RE.get_or_init(|| {
        let parameter = r"\s+[*+]?\$?[A-Za-z_][\w-]*(?:\s*=\s*[\w-]+)?";
        let header = format!(r"^@?([A-Za-z0-9_][\w-]*)((?:{parameter})*)\s*:(?:$|[^=])");
        Regex::new(&header).unwrap()
    })
}

/// One logical line of a justfile, and what follows it.
struct Line<'a> {
    /// The line with every string, command and parenthesis put as the letter `x`, so that a
    /// parameter's default is one word, whatever colons and equals signs it holds.
    folded: String,
    rest: &'a str,
    /// Whether the line was understood: a string with code inside is not taken apart.
    plain: bool,
}

/// Read one line. A string, a parenthesis and a `\\` at the end carry it on to the next.
fn fold(text: &str) -> Line<'_> {
    let (mut folded, mut plain, mut depth, mut at) = (String::new(), true, 0, 0);
    while let Some(c) = text[at..].chars().next() {
        let from = &text[at..];
        at += c.len_utf8();
        match c {
            '\'' | '"' | '`' => {
                plain &= !text[..at - 1].ends_with('f');
                let triple = c.to_string().repeat(3);
                let mark = if from.starts_with(&triple) { 3 } else { 1 };
                at += mark - 1;
                while !text[at..].is_empty() && !text[at..].starts_with(&triple[..mark]) {
                    let escaped = c == '"' && text[at..].starts_with('\\');
                    let step = text[at..].chars().take(1 + usize::from(escaped));
                    at += step.map(char::len_utf8).sum::<usize>();
                }
                at = (at + mark).min(text.len());
            }
            '(' => {
                // `env ('X')` is one word, and so is `arg ('p')`.
                folded.truncate(folded.trim_end().len());
                depth += 1;
            }
            ')' if depth > 0 => depth -= 1,
            '#' => {
                at = text[at..].find('\n').map_or(text.len(), |end| at + end);
                continue;
            }
            // The attributes of a recipe may stand on more lines.
            '\n' if depth == 0 && (!folded.starts_with('[') || folded.contains(']')) => break,
            '\\' if from.starts_with("\\\n") => {
                at += 1;
                folded.push(' ');
                continue;
            }
            _ => {
                folded.extend((depth == 0).then_some(c));
                continue;
            }
        }
        if depth == 0 {
            folded.push('x');
        }
    }
    let rest = &text[at..];
    Line {
        folded,
        rest,
        plain,
    }
}

/// The recipes of a justfile, each with the most arguments weapon passes to it (`None`: any
/// number). `just` runs a word too many as a recipe of that name, so where the number is not
/// certain it is none: after an `[arg(…)]`, which moves a parameter out of the row, for a recipe
/// of other systems only, whose name an import or a module may hold here, and in a file with a
/// string that holds code or a command that goes on inside `{{ }}`. Of two recipes with one name
/// the smaller number counts. `just --one` refuses a second recipe as well.
fn recipes(mut text: &str) -> Vec<(String, Option<usize>)> {
    let mut found: Vec<(String, Option<usize>, bool)> = Vec::new();
    let (mut body, mut moved, mut plain) = (false, false, true);
    let mut systems: Vec<bool> = Vec::new();
    while !text.is_empty() {
        // The commands of a recipe are the shell's, with quotes of their own.
        if body && text.starts_with([' ', '\t', '\r', '\n']) {
            let (line, rest) = text.split_once('\n').unwrap_or((text, ""));
            plain &= line.rfind("{{") <= line.rfind("}}");
            text = rest;
            continue;
        }
        let line = fold(text);
        text = line.rest;
        plain &= line.plain;
        body = line.folded.replace(":=", "").contains(':');
        if line.folded.starts_with('[') {
            let words = line.folded.split(|c: char| !c.is_ascii_alphanumeric());
            for word in words {
                moved |= ["arg", "argx"].contains(&word);
                systems.extend(SYSTEMS.contains(&word).then(|| here(word)));
            }
        }
        if let Some((name, most)) = recipe(&line.folded) {
            let runs = systems.is_empty() || systems.contains(&true);
            found.push((name, if moved { Some(0) } else { most }, runs));
            moved = false;
            systems.clear();
        }
    }
    let least = |name: &str| {
        let same = || {
            found
                .iter()
                .filter(|(other, _, runs)| other == name && *runs)
        };
        if plain && same().next().is_some() {
            same().filter_map(|(_, most, _)| *most).min()
        } else {
            Some(0)
        }
    };
    let all = found.iter().map(|(name, ..)| (name.clone(), least(name)));
    all.collect()
}

/// The name of the recipe a folded line starts, and the most arguments it takes (`None`: any number).
fn recipe(line: &str) -> Option<(String, Option<usize>)> {
    let found = header_re().captures(line)?;
    let (name, parameters) = (&found[1], &found[2]);
    if RESERVED.contains(&name) {
        return None;
    }
    let variadic = parameters.contains(['*', '+']);
    // A default is glued to its parameter first, so that each word is one parameter.
    let glued: Vec<_> = parameters.split('=').map(str::trim).collect();
    let most = (!variadic).then(|| glued.join("=").split_whitespace().count());
    Some((name.to_string(), most))
}

/// Scan the configured root and modules directory for capabilities.
pub fn discover(cfg: &Config) -> Vec<Capability> {
    let mut caps = Vec::new();
    let modules_root = cfg.root.join(&cfg.modules_dir);
    scan_tree(
        &cfg.root,
        cfg.max_depth,
        None,
        Some(&modules_root),
        &mut caps,
    );

    // Without a modules directory there is nothing to walk.
    let modules = std::fs::read_dir(&modules_root).into_iter().flatten();
    for entry in modules.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let module = path.file_name().map(|n| n.to_string_lossy().into_owned());
            scan_tree(&path, cfg.max_depth, module, None, &mut caps);
        }
    }

    // Rhai scripts in the scripts directory become first-class capabilities.
    if let Ok(dir) = crate::scripts::folder(cfg) {
        discover_rhai(&dir, &mut caps);
    }

    // Native plugins run code when they are loaded, so only the operator's own folder counts.
    match crate::plugin::trusted(cfg) {
        Ok(files) => caps.extend(crate::plugin_ffi::load(&files)),
        Err(why) => tracing::warn!("no plugin was loaded: {why}"),
    }

    // Before the copies are dropped: which one is kept must not decide whether it runs.
    crate::federation::close_sources(&cfg.federation, &mut caps);
    dedupe(&mut caps);
    caps
}

/// Discover `.rhai` scripts as [`CapabilityKind::RhaiPipeline`] capabilities.
fn discover_rhai(dir: &Path, out: &mut Vec<Capability>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let rhai = path.extension().and_then(|e| e.to_str()) == Some("rhai");
        if !rhai || !crate::scripts::own_file(&path) {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("pipeline");
        out.push(Capability {
            id: slug(&["rhai", stem]),
            kind: CapabilityKind::RhaiPipeline,
            name: stem.to_string(),
            description: format!("Rhai pipeline {}", path.display()),
            source: path.clone(),
            module: None,
            tags: vec!["rhai".into(), "pipeline".into()],
            danger: Danger::Medium,
            invocation: None,
        });
    }
}

/// Walk `root`, leaving out `except`: the submodules are walked on their own, so that
/// each of their capabilities is found once and names its module.
fn scan_tree(
    root: &Path,
    max_depth: usize,
    module: Option<String>,
    except: Option<&Path>,
    out: &mut Vec<Capability>,
) {
    let walker = WalkDir::new(root)
        .max_depth(max_depth)
        .into_iter()
        .filter_entry(|e| !is_skipped(e.path()) && Some(e.path()) != except);

    for entry in walker.flatten() {
        let path = entry.path();
        let fname = match path.file_name().and_then(|n| n.to_str()) {
            Some(f) => f,
            None => continue,
        };
        match fname {
            "justfile" | "Justfile" | ".justfile" => discover_just(path, module.as_deref(), out),
            "Cargo.toml" => discover_cargo(path, module.as_deref(), out),
            _ => {
                if is_script(fname) && in_scripts_dir(path) {
                    discover_script(path, module.as_deref(), out)
                }
            }
        }
    }
}

fn is_skipped(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| SKIP_DIRS.contains(&n))
        .unwrap_or(false)
}

fn is_script(fname: &str) -> bool {
    matches!(
        Path::new(fname).extension().and_then(|e| e.to_str()),
        Some("sh") | Some("bash") | Some("mjs") | Some("js")
    )
}

fn in_scripts_dir(path: &Path) -> bool {
    path.components().any(|c| {
        matches!(
            c.as_os_str().to_str(),
            Some("scripts") | Some("bin") | Some("tools")
        )
    })
}

fn rel_label(path: &Path) -> String {
    path.parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "root".into())
}

fn discover_just(path: &Path, module: Option<&str>, out: &mut Vec<Capability>) {
    let text = match crate::scripts::text(path) {
        Ok(t) => t,
        Err(_) => return,
    };
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let label = rel_label(path);
    for (name, max_extra) in recipes(&text) {
        out.push(Capability {
            id: slug(&[module.unwrap_or("local"), &label, "just", &name]),
            kind: CapabilityKind::JustRecipe,
            name: name.clone(),
            description: format!("just recipe `{name}` in {}", dir.display()),
            source: path.to_path_buf(),
            module: module.map(str::to_string),
            tags: vec!["just".into(), label.clone()],
            danger: Danger::Medium,
            invocation: Some(Invocation {
                program: "just".into(),
                args: vec!["--one".into(), name],
                cwd: dir.clone(),
                // `just` runs a word too many as a recipe of that name.
                max_extra,
            }),
        });
    }
}

const RESERVED: &[&str] = &["set", "export", "alias", "import", "mod"];

fn discover_cargo(path: &Path, module: Option<&str>, out: &mut Vec<Capability>) {
    let text = match crate::scripts::text(path) {
        Ok(t) => t,
        Err(_) => return,
    };
    let value: toml::Value = match toml::from_str(&text) {
        Ok(v) => v,
        Err(_) => return,
    };
    // Skip virtual workspace manifests with no package.
    let pkg_name = value
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str());

    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let label = rel_label(path);

    let mut bins: Vec<String> = Vec::new();
    if let Some(arr) = value.get("bin").and_then(|b| b.as_array()) {
        for b in arr {
            if let Some(n) = b.get("name").and_then(|n| n.as_str()) {
                bins.push(n.to_string());
            }
        }
    }
    if bins.is_empty() {
        if let Some(name) = pkg_name {
            if dir.join("src/main.rs").exists() {
                bins.push(name.to_string());
            }
        }
    }

    for bin in bins {
        out.push(Capability {
            id: slug(&[module.unwrap_or("local"), &label, "cargo", &bin]),
            kind: CapabilityKind::CargoBin,
            name: bin.clone(),
            description: format!("cargo binary `{bin}` in {}", dir.display()),
            source: path.to_path_buf(),
            module: module.map(str::to_string),
            tags: vec!["cargo".into(), "rust".into(), label.clone()],
            danger: Danger::Medium,
            invocation: Some(Invocation {
                program: "cargo".into(),
                args: vec![
                    "run".into(),
                    "--quiet".into(),
                    "--bin".into(),
                    bin,
                    "--".into(),
                ],
                cwd: dir.clone(),
                max_extra: None,
            }),
        });
    }
}

fn discover_script(path: &Path, module: Option<&str>, out: &mut Vec<Capability>) {
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("script");
    let ext = Path::new(fname)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let program = match ext {
        "mjs" | "js" => "node",
        _ => "bash",
    };
    out.push(Capability {
        id: slug(&[module.unwrap_or("local"), fname]),
        kind: CapabilityKind::Script,
        name: fname.to_string(),
        description: format!("{program} script {}", path.display()),
        source: path.to_path_buf(),
        module: module.map(str::to_string),
        tags: vec!["script".into(), ext.to_string()],
        danger: Danger::Medium,
        invocation: Some(Invocation {
            program: program.into(),
            // It starts in its own folder, also when the root is a relative path.
            args: vec![format!("./{fname}")],
            cwd: path.parent().unwrap_or(Path::new(".")).to_path_buf(),
            max_extra: None,
        }),
    });
}

/// Keep the first capability for any duplicated id.
fn dedupe(caps: &mut Vec<Capability>) {
    let mut seen = std::collections::HashSet::new();
    caps.retain(|c| seen.insert(c.id.clone()));
    caps.sort_by(|a, b| a.id.cmp(&b.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// Whoever wrote the tree could hold weapon up with a pipe that nobody writes to.
    #[cfg(unix)]
    #[test]
    fn a_pipe_with_the_name_of_a_justfile_holds_nobody_up() {
        let dir = scratch();
        for name in ["justfile", "Cargo.toml"] {
            let mut make = std::process::Command::new("mkfifo");
            assert!(make.arg(dir.join(name)).status().unwrap().success());
        }
        let cfg = Config {
            root: dir.clone(),
            ..Config::default()
        };
        let (say, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || say.send(discover(&cfg).len()));
        let long = std::time::Duration::from_secs(60);
        assert_eq!(told.recv_timeout(long), Ok(0));
        fs::remove_dir_all(dir).unwrap();
    }

    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "weapon-disc-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_just_recipes_but_not_assignments() {
        let dir = scratch();
        fs::write(
            dir.join("justfile"),
            "set shell := [\"bash\"]\nname := \"x\"\n\nbuild:\n\tcargo build\n\ntest arg:\n\techo {{arg}}\n",
        )
        .unwrap();
        let mut caps = Vec::new();
        discover_just(&dir.join("justfile"), None, &mut caps);
        let names: Vec<_> = caps.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"build"), "got {names:?}");
        assert!(names.contains(&"test"), "got {names:?}");
        assert!(!names.contains(&"name"), "assignment leaked: {names:?}");
        assert!(!names.contains(&"set"), "reserved leaked: {names:?}");
    }

    #[test]
    fn a_header_says_how_many_arguments_its_recipe_takes() {
        for (line, wanted) in [
            ("build:", Some(("build", Some(0)))),
            ("@quiet a b: build", Some(("quiet", Some(2)))),
            ("deploy target=\"stage\":", Some(("deploy", Some(1)))),
            (
                "serve root='a:=b' port = \"8\\\"0:\" :",
                Some(("serve", Some(2))),
            ),
            (
                "at $when=`date +%H:%M` where=(HOST + (\":\" + p)):",
                Some(("at", Some(2))),
            ),
            (
                "f a=env(\"X:\", 'y') b=x'~/z' c=host d='''a:b''':",
                Some(("f", Some(4))),
            ),
            ("wide a  =  \"1\"  b:", Some(("wide", Some(2)))),
            ("any first *rest:", Some(("any", None))),
            ("some +files=\"a b\":", Some(("some", None))),
            ("late: build # it's := fine", Some(("late", Some(0)))),
            ("name := \"x:\"", None),
            ("set shell := [\"bash\"]", None),
            ("import:", None),
            ("    echo a:", None),
            ("half a=\"open:", None),
            ("odd ):", None),
        ] {
            let wanted = wanted.map(|(name, most)| (name.to_string(), most));
            assert_eq!(recipes(line).pop(), wanted, "{line}");
        }
    }

    #[test]
    fn a_script_of_a_relative_root_is_found_when_it_runs() {
        let mut caps = Vec::new();
        discover_script(Path::new("scripts/a.sh"), None, &mut caps);
        let inv = caps[0].invocation.as_ref().unwrap();
        assert_eq!((&*inv.args[0], &*inv.cwd), ("./a.sh", Path::new("scripts")));
    }

    /// Each file here once let a word too many through, and `just` ran it as a second recipe.
    #[test]
    fn an_uncertain_header_takes_no_argument() {
        let two = |a: Option<usize>, b| vec![("a".to_string(), a), ("b".to_string(), b)];
        for (text, wanted) in [
            // One name for two systems, of which this is one.
            (
                "[windows]\na:\n\n[unix]\na x:\nb:\n",
                Some(usize::from(cfg!(unix))),
            ),
            ("a:\na x:\nb:\n", Some(0)),
            // An option is no word of the row.
            ("[arg('p', long)]\na p='d':\nb:\n", Some(0)),
            (
                "[private, arg(\n  'p', long)]\n# why\na p='d':\nb:\n",
                Some(0),
            ),
            ("[arg ('p', long)]\na p='d':\nb:\n", Some(0)),
            ("[private,\n arg('p', long)]\na p='d':\nb:\n", Some(0)),
            // The recipe of another system: here a module, an alias or an import may answer.
            ("[private, dragonfly]\na x:\nb:\n", Some(0)),
            (
                "[dragonfly, unix]\na x:\nb:\n",
                Some(usize::from(cfg!(unix))),
            ),
            // A text inside `{{ }}` goes on: its second line is no recipe.
            ("a p:\n  echo {{ 'x\nb q: c\n' }}\n", Some(0)),
            ("a p:\n  echo {{ p }} }} {{p}}\nb:\n", Some(1)),
            ("[group('linux')]\na x:\nb:\n", Some(1)),
            ("a p=env ('HOME'):\nb:\n", Some(1)),
            // A text over more lines, and the quotes inside one.
            (
                "help := \'\'\'\na one two: usage\n\'\'\'\na:\nb:\n",
                Some(0),
            ),
            ("help := 'x\na one two: usage\n'\na:\nb:\n", Some(0)),
            ("a p=\"\"\"say \"hi there\" \"\"\":\nb:\n", Some(1)),
            ("a p=\'\'\'it's b c: \'\'\':\nb:\n", Some(1)),
            ("a p=f'{{ 'a b' }}':\nb:\n", Some(0)),
            // A header over more lines.
            ("a p \\\n  q:\n  echo \"it's\n\n  c d:\nb:\n", Some(2)),
            ("a p=(\n  'x'\n):\nb:\n", Some(1)),
            // The shell's own quotes end nothing.
            ("a *p:\n\techo it's \\\n\t'\nb:\n", None),
        ] {
            let mut found = recipes(text);
            found.dedup();
            assert_eq!(found, two(wanted, Some(0)), "{text}");
        }
        assert_eq!(recipes("a:\n  echo 'open"), [("a".to_string(), Some(0))]);
        assert_eq!(recipes("x := \"open\\"), []);
    }

    #[test]
    fn finds_cargo_bin_from_main() {
        let dir = scratch();
        let crate_dir = dir.join("mytool");
        fs::create_dir_all(crate_dir.join("src")).unwrap();
        fs::write(
            crate_dir.join("Cargo.toml"),
            "[package]\nname = \"mytool\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(crate_dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        let mut caps = Vec::new();
        discover_cargo(&crate_dir.join("Cargo.toml"), None, &mut caps);
        assert_eq!(caps.len(), 1);
        assert_eq!(caps[0].name, "mytool");
        assert_eq!(caps[0].kind, CapabilityKind::CargoBin);
    }

    #[test]
    fn virtual_manifest_yields_nothing() {
        let dir = scratch();
        fs::write(dir.join("Cargo.toml"), "[workspace]\nmembers = [\"a\"]\n").unwrap();
        let mut caps = Vec::new();
        discover_cargo(&dir.join("Cargo.toml"), None, &mut caps);
        assert!(caps.is_empty());
    }

    #[test]
    fn full_discover_walks_tree() {
        let dir = scratch();
        fs::create_dir_all(dir.join("proj")).unwrap();
        fs::write(dir.join("proj/justfile"), "serve:\n\techo hi\n").unwrap();
        let cfg = Config {
            root: dir.clone(),
            max_depth: 4,
            ..Config::default()
        };
        let caps = discover(&cfg);
        assert!(caps.iter().any(|c| c.name == "serve"));
    }

    /// A library of the examined tree is never opened; one that is no library only fails to load.
    #[test]
    fn a_plugin_loads_only_from_the_operators_folder() {
        let dir = scratch().with_extension("plugins");
        let _ = fs::remove_dir_all(&dir);
        for folder in ["tree/.weapon/plugins", "own"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
            fs::write(dir.join(folder).join("a.so"), "no library").unwrap();
        }
        let folders = ["tree/.weapon/plugins", "own"].map(|folder| dir.join(folder));
        for plugins_dir in folders.into_iter().chain([PathBuf::new()]) {
            let cfg = Config {
                root: dir.join("tree"),
                plugins_dir,
                ..Config::default()
            };
            assert!(discover(&cfg).is_empty());
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_submodule_is_found_once_and_names_its_module() {
        let dir = scratch().with_extension("external");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("external/tool")).unwrap();
        fs::write(dir.join("external/tool/justfile"), "scan:\n\techo hi\n").unwrap();
        let cfg = Config {
            root: dir.clone(),
            ..Config::default()
        };
        let found: Vec<_> = discover(&cfg)
            .into_iter()
            .filter(|c| c.name == "scan")
            .collect();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].module.as_deref(), Some("tool"));
    }

    #[test]
    fn discovers_rhai_scripts() {
        let dir = scratch();
        let scripts = dir.join("scripts");
        fs::create_dir_all(&scripts).unwrap();
        fs::write(scripts.join("sweep.rhai"), "count()\n").unwrap();
        fs::write(scripts.join("notes.txt"), "ignored\n").unwrap();
        let mut caps = Vec::new();
        discover_rhai(&scripts, &mut caps);
        assert_eq!(caps.len(), 1);
        assert_eq!(caps[0].kind, CapabilityKind::RhaiPipeline);
        assert_eq!(caps[0].id, "rhai-sweep");
        assert!(caps[0].invocation.is_none());
        // missing directory is a no-op
        let mut empty = Vec::new();
        discover_rhai(&dir.join("nope"), &mut empty);
        assert!(empty.is_empty());
    }

    #[test]
    fn discover_includes_rhai_via_config() {
        let dir = scratch();
        let scripts = dir.join("pipelines");
        fs::create_dir_all(&scripts).unwrap();
        fs::write(scripts.join("hello.rhai"), "count()\n").unwrap();
        let cfg = Config {
            root: dir.clone(),
            rhai_dir: PathBuf::from("pipelines"),
            max_depth: 4,
            ..Config::default()
        };
        let caps = discover(&cfg);
        assert!(caps
            .iter()
            .any(|c| c.kind == CapabilityKind::RhaiPipeline && c.name == "hello"));
    }

    #[test]
    fn scripts_binaries_and_modules_are_found() {
        let dir = scratch();
        let write = |path: &str, text: &str| {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("scripts/run.sh", "echo hi\n");
        write("scripts/page.mjs", "");
        write("scripts/notes.txt", "");
        write("notes/run.js", "");
        write(
            "app/Cargo.toml",
            "[package]\nname = \"app\"\n[[bin]]\nname = \"one\"\n[[bin]]\npath = \"x.rs\"\n",
        );
        write("mods/tool/justfile", "scan:\n\techo hi\n");
        write("mods/README.md", "");
        let cfg = Config {
            root: dir.clone(),
            modules_dir: PathBuf::from("mods"),
            ..Config::default()
        };
        let caps = discover(&cfg);
        let program = |name: &str| {
            let cap = caps.iter().find(|c| c.name == name)?;
            Some(cap.invocation.as_ref()?.program.clone())
        };
        assert_eq!(program("run.sh").as_deref(), Some("bash"));
        assert_eq!(program("page.mjs").as_deref(), Some("node"));
        assert_eq!(program("one").as_deref(), Some("cargo"));
        assert_eq!(program("notes.txt"), None);
        assert_eq!(program("run.js"), None);
        assert!(caps.iter().any(|c| c.module.as_deref() == Some("tool")));
    }

    #[test]
    fn unreadable_and_invalid_files_yield_nothing() {
        let dir = scratch();
        fs::write(dir.join("Cargo.toml"), "not toml [").unwrap();
        fs::write(dir.join("justfile"), "import:\n").unwrap();
        let mut caps = Vec::new();
        discover_cargo(&dir.join("Cargo.toml"), None, &mut caps);
        discover_cargo(&dir.join("absent.toml"), None, &mut caps);
        discover_just(&dir.join("justfile"), None, &mut caps);
        discover_just(&dir.join("absent"), None, &mut caps);
        // The path "." has no file name.
        scan_tree(Path::new("."), 0, None, None, &mut caps);
        assert!(caps.is_empty());
    }

    #[test]
    fn a_file_without_a_named_directory_is_labelled_root() {
        assert_eq!(rel_label(Path::new("justfile")), "root");
    }
}
