//! The Rhai scripts of a workspace, as an editor reads and writes them.
//!
//! Only plain `name.rhai` files directly in the configured folder. A name cannot leave it.

use std::io;
use std::path::{Path, PathBuf};

use crate::config::Config;

const ENDING: &str = ".rhai";

/// The folder of the scripts; `join` keeps an absolute `rhai_dir` as it is.
fn dir(cfg: &Config) -> PathBuf {
    cfg.root.join(&cfg.rhai_dir)
}

/// The folder, unless a link leads it out of the examined tree. An absolute `rhai_dir` is the
/// operator's own word and may be anywhere.
pub fn folder(cfg: &Config) -> io::Result<PathBuf> {
    let dir = dir(cfg);
    let (Ok(real), Ok(root)) = (dir.canonicalize(), cfg.root.canonicalize()) else {
        return Ok(dir);
    };
    if cfg.rhai_dir.is_absolute() || real.starts_with(root) {
        return Ok(dir);
    }
    let why = "the scripts folder is a link out of the tree; name it in `rhai_dir`";
    Err(io::Error::new(io::ErrorKind::InvalidInput, why))
}

/// A name of letters, digits, `-` and `_`, at most 64, that ends in `.rhai`.
pub fn valid(name: &str) -> bool {
    let stem = name.strip_suffix(ENDING).unwrap_or_default();
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !stem.is_empty() && stem.len() <= 64 && stem.chars().all(plain)
}

fn path(cfg: &Config, name: &str) -> io::Result<PathBuf> {
    if valid(name) {
        return Ok(folder(cfg)?.join(name));
    }
    let why = "a script is named with letters, digits, - and _, and ends in .rhai";
    Err(io::Error::new(io::ErrorKind::InvalidInput, why))
}

/// Is this a file of its own? A link in the folder may name any file of the machine, the
/// server's token among them, so a link is neither read nor written through.
pub fn own_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}

fn linked() -> io::Error {
    let why = "not a plain file in the scripts folder";
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

/// The names of all scripts, sorted. A folder that is not there holds none.
pub fn names(cfg: &Config) -> Vec<String> {
    let files = folder(cfg).and_then(std::fs::read_dir);
    let files = files.into_iter().flatten().flatten();
    let mut names: Vec<String> = files
        .filter(|f| own_file(&f.path()))
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|name| valid(name))
        .collect();
    names.sort();
    names
}

pub fn open(cfg: &Config, name: &str) -> io::Result<String> {
    let path = path(cfg, name)?;
    if !own_file(&path) {
        return Err(linked());
    }
    text(&path)
}

/// Read a file. A pipe or a device would hold weapon up for as long as nobody writes to it.
pub(crate) fn text(path: &Path) -> io::Result<String> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    // So that the opening of a pipe does not wait either.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        rustix::fs::OFlags::NONBLOCK.bits() as i32,
    );
    let mut file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "it is no file"));
    }
    let mut text = String::new();
    io::Read::read_to_string(&mut file, &mut text)?;
    Ok(text)
}

/// Write a script, making the folder when it is the first one.
pub fn save(cfg: &Config, name: &str, script: &str) -> io::Result<()> {
    let path = path(cfg, name)?;
    std::fs::create_dir_all(dir(cfg))?;
    if path.symlink_metadata().is_ok() && !own_file(&path) {
        return Err(linked());
    }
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
        assert_eq!(text(&root).unwrap_err().to_string(), "it is no file");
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
        // A link in the folder leads to no other file.
        #[cfg(unix)]
        {
            let kept = root.join("kept");
            std::fs::write(&kept, "secret").unwrap();
            std::os::unix::fs::symlink(&kept, dir(&cfg).join("l.rhai")).unwrap();
            assert_eq!(names(&cfg), ["a-1_x.rhai", "b.rhai"]);
            assert!(open(&cfg, "l.rhai").is_err());
            assert!(save(&cfg, "l.rhai", "x").is_err());
            assert_eq!(std::fs::read_to_string(&kept).unwrap(), "secret");
            // Neither does the folder itself, unless the operator names it.
            let mut out = Config {
                root: root.join("tree"),
                ..Config::default()
            };
            std::fs::create_dir_all(out.root.join(".weapon")).unwrap();
            std::os::unix::fs::symlink(dir(&cfg), dir(&out)).unwrap();
            assert_eq!(names(&out), Vec::<String>::new());
            assert!(open(&out, "b.rhai").is_err());
            assert!(save(&out, "c.rhai", "x").is_err());
            out.rhai_dir = dir(&cfg);
            assert_eq!(open(&out, "b.rhai").unwrap(), "2");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
