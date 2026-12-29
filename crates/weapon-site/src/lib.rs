//! The weapon website, in Czech and English.
//!
//! `data` projects the discovered capabilities and the words of `site/i18n/` into what Zola
//! reads; it refuses a word that lacks a language. `check` reads the built pages and refuses
//! a site that is not whole in both. `scripts/site-build.sh` runs both around `zola build`.

pub mod cases;
pub mod check;
pub mod html;
pub mod look;
pub mod model;
pub mod paper;
pub mod project;
pub mod topics;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The languages, the default first. A language's pages live under its prefix.
pub const LANGS: [(&str, &str); 2] = [("en", ""), ("cs", "cs/")];
/// Where production serves the site.
pub const ORIGIN: &str = "https://korczis.github.io";
/// The path of the site under its origin.
pub const ROOT: &str = "/weapon/";

const USAGE: &str =
    "usage: weapon-site data <capabilities.json> <site dir> <commit> <built at> <openapi.json>
       weapon-site check <site dir>
       weapon-site look <site dir>";

/// Run one command; the answer is what to print, the error why the build must stop.
pub fn run(args: &[&str]) -> Result<String, String> {
    match args {
        ["data", caps, site, commit, built_at, openapi] => {
            data(caps, Path::new(site), commit, built_at, openapi)
        }
        ["check", site] => check::site(Path::new(site)),
        ["look", site] => look::site(Path::new(site)),
        _ => Err(USAGE.into()),
    }
}

fn data(
    caps: &str,
    site: &Path,
    commit: &str,
    built_at: &str,
    openapi: &str,
) -> Result<String, String> {
    let caps = serde_json::from_str(&read(Path::new(caps))?).map_err(|e| format!("{caps}: {e}"))?;
    let openapi: serde_json::Value =
        serde_json::from_str(&read(Path::new(openapi))?).map_err(|e| format!("{openapi}: {e}"))?;
    let mut words = model::load(&read(&site.join("i18n/site.toml"))?)?;
    let proofs = theorems(&site.join("../lean/Weapon"))?;
    for lang in &mut words.by_lang {
        lang["proofs"] = proofs.into();
    }
    let about = model::load(&read(&site.join("i18n/capabilities.toml"))?)?;
    let references = read(&site.join("i18n/references.toml"))?;
    let topic_texts = texts(&site.join("i18n/topics"))?;
    let topic_ids: BTreeSet<String> = topic_texts.iter().map(|(id, _)| id.clone()).collect();
    let topics = topics::load(&references, &topic_texts)?;
    let cases = cases::load(
        &references,
        &topic_ids,
        &maybe_texts(&site.join("i18n/use-cases"))?,
        &maybe_texts(&site.join("i18n/applications"))?,
        &maybe_texts(&site.join("i18n/services"))?,
    )?;
    let mut faults = topics.unused(&cases.cited());
    faults.extend(cases.papers());
    if !faults.is_empty() {
        return Err(format!("i18n:\n  {}", faults.join("\n  ")));
    }
    let files = project::files(
        &caps, &words, &about, &topics, &cases, &openapi, commit, built_at,
    )?;
    for made in ["content", "data", "static/data"] {
        let dir = site.join(made);
        if dir.exists() {
            told(&dir, fs::remove_dir_all(&dir))?;
        }
    }
    for (path, text) in &files {
        let path = site.join(path);
        let dir = path.parent().unwrap_or(site);
        told(dir, fs::create_dir_all(dir))?;
        told(&path, fs::write(&path, text))?;
    }
    Ok(format!("site data: {} files", files.len()))
}

/// How many theorems the Lean files of a folder state.
fn theorems(dir: &Path) -> Result<usize, String> {
    let mut found = 0;
    for entry in told(dir, fs::read_dir(dir))?.flatten() {
        let text = read(&entry.path())?;
        found += text.lines().filter(|l| l.starts_with("theorem ")).count();
    }
    Ok(found)
}

/// The TOML files of an optional folder, or nothing when the folder is not there: use cases,
/// applications and services are content a site may carry or not, unlike the topics it must explain.
fn maybe_texts(dir: &Path) -> Result<Vec<(String, String)>, String> {
    if dir.exists() {
        texts(dir)
    } else {
        Ok(Vec::new())
    }
}

/// The TOML files of a folder: the name without its ending, and the text.
fn texts(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for entry in told(dir, fs::read_dir(dir))?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "toml") {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            out.push((name.into_owned(), read(&path)?));
        }
    }
    out.sort();
    Ok(out)
}

pub(crate) fn read(path: &Path) -> Result<String, String> {
    told(path, fs::read_to_string(path))
}

fn told<T>(path: &Path, done: std::io::Result<T>) -> Result<T, String> {
    done.map_err(|e| format!("{}: {e}", path.display()))
}
