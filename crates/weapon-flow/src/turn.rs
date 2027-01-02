//! One run at a time inside an engagement.
//!
//! An engagement names a rate, and every run may use all of it, so two at once would exceed it. The
//! turn belongs to the file of the engagement and not to a configuration, since two configurations
//! can name the same one. A copy of the file is another engagement here, and so is the same file in the
//! hands of another user of this machine.
//!
//! One file can have two paths that both look final: macOS shows its data volume twice, a file can be
//! renamed, and a hard link is a second name. So each lock is held twice, once by the path of the file
//! and once by its number on its device. By the number alone, an editor that writes a new file in the
//! place of the old one would free the turn.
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
//!
//! The runs of local programs over MCP have a turn too, one for each user of the machine, because a model
//! can ask often and many servers run side by side ([`Turn::place`]). It is held in the same way, by the server
//! and by the guard. Nobody at the command line takes it.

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
    /// By the path of the engagement, and by its number.
    locks: Vec<Lock>,
    /// The files of both locks, for [`touch`].
    pub(crate) files: Vec<PathBuf>,
}

/// Which lock is that of the flows.
const FLOW: usize = 2;

/// The name of the locks of the runs over MCP. Those of an engagement are hashes.
const PLACE: &str = "over-mcp";

/// A file whose lock this process holds, until the value goes.
///
/// To close the file is not enough. A process that another thread starts at this moment holds a copy of
/// it until it becomes its program, and the lock would stay with that copy: the next run would be
/// refused for one that is over. So the lock is given back, which counts for every copy.
#[derive(Debug)]
pub(crate) struct Lock(File);

impl Lock {
    /// Take the lock of a file, if it is free.
    pub(crate) fn take(file: File) -> Result<Option<Self>, Errno> {
        Self::ask(file, FlockOperation::NonBlockingLockExclusive)
    }

    /// Whether nobody holds the lock of a file. Any number of processes may ask this at once.
    pub(crate) fn is_free(file: File) -> Result<bool, Errno> {
        Self::ask(file, FlockOperation::NonBlockingLockShared).map(|lock| lock.is_some())
    }

    fn ask(file: File, how: FlockOperation) -> Result<Option<Self>, Errno> {
        match flock(&file, how) {
            Err(Errno::WOULDBLOCK) => Ok(None),
            said => said.map(|()| Some(Self(file))),
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // One that cannot be given back goes with the file.
        let _ = flock(&self.0, FlockOperation::Unlock);
    }
}

impl std::ops::Deref for Lock {
    type Target = File;

