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
//!
//! The locks lie in `/tmp`, which systems clean. So a lock counts only while its file is the one that
//! others would open, and a long run touches both files now and then. A service that has a `/tmp` of
//! its own has turns of its own.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rustix::fs::{flock, FlockOperation, OFlags};
use rustix::io::Errno;
use rustix::process::getuid;
use sha2::{Digest, Sha256};

/// How often a lock is tried whose file was replaced meanwhile.
const TRIES: usize = 10;

/// Held for as long as the value lives. The program does not inherit it.
#[derive(Debug)]
pub struct Turn {
    _lock: File,
    /// The files of both locks, for [`touch`].
    pub(crate) files: [PathBuf; 2],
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

/// Let the files look used, for whatever cleans the folder.
pub(crate) fn touch(files: &[PathBuf]) {
    for file in files {
        // Without one there is nothing to keep.
        let _ = open(file).and_then(|file| file.set_modified(SystemTime::now()));
    }
}

/// Open the file of a lock, a new one if need be, and follow no link.
fn open(path: &Path) -> io::Result<File> {
    let mut how = OpenOptions::new();
    how.write(true).create(true).truncate(false).mode(0o600);
    how.custom_flags(OFlags::NOFOLLOW.bits() as i32);
    how.open(path)
}

/// Lock the file at a path. When it was removed or replaced since it was opened, the lock would hold
/// nobody back, so the file that is there now is taken.
fn hold(path: &Path, open: &dyn Fn(&Path) -> io::Result<File>) -> io::Result<Option<File>> {
    for _ in 0..TRIES {
        let file = open(path)?;
        if !lock(&file)? {
            return Ok(None);
        }
        let there = std::fs::symlink_metadata(path).map(|f| f.ino()).ok();
        if there == Some(file.metadata()?.ino()) {
            return Ok(Some(file));
        }
    }
    Err(io::Error::other("the file is replaced again and again"))
}

fn take(locks: &Path, engagement: &Path, whose: usize) -> Result<Turn, String> {
    // The same file by another name is the same engagement.
    let path = std::fs::canonicalize(engagement);
    let path = path.map_err(|e| format!("{}: {e}", engagement.display()))?;
    let name = format!("{:x}", Sha256::digest(path.as_os_str().as_bytes()));
    let files = ["turn", "guard"].map(|whose| locks.join(format!("{name}.{whose}")));
    let lock = own_folder(locks).and_then(|()| hold(&files[whose], &open));
    let lock = lock.map_err(|e| format!("no lock in {}: {e}", locks.display()))?;
    let why = "a run inside this engagement is not over yet, and one runs at a time";
    let _lock = lock.ok_or(why)?;
    Ok(Turn { _lock, files })
}

impl Turn {
    /// The turn of the first process. It is given only when the guard of the run before is gone too.
    pub fn first(engagement: &Path) -> Result<Self, String> {
        let turn = take(&locks(), engagement, 0)?;
        Self::guard(engagement)?;
        Ok(turn)
    }

    /// The turn of the guard, which the first process has asked for and left free. It has to be held
    /// until the program is killed.
    pub fn guard(engagement: &Path) -> Result<Self, String> {
        take(&locks(), engagement, 1)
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
        let turn = take(&locks, &file, 0).unwrap();
        // Something cleaned the folder: the next lock is the one that counts.
        std::fs::remove_file(&turn.files[0]).unwrap();
        let next = take(&locks, &file, 0).unwrap();
        assert!(take(&locks, &file, 0).unwrap_err().contains("not over yet"));
        drop((turn, next));
        // A link in the place of the lock is not followed.
        let lock = std::fs::read_dir(&locks).unwrap().next().unwrap().unwrap();
        std::fs::remove_file(lock.path()).unwrap();
        symlink(dir.join("elsewhere"), lock.path()).unwrap();
        assert!(take(&locks, &file, 0).unwrap_err().contains("no lock"));
        assert!(!dir.join("elsewhere").exists());
        std::fs::set_permissions(&locks, PermissionsExt::from_mode(0o777)).unwrap();
        let why = take(&locks, &file, 1).unwrap_err();
        assert!(why.contains("only you may write"), "{why}");
        symlink(&dir, dir.join("linked")).unwrap();
        assert!(own_folder(&dir.join("linked")).is_err());
        assert!(own_folder(&dir.join("a/b")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_lock_on_a_file_that_was_replaced_is_none() {
        let name = format!("weapon-hold-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let times = std::cell::Cell::new(0);
        let replaced = |most: usize| {
            times.set(0);
            let (times, most) = (&times, most);
            move |path: &Path| {
                let file = open(path)?;
                if times.replace(times.get() + 1) < most {
                    std::fs::remove_file(path)?;
                }
                Ok(file)
            }
        };
        assert!(hold(&path, &replaced(1)).unwrap().is_some());
        assert_eq!(times.get(), 2);
        let why = hold(&path, &replaced(usize::MAX)).unwrap_err();
        assert!(why.to_string().contains("again and again"));
    }
}
