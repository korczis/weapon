//! Read-only discovery of capabilities under a workspace tree.
//!
//! Discovery parses files and executes nothing of the tree it reads. `justfile` recipes,
//! Cargo binary targets, standalone scripts and vendored submodules all become
//! [`Capability`] records. A native plugin is known from the description beside its library, and only
//! from a folder outside the tree that the operator names ([`crate::plugin::trusted`]).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use regex::Regex;
use walkdir::WalkDir;

use crate::capability::{slug, Capability, CapabilityKind, Danger, Invocation};
use crate::chase::Chase;
use crate::config::Config;
use crate::definition::{bytes_of, hash, text_of, Definition, MOST_BYTES};
use crate::justfile::{ELSEWHERE, UNJUDGED};
use crate::signs::{follow, of_other, Found, Known};
use crate::trace::Ground;

/// The folders that are not looked into.
pub const SKIP_DIRS: &[&str] = &[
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

/// What a text of medium danger is told to be. It is not called safe.
pub const NO_SIGN: &str =
    "no listed sign in a text that weapon could follow; that is no proof that it does no harm";
/// What starts a program that weapon does not read is told to do, before the names of that code.
pub const CODE: &str = "it starts code that weapon does not read";
const AWAY: &str = "it is built from a file outside the workspace, which is not read";
/// The most files of a crate that are hashed, and their bytes together.
const SOURCES: usize = 1024;
const SOURCE_BYTES: usize = 16 << 20;

/// What was found, and what was found once more under a taken identifier and is therefore in no list.
#[derive(Debug, Default)]
pub struct Scan {
    pub caps: Vec<Capability>,
    pub twins: Vec<Capability>,
    /// The files that hold capabilities, and the folders, that could not be read. What they hold is in
    /// no list, which is not the same as nothing.
    pub missed: Vec<PathBuf>,
}

/// Scan the configured root and modules directory for capabilities.
pub fn discover(cfg: &Config) -> Vec<Capability> {
    scan(cfg).caps
}

/// What [`discover`] finds, without following a text, which takes most of its time. A script, a recipe
/// and a Cargo binary are high there with [`UNJUDGED`] as the reason: what nobody looked at is never shown
/// as harmless. A call reads the files itself.
pub fn names(cfg: &Config) -> Vec<Capability> {
    walk(cfg, false).caps
}

/// [`discover`], which also tells what has no identifier of its own.
pub fn scan(cfg: &Config) -> Scan {
    walk(cfg, true)
}

fn walk(cfg: &Config, judge: bool) -> Scan {
    let (mut caps, mut missed) = (Vec::new(), Vec::new());
    let modules_root = cfg.root.join(&cfg.modules_dir);
    scan_tree(
        &cfg.root,
        cfg.max_depth,
        None,
        Some(&modules_root),
        judge,
        &mut caps,
        &mut missed,
    );

    // Without a modules directory there is nothing to walk.
    for path in files(&modules_root) {
        if path.is_dir() {
            let module = path.file_name().map(|n| n.to_string_lossy().into_owned());
            scan_tree(
                &path,
                cfg.max_depth,
                module,
                None,
                judge,
                &mut caps,
                &mut missed,
            );
        }
    }

    // Rhai scripts in the scripts directory become first-class capabilities.
    if let Ok(dir) = crate::scripts::folder(cfg) {
        missed.extend(discover_rhai(&dir, &mut caps));
    }

    // A library is not opened here. Only the operator's own folder counts, because a call opens it.
    match crate::plugin::trusted(cfg) {
        Ok(files) => caps.extend(files.iter().flat_map(|f| crate::plugin::described(f))),
        Err(why) => tracing::warn!("no plugin is known: {why}"),
    }

    // Before the copies are dropped: which one is kept must not decide whether it runs.
    crate::federation::close_sources(&cfg.federation, &mut caps);
    crate::risk::settle(&mut caps, &cfg.danger);
    let twins = dedupe(&mut caps);
    Scan {
        caps,
        twins,
        missed,
    }
}

/// The capability as its files define it now, and the text of a saved script. The files are read
/// again, so a server that listed it long ago neither judges nor runs what is no longer there.
pub fn again(cfg: &Config, known: &Capability) -> Result<(Capability, Option<String>), String> {
    let (mut caps, mut text) = (Vec::new(), None);
    let module = known.module.as_deref();
    let tree = || match module {
        Some(module) => cfg.root.join(&cfg.modules_dir).join(module),
        None => cfg.root.clone(),
    };
    match known.kind {
        // Made by the program and not by a file.
        CapabilityKind::McpServer | CapabilityKind::Exec => return Ok((known.clone(), None)),
        // What could not be read has no definition either, but then its file is there. A saved script
        // that is not read is in no list.
        kind if kind != CapabilityKind::Plugin
            && known.definition.is_none()
            && (kind == CapabilityKind::RhaiPipeline || !known.source.exists()) =>
        {
            return Ok((known.clone(), None));
        }
        // The folder is judged again as well: since the list a library may have become a link into
        // the tree that is read.
        CapabilityKind::Plugin => {
            if !crate::plugin::trusted(cfg)?.contains(&known.source) {
                return Err(format!("the library of `{}` is no longer there", known.id));
            }
            caps = crate::plugin::described(&known.source);
        }
        CapabilityKind::JustRecipe => {
            discover_just(&known.source, module, &tree(), true, &mut caps);
        }
        CapabilityKind::CargoBin => {
            discover_cargo(&known.source, module, &tree(), true, &mut caps);
        }
        CapabilityKind::Script => discover_script(&known.source, module, &tree(), true, &mut caps),
        CapabilityKind::RhaiPipeline => {
            let read = pipeline(&known.source);
            (caps, text) = read.map_or((vec![], None), |(cap, text)| (vec![cap], Some(text)));
        }
    }
    crate::federation::close_sources(&cfg.federation, &mut caps);
    crate::risk::settle(&mut caps, &cfg.danger);
    let now = caps.into_iter().find(|c| c.id == known.id);
    let now = now.ok_or_else(|| format!("capability `{}` is no longer there", known.id))?;
    Ok((now, text))
}

/// What lies in a folder, by name, because a disk returns it in any order.
fn files(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = entries.map(|e| e.path()).collect();
    files.sort();
    files
}

/// The danger of a text by its signs, and why, with the code that it starts and nobody read. That is no
/// sign, but it is never left out.
fn judged(signs: Vec<String>, code: &BTreeSet<String>) -> (Danger, Vec<String>) {
    /// The most signs, and the most names of code, that are told of one capability.
    const MOST: usize = 8;
    let more = |all: usize| (all > MOST).then(|| format!("and {} more", all - MOST));
    let (danger, mut why) = match signs.len() {
        0 => (Danger::Medium, vec![NO_SIGN.into()]),
        _ => (Danger::High, signs.iter().take(MOST).cloned().collect()),
    };
    why.extend(more(signs.len()));
    if !code.is_empty() {
        let mut names: Vec<_> = code.iter().take(MOST).cloned().collect();
        names.extend(more(code.len()));
        why.push(format!("{CODE}: {}", names.join(", ")));
    }
    (danger, why)
}

/// Discover `.rhai` scripts as [`CapabilityKind::RhaiPipeline`] capabilities.
/// Those that could not be read are given back.
fn discover_rhai(dir: &Path, out: &mut Vec<Capability>) -> Vec<PathBuf> {
    let rhai = |path: &PathBuf| path.extension().and_then(|e| e.to_str()) == Some("rhai");
    let mut missed = Vec::new();
    for path in files(dir).into_iter().filter(rhai) {
        match pipeline(&path) {
            Some((cap, _)) => out.push(cap),
            None => missed.push(path),
        }
    }
    missed
}

/// Say of a file that it is not listed, and why.
fn unlisted(path: &Path, why: &str) {
    tracing::warn!(path = %path.display(), %why, "not listed");
}

/// One script and its text, which define each other: they come from one reading.
fn pipeline(path: &Path) -> Option<(Capability, String)> {
    let read = || match crate::scripts::own_file(path) {
        true => text_of(path),
        false => Err("is no plain file".into()),
    };
    let text = read().map_err(|why| unlisted(path, &why)).ok()?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pipeline");
    let cap = Capability {
        id: slug(&["rhai", stem]),
        kind: CapabilityKind::RhaiPipeline,
        name: stem.to_string(),
        description: format!("Rhai pipeline {}", path.display()),
        says: crate::says::opening(&text, "//"),
        source: path.to_path_buf(),
        module: None,
        tags: vec!["rhai".into(), "pipeline".into()],
        danger: Danger::Medium,
        why: vec!["each call that it makes is judged on its own".into()],
        definition: Some(Definition::file(text.as_bytes())),
        unread_code: vec![],
        ruled: None,
        invocation: None,
    };
    Some((cap, text))
}

/// Walk `root`, leaving out `except`: the submodules are walked on their own, so that
/// each of their capabilities is found once and names its module.
fn scan_tree(
    root: &Path,
    max_depth: usize,
    module: Option<String>,
    except: Option<&Path>,
    judge: bool,
    out: &mut Vec<Capability>,
    missed: &mut Vec<PathBuf>,
) {
    let walker = WalkDir::new(root)
        .max_depth(max_depth)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| !is_skipped(e.path()) && Some(e.path()) != except);

    let mut files = Vec::new();
    for entry in walker {
        match entry {
            Ok(entry) => files.extend(Kind::of(entry.path()).map(|kind| (kind, entry.into_path()))),
            Err(why) => missed.extend(why.path().map(Path::to_path_buf)),
        }
    }
    let module = module.as_deref();
    for (path, (caps, read)) in files.iter().zip(each(&files, |(kind, path)| {
        let mut caps = Vec::new();
        let read = match kind {
            Kind::Just => discover_just(path, module, root, judge, &mut caps),
            Kind::Cargo => discover_cargo(path, module, root, judge, &mut caps),
            Kind::Script => {
                discover_script(path, module, root, judge, &mut caps);
                true
            }
        };
        (caps, read)
    })) {
        out.extend(caps);
        missed.extend((!read).then(|| path.1.clone()));
    }
}

