//! Read-only discovery of capabilities under a workspace tree.
//!
//! Discovery never executes anything: it parses files only. `justfile` recipes,
//! Cargo binary targets, standalone scripts and vendored submodules all become
//! [`Capability`] records.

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

fn recipe_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // A just recipe header: optional `@`, a name, optional parameters, then `:`
    // not followed by `=` (which would be an assignment).
    RE.get_or_init(|| {
        Regex::new(r"^@?([A-Za-z0-9_][A-Za-z0-9_-]*)\s*([^:=\n]*):(?:$|[^=])").unwrap()
    })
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
    discover_rhai(&cfg.root.join(&cfg.rhai_dir), &mut caps);

    // Native plugins (.so/.dll/.dylib) contribute capabilities via the C ABI.
    caps.extend(crate::plugin_ffi::load_dir(
        &cfg.root.join(&cfg.plugins_dir),
    ));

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
        if path.extension().and_then(|e| e.to_str()) != Some("rhai") {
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
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return,
    };
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let label = rel_label(path);
    for line in text.lines() {
        if line.starts_with(char::is_whitespace) || line.contains(":=") {
            continue;
        }
        if let Some(caps) = recipe_re().captures(line) {
            let name = caps.get(1).map(|m| m.as_str()).unwrap_or_default();
            if name.is_empty() || RESERVED.contains(&name) {
                continue;
            }
            out.push(Capability {
                id: slug(&[module.unwrap_or("local"), &label, "just", name]),
                kind: CapabilityKind::JustRecipe,
                name: name.to_string(),
                description: format!("just recipe `{name}` in {}", dir.display()),
                source: path.to_path_buf(),
                module: module.map(str::to_string),
                tags: vec!["just".into(), label.clone()],
                danger: Danger::Medium,
                invocation: Some(Invocation {
                    program: "just".into(),
                    args: vec![name.to_string()],
                    cwd: dir.clone(),
                }),
            });
        }
    }
}

const RESERVED: &[&str] = &["set", "export", "alias", "import", "mod"];

fn discover_cargo(path: &Path, module: Option<&str>, out: &mut Vec<Capability>) {
    let text = match std::fs::read_to_string(path) {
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
            args: vec![path.to_string_lossy().into_owned()],
            cwd: path.parent().unwrap_or(Path::new(".")).to_path_buf(),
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
