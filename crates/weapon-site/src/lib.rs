//! The weapon website, in Czech and English.
//!
//! `data` projects the discovered capabilities and the words of `site/i18n/` into what Zola
//! reads; it refuses a word that lacks a language. `check` reads the built pages and refuses
//! a site that is not whole in both. `scripts/site-build.sh` runs both around `zola build`.

pub mod check;
pub mod html;
pub mod model;
pub mod project;
pub mod topics;

use std::fs;
use std::path::Path;

/// The languages, the default first. A language's pages live under its prefix.
pub const LANGS: [(&str, &str); 2] = [("en", ""), ("cs", "cs/")];
/// Where production serves the site.
pub const ORIGIN: &str = "https://korczis.github.io";
/// The path of the site under its origin.
pub const ROOT: &str = "/weapon/";

const USAGE: &str = "usage: weapon-site data <capabilities.json> <site dir> <commit> <built at>
       weapon-site check <site dir>";

/// Run one command; the answer is what to print, the error why the build must stop.
pub fn run(args: &[&str]) -> Result<String, String> {
    match args {
        ["data", caps, site, commit, built_at] => data(caps, Path::new(site), commit, built_at),
        ["check", site] => check::site(Path::new(site)),
        _ => Err(USAGE.into()),
    }
}

fn data(caps: &str, site: &Path, commit: &str, built_at: &str) -> Result<String, String> {
    let caps = serde_json::from_str(&read(Path::new(caps))?).map_err(|e| format!("{caps}: {e}"))?;
    let words = model::load(&read(&site.join("i18n/site.toml"))?)?;
    let about = model::load(&read(&site.join("i18n/capabilities.toml"))?)?;
    let topics = topics::load(
        &read(&site.join("i18n/references.toml"))?,
        &texts(&site.join("i18n/topics"))?,
    )?;
    let files = project::files(&caps, &words, &about, &topics, commit, built_at)?;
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