/// What a file is that holds capabilities.
#[derive(Clone, Copy)]
enum Kind {
    Just,
    Cargo,
    Script,
}

impl Kind {
    fn of(path: &Path) -> Option<Self> {
        match path.file_name()?.to_str()? {
            "justfile" | "Justfile" | ".justfile" => Some(Self::Just),
            "Cargo.toml" => Some(Self::Cargo),
            name => (is_script(name) && in_scripts_dir(path)).then_some(Self::Script),
        }
    }
}

/// The stack of a thread that follows a text, whose parts may lie deep in each other.
const STACK: usize = 16 << 20;

/// Do the same with each one, several at a time, and give the results in the order of the list. A folder
/// with many repositories holds so many texts that one after the other takes minutes.
fn each<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let many = std::thread::available_parallelism().map_or(1, |n| n.get().min(all.len()));
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(all.len()));
    let take = || {
        while let Some((at, one)) =
            Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|at| Some((at, all.get(at)?)))
        {
            let result = work(one);
            let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
            done.push((at, result));
        }
    };
    std::thread::scope(|threads| {
        // This one works too, so all is done also when the system has no thread to give.
        for _ in 1..many {
            let made = std::thread::Builder::new().stack_size(STACK);
            let _ = made.spawn_scoped(threads, take);
        }
        take();
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, result)| result).collect()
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

/// The folder of a file, by which an identifier tells two justfiles apart. The root itself is `root`,
/// whatever the folder is called that the tree lies in.
fn rel_label(path: &Path, module: Option<&str>, root: &Path) -> String {
    path.parent()
        .filter(|p| module.is_some() || *p != root)
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "root".into())
}