    fn deref(&self) -> &File {
        &self.0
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
fn hold(path: &Path, open: &dyn Fn(&Path) -> io::Result<File>) -> io::Result<Option<Lock>> {
    for _ in 0..TRIES {
        let Some(file) = Lock::take(open(path)?)? else {
            return Ok(None);
        };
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
    start_told(&told)
}

/// The start in what `ps` told. It says nothing of a process that is gone, and one that failed says why
/// or was killed. Its test runs everywhere, so a build for tests has it everywhere.
#[cfg(any(test, not(target_os = "linux")))]
fn start_told(told: &std::process::Output) -> io::Result<Option<String>> {
    let text = |bytes| String::from_utf8_lossy(bytes).trim().to_string();
    if told.status.code().is_none() || !told.stderr.is_empty() {
        let why = format!("ps: {}: {}", told.status, text(&told.stderr));
        return Err(io::Error::other(why));
    }
    Ok(Some(text(&told.stdout)).filter(|t| !t.is_empty()))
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

/// Kill the program of a run whose processes were all killed. `engagement` is the path that the run
/// wrote down, which may lead nowhere by now, and `group` the number of its program as the run told it.
/// False when nothing runs any more.
pub(crate) fn end_left(engagement: &Path, group: Option<i64>) -> Result<bool, String> {
    // Held meanwhile, so that no other run begins. By the path alone: another engagement may lie there
    // by now, and its run is none of this one's business.
    let turn = hold_all(&locks(), &[by_path(engagement)], 1).map_err(|e| match group {
        Some(group) => format!("whether the process group {group} still runs is not known: {e}"),
        None => format!("whether the job left a program is not known: {e}"),
    })?;
    let Some(left) = turn.program() else {
        return Ok(false);
    };
    let its = i64::from(left.group.as_raw_nonzero().get());
    match group {
        // It may be the program of another run.
        None => {
            return Err(format!(
                "the job did not say which program it started, and the process group {its} of a run inside this engagement goes on without its guards; end it with `kill -9 -{its}`"
            ))
        }
        Some(group) if group != its => return Ok(false),
        Some(_) => {}
    }
    if left.is_it() != Some(true) {
        return Err(format!(
            "the program is gone and what it started still runs, as the process group {its}"
        ));
    }
    let killed = kill_process_group(left.group, Signal::KILL);
    trouble(killed, left.group, test_kill_process_group).map_or(Ok(()), Err)?;
    // The record of a dead program holds nobody back, so it may stay.
    let _ = turn.forget();
    Ok(true)
}

/// The same file by another name is the same engagement.
fn real(engagement: &Path) -> Result<PathBuf, String> {
    of(engagement, std::fs::canonicalize(engagement))
}

/// What was asked of a file, or its name and why not.
fn of<T>(file: &Path, asked: io::Result<T>) -> Result<T, String> {
    asked.map_err(|e| format!("{}: {e}", file.display()))
}

fn by_path(engagement: &Path) -> String {
    format!("{:x}", Sha256::digest(engagement.as_os_str().as_bytes()))
}

fn take(locks: &Path, engagement: &Path, whose: usize) -> Result<Turn, String> {
    let file = of(engagement, std::fs::metadata(engagement))?;
    let number = Sha256::digest(format!("{}:{}", file.dev(), file.ino()));
    hold_all(locks, &[by_path(engagement), format!("{number:x}")], whose)
}

/// Hold the locks with these names, or none.
fn hold_all(locks: &Path, names: &[String], whose: usize) -> Result<Turn, String> {
    let why = "a run inside this engagement is not over yet, and one runs at a time";
    hold_free(locks, names, whose)?.ok_or_else(|| why.into())
}

/// The same; nothing when somebody else holds one of them.
fn hold_free(locks: &Path, names: &[String], whose: usize) -> Result<Option<Turn>, String> {
    let kinds = ["turn", "guard", "flow"];
    let files = names
        .iter()
        .map(|name| kinds.map(|kind| locks.join(format!("{name}.{kind}"))));
    let files: Vec<_> = files.collect();
    let lock = |files: &[PathBuf; 3]| {
        let lock = own_folder(locks).and_then(|()| hold(&files[whose], &open));
        lock.map_err(|e| format!("no lock in {}: {e}", locks.display()))
    };
    let held: Result<Vec<_>, _> = files.iter().map(lock).collect();
    let held: Option<Vec<_>> = held?.into_iter().collect();
    // A flow is one process, and the jobs it starts take turns of their own.
    let files = files
        .into_iter()
        .flat_map(|files| files.into_iter().enumerate());
    let files = files.filter(|(n, _)| (*n == FLOW) == (whose == FLOW));
    let files = files.map(|(_, file)| file).collect();
    Ok(held.map(|locks| Turn { locks, files }))
}

impl Turn {
    /// The turn of the first process. It is given only when the guard of the run before is gone too.
    pub fn first(engagement: &Path) -> Result<Self, String> {
        let engagement = real(engagement)?;
        let turn = take(&locks(), &engagement, 0)?;
        Self::guard(&engagement).map(|_| turn)
    }

    /// The turn of the guard, which the first process has asked for and left free. It has to be held
    /// until the program is killed.
    pub fn guard(engagement: &Path) -> Result<Self, String> {
        let guard = take(&locks(), &real(engagement)?, 1)?;
        match guard.program() {
            Some(Program { group, .. }) => Err(format!(
                "the processes that guarded an earlier run were killed and its program still runs; stop its job, or end the process group {group}"
            )),
            None => Ok(guard),
        }
    }

    /// The one place of the runs over MCP, for the server that asks. Nothing while another run has it: its
    /// server, its guard, or its program when both were killed.
    pub fn place() -> Result<Option<Self>, String> {
        Self::place_in(&locks())
    }

    fn place_in(locks: &Path) -> Result<Option<Self>, String> {
        let name = [PLACE.to_string()];
        let Some(mine) = hold_free(locks, &name, 0)? else {
            return Ok(None);
        };
        let free = |guard: &Self| guard.program().is_none();
        let guard = hold_free(locks, &name, 1);
        guard.map(|guard| guard.filter(free).map(|_| mine))
    }

    /// The same place for the guard, which the server has asked for and left free.
    pub fn placed() -> Result<Self, String> {
        Self::placed_in(&locks())
    }

    fn placed_in(locks: &Path) -> Result<Self, String> {
        let guard = hold_free(locks, &[PLACE.to_string()], 1)?;
        guard.ok_or_else(|| "another run over MCP is not over yet".into())
    }

    /// The program that one of the locks names, when it lives.
    fn program(&self) -> Option<Program> {
        let named = self.locks.iter().filter_map(|lock| Program::read(lock));
        named.into_iter().find(Program::lives)
    }

    /// Write the same into both locks. Each is read without the other.
    fn write(&self, text: &str) -> io::Result<()> {
        self.locks.iter().try_for_each(|lock| {
            lock.set_len(0)?;
            lock.write_all_at(text.as_bytes(), 0)
        })
    }

    /// The turn of a flow. Flows divide the rate among their steps, so one runs at a time.
    pub fn flow(engagement: &Path) -> Result<Self, String> {
        take(&locks(), &real(engagement)?, FLOW)
    }

    /// Write down which flow has the turn. It stays when the flow is over, for the next one to read.
    pub(crate) fn note(&self, text: &str) -> io::Result<()> {
        self.write(text)
    }

    /// What was noted by the path of the engagement, and by its number.
    pub(crate) fn noted(&self) -> Vec<String> {
        let noted = self.files.iter().map(std::fs::read_to_string);
        noted.flatten().collect()
    }

    /// Write down which program runs in this turn, before it may start.
    pub(crate) fn tell(&self, group: Pid) -> io::Result<()> {
        let started = started(group)?.ok_or(ErrorKind::NotFound)?;
        self.write(&format!("{group} {started}"))
    }

    /// The program is dead.
    pub(crate) fn forget(&self) -> io::Result<()> {
        self.write("")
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
        // As a run writes it down.
        std::fs::canonicalize(dir).unwrap()
    }

    /// What is refused with these words.
    fn refused<T>(asked: Result<T, String>, words: &str) {
        let why = asked.err().unwrap_or_default();
        assert!(why.contains(words), "{why}");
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
        drop(Turn::first(&copy).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_run_over_mcp_has_the_place_until_its_server_its_guard_and_its_program_are_gone() {
        let dir = folder("place").join("locks");
        let free = || Turn::place_in(&dir).unwrap().is_some();
        let server = Turn::place_in(&dir).unwrap().unwrap();
        assert!(!free());
        let guard = Turn::placed_in(&dir).unwrap();
        refused(Turn::placed_in(&dir), "another run over MCP");
        drop(server);
        assert!(!free(), "the guard goes on");
        // Killed at once with its server, it leaves the program.
        let mut program = std::process::Command::new("/bin/sleep");
        let program = std::os::unix::process::CommandExt::process_group(&mut program, 0);
        let mut program = program.arg("60").spawn().unwrap();
        guard.tell(Pid::from_child(&program)).unwrap();
        drop(guard);
        assert!(!free(), "the program goes on");
        program.kill().unwrap();
        program.wait().unwrap();
        assert!(free());
        // A folder that somebody else may write to gives no place.
        let open = std::fs::Permissions::from_mode(0o777);
        std::fs::set_permissions(&dir, open).unwrap();
        refused(Turn::place_in(&dir), "only you may write to");
        refused(Turn::placed_in(&dir), "only you may write to");
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    /// What a process has of a file between its start and the start of its program.
    #[test]
    fn a_lock_that_was_let_go_is_free_while_a_copy_of_its_file_is_open() {
        let dir = folder("copy");
        let path = dir.join("lock");
        let held = Lock::take(open(&path).unwrap()).unwrap().unwrap();
        let _copy = held.try_clone().unwrap();
        assert!(!Lock::is_free(open(&path).unwrap()).unwrap());
        assert!(Lock::take(open(&path).unwrap()).unwrap().is_none());
        drop(held);
        assert!(Lock::is_free(open(&path).unwrap()).unwrap());
        Lock::take(open(&path).unwrap()).unwrap().unwrap();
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
        let guard = Turn::guard(&file).unwrap();
        guard.tell(group).unwrap();
        // While its guard lives nobody else ends it.
        assert!(end_left(&file, Some(number))
            .unwrap_err()
            .contains("not over yet"));
        drop(guard);
        refused(Turn::first(&file), &format!("process group {number}"));
        // Another number, or another process with this one, is not touched.
        assert!(!end_left(&file, Some(number + 1)).unwrap());
        refused(Turn::guard(&file), "stop its job");
        let guard = take(&locks(), &file, 1).unwrap();
        let text = format!("{number} another time");
        guard.note(&text).unwrap();
        drop(guard);
        assert!(!end_left(&file, Some(number)).unwrap());
        assert!(program.try_wait().unwrap().is_none());
        Turn::first(&file).unwrap();
        let guard = Turn::guard(&file).unwrap();
        guard.tell(group).unwrap();
        drop(guard);
        let waits = std::thread::spawn(move || program.wait().unwrap());
        assert!(end_left(&file, Some(number)).unwrap());
        assert!(!waits.join().unwrap().success());
        assert!(!end_left(&file, Some(number)).unwrap());
        assert!(Turn::guard(&file).unwrap().tell(group).is_err());
        // Its first process ended, and a child of it goes on.
        let mut program = sleeps("sleep 60 & read -r go < /dev/null; sleep 1");
        let (group, number) = (Pid::from_child(&program), i64::from(program.id()));
        let guard = Turn::guard(&file).unwrap();
        guard.tell(group).unwrap();
        drop(guard);
        program.wait().unwrap();
        assert!(Turn::first(&file).is_err());
        refused(end_left(&file, Some(number)), "what it started");
        kill_process_group(group, Signal::KILL).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_engagement_is_the_same_by_its_path_and_by_its_number() {
        use std::os::unix::process::CommandExt;
        let dir = folder("names");
        let (file, moved) = (dir.join("engagement.toml"), dir.join("moved.toml"));
        std::fs::write(&file, "").unwrap();
        std::fs::hard_link(&file, &moved).unwrap();
        let first = Turn::first(&file).unwrap();
        assert!(Turn::first(&moved)
            .unwrap_err()
            .contains("one runs at a time"));
        drop(first);
        let mut sleep = std::process::Command::new("/bin/sleep");
        let mut program = sleep.arg("60").process_group(0).spawn().unwrap();
        let number = i64::from(program.id());
        let guard = Turn::guard(&file).unwrap();
        guard.tell(Pid::from_child(&program)).unwrap();
        drop(guard);
        // Moved, or written anew in the same place: the program is found either way.
        std::fs::remove_file(&file).unwrap();
        let group = format!("process group {number}");
        refused(Turn::first(&moved), &group);
        std::fs::write(&file, "").unwrap();
        refused(Turn::first(&file), &group);
        // Nobody knows whose it is, so it is named and left alone.
        refused(end_left(&file, None), &format!("kill -9 -{number}"));
        assert!(program.try_wait().unwrap().is_none());
        // Whoever ends it needs no file any more.
        let held = take(&locks(), &file, 1).unwrap();
        for (asked, wanted) in [(Some(number), &*group), (None, "left a program")] {
            assert!(end_left(&file, asked).unwrap_err().contains(wanted));
        }
        drop(held);
        // Another engagement lies in its place by now, and a run is inside it.
        let other = dir.join("other.toml");
        std::fs::write(&other, "").unwrap();
        let running = Turn::guard(&other).unwrap();
        std::fs::rename(&other, &file).unwrap();
        let waits = std::thread::spawn(move || program.wait().unwrap());
        assert!(end_left(&file, Some(number)).unwrap());
        assert!(!waits.join().unwrap().success());
        assert!(!end_left(&file, None).unwrap());
        drop(running);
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
        assert!(
            turn.files
                .iter()
                .filter(|f| std::fs::remove_file(f).is_ok())
                .count()
                == 2
        );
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
        hold(&path, &replaced(1)).unwrap().unwrap();
        assert_eq!(times.get(), 2);
        let why = hold(&path, &replaced(usize::MAX)).unwrap_err();
        assert!(why.to_string().contains("again and again"));
    }

    #[test]
    fn a_ps_that_failed_does_not_say_that_a_process_is_gone() {
        let told = |script: &str| {
            let mut shell = std::process::Command::new("/bin/sh");
            start_told(&shell.args(["-c", script]).output().unwrap())
        };
        assert_eq!(told("echo ' Wed '").unwrap().unwrap(), "Wed");
        assert_eq!(told("exit 1").unwrap(), None);
        let why = told("echo no room >&2; exit 1").unwrap_err().to_string();
        assert!(why.contains("no room"), "{why}");
        let why = told("kill -9 $$").unwrap_err().to_string();
        assert!(why.contains("signal: 9"), "{why}");
    }
}
