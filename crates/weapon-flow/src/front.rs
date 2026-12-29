//! The process a person started.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{ChildStdout, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use rustix::io::Errno;
use rustix::process::{kill_process_group, test_kill_process_group, Pid, Signal};
use serde_json::{json, Value};
use weapon_core::audit::Audit;

use crate::{apart, hear_end, hear_signals, line, pass_on, settle, trouble, Rest, Word};

/// How long a guard that was told to stop may take. It needs [`crate::LAST_WORDS`] at most,
/// unless something stopped or stalled it.
const PATIENCE: Duration = Duration::from_secs(3);
/// How long to wait for a word when nothing is due.
const LONG: Duration = Duration::from_secs(3600);

/// What is printed last: what the guard said on its error output, and the end of the run.
type Last = (Vec<u8>, String);

/// Run the guard and pass on what it tells, until it ends. The exit code of the run is given
/// back. Must be called inside a tokio runtime with threads.
///
/// The output and the words of the guard come on two ways. A reader can hold up the first; the
/// second says which process group to kill, that it is killed and that the end is logged.
pub fn follow(mut guard: Command, audit: &Audit, caller: &str) -> Result<i32, String> {
    let (to, inbox) = channel();
    let failed = |e| format!("the guard: {e}");
    hear_signals(&to).map_err(failed)?;
    let (wire, theirs) = UnixStream::pair().map_err(failed)?;
    guard.stdin(OwnedFd::from(theirs));
    guard.stdout(Stdio::piped()).stderr(Stdio::piped());
    // A group of its own: what a terminal sends, Ctrl-Z among it, reaches this process only. It
    // has the pipes, since a terminal may stop a group in the background that writes to it.
    let mut child = guard.process_group(0).spawn().map_err(failed)?;
    // It still holds the guard's end of the wire.
    drop(guard);
    hear_end(&child, to.clone()).map_err(failed)?;
    let (last, end) = channel();
    let out = child.stdout.take().map(BufReader::new);
    let err = child.stderr.take();
    let (words, told) = (wire.try_clone().map_err(failed)?, to.clone());
    let listen = move || hear(words, &told);
    apart(listen).map_err(failed)?;
    let collect = move || {
        let mut said = Vec::new();
        let _ = err.map(|mut err| err.read_to_end(&mut said));
        said
    };
    let said = std::thread::Builder::new().spawn(collect).map_err(failed)?;
    let print = move || {
        let done = out.map_or(Ok(()), copy).and_then(|()| print_last(&end));
        // Nobody reads any more.
        let gone = done.err().map(|e| Word::Stop(e.to_string()));
        for word in gone.into_iter().chain([Word::Told]) {
            let _ = to.send(word);
        }
    };
    apart(print).map_err(failed)?;

    let (mut group, mut killed, mut end) = (None, false, None);
    let (mut ended, mut hung_up) = (false, false);
    let (mut stop, mut rest) = (None, Rest::Slow);
    while !(ended && hung_up) {
        let left = stop.map(|at: Instant| at.saturating_duration_since(Instant::now()));
        match inbox.recv_timeout(left.unwrap_or(LONG)) {
            Ok(Word::Stop(_)) if stop.is_none() => {
                // Its end of the wire says so. The words of the guard still arrive.
                let _ = wire.shutdown(Shutdown::Write);
                stop = Some(Instant::now() + PATIENCE);
                rest = rest.min(Rest::Hurry);
            }
            Ok(Word::Group(program)) => {
                // Only now the program may start, since only now somebody else can kill it.
                group = program;
                let _ = (&wire).write_all(b"\n");
            }
            Ok(Word::Killed) => killed = true,
            Ok(Word::End(told)) => end = Some(told),
            // Before the end is printed only when nobody reads.
            Ok(Word::Told) => rest = Rest::Done,
            Ok(Word::HungUp) => hung_up = true,
            Ok(Word::Ended) => ended = true,
            // It was told to stop and does not answer.
            Err(_) if stop.is_some() => {
                let _ = child.kill();
                stop = Some(Instant::now() + PATIENCE);
            }
            _ => {}
        }
    }
    let status = child.wait().map_err(failed)?;
    if end.is_none() && (group.is_some() || status.code().is_none()) {
        // The guard is gone, so this process does the last of its work, before anything waits.
        let why = finish(group.filter(|_| !killed));
        let told = json!({ "event": "failed", "why": why });
        audit.record("arsenal.end", caller, json!({ "end": told }));
        end = Some(told);
    }
    let line = end.as_ref().map(|end| line(&end.to_string()));
    let _ = last.send((said.join().unwrap_or_default(), line.unwrap_or_default()));
    settle(&inbox, rest);
    // A run without an end was refused, and its guard says so with its own code.
    let code = end.map_or(status.code().map(i64::from), |end| end["code"].as_i64());
    Ok(code.unwrap_or(1) as i32)
}

/// Kill the program of a guard that did not, and say how that went. A program whose group was
/// not told was not allowed to start.
fn finish(group: Option<Pid>) -> String {
    let left = group.and_then(|group| {
        let killed = kill_process_group(group, Signal::KILL);
        trouble(killed, group, after_a_while)
    });
    let program = left.unwrap_or("no program is left".into());
    format!("the guard of the program was killed; {program}")
}

/// The system reaps a program without a guard, a little later.
fn after_a_while(group: Pid) -> Result<(), Errno> {
    std::thread::sleep(Duration::from_millis(200));
    test_kill_process_group(group)
}

/// Turn the lines of the guard into words.
fn hear(from: UnixStream, to: &Sender<Word>) {
    for line in BufReader::new(from).lines().map_while(Result::ok) {
        let _ = to.send(word(&line));
    }
    let _ = to.send(Word::HungUp);
}

fn word(line: &str) -> Word {
    match line.split_once(' ') {
        Some(("group", id)) => Word::Group(id.parse().ok().and_then(Pid::from_raw)),
        Some((_, end)) => Word::End(serde_json::from_str(end).unwrap_or(Value::Null)),
        None => Word::Killed,
    }
}

/// Pass the whole lines on. A guard that is killed may leave a part of one.
fn copy(mut from: BufReader<ChildStdout>) -> io::Result<()> {
    let mut line = Vec::new();
    while from.read_until(b'\n', &mut line)? > 0 {
        let whole = line.ends_with(b"\n");
        pass_on(if whole { &line } else { b"" })?;
        line.clear();
    }
    Ok(())
}

/// Print the end, once it is known and everything before it is printed.
fn print_last(end: &Receiver<Last>) -> io::Result<()> {
    let (said, line) = end.recv().unwrap_or_default();
    io::stderr().write_all(&said)?;
    pass_on(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_guard_that_does_not_start_is_told() {
        let guard = Command::new("/nowhere/weapon");
        let told = follow(guard, &Audit::new("/nowhere/audit"), "test");
        assert!(told.unwrap_err().starts_with("the guard: "));
    }

    #[test]
    fn a_group_is_asked_whether_it_is_left() {
        // This test's own group, which gets no signal by the question.
        assert_eq!(after_a_while(rustix::process::getpgrp()), Ok(()));
    }

    #[test]
    fn a_program_that_was_not_allowed_to_start_is_not_left() {
        assert!(finish(None).ends_with("no program is left"));
    }
}
