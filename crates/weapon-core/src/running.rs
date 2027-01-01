//! What weapon runs at this moment: every beginning in the audit log whose end is not written yet, and the
//! programs that were started. A server that is told to stop ends them by this and writes what became of each.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// Why nothing starts any more.
const LEAVES: &str = "weapon is stopping and starts nothing more";

/// The word that a process waits for which weapon started to go on without it, and the one that ends it.
pub const GO: &str = "go";
const STOP: &str = "stop";

/// Shared by all copies of one [`crate::audit::Audit`]. `T` is what the end of a beginning needs.
#[derive(Debug)]
pub(crate) struct Running<T>(Arc<(Mutex<All<T>>, Condvar)>);

#[derive(Debug)]
struct All<T> {
    open: BTreeMap<u64, T>,
    /// Lines of a beginning or an end that are being written.
    writing: usize,
    next: u64,
    groups: BTreeSet<u32>,
    /// The inputs of those that wait for their word, by their numbers.
    waits: BTreeMap<u32, ChildStdin>,
    /// Each program is in a process group of its own, so that it can be ended with all it started.
    serves: bool,
    leaves: bool,
}

impl<T> Clone for Running<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Running<T> {
    fn default() -> Self {
        let all = All {
            open: BTreeMap::new(),
            writing: 0,
            next: 0,
            groups: BTreeSet::new(),
            waits: BTreeMap::new(),
            serves: false,
            leaves: false,
        };
        Self(Arc::new((Mutex::new(all), Condvar::new())))
    }
}

/// Held while a line is written, so that nobody takes weapon for idle before it is in the log.
pub(crate) struct Writing<T>(Running<T>);

impl<T> Drop for Writing<T> {
    fn drop(&mut self) {
        self.0.all().writing -= 1;
        self.0 .0 .1.notify_all();
    }
}

impl<T> Running<T> {
    fn all(&self) -> MutexGuard<'_, All<T>> {
        // Nothing panics while it is held but for the memory running out.
        self.0 .0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn writing(&self, all: &mut All<T>) -> Writing<T> {
        all.writing += 1;
        Writing(self.clone())
    }

    /// Before the line of a beginning is written. Refused once weapon stops.
    pub(crate) fn enter(&self) -> io::Result<Writing<T>> {
        let mut all = self.all();
        if all.leaves {
            return Err(io::Error::other(LEAVES));
        }
        Ok(self.writing(&mut all))
    }

    /// The same for a stop, which is sent also then.
    pub(crate) fn enter_anyway(&self) -> Writing<T> {
        self.writing(&mut self.all())
    }

    /// The line of a beginning is written, and it is open from now on.
    pub(crate) fn opened(&self, run: T) -> u64 {
        let mut all = self.all();
        all.next += 1;
        let id = all.next;
        all.open.insert(id, run);
        id
    }

    /// Take a beginning to write its end. None where somebody else has done so.
    pub(crate) fn over(&self, id: u64) -> Option<(T, Writing<T>)> {
        let mut all = self.all();
        let run = all.open.remove(&id)?;
        Some((run, self.writing(&mut all)))
    }

    /// Take all that is open, to write their ends in place of those who run them.
    pub(crate) fn rest(&self) -> Vec<T> {
        std::mem::take(&mut self.all().open).into_values().collect()
    }

    pub(crate) fn serve(&self) {
        self.all().serves = true;
    }

    /// From now on nothing starts, and what waits for its word ends.
    pub(crate) fn leave(&self) {
        let mut all = self.all();
        all.leaves = true;
        for mut input in std::mem::take(&mut all.waits).into_values() {
            // Another program may hold a copy of the pipe, so that closing it says nothing.
            let _ = writeln!(input, "{STOP}");
        }
    }

    /// Start a program that goes on without weapon, but does nothing before it has its word.
    pub(crate) fn start(&self, command: &mut Command) -> io::Result<Child> {
        command.stdin(Stdio::piped());
        let mut all = self.all();
        if all.leaves {
            return Err(io::Error::other(LEAVES));
        }
        let mut child = command.spawn()?;
        let input = child.stdin.take();
        all.waits.extend(input.map(|input| (child.id(), input)));
        Ok(child)
    }

    /// Give it the word, or take the word back. Without effect once weapon stops: it was told so.
    pub(crate) fn word(&self, id: u32, go: bool) {
        let input = self.all().waits.remove(&id);
        if let Some(mut input) = input.filter(|_| go) {
            // One that has ended says so itself.
            let _ = writeln!(input, "{GO}");
        }
    }

