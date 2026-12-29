//! The process that owns the program.

use std::io::{self, BufReader};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use rustix::io::Errno;
use rustix::process::{kill_process_group, test_kill_process_group, Pid, Signal};
use serde_json::json;
use tokio::signal::unix::{signal, SignalKind};
use weapon_arsenal::{Cleared, Parser, Run};

use crate::pipe::{line, Pipe};
use crate::{apart, hear_end, hear_signals, settle, tell, BoxEvent, Channel, Word};

/// How often the clocks are read.
const TICK: Duration = Duration::from_millis(200);

/// Run what was cleared and print what happens. The end is in the log before this returns the
/// exit code. Must be called inside a tokio runtime with threads, and with a pipe as its input,
/// whose end stops the program.
pub fn guard(cleared: Cleared) -> Result<i32, String> {
    let (to, inbox) = channel();
    let home = prepare(&to).map_err(|e| format!("not started: {e}"))?;
    let run = cleared.begin(Utc::now())?;
    let over = Arc::new(AtomicBool::new(false));
    let (last, end) = channel();
    let mut child = None;
    let started = start(&run, &home, &mut child, &over, (to, end));
    let why = match started {
        Ok(()) => wait(&run, &inbox),
        Err(e) => Some(format!("{}: {e}", run.plan.program)),
    };
    let (code, trouble) = child.map_or((None, None), kill);
    over.store(true, Ordering::SeqCst);
    let end = match (why, trouble) {
        (None, None) => BoxEvent::Exited { code },
        (why, trouble) => {
            let all: Vec<_> = why.into_iter().chain(trouble).collect();
            let why = all.join("; ");
            BoxEvent::Failed { why }
        }
    };
    let detail = json!({ "tool": run.plan.tool, "target": run.plan.target, "end": end });
    run.audit.record("arsenal.end", &run.caller, detail);
    let exit = match &end {
        BoxEvent::Exited { code } => code.unwrap_or(1),
        _ => 1,
    };
    let stopped = matches!(end, BoxEvent::Failed { .. });
    match last.send(end) {
        Ok(()) => settle(&inbox, stopped),
        // Nothing was started, so there is no thread that tells it.
        Err(unsent) => drop(tell(&unsent.0)),
    }
    Ok(exit)
}

/// A folder that is removed with the run.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Everything that can fail before the start is logged: the signals, the pipe from the first
/// process, and an empty home for the program, so that it finds no configuration.
fn prepare(to: &Sender<Word>) -> io::Result<Home> {
    hear_signals(to)?;
    // A guard that stands still would guard nothing. Listening replaces the signal's effect.
    for quiet in [Signal::TSTP, Signal::TTIN, Signal::TTOU] {
        let _ = signal(SignalKind::from_raw(quiet.as_raw()))?;
    }
    let to = to.clone();
    let hear = move || {
        let _ = io::copy(&mut io::stdin(), &mut io::sink());
        let _ = to.send(Word::Stop("stopped, weapon ended or was told to".into()));
    };
    apart(hear)?;
    let now = Utc::now().timestamp_micros();
    let name = format!("weapon-home-{}-{now}", std::process::id());
    let home = std::env::temp_dir().join(name);
    std::fs::DirBuilder::new().mode(0o700).create(&home)?;
    Ok(Home(home))
}

/// Start the program and the threads around it. No shell reads the command line.
fn start(
    run: &Run,
    home: &Home,
    child: &mut Option<Child>,
    over: &Arc<AtomicBool>,
    (to, end): (Sender<Word>, Receiver<BoxEvent>),
) -> io::Result<()> {
    let mut command = Command::new(&run.plan.program);
    command.args(&run.plan.argv).current_dir(&home.0);
    command
        .env_clear()
        .envs(run.env.iter().map(|(n, v)| (n, v)));
    command.env("HOME", &home.0).env("XDG_CONFIG_HOME", &home.0);
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    let child = child.insert(command.stderr(Stdio::piped()).process_group(0).spawn()?);
    hear_end(child, to.clone())?;
    let (plan, pid) = (run.plan.clone(), child.id());
    let parser = Parser::new(plan.tool, plan.target.clone());
    let out = child.stdout.take().map(|out| Pipe::new(out, over));
    let err = child.stderr.take().map(|err| Pipe::new(err, over));
    apart(move || {
        let told = tell(&BoxEvent::Started { plan, pid }).and_then(|()| {
            let remarks = std::thread::Builder::new().spawn(|| remarks(err))?;
            results(out, parser)?;
            remarks.join().unwrap_or(Ok(()))
        });
        let told = told.and_then(|()| end.recv().map_or(Ok(()), |end| tell(&end)));
        if let Err(e) = told {
            let _ = to.send(Word::Stop(format!("stopped, nobody reads it: {e}")));
        }
        let _ = to.send(Word::Told);
    })
}

