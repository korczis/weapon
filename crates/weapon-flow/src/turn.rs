//! One run at a time inside an engagement.
//!
//! An engagement names a rate, and every run may use all of it, so two at once would exceed it. The
//! turn belongs to the file of the engagement and not to a configuration, since two configurations
//! can name the same one.
//!
//! Two processes take part in a run, and each holds a lock of its own: the first process while it
//! passes the output on, and the guard while the program may live. Whoever wants the next turn needs
//! both. So when the first process is killed, the next run still waits for the guard to have killed
//! its program. The system frees a lock with its process; none is left behind.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::{flock, FlockOperation};
use rustix::io::Errno;

/// Held for as long as the value lives. The program does not inherit it.
#[derive(Debug)]
pub struct Turn {
    _lock: File,
}

/// Whether nobody holds the lock of a file. Any number of processes may ask this at once.
pub(crate) fn is_free(file: &File) -> Result<bool, Errno> {
    got(flock(file, FlockOperation::NonBlockingLockShared))
}

/// Take the lock of a file, if it is free.
pub(crate) fn lock(file: &File) -> Result<bool, Errno> {
    got(flock(file, FlockOperation::NonBlockingLockExclusive))
}

fn got(said: Result<(), Errno>) -> Result<bool, Errno> {
    match said {
        Err(Errno::WOULDBLOCK) => Ok(false),
        said => said.map(|()| true),
    }
}

fn take(engagement: &Path, whose: &str) -> Result<Turn, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", engagement.display());
    // The same file by another name is the same engagement.
    let path = std::fs::canonicalize(engagement).map_err(failed)?;
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(whose);
    let path = path.with_file_name(name);
    let mut how = OpenOptions::new();
    how.write(true).create(true).truncate(false).mode(0o600);
    let failed = |e: std::io::Error| format!("no lock {}: {e}", path.display());
    let file = how.open(&path).map_err(failed)?;
    match lock(&file).map_err(|e| failed(e.into()))? {
        true => Ok(Turn { _lock: file }),
        false => Err("a run inside this engagement is not over yet, and one runs at a time".into()),
    }
}

impl Turn {
    /// The turn of the first process. It is given only when the guard of the run before is gone too.
    pub fn first(engagement: &Path) -> Result<Self, String> {
        let turn = take(engagement, ".turn")?;
        Self::guard(engagement)?;
        Ok(turn)
    }

    /// The turn of the guard, which the first process has asked for and left free.
    pub fn guard(engagement: &Path) -> Result<Self, String> {
        take(engagement, ".guard")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_run_waits_for_both_processes() {
        let dir = std::env::temp_dir().join(format!("weapon-turn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (file, other) = (dir.join("engagement.toml"), dir.join("other.toml"));
        std::fs::write(&file, "").unwrap();
        std::os::unix::fs::symlink(&file, &other).unwrap();
        let first = Turn::first(&file).unwrap();
        let guard = Turn::guard(&file).unwrap();
        for path in [&file, &other] {
            let why = Turn::first(path).unwrap_err();
            assert!(why.contains("one runs at a time"), "{why}");
        }
        drop(first);
        assert!(Turn::first(&other).is_err());
        drop(guard);
        drop(Turn::first(&other).unwrap());
        // A run that was refused holds nothing back.
        drop(Turn::first(&file).unwrap());
        assert!(Turn::first(&dir.join("none")).is_err());
        std::fs::remove_file(dir.join(".engagement.toml.turn")).unwrap();
        std::fs::create_dir(dir.join(".engagement.toml.turn")).unwrap();
        assert!(Turn::first(&file).unwrap_err().contains("no lock"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
