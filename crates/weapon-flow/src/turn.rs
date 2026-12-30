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
//! When both are killed at once, nobody is left to kill the program. So the guard writes the group of
//! the program into its lock before the program may start, and the next run is refused while that
//! group lives.
//!
//! The locks lie in `/tmp`, which systems clean. So a lock counts only while its file is the one that
//! others would open, and a long run touches both files now and then. A service that has a `/tmp` of
//! its own has turns of its own.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rustix::fs::{flock, FlockOperation, OFlags};
use rustix::io::Errno;
use rustix::process::{getuid, kill_process_group, test_kill_process_group, Pid, Signal};
use sha2::{Digest, Sha256};

use crate::trouble;

/// How often a lock is tried whose file was replaced meanwhile.
const TRIES: usize = 10;

/// Held for as long as the value lives. The program does not inherit it.
#[derive(Debug)]
pub struct Turn {
    _lock: File,
    /// The files of both locks, for [`touch`].
    pub(crate) files: Vec<PathBuf>,
}

/// Which lock is that of the flows.
const FLOW: usize = 2;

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
    is_own(path)
}

/// Whether a path is a folder that only this user may write to, and no link to one.
pub(crate) fn is_own(path: &Path) -> io::Result<()> {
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
    how.read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600);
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

/// When a process started, in the words of the system; nothing when there is none. A number is given
/// to another process later, but not with the same start.
#[cfg(target_os = "linux")]
pub(crate) fn started(pid: Pid) -> io::Result<Option<String>> {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        // The name stands in brackets and may hold anything. The start is the 20th field after it.
        stat => {
            let stat = stat?;
            let fields = stat.rsplit(')').next().unwrap_or_default();
            Ok(fields.split_whitespace().nth(19).map(String::from))
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn started(pid: Pid) -> io::Result<Option<String>> {
    let mut ps = std::process::Command::new("/bin/ps");
    ps.env_clear().env("TZ", "UTC").env("LC_ALL", "C");
    let told = ps
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .output()?;
    let told = String::from_utf8_lossy(&told.stdout).trim().to_string();
    Ok(Some(told).filter(|t| !t.is_empty()))
}

/// The program of a run, as the guard wrote it down.
#[derive(Debug, PartialEq)]
struct Program {
    group: Pid,
    started: String,
}

impl Program {
    fn read(lock: &File) -> Option<Self> {
        let mut text = [0; 64];
        let length = lock.read_at(&mut text, 0).ok()?;
        let text = std::str::from_utf8(&text[..length]).ok()?;
        let (group, started) = text.split_once(' ')?;
        Some(Self {
            group: Pid::from_raw(group.parse().ok()?)?,
            started: started.into(),
        })
    }

    /// Whether the first process of the group is still the one that was written down. Nothing when
    /// it is gone; what it started can go on without it.
    fn is_it(&self) -> Option<bool> {
        let now = started(self.group).ok().flatten();
        now.map(|now| now == self.started)
    }

    fn lives(&self) -> bool {
        test_kill_process_group(self.group) != Err(Errno::SRCH) && self.is_it() != Some(false)
    }
}

/// Kill the program of a run whose processes were all killed. `group` is its number as the run told
/// it. False when it does not run any more.
pub(crate) fn end_left(engagement: &Path, group: i64) -> Result<bool, String> {
    // Held meanwhile, so that no other run begins.
    let turn = take(&locks(), engagement, 1)?;
    let left = Program::read(&turn._lock);
    let left = left.filter(|p| i64::from(p.group.as_raw_nonzero().get()) == group && p.lives());
    let Some(left) = left else {
        return Ok(false);
    };
    if left.is_it() != Some(true) {
        return Err(format!(
            "the program is gone and what it started still runs, as the process group {group}"
        ));
    }
    let killed = kill_process_group(left.group, Signal::KILL);
    trouble(killed, left.group, test_kill_process_group).map_or(Ok(()), Err)?;
    let forgot = turn.forget();
    forgot.as_ref().map_err(ToString::to_string)?;
    Ok(true)
}

fn take(locks: &Path, engagement: &Path, whose: usize) -> Result<Turn, String> {
    // The same file by another name is the same engagement.
    let path = std::fs::canonicalize(engagement);
    let path = path.map_err(|e| format!("{}: {e}", engagement.display()))?;
    let name = format!("{:x}", Sha256::digest(path.as_os_str().as_bytes()));
    let files = ["turn", "guard", "flow"].map(|whose| locks.join(format!("{name}.{whose}")));
    let lock = own_folder(locks).and_then(|()| hold(&files[whose], &open));
    let lock = lock.map_err(|e| format!("no lock in {}: {e}", locks.display()))?;
    let why = "a run inside this engagement is not over yet, and one runs at a time";
    let _lock = lock.ok_or(why)?;
    // A flow is one process, and the jobs it starts take turns of their own.
    let files = files.into_iter().enumerate();
    let files = files.filter(|(n, _)| (*n == FLOW) == (whose == FLOW));
    let files = files.map(|(_, file)| file).collect();
    Ok(Turn { _lock, files })
}

impl Turn {
    /// The turn of the first process. It is given only when the guard of the run before is gone too.
    pub fn first(engagement: &Path) -> Result<Self, String> {
        let turn = take(&locks(), engagement, 0)?;
        let guard = Self::guard(engagement)?;
        match Program::read(&guard._lock).filter(Program::lives) {
            Some(Program { group, .. }) => Err(format!(
                "the processes that guarded an earlier run were killed and its program still runs; stop its job, or end the process group {group}"
            )),
            None => Ok(turn),
        }
    }

    /// The turn of the guard, which the first process has asked for and left free. It has to be held
    /// until the program is killed.
    pub fn guard(engagement: &Path) -> Result<Self, String> {
        take(&locks(), engagement, 1)
    }

    /// The turn of a flow. Flows divide the rate among their steps, so one runs at a time.
    pub fn flow(engagement: &Path) -> Result<Self, String> {
        take(&locks(), engagement, FLOW)
    }

    /// Write down which flow has the turn. It stays when the flow is over, for the next one to read.
    pub(crate) fn note(&self, text: &str) -> io::Result<()> {
        self.forget()?;
        self._lock.write_all_at(text.as_bytes(), 0)
    }

    /// What was noted, or nothing.
    pub(crate) fn noted(&self) -> String {
        std::fs::read_to_string(&self.files[0]).unwrap_or_default()
    }

    /// Write down which program runs in this turn, before it may start.
    pub(crate) fn tell(&self, group: Pid) -> io::Result<()> {
        let started = started(group)?.ok_or(ErrorKind::NotFound)?;
        self.forget()?;
        self._lock
            .write_all_at(format!("{group} {started}").as_bytes(), 0)
    }

    /// The program is dead.
    pub(crate) fn forget(&self) -> io::Result<()> {
        self._lock.set_len(0)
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

    /// What needs a free lock, once it is free: a process that another test starts at the same moment
    /// holds a copy of it until it becomes another program.
    fn given<T>(ask: impl Fn() -> Result<T, String>) -> T {
        let pause = std::time::Duration::from_millis(20);
        let given = (0..500u32).find_map(|n| {
            std::thread::sleep(pause * n.min(1));
            ask().ok()
        });
        given.unwrap()
    }

    #[test]
    fn the_next_run_waits_for_both_processes() {
        let dir = folder("both");
        let (file, link) = (dir.join("engagement.toml"), dir.join("link.toml"));
        std::fs::write(&file, "").unwrap();
        symlink(&file, &link).unwrap();
        let first = given(|| Turn::first(&file));
        let guard = given(|| Turn::guard(&file));
        for path in [&file, &link] {
            let why = Turn::first(path).unwrap_err();
            assert!(why.contains("one runs at a time"), "{why}");
        }
        drop(first);
        assert!(Turn::first(&link).is_err());
        drop(guard);
        drop(given(|| Turn::first(&link)));
        // A run that was refused holds nothing back.
        drop(given(|| Turn::first(&file)));
        assert!(Turn::first(&dir.join("none")).is_err());
        let copy = dir.join("copy.toml");
        std::fs::write(&copy, "").unwrap();
        let _one = given(|| Turn::first(&file));
        drop(given(|| Turn::first(&copy)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_program_that_nobody_guards_holds_the_next_run_back() {
        use std::os::unix::process::CommandExt;
        let dir = folder("left");
        let file = dir.join("engagement.toml");
        std::fs::write(&file, "").unwrap();
        let sleeps = |how: &str| {
            let mut program = std::process::Command::new("/bin/sh");
            program.args(["-c", how]).process_group(0).spawn().unwrap()
        };
        let mut program = sleeps("exec sleep 60");
        let group = Pid::from_child(&program);
        let number = i64::from(program.id());
        let guard = given(|| Turn::guard(&file));
        guard.tell(group).unwrap();
        // While its guard lives nobody else ends it.
        assert!(end_left(&file, number)
            .unwrap_err()
            .contains("not over yet"));
        drop(guard);
        let why = Turn::first(&file).unwrap_err();
        assert!(why.contains(&format!("process group {number}")), "{why}");
        // Another number, or another process with this one, is not touched.
        assert!(!given(|| end_left(&file, number + 1)));
        let guard = given(|| Turn::guard(&file));
        let text = format!("{number} another time");
        guard.forget().unwrap();
        guard._lock.write_all_at(text.as_bytes(), 0).unwrap();
        drop(guard);
        assert!(!given(|| end_left(&file, number)));
        assert!(program.try_wait().unwrap().is_none());
        given(|| Turn::first(&file));
        let guard = given(|| Turn::guard(&file));
        guard.tell(group).unwrap();
        drop(guard);
        let waits = std::thread::spawn(move || program.wait().unwrap());
        assert!(given(|| end_left(&file, number)));
        assert!(!waits.join().unwrap().success());
        assert!(!given(|| end_left(&file, number)));
        assert!(given(|| Turn::guard(&file)).tell(group).is_err());
        // Its first process ended, and a child of it goes on.
        let mut program = sleeps("sleep 60 & read -r go < /dev/null; sleep 1");
        let (group, number) = (Pid::from_child(&program), i64::from(program.id()));
        let guard = given(|| Turn::guard(&file));
        guard.tell(group).unwrap();
        drop(guard);
        program.wait().unwrap();
        assert!(Turn::first(&file).is_err());
        assert!(end_left(&file, number)
            .unwrap_err()
            .contains("what it started"));
        kill_process_group(group, Signal::KILL).unwrap();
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
        given(|| hold(&path, &replaced(1)).unwrap().ok_or("held".into()));
        assert_eq!(times.get(), 2);
        let why = given(|| {
            hold(&path, &replaced(usize::MAX))
                .err()
                .ok_or("held".into())
        });
        assert!(why.to_string().contains("again and again"));
    }
}
