//! The Rhai scripts of a workspace, as an editor reads and writes them.
//!
//! Only plain `name.rhai` files directly in the configured folder. A name cannot leave it.

use std::io;
use std::path::PathBuf;

use crate::config::Config;

const ENDING: &str = ".rhai";

/// The folder of the scripts; `join` keeps an absolute `rhai_dir` as it is.
fn dir(cfg: &Config) -> PathBuf {
    cfg.root.join(&cfg.rhai_dir)
}

/// A name of letters, digits, `-` and `_`, at most 64, that ends in `.rhai`.
pub fn valid(name: &str) -> bool {
    let stem = name.strip_suffix(ENDING).unwrap_or_default();
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !stem.is_empty() && stem.len() <= 64 && stem.chars().all(plain)
}

fn path(cfg: &Config, name: &str) -> io::Result<PathBuf> {
    if valid(name) {
        return Ok(dir(cfg).join(name));
    }
    let why = "a script is named with letters, digits, - and _, and ends in .rhai";
    Err(io::Error::new(io::ErrorKind::InvalidInput, why))
}

/// The names of all scripts, sorted. A folder that is not there holds none.
pub fn names(cfg: &Config) -> Vec<String> {
    let files = std::fs::read_dir(dir(cfg)).into_iter().flatten().flatten();
    let mut names: Vec<String> = files
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|name| valid(name))
        .collect();
    names.sort();
    names
}

pub fn open(cfg: &Config, name: &str) -> io::Result<String> {
    std::fs::read_to_string(path(cfg, name)?)
}

/// Write a script, making the folder when it is the first one.
pub fn save(cfg: &Config, name: &str, script: &str) -> io::Result<()> {
    let path = path(cfg, name)?;
    std::fs::create_dir_all(dir(cfg))?;
    std::fs::write(path, script)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_saved_listed_and_opened_and_no_name_leaves_the_folder() {
        let root = std::env::temp_dir().join(format!("weapon-scripts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cfg = Config {
            root: root.clone(),
            ..Config::default()
        };
        assert_eq!(names(&cfg), Vec::<String>::new());
        save(&cfg, "b.rhai", "2").unwrap();
        save(&cfg, "a-1_x.rhai", "1").unwrap();
        std::fs::write(dir(&cfg).join("notes.txt"), "").unwrap();
        assert_eq!(names(&cfg), ["a-1_x.rhai", "b.rhai"]);
        assert_eq!(open(&cfg, "b.rhai").unwrap(), "2");
        let long = "x".repeat(65) + ".rhai";
        for name in [
            "../b.rhai",
            "a/b.rhai",
            ".rhai",
            "b",
            "b.rhai.sh",
            "",
            &long,
        ] {
            assert!(open(&cfg, name).is_err(), "{name}");
            assert!(save(&cfg, name, "").is_err(), "{name}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