/// Whether it could be read is given back, here and for the next.
fn discover_just(
    path: &Path,
    module: Option<&str>,
    root: &Path,
    judge: bool,
    out: &mut Vec<Capability>,
) -> bool {
    let read = match judge {
        true => crate::justfile::read(path, root),
        false => crate::justfile::names(path),
    };
    let read = read.map_err(|why| unlisted(path, &why));
    let done = read.is_ok();
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let label = rel_label(path, module, root);
    for recipe in read.unwrap_or_default() {
        // A program that stands in no list is code that weapon does not read as well.
        let code: BTreeSet<_> = recipe.code.union(&recipe.strangers).cloned().collect();
        let judged = judged(recipe.signs, &code);
        let (name, (danger, why)) = (recipe.name, judged);
        out.push(Capability {
            id: slug(&[module.unwrap_or("local"), &label, "just", &name]),
            kind: CapabilityKind::JustRecipe,
            name: name.clone(),
            description: format!("just recipe `{name}` in {}", dir.display()),
            says: recipe.says,
            source: path.to_path_buf(),
            module: module.map(str::to_string),
            tags: vec!["just".into(), label.clone()],
            danger,
            why,
            definition: recipe.definition,
            unread_code: code.into_iter().collect(),
            ruled: None,
            invocation: Some(Invocation {
                program: "just".into(),
                args: vec!["--one".into(), name],
                cwd: dir.clone(),
                // `just` runs a word too many as a recipe of that name.
                max_extra: recipe.most,
            }),
        });
    }
    done
}