    pub(crate) fn idle(&self) -> bool {
        let all = self.all();
        all.open.is_empty() && all.writing == 0
    }

    /// Wait until every beginning has its end in the log, and say whether that came before `until`.
    pub(crate) fn idle_by(&self, until: Instant) -> bool {
        let mut all = self.all();
        loop {
            if all.open.is_empty() && all.writing == 0 {
                return true;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            let waited = self.0 .1.wait_timeout(all, left);
            all = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Ask every program and all that it started to end, or end them `hard`.
    pub(crate) fn stop(&self, hard: bool) {
        // A group is taken from the list before its first process is reaped, so no other has its number.
        let all = self.all();
        all.groups
            .iter()
            .for_each(|first| group::stop(*first, hard));
    }

    /// Start a program that a stop of the server finds. Unless it `leads` a group already, by a session that
    /// it makes, it gets one.
    fn spawn(&self, command: &mut Command, leads: bool) -> io::Result<Child> {
        // Held over the start: whoever stops weapon finds the program in the list or prevents it.
        let mut all = self.all();
        if all.leaves {
            return Err(io::Error::other(LEAVES));
        }
        if all.serves && !leads {
            group::own(command);
        }
        let child = command.spawn()?;
        if all.serves {
            all.groups.insert(child.id());
        }
        Ok(child)
    }

    /// The same for weapon itself, in a session of its own, which writes its own lines in the log. The server waits for it as for a line
    /// that is being written.
    pub(crate) fn own(&self, command: &mut Command) -> io::Result<(Child, Writing<T>)> {
        let writing = self.enter()?;
        Ok((self.spawn(command, true)?, writing))
    }

    /// Before a program is reaped: from now on its number may be that of another.
    pub(crate) fn forget(&self, first: u32) {
        self.all().groups.remove(&first);
    }

    /// Start a program, read what it says and wait for its end. Blocking.
    pub(crate) fn output(&self, command: &mut Command) -> io::Result<Output> {
        command.stdin(Stdio::null());
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = self.spawn(command, false)?;
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let (stdout, stderr) = std::thread::scope(|both| {
            let err = both.spawn(|| read(err));
            let lost = Err(io::Error::other("its reader was lost"));
            (read(out), err.join().unwrap_or(lost))
        });
        group::ended(child.id());
        {
            let mut all = self.all();
            // What it started may not have heard that weapon stops, and nobody would find it later.
            if all.groups.remove(&child.id()) && all.leaves {
                group::stop(child.id(), true);
            }
        }
        let status = child.wait()?;
        Ok(Output {
            status,
            stdout: stdout?,
            stderr: stderr?,
        })
    }
}

/// The process group of a program that is the first of its own.
#[cfg(unix)]
mod group {
    use rustix::process::{kill_process_group, waitid, Pid, Signal, WaitId, WaitIdOptions};

    pub(super) fn own(command: &mut std::process::Command) {
        std::os::unix::process::CommandExt::process_group(command, 0);
    }

    pub(super) fn stop(first: u32, hard: bool) {
        let signal = if hard { Signal::KILL } else { Signal::TERM };
        // One that belongs to another user, or that has just ended, takes no signal.
        let _ = pid(first).map(|first| kill_process_group(first, signal));
    }

    /// Wait until the program has ended. Its number stays taken until it is reaped.
    pub(super) fn ended(first: u32) {
        let how = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
        let wait = |first| rustix::io::retry_on_intr(|| waitid(WaitId::Pid(first), how));
        let _ = pid(first).map(wait);
    }

    fn pid(first: u32) -> Option<Pid> {
        Pid::from_raw(first.try_into().ok()?)
    }
}

/// Elsewhere a program that runs is left alone, and its end is written in its place.
#[cfg(not(unix))]
mod group {
    pub(super) fn own(_: &mut std::process::Command) {}
    pub(super) fn stop(_: u32, _: bool) {}
    pub(super) fn ended(_: u32) {}
}

/// All that comes out of a pipe.
fn read(from: Option<impl io::Read>) -> io::Result<Vec<u8>> {
    let mut all = Vec::new();
    from.map(|mut from| from.read_to_end(&mut all))
        .transpose()?;
    Ok(all)
}
