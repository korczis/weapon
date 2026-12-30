//! One run at a time inside an engagement.
//!
//! An engagement names a rate, and every run may use all of it, so two at once would exceed it. The
//! turn belongs to the file of the engagement and not to a configuration, since two configurations
//! can name the same one. A copy or a hard link of the file is another engagement here, and so is the
//! same file in the hands of another user of this machine.
//!
//! Two processes take part in a run, and each holds a lock of its own: the first process while it
//! passes the output on, and the guard while the program may live. Whoever wants the next turn needs
//! both. So when the first process is killed, the next run still waits for the guard to have killed
//! its program. The system frees a lock with its process; none is left behind.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{flock, FlockOperation, OFlags};
use rustix::io::Errno;
use rustix::process::getuid;
use sha2::{Digest, Sha256};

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

/// Make a folder that only this user may write to. One that is there already has to be like that.
pub(crate) fn own_folder(path: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(path) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let found = std::fs::symlink_metadata(path)?;
    let ours = found.is_dir() && found.uid() == getuid().as_raw() && found.mode() & 0o022 == 0;
    let why = "it is not a folder that only you may write to";
    ours.then_some(()).ok_or_else(|| io::Error::other(why))
}

/// The folder of the locks. The environment has no say in it: another `TMPDIR` or `HOME` would be
/// another turn.
fn locks() -> PathBuf {
    format!("/tmp/weapon-{}", getuid().as_raw()).into()
}

fn take(locks: &Path, engagement: &Path, whose: &str) -> Result<Turn, String> {
    // The same file by another name is the same engagement.
    let path = std::fs::canonicalize(engagement);
    let path = path.map_err(|e| format!("{}: {e}", engagement.display()))?;
    let name = format!("{:x}.{whose}", Sha256::digest(path.as_os_str().as_bytes()));
    let open = || {
        own_folder(locks)?;
        let mut how = OpenOptions::new();
        how.write(true).create(true).truncate(false).mode(0o600);
        how.custom_flags(OFlags::NOFOLLOW.bits() as i32);
        let file = how.open(locks.join(name))?;
        let taken = lock(&file)?;
        Ok(taken.then_some(Turn { _lock: file }))
    };
    let taken = open().map_err(|e: io::Error| format!("no lock in {}: {e}", locks.display()))?;
    let why = "a run inside this engagement is not over yet, and one runs at a time";
    taken.ok_or_else(|| why.into())
}

impl Turn {
    /// The turn of the first process. It is given only when the guard of the run before is gone too.
    pub fn first(engagement: &Path) -> Result<Self, String> {
        let turn = take(&locks(), engagement, "turn")?;
        Self::guard(engagement)?;
        Ok(turn)
    }

    /// The turn of the guard, which the first process has asked for and left free. It has to be held
    /// until the program is killed.
    pub fn guard(engagement: &Path) -> Result<Self, String> {
        take(&locks(), engagement, "guard")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("weapon-turn-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_next_run_waits_for_both_processes() {
        let dir = folder("both");
        let (file, link) = (dir.join("engagement.toml"), dir.join("link.toml"));
        std::fs::write(&file, "").unwrap();
        symlink(&file, &link).unwrap();
        let first = Turn::first(&file).unwrap();
        let guard = Turn::guard(&file).unwrap();
        for path in [&file, &link] {
            let why = Turn::first(path).unwrap_err();
            assert!(why.contains("one runs at a time"), "{why}");
        }
        drop(first);
        assert!(Turn::first(&link).is_err());
        drop(guard);
        drop(Turn::first(&link).unwrap());
        // A run that was refused holds nothing back.
        drop(Turn::first(&file).unwrap());
        assert!(Turn::first(&dir.join("none")).is_err());
        let copy = dir.join("copy.toml");
        std::fs::write(&copy, "").unwrap();
        let _one = Turn::first(&file).unwrap();
        assert!(Turn::first(&copy).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_lock_that_somebody_else_could_move_is_none() {
        let dir = folder("planted");
        let file = dir.join("engagement.toml");
        std::fs::write(&file, "").unwrap();
        let locks = dir.join("locks");
        drop(take(&locks, &file, "turn").unwrap());
        // A link in the place of the lock is not followed.
        let lock = std::fs::read_dir(&locks).unwrap().next().unwrap().unwrap();
        std::fs::remove_file(lock.path()).unwrap();
        symlink(dir.join("elsewhere"), lock.path()).unwrap();
        assert!(take(&locks, &file, "turn").unwrap_err().contains("no lock"));
        assert!(!dir.join("elsewhere").exists());
        std::fs::set_permissions(&locks, PermissionsExt::from_mode(0o777)).unwrap();
        let why = take(&locks, &file, "guard").unwrap_err();
        assert!(why.contains("only you may write"), "{why}");
        symlink(&dir, dir.join("linked")).unwrap();
        assert!(own_folder(&dir.join("linked")).is_err());
        assert!(own_folder(&dir.join("a/b")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