fn discover_cargo(
    path: &Path,
    module: Option<&str>,
    root: &Path,
    judge: bool,
    out: &mut Vec<Capability>,
) -> bool {
    let text = match text_of(path) {
        Ok(t) => t,
        Err(_) => return false,
    };
    let value: toml::Value = match toml::from_str(&text) {
        Ok(v) => v,
        Err(_) => return false,
    };
    // Skip virtual workspace manifests with no package.
    let pkg_name = value
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str());

    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let label = rel_label(path, module, root);

    let mut bins: Vec<(String, Option<&str>)> = Vec::new();
    if let Some(arr) = value.get("bin").and_then(|b| b.as_array()) {
        for b in arr {
            if let Some(n) = b.get("name").and_then(|n| n.as_str()) {
                bins.push((n.to_string(), b.get("path").and_then(|p| p.as_str())));
            }
        }
    }
    if bins.is_empty() {
        if let Some(name) = pkg_name {
            if dir.join("src/main.rs").exists() {
                bins.push((name.to_string(), Some("src/main.rs")));
            }
        }
    }

    // A `Cargo.toml` that is a link out of the tree is listed, and nothing more is told of it.
    let own = from_tree(path, root).is_some();
    let about = value.get("package").and_then(|p| p.get("description"));
    let about = about.and_then(|d| d.as_str()).filter(|_| own);
    let says = about.and_then(|d| crate::says::line([d]));
    let mut sources = Sources::default();
    if own && judge && !bins.is_empty() {
        sources.crates(&dir, &value, root);
    }
    for (bin, main) in bins {
        // Where Cargo looks for a binary that names no file.
        let usual = [
            format!("src/bin/{bin}.rs"),
            format!("src/bin/{bin}/main.rs"),
        ];
        let usual = usual.iter().map(String::as_str).chain(["src/main.rs"]);
        let places: Vec<_> = main.map_or_else(|| usual.collect(), |main| vec![main]);
        let main = places.iter().find(|p| dir.join(p).is_file());
        let mut sources = sources.clone();
        match main.filter(|_| judge) {
            Some(main) => sources.add(&dir.join(main), &dir, root),
            None => sources.unread = true,
        }
        let list = sources.list();
        let lines = |all: &[String]| all.concat();
        let mut definition = Definition::of([
            ("manifest", text.as_bytes()),
            ("source", list.as_bytes()),
            ("lock", lines(&sources.lock).as_bytes()),
            ("config", lines(&sources.config).as_bytes()),
        ]);
        if sources.unread {
            let what = "one or more of the source files that it is built from";
            definition.unread.push(what.into());
        }
        if sources.loose {
            let what = "a Cargo.lock that says which versions of other crates it is built from";
            definition.unread.push(what.into());
        }
        let code = format!("cargo run --bin {bin}");
        let (danger, why) = match own {
            _ if !judge => (Danger::High, UNJUDGED.into()),
            true if sources.away => (Danger::High, AWAY.into()),
            true => (Danger::Medium, format!("{CODE}: {code}")),
            false => (Danger::High, ELSEWHERE.to_string()),
        };
        out.push(Capability {
            id: slug(&[module.unwrap_or("local"), &label, "cargo", &bin]),
            kind: CapabilityKind::CargoBin,
            name: bin.clone(),
            description: format!("cargo binary `{bin}` in {}", dir.display()),
            says: says.clone(),
            source: path.to_path_buf(),
            module: module.map(str::to_string),
            tags: vec!["cargo".into(), "rust".into(), label.clone()],
            danger,
            why: vec![why],
            definition: (own && judge).then_some(definition),
            unread_code: vec![code],
            ruled: None,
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
    true
}

/// Where a file lies from the tree on, once every link is followed. None: outside of it.
fn from_tree(path: &Path, tree: &Path) -> Option<PathBuf> {
    let (path, tree) = (path.canonicalize().ok()?, tree.canonicalize().ok()?);
    Some(path.strip_prefix(tree).ok()?.to_path_buf())
}

/// The files that a crate is made of, each by its place and its hash.
#[derive(Debug, Clone, Default)]
struct Sources {
    files: std::collections::BTreeMap<String, String>,
    bytes: usize,
    /// Whether one was not read.
    unread: bool,
    /// Whether one lies outside the workspace.
    away: bool,
    /// `Cargo.lock`, and the settings of `cargo` with the folders above the crate that have some.
    lock: Vec<String>,
    config: Vec<String>,
    /// Whether it needs other crates and nothing says in which version.
    loose: bool,
}

/// What a manifest says of other folders: the crates it takes from there, whatever table names them.
fn near(value: &toml::Value, within: bool, out: &mut Vec<String>, any: &mut bool) {
    let Some(table) = value.as_table() else {
        return;
    };
    for (key, value) in table {
        let needs = key.ends_with("dependencies") || key == "patch" || key == "replace";
        *any |= needs && value.as_table().is_some_and(|t| !t.is_empty());
        match value.as_str() {
            Some(path) if within && key == "path" => out.push(path.into()),
            _ => near(value, within || needs, out, any),
        }
    }
}

/// The files that the text of a Rust file takes in: each name, or none where the text does not tell it.
fn included(text: &str) -> Vec<Option<String>> {
    static TAKES: OnceLock<Regex> = OnceLock::new();
    let takes = r#"\binclude\w*\s*!\s*[\(\[\{]\s*(?:"([^"\\]*)"\s*,?\s*[\)\]\}])?|\[\s*path\s*=\s*"([^"\\]*)""#;
    let takes = TAKES.get_or_init(|| Regex::new(takes).expect("a pattern"));
    let one = |c: regex::Captures| c.get(1).or(c.get(2)).map(|m| m.as_str().to_string());
    takes.captures_iter(text).map(one).collect()
}

impl Sources {
    /// Take in a crate with all that `cargo` builds it from in this tree: its sources, the crates it
    /// names by their folder, the manifests and settings above it, and the file that fixes the rest.
    fn crates(&mut self, dir: &Path, manifest: &toml::Value, tree: &Path) {
        let (mut waiting, mut any) = (Vec::new(), false);
        self.own(dir, manifest, dir, tree);
        let mut look = |value: &toml::Value, from: &Path, waiting: &mut Vec<PathBuf>| {
            let mut names = Vec::new();
            near(value, false, &mut names, &mut any);
            waiting.extend(names.iter().map(|n| from.join(n)));
        };
        look(manifest, dir, &mut waiting);
        let mut seen = std::collections::BTreeSet::from([dir.canonicalize().ok()]);
        // A crate in another folder is built with its own manifest, but with the settings of this one.
        for above in dir.ancestors() {
            if from_tree(above, tree).is_none() {
                break;
            }
            for name in [
                ".cargo/config.toml",
                ".cargo/config",
                "rust-toolchain.toml",
                "rust-toolchain",
            ] {
                self.note(above, name, tree, false);
            }
            if self.lock.is_empty() {
                self.note(above, "Cargo.lock", tree, true);
            }
            let file = above.join("Cargo.toml");
            if above != dir && file.symlink_metadata().is_ok() {
                self.add(&file, dir, tree);
                match text_of(&file).ok().and_then(|t| toml::from_str(&t).ok()) {
                    Some(value) => look(&value, above, &mut waiting),
                    None => self.unread = true,
                }
            }
        }
        while let Some(next) = waiting.pop() {
            if !seen.insert(next.canonicalize().ok()) {
                continue;
            }
            let file = next.join("Cargo.toml");
            let inside = from_tree(&file, tree).is_some();
            self.away |= !inside && file.exists();
            let text = inside.then(|| text_of(&file).ok()).flatten();
            let Some(value) = text.and_then(|t| toml::from_str::<toml::Value>(&t).ok()) else {
                self.unread = true;
                continue;
            };
            self.add(&file, dir, tree);
            self.own(&next, &value, dir, tree);
            look(&value, &next, &mut waiting);
        }
        self.loose = any && self.lock.is_empty();
    }

    /// The sources of one crate.
    fn own(&mut self, at: &Path, manifest: &toml::Value, dir: &Path, tree: &Path) {
        let named = |table: &str, key: &str| manifest.get(table)?.get(key)?.as_str();
        let build = named("package", "build").unwrap_or("build.rs");
        let places = ["src", build].into_iter().chain(named("lib", "path"));
        for place in places {
            if at.join(place).symlink_metadata().is_ok() {
                self.add(&at.join(place), dir, tree);
            }
        }
    }

    /// Take in the hash of a file that `cargo` looks for in this folder.
    fn note(&mut self, folder: &Path, name: &str, tree: &Path, lock: bool) {
        let file = folder.join(name);
        if file.symlink_metadata().is_err() {
            return;
        }
        let place = from_tree(folder, tree).map(|p| p.join(name).display().to_string());
        match place.zip(from_tree(&file, tree).and_then(|_| bytes_of(&file, MOST_BYTES).ok())) {
            Some((place, bytes)) => {
                let to = if lock {
                    &mut self.lock
                } else {
                    &mut self.config
                };
                to.push(format!("{place} {}\n", hash(&bytes)));
            }
            None => self.unread = true,
        }
    }

    /// Take a file or a folder in, with a place told from the folder of the crate on.
    fn add(&mut self, place: &Path, dir: &Path, tree: &Path) {
        for entry in WalkDir::new(place).sort_by_file_name() {
            let Ok(entry) = entry else {
                self.unread |= place.symlink_metadata().is_ok();
                continue;
            };
            let path = entry.path();
            if entry.file_type().is_dir() {
                continue;
            }
            // One that lies elsewhere is told by its place in the tree, whatever folder that lies in.
            let far = || Some(format!("//{}", from_tree(path, tree)?.display()));
            let own = path.strip_prefix(dir).ok().map(|p| p.display().to_string());
            let name = own.or_else(far).unwrap_or_default();
            if self.files.contains_key(&name) {
                continue;
            }
            self.away |= path.exists() && from_tree(path, tree).is_none();
            let left = SOURCE_BYTES - self.bytes;
            let room = self.files.len() < SOURCES && from_tree(path, tree).is_some();
            // A folder behind a link is not walked, so it cannot be read here.
            match room.then(|| bytes_of(path, MOST_BYTES.min(left as u64))) {
                Some(Ok(bytes)) => {
                    self.bytes += bytes.len();
                    self.files.insert(name, hash(&bytes));
                    let rust = path.extension().is_some_and(|e| e == "rs");
                    let text = rust.then(|| std::str::from_utf8(&bytes).ok()).flatten();
                    for name in text.map(included).into_iter().flatten() {
                        let file = name.zip(path.parent()).map(|(name, at)| at.join(name));
                        match file.filter(|f| f.is_file()) {
                            Some(file) => self.add(&file, dir, tree),
                            None => self.unread = true,
                        }
                    }
                }
                _ => {
                    self.unread = true;
                    if self.files.len() >= SOURCES {
                        return;
                    }
                }
            }
        }
    }

    fn list(&self) -> String {
        let line = |(name, hash): (&String, &String)| format!("{name} {hash}\n");
        self.files.iter().map(line).collect()
    }
}

fn discover_script(
    path: &Path,
    module: Option<&str>,
    root: &Path,
    judge: bool,
    out: &mut Vec<Capability>,
) {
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
    let place = from_tree(path, root);
    let read = match &place {
        _ if !judge => Err(UNJUDGED.to_string()),
        Some(_) => bytes_of(path, MOST_BYTES),
        // A link to nothing is no other place.
        None if path.exists() => Err(ELSEWHERE.to_string()),
        None => bytes_of(path, MOST_BYTES),
    };
    let mut definition = read.as_ref().ok().map(|bytes| Definition::file(bytes));
    let mut code = BTreeSet::new();
    let mark = if program == "node" { "//" } else { "#" };
    let text = read.as_ref().ok().and_then(|b| std::str::from_utf8(b).ok());
    let says = text.and_then(|text| crate::says::opening(text, mark));
    let (danger, why) = match &read {
        Err(why) if !judge => (Danger::High, vec![why.clone()]),
        Err(why) => (Danger::High, vec![format!("it was not read: {why}")]),
        Ok(bytes) => {
            let tree = root.canonicalize().unwrap_or_default();
            // It runs in the folder where its name lies, also when the file itself is a link.
            let folder = path.parent().and_then(|folder| from_tree(folder, root));
            let folder = folder.unwrap_or_default();
            let zero = format!("./{fname}");
            let ground = Ground {
                root: Some(&tree),
                folder: &folder.to_string_lossy(),
                zero: Some(&zero),
                ..Ground::default()
            };
            if program == "node" {
                code.extend(place.iter().map(|p| p.display().to_string()));
            }
            let found = match std::str::from_utf8(bytes) {
                // Node runs such a text too, with a sign in the place of what it cannot read.
                _ if program == "node" => of_other(&String::from_utf8_lossy(bytes), 1),
                Err(_) => vec![Found::unread(1, "a text that is not UTF-8")],
                Ok(text) => {
                    let traced = follow(text, 1, &ground);
                    let reached = Chase::new(Some(&tree)).reach(&traced.runs);
                    let known = Known::of(traced.runs.iter().chain(reached.runs()), &ground);
                    code.clone_from(&reached.code);
                    code.extend(reached.strangers(&traced));
                    definition = definition.map(|made| reached.defines(made));
                    reached.signs(&traced, &known)
                }
            };
            let signs = found.iter().map(Found::told).collect();
            // No text was followed there, so nothing is said of one.
            match judged(signs, &code) {
                (Danger::Medium, why) if program == "node" => (Danger::Medium, why[1..].to_vec()),
                judged => judged,
            }
        }
    };
    out.push(Capability {
        id: slug(&[module.unwrap_or("local"), fname]),
        kind: CapabilityKind::Script,
        name: fname.to_string(),
        description: format!("{program} script {}", path.display()),
        says,
        source: path.to_path_buf(),
        module: module.map(str::to_string),
        tags: vec!["script".into(), ext.to_string()],
        danger,
        why,
        definition,
        unread_code: code.into_iter().collect(),
        ruled: None,
        invocation: Some(Invocation {
            program: program.into(),
            // It starts in its own folder, also when the root is a relative path.
            args: vec![format!("./{fname}")],
            cwd: path.parent().unwrap_or(Path::new(".")).to_path_buf(),
            max_extra: None,
        }),
    });
}

/// Keep the first capability for any duplicated id, and give back the others.
fn dedupe(caps: &mut Vec<Capability>) -> Vec<Capability> {
    let mut seen = std::collections::HashSet::new();
    let all = std::mem::take(caps).into_iter();
    let (own, twins) = all.partition(|c: &Capability| seen.insert(c.id.clone()));
    *caps = own;
    caps.sort_by(|a, b| a.id.cmp(&b.id));
    twins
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
        discover_just(&dir.join("justfile"), None, &dir, true, &mut caps);
        let names: Vec<_> = caps.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"build"), "got {names:?}");
        assert!(names.contains(&"test"), "got {names:?}");
        assert!(!names.contains(&"name"), "assignment leaked: {names:?}");
        assert!(!names.contains(&"set"), "reserved leaked: {names:?}");
    }

    #[test]
    fn a_script_of_a_relative_root_is_found_when_it_runs() {
        let mut caps = Vec::new();
        discover_script(
            Path::new("scripts/a.sh"),
            None,
            Path::new("."),
            true,
            &mut caps,
        );
        let inv = caps[0].invocation.as_ref().unwrap();
        assert_eq!((&*inv.args[0], &*inv.cwd), ("./a.sh", Path::new("scripts")));
    }

    #[test]
    fn a_list_of_names_finds_the_same_and_shows_nothing_as_harmless() {
        let dir = scratch();
        for folder in ["scripts", "src", ".weapon/scripts"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let manifest = "[package]\nname = \"tool\"\nversion = \"0.1.0\"\n";
        for (name, text) in [
            ("justfile", "a: b\n\techo a\nb:\n\techo b\nb:\n\techo c\n"),
            ("scripts/calm.sh", "echo a\n"),
            ("scripts/calm.mjs", "a()\n"),
            ("Cargo.toml", manifest),
            ("src/main.rs", "fn main() {}\n"),
            (".weapon/scripts/count.rhai", "count()\n"),
        ] {
            fs::write(dir.join(name), text).unwrap();
        }
        let cfg = Config {
            root: dir,
            ..Config::default()
        };
        let (all, bare) = (discover(&cfg), names(&cfg));
        let ids = |caps: &[Capability]| caps.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        assert_eq!((ids(&all), all.len()), (ids(&bare), 6));
        for (cap, bare) in all.iter().zip(&bare) {
            assert_eq!(cap.danger, Danger::Medium, "{cap:?}");
            if cap.kind != CapabilityKind::RhaiPipeline {
                let told = (bare.danger, bare.definition.is_none());
                assert_eq!(
                    (told, &*bare.why),
                    ((Danger::High, true), &[UNJUDGED.into()][..])
                );
            }
            // What a call goes by is read then, so it is the same from either list.
            let now = again(&cfg, bare).unwrap().0;
            assert_eq!(
                (now.danger, now.definition),
                (cap.danger, cap.definition.clone())
            );
        }
    }

    #[test]
    fn a_text_with_signs_is_high_and_says_why() {
        let dir = scratch();
        fs::create_dir_all(dir.join("scripts/folder.sh")).unwrap();
        let long = "git push\n".repeat(9);
        for (name, text) in [
            ("calm.sh", "echo a\n"),
            ("push.mjs", "exec('git push')\n"),
            ("calm.mjs", "a()\n"),
            ("many.sh", &long),
        ] {
            fs::write(dir.join("scripts").join(name), text).unwrap();
        }
        let cfg = Config {
            root: dir.clone(),
            ..Config::default()
        };
        let caps = discover(&cfg);
        let told = |name: &str| {
            let cap = caps.iter().find(|c| c.name == name).unwrap();
            (cap.danger, cap.why.clone())
        };
        assert_eq!(told("calm.sh"), (Danger::Medium, vec![NO_SIGN.to_string()]));
        let other = format!("{CODE}: scripts/push.mjs");
        assert_eq!(
            told("calm.mjs"),
            (Danger::Medium, vec![format!("{CODE}: scripts/calm.mjs")])
        );
        let push = "line 1: `git push` changes something on another machine".to_string();
        assert_eq!(told("push.mjs"), (Danger::High, vec![push, other]));
        fs::write(dir.join("scripts/odd.sh"), b"echo \xff\n").unwrap();
        let odd = discover(&cfg)
            .into_iter()
            .find(|c| c.name == "odd.sh")
            .unwrap();
        assert_eq!(odd.why, ["line 1: a text that is not UTF-8 is not read"]);
        // Node runs a text with a byte that is no letter, so such a byte hides no sign.
        fs::write(dir.join("scripts/odd.mjs"), b"// \xff\nexec('git push')\n").unwrap();
        let odd = discover(&cfg)
            .into_iter()
            .find(|c| c.name == "odd.mjs")
            .unwrap();
        assert_eq!(odd.danger, Danger::High);
        assert!(odd.why[0].starts_with("line 2: `git push`"), "{odd:?}");
        let (danger, why) = told("many.sh");
        assert_eq!(
            (danger, why.len(), why[8].as_str()),
            (Danger::High, 9, "and 1 more")
        );
        let (danger, why) = told("folder.sh");
        assert_eq!(danger, Danger::High);
        assert!(why[0].starts_with("it was not read: "), "{why:?}");
    }

    #[test]
    fn a_binary_is_defined_by_the_file_it_starts_in() {
        let dir = scratch();
        fs::create_dir_all(dir.join("src/bin/two")).unwrap();
        let bins = "[[bin]]\nname = \"one\"\npath = \"one.rs\"\n[[bin]]\nname = \"two\"\n[[bin]]\nname = \"none\"\npath = \"no.rs\"\n";
        fs::write(dir.join("Cargo.toml"), bins).unwrap();
        fs::write(dir.join("one.rs"), "1").unwrap();
        fs::write(dir.join("src/bin/two/main.rs"), "2").unwrap();
        let mut caps = Vec::new();
        discover_cargo(&dir.join("Cargo.toml"), None, &dir, true, &mut caps);
        let made: Vec<_> = caps
            .iter()
            .map(|c| c.definition.as_ref().unwrap())
            .collect();
        let list = |names: &[(&str, &str)]| {
            let lines = names.iter().map(|(n, t)| format!("{n} {}\n", hash(t)));
            hash(lines.collect::<String>())
        };
        let two = ("src/bin/two/main.rs", "2");
        assert_eq!(made[0].parts["source"], list(&[("one.rs", "1"), two]));
        assert_eq!(made[1].parts["source"], list(&[two]));
        assert_eq!((made[0].unread.len(), made[2].unread.len()), (0, 1));
        assert_eq!(caps[0].danger, Danger::Medium);
        assert_eq!(caps[0].unread_code, ["cargo run --bin one"]);
        // Another file of the crate, and the program that builds it, belong to it.
        let source = || {
            let mut caps = Vec::new();
            discover_cargo(&dir.join("Cargo.toml"), None, &dir, true, &mut caps);
            let made = caps.remove(0).definition.unwrap();
            (made.sha256, made.unread.len())
        };
        let before = source();
        fs::write(dir.join("src/lib.rs"), "3").unwrap();
        let more = source();
        fs::write(dir.join("build.rs"), "4").unwrap();
        let built = source();
        assert!(before != more && more != built && built.1 == 0);
        fs::write(dir.join("src/big"), vec![b'x'; MOST_BYTES as usize + 1]).unwrap();
        assert_eq!(source().1, 1);
        fs::remove_file(dir.join("src/big")).unwrap();
        for n in 0..=SOURCES {
            fs::write(dir.join("src").join(n.to_string()), "").unwrap();
        }
        assert_eq!(source().1, 1);
    }

    /// What `cargo` builds the program from beside its own folder belongs to it as well.
    #[test]
    fn a_binary_is_defined_by_all_that_it_is_built_from() {
        let dir = scratch();
        let put = |name: &str, text: &str| {
            fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
            fs::write(dir.join(name), text).unwrap();
        };
        put(
            "Cargo.toml",
            "[workspace]\n[workspace.dependencies]\nfar = { path = \"far\" }\n",
        );
        put("app/Cargo.toml", "[package]\nname = \"app\"\n[dependencies]\ndep = { path = \"../dep\" }\nfar.workspace = true\n");
        put("app/src/main.rs", "include!(\"../../gen.rs\"); include_str!(\"a.txt\",); #[path = \"../odd.rs\"] mod odd;");
        for name in [
            "app/src/a.txt",
            "app/odd.rs",
            "gen.rs",
            "dep/src/lib.rs",
            "dep/own.rs",
            "far/src/lib.rs",
        ] {
            put(name, "");
        }
        put("dep/Cargo.toml", "[package]\nname = \"dep\"\nbuild = \"own.rs\"\n[dependencies]\napp = { path = \"../app\" }\n");
        put("far/Cargo.toml", "[package]\nname = \"far\"\n");
        let made = || {
            let mut caps = Vec::new();
            discover_cargo(&dir.join("app/Cargo.toml"), None, &dir, true, &mut caps);
            caps.remove(0).definition.unwrap()
        };
        assert!(made().unread[0].contains("Cargo.lock"));
        put("Cargo.lock", "1");
        let mut before = made();
        assert_eq!(before.unread, [""; 0]);
        for (name, part) in [
            ("Cargo.lock", "lock"),
            (".cargo/config.toml", "config"),
            ("app/.cargo/config", "config"),
            ("rust-toolchain", "config"),
            ("gen.rs", "source"),
            ("app/src/a.txt", "source"),
            ("app/odd.rs", "source"),
            ("dep/own.rs", "source"),
            ("dep/src/lib.rs", "source"),
            ("far/src/lib.rs", "source"),
        ] {
            put(name, "// other");
            let now = made();
            assert_ne!(before.parts.get(part), now.parts.get(part), "{name}");
            before = now;
        }
        for (name, text) in [
            (
                "app/src/more.rs",
                "include!(concat!(env!(\"OUT_DIR\"), \"/x.rs\"));",
            ),
            ("app/src/more.rs", "include_dir!(\"$CARGO_MANIFEST_DIR/x\")"),
            ("dep/Cargo.toml", "no toml"),
            ("Cargo.toml", "no toml"),
        ] {
            let was = fs::read(dir.join(name)).unwrap_or_default();
            put(name, text);
            assert_eq!(made().unread.len(), 1, "{name}");
            fs::write(dir.join(name), was).unwrap();
        }
        fs::remove_file(dir.join("Cargo.lock")).unwrap();
        fs::create_dir(dir.join("Cargo.lock")).unwrap();
        assert_eq!(made().unread.len(), 2);
    }

    /// A link that leaves the tree is listed as high, and no hash of what lies there is told.
    #[cfg(unix)]
    #[test]
    fn what_lies_outside_the_tree_is_not_read() {
        use std::os::unix::fs::symlink;
        let base = scratch().with_extension("outside");
        let _ = fs::remove_dir_all(&base);
        let root = base.join("tree");
        for folder in ["tree/scripts", "tree/app", "tree/own/src", "far/src"] {
            fs::create_dir_all(base.join(folder)).unwrap();
        }
        let far = base.join("far");
        fs::write(far.join("a.sh"), "echo a\n").unwrap();
        fs::write(far.join("justfile"), "far:\n\techo a\nfar:\n").unwrap();
        fs::write(far.join("Cargo.toml"), "[package]\nname = \"far\"\n").unwrap();
        fs::write(far.join("src/main.rs"), "fn main() {}").unwrap();
        symlink(far.join("a.sh"), root.join("scripts/a.sh")).unwrap();
        symlink(far.join("justfile"), root.join("justfile")).unwrap();
        symlink(far.join("Cargo.toml"), root.join("app/Cargo.toml")).unwrap();
        symlink(far.join("src"), root.join("app/src")).unwrap();
        fs::write(
            root.join("own/Cargo.toml"),
            "[[bin]]\nname = \"up\"\npath = \"../../far/src/main.rs\"\n",
        )
        .unwrap();
        symlink(far.join("src/main.rs"), root.join("own/src/lib.rs")).unwrap();
        let cfg = Config {
            root: root.clone(),
            ..Config::default()
        };
        let caps = discover(&cfg);
        assert_eq!(caps.len(), 4);
        let hidden = hash("fn main() {}");
        for cap in &caps {
            assert_eq!(cap.danger, Danger::High, "{cap:?}");
            match &cap.definition {
                None => assert!(cap.why.iter().any(|w| w.contains(ELSEWHERE)), "{cap:?}"),
                Some(made) => {
                    assert_eq!((cap.name.as_str(), made.unread.len()), ("up", 1));
                    assert_eq!(made.parts.len(), 1);
                }
            }
            assert!(!format!("{cap:?}").contains(&hidden));
            // A call reads it again and comes to the same.
            assert_eq!(again(&cfg, cap).unwrap().0.danger, Danger::High);
        }
        fs::remove_dir_all(&base).unwrap();
    }

    /// A crate that is taken from a folder outside the tree is not read, and its program says so.
    #[test]
    fn a_crate_that_needs_one_outside_the_tree_is_high() {
        let base = scratch().with_extension("needs");
        let _ = fs::remove_dir_all(&base);
        let root = base.join("tree");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(base.join("far")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(base.join("far/Cargo.toml"), "[package]\nname = \"far\"\n").unwrap();
        let cfg = Config {
            root: root.clone(),
            ..Config::default()
        };
        let why = |needs: &str| {
            let text = format!("[package]\nname = \"near\"\n[dependencies]\n{needs}");
            fs::write(root.join("Cargo.toml"), text).unwrap();
            let caps = discover(&cfg);
            assert_eq!(caps.len(), 1);
            (caps[0].danger, caps[0].why.iter().any(|w| w == AWAY))
        };
        assert_eq!(why("far = { path = \"../far\" }\n"), (Danger::High, true));
        // One that is not there cannot be built, so nothing of it is called unread from outside.
        assert!(!why("far = { path = \"../gone\" }\n").1);
        fs::remove_dir_all(&base).unwrap();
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
        discover_cargo(&crate_dir.join("Cargo.toml"), None, &dir, true, &mut caps);
        assert_eq!(caps.len(), 1);
        assert_eq!(caps[0].name, "mytool");
        assert_eq!(caps[0].kind, CapabilityKind::CargoBin);
        let unread = |cap: &Capability| cap.definition.as_ref().unwrap().unread.len();
        let whole = unread(&caps[0]);
        // A folder that cannot be opened is told, or two different trees would have one hash.
        let shut = crate_dir.join("src/shut");
        fs::create_dir(&shut).unwrap();
        let mode = |bits| std::os::unix::fs::PermissionsExt::from_mode(bits);
        fs::set_permissions(&shut, mode(0)).unwrap();
        discover_cargo(&crate_dir.join("Cargo.toml"), None, &dir, true, &mut caps);
        fs::set_permissions(&shut, mode(0o755)).unwrap();
        assert_eq!(unread(&caps[1]), whole + 1);
    }

    #[test]
    fn a_file_that_is_gone_gives_nothing_and_the_shell_of_weapon_has_no_file() {
        let (dir, mut caps) = (scratch(), Vec::new());
        assert!(pipeline(&dir.join("none.rhai")).is_none());
        assert!(!discover_just(
            &dir.join("justfile"),
            None,
            &dir,
            true,
            &mut caps
        ));
        assert!(caps.is_empty());
        fs::write(dir.join("justfile"), "a:\n    echo x\n").unwrap();
        assert!(discover_just(
            &dir.join("justfile"),
            None,
            &dir,
            true,
            &mut caps
        ));
        let own = Capability {
            kind: CapabilityKind::Exec,
            ..caps.remove(0)
        };
        let (same, text) = again(&Config::default(), &own).unwrap();
        assert_eq!((same.id, text), (own.id, None));
    }

    #[test]
    fn virtual_manifest_yields_nothing() {
        let dir = scratch();
        fs::write(dir.join("Cargo.toml"), "[workspace]\nmembers = [\"a\"]\n").unwrap();
        let mut caps = Vec::new();
        discover_cargo(&dir.join("Cargo.toml"), None, &dir, true, &mut caps);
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

    /// A library of the examined tree is not even listed. One of the operator's folder is, unopened.
    #[test]
    fn a_plugin_loads_only_from_the_operators_folder() {
        let dir = scratch().with_extension("plugins");
        let _ = fs::remove_dir_all(&dir);
        for folder in ["tree/.weapon/plugins", "own"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
            fs::write(dir.join(folder).join("a.so"), "no library").unwrap();
        }
        let folders = ["tree/.weapon/plugins", "own"].map(|folder| dir.join(folder));
        for (plugins_dir, known) in folders.into_iter().zip([0, 1]).chain([(PathBuf::new(), 0)]) {
            let cfg = Config {
                root: dir.join("tree"),
                plugins_dir,
                ..Config::default()
            };
            assert_eq!(discover(&cfg).len(), known);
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

    /// A folder of scripts that a link leads out of the tree belongs to somebody else.
    #[cfg(unix)]
    #[test]
    fn scripts_behind_a_link_out_of_the_tree_are_not_found() {
        let both = scratch();
        let (dir, far) = (both.join("root"), both.join("far"));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(&far).unwrap();
        fs::write(far.join("hello.rhai"), "count()\n").unwrap();
        std::os::unix::fs::symlink(&far, dir.join("pipelines")).unwrap();
        let of = |rhai_dir: PathBuf| {
            let root = dir.clone();
            let caps = discover(&Config {
                root,
                rhai_dir,
                ..Config::default()
            });
            caps.iter().any(|c| c.name == "hello")
        };
        assert!(!of("pipelines".into()));
        // The operator named this place itself.
        assert!(of(dir.join("pipelines")));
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
        let own = caps.iter().find(|c| c.module.as_deref() == Some("tool"));
        let own = own.unwrap();
        // One of a module is read again in the folder of that module.
        assert_eq!(again(&cfg, own).unwrap().0.definition, own.definition);
    }

    #[test]
    fn unreadable_and_invalid_files_yield_nothing() {
        let dir = scratch();
        fs::write(dir.join("Cargo.toml"), "not toml [").unwrap();
        fs::write(dir.join("justfile"), "import:\n").unwrap();
        let mut caps = Vec::new();
        discover_cargo(&dir.join("Cargo.toml"), None, &dir, true, &mut caps);
        discover_cargo(&dir.join("absent.toml"), None, &dir, true, &mut caps);
        discover_just(&dir.join("justfile"), None, &dir, true, &mut caps);
        discover_just(&dir.join("absent"), None, &dir, true, &mut caps);
        // The path "." has no file name.
        let mut missed = Vec::new();
        scan_tree(Path::new("."), 0, None, None, true, &mut caps, &mut missed);
        assert_eq!(missed, [""; 0].map(PathBuf::from));
        assert!(caps.is_empty());
    }

    #[test]
    fn a_file_without_a_named_directory_is_labelled_root() {
        let label = |file, module| rel_label(Path::new(file), module, Path::new("/a/tree"));
        assert_eq!(label("justfile", None), "root");
        assert_eq!(label("/a/tree/justfile", None), "root");
        assert_eq!(label("/a/tree/x/justfile", None), "x");
        // A module keeps its own name, which does not depend on where the tree lies.
        assert_eq!(label("/a/tree/justfile", Some("tree")), "tree");
    }

    /// The recipes of one text with the most arguments of each.
    fn recipes(text: &str) -> Vec<(String, Option<usize>)> {
        let dir = scratch();
        let file = dir.join("justfile");
        fs::write(&file, text).unwrap();
        let read = crate::justfile::read(&file, &dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        read.into_iter().map(|r| (r.name, r.most)).collect()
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
    fn a_capability_tells_what_its_file_says_of_itself() {
        let root = scratch();
        let put = |name: &str, text: &str| {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        put("justfile", "# Apart.\n\n# Builds\n# it all.\n[private]\nbuild:\n\tls\n\nx := '1'\nbare:\n\tls\n# Of x.\ny := '1'\nlast:\n\tls\n");
        put("scripts/a.sh", "#!/bin/sh\n# Runs a.\n\nls\n");
        put("scripts/b.mjs", "// Runs b.\nx();\n");
        put("scripts/c.sh", "ls\n");
        put(
            "tool/Cargo.toml",
            "[package]\nname = 'tool'\ndescription = 'A tool.'\n",
        );
        put("tool/src/main.rs", "fn main() {}\n");
        put("rhai/p.rhai", "// Joins them.\n1\n");
        let cfg = Config {
            root: root.clone(),
            rhai_dir: root.join("rhai"),
            ..Config::default()
        };
        let all = discover(&cfg);
        let says = |name: &str| {
            let one = all.iter().find(|c| c.name == name).unwrap();
            one.says.clone()
        };
        for (name, wanted) in [
            ("build", Some("Builds it all.")),
            ("bare", None),
            ("last", None),
            ("a.sh", Some("Runs a.")),
            ("b.mjs", Some("Runs b.")),
            ("c.sh", None),
            ("tool", Some("A tool.")),
            ("p", Some("Joins them.")),
        ] {
            assert_eq!(says(name).as_deref(), wanted, "{name}");
        }
        // It is marked as the text of a stranger wherever it is shown, and a list can be searched by it.
        let shown = serde_json::to_value(all.iter().find(|c| c.name == "a.sh").unwrap()).unwrap();
        assert_eq!(shown["untrusted_text"], "Runs a.");
        let filter = crate::registry::Filter {
            query: Some("JOINS".into()),
            ..Default::default()
        };
        let found = crate::registry::Registry::new(all);
        assert_eq!(found.list(&filter).len(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