type From<T> = Option<Pipe<T>>;

fn results(from: From<std::process::ChildStdout>, mut parser: Parser) -> io::Result<()> {
    let mut from = BufReader::new(from.ok_or(io::ErrorKind::NotFound)?);
    while let Some(text) = line(&mut from)? {
        for finding in parser.push(&text) {
            tell(&BoxEvent::Finding { finding })?;
        }
        let channel = Channel::Stdout;
        tell(&BoxEvent::Line { channel, text })?;
    }
    Ok(())
}

fn remarks(from: From<std::process::ChildStderr>) -> io::Result<()> {
    let mut from = BufReader::new(from.ok_or(io::ErrorKind::NotFound)?);
    while let Some(text) = line(&mut from)? {
        let channel = Channel::Stderr;
        tell(&BoxEvent::Line { channel, text })?;
    }
    Ok(())
}

/// Wait for the end of the program, or for a reason to stop it. Nothing is read or written here.
fn wait(run: &Run, inbox: &Receiver<Word>) -> Option<String> {
    let started = Instant::now();
    loop {
        match inbox.recv_timeout(TICK) {
            Ok(Word::Stop(why)) => return Some(why),
            Ok(Word::Ended) => return None,
            _ if past(run.limit, started.elapsed(), Utc::now()) => {
                return Some("stopped, its time is over".into())
            }
            _ => {}
        }
    }
}

/// Whether the time is over by either clock. The first does not advance while the machine
/// sleeps, the second can be set back.
fn past(limit: Option<(u64, DateTime<Utc>)>, ran: Duration, now: DateTime<Utc>) -> bool {
    limit.is_some_and(|(seconds, until)| ran.as_secs() >= seconds || now >= until)
}

/// Kill the program and everything in its group, also when the program ended by itself: its
/// children may go on. It is reaped after that, so its number is still its own.
fn kill(mut child: Child) -> (Option<i32>, Option<String>) {
    let group = Pid::from_child(&child);
    let killed = kill_process_group(group, Signal::KILL);
    // It could have moved to another group.
    let status = child.kill().and_then(|()| child.wait());
    let trouble = trouble(killed, group, test_kill_process_group);
    (status.ok().and_then(|s| s.code()), trouble)
}

type Asked = fn(Pid) -> Result<(), Errno>;

/// A group that had nobody left to kill is no trouble. macOS says "not permitted" for it as
/// long as the first process is not reaped, so it is asked again.
fn trouble(killed: Result<(), Errno>, group: Pid, again: Asked) -> Option<String> {
    let why = killed.err()?;
    (again(group) != Err(Errno::SRCH))
        .then(|| format!("it may still run, killing it failed: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_clock_ends_a_run() {
        let at = |s: &str| s.parse::<DateTime<Utc>>().unwrap();
        let limit = Some((60, at("2030-01-01T00:01:00Z")));
        let early = at("2030-01-01T00:00:30Z");
        let short = Duration::from_secs(5);
        assert!(!past(limit, short, early));
        // The machine slept: by the first clock five seconds went by.
        assert!(past(limit, short, at("2030-01-01T00:01:00Z")));
        // The clock on the wall was set back.
        assert!(past(limit, Duration::from_secs(60), early));
        assert!(!past(None, Duration::MAX, early));
    }

    #[test]
    fn a_kill_that_failed_is_told() {
        let me = rustix::process::getpid();
        let gone = |_| Err(Errno::SRCH);
        assert_eq!(trouble(Ok(()), me, gone), None);
        assert_eq!(trouble(Err(Errno::PERM), me, gone), None);
        let told = trouble(Err(Errno::PERM), me, |_| Ok(())).unwrap();
        assert!(told.contains("may still run"));
        assert!(trouble(Err(Errno::PERM), me, |_| Err(Errno::PERM)).is_some());
    }
}
