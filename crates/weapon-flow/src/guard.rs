//! The process that owns the program.

use std::io::{self, BufReader, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use rustix::process::{kill_process_group, test_kill_process_group, Pid, Signal};
use serde_json::json;
use tokio::signal::unix::{signal, SignalKind};
use weapon_arsenal::{Cleared, Parser, Run};
use weapon_core::audit::{After, Ending};

use crate::pipe::{line, Pipe};
use crate::turn::{started, Turn};
use crate::{apart, hear_end, hear_signals, settle, tell, trouble, BoxEvent, Channel, Rest, Word};

/// Why output is missing that nobody read.
const UNREAD: &str = "not all of the output was read";

/// How often the clocks are read.
const TICK: Duration = Duration::from_millis(200);

/// What the program waits behind. It reads one line, which comes when the first process can kill it,
/// and becomes the program. When the guard dies before that, it reads the end and gives up. The
/// command line is in its arguments, so the shell does not interpret it.
const GATE: &str = r#"read -r go && exec "$@" </dev/null"#;

/// Run what was cleared and print what happens. The end is in the log before this returns the
/// exit code. Must be called inside a tokio runtime with threads, and with the wire of
/// [`crate::follow`] as its input. The turn of an active program is held until
/// the program is killed.
pub fn guard(cleared: Cleared, turn: Option<Turn>) -> Result<i32, String> {
    let (to, inbox) = channel();
    let (wire, home) = prepare(&to).map_err(|e| format!("not started: {e}"))?;
    let run = cleared.begin(Utc::now())?;
    // Whoever has to write the end in the place of this process names that line.
    say(&wire, &format!("begun {}", run.begun.line()));
    let (over, short) = (Arc::default(), Arc::default());
    let mut child = None;
    let started = start(
        &run,
        &home,
        &mut child,
        (&over, &short),
        (&wire, to),
        turn.as_ref(),
    );
    let gate = child.as_mut().and_then(|c| c.stdin.take());
    let early = started.err().as_ref().map(ToString::to_string);
    let (why, rest) = wait(run.limit, &inbox, gate, early);
    let (code, trouble) = child.map_or((None, None), |child| kill(child, &wire));
    if let (None, Some(turn)) = (&trouble, &turn) {
        // Left there, it names a process that is gone, which holds nobody back.
        let _ = turn.forget();
    }
    // The next run need not wait until somebody has read what is left of the output.
    drop(turn);
    over.store(true, Ordering::SeqCst);
    let end = match (why, trouble) {
        (None, None) => BoxEvent::Exited { code },
        (why, trouble) => {
            let all: Vec<_> = why.into_iter().chain(trouble).collect();
            let why = all.join("; ");
            BoxEvent::Failed { why }
        }
    };
    let line = run.begun.line().clone();
    run.begun.end(Ending::told(&json!(end)));
    // The first process prints it, after the output. The reader may be slow or gone.
    say(&wire, &format!("end {}", json!(end)));
    // The end is told already, so this is a word of its own. Whoever hears neither, because this
    // process is killed now, takes the output for cut.
    let read = settle(&inbox, rest);
    // One that failed says why, and that its output is short as well is no news.
    let ended = matches!(end, BoxEvent::Exited { code: Some(0) });
    let short = short.get().filter(|_| ended).copied();
    let missing = if read { short } else { Some(UNREAD) };
    if let Some(why) = missing {
        // The end in the log says only how the program ended.
        let how = Ending::failed(why).cut(true);
        run.audit.ended(After::ArsenalCut, &run.caller, &line, how);
    }
    say(
        &wire,
        &missing.map_or("whole".into(), |why| format!("cut {why}")),
    );
    Ok(match end {
        BoxEvent::Exited { code } => code.unwrap_or(1),
        _ => 1,
    })
}

/// Tell the first process something. When it is gone, the wire says so by itself.
fn say(mut wire: &UnixStream, line: &str) {
    let _ = wire.write_all(format!("{line}\n").as_bytes());
}

/// A folder that is removed with the run.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Everything that can fail before the start is logged: the signals, the wire from the first
/// process, and an empty home for the program, so that it finds no configuration.
fn prepare(to: &Sender<Word>) -> io::Result<(UnixStream, Home)> {
    hear_signals(to)?;
    // A guard that stands still would guard nothing. Listening replaces the signal's effect.
    for quiet in [Signal::TSTP, Signal::TTIN, Signal::TTOU] {
        let _ = signal(SignalKind::from_raw(quiet.as_raw()))?;
    }
    let wire = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    // Anything else, such as a terminal, could not answer.
    wire.peer_addr()?;
    let (mut from, to) = (wire.try_clone()?, to.clone());
    let hear = move || {
        while from.read_exact(&mut [0]).is_ok() {
            let _ = to.send(Word::Go);
        }
        let _ = to.send(Word::Stop("stopped, weapon ended or was told to".into()));
    };
    apart(hear)?;
    let now = Utc::now().timestamp_micros();
    let name = format!("weapon-home-{}-{now}", std::process::id());
    // The program works in this folder, where a relative path would mean something else.
    let home = std::path::absolute(std::env::temp_dir())?.join(name);
    std::fs::DirBuilder::new().mode(0o700).create(&home)?;
    Ok((wire, Home(home)))
}

/// Start the gate of the program and the threads around it.
fn start(
    run: &Run,
    home: &Home,
    child: &mut Option<Child>,
    (over, short): (&Arc<AtomicBool>, &Arc<OnceLock<&'static str>>),
    (wire, to): (&UnixStream, Sender<Word>),
    turn: Option<&Turn>,
) -> io::Result<()> {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", GATE, "sh", &run.plan.program]);
    command.args(&run.plan.argv).current_dir(&home.0);
    command
        .env_clear()
        .envs(run.env.iter().map(|(n, v)| (n, v)));
    command.env("HOME", &home.0).env("XDG_CONFIG_HOME", &home.0);
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let child = child.insert(command.stderr(Stdio::piped()).process_group(0).spawn()?);
    hear_end(child, to.clone())?;
    turn.map_or(Ok(()), |turn| turn.tell(Pid::from_child(child)))?;
    // With its start: a number can belong to another program by the time somebody reads this.
    let born = started(Pid::from_child(child))?.ok_or(io::ErrorKind::NotFound)?;
    say(wire, &format!("group {} {born}", child.id()));
    let (plan, pid, log) = (run.plan.clone(), child.id(), run.begun.line().clone());
    let (mut parser, short) = (Parser::of(&plan), Arc::clone(short));
    let out = child.stdout.take().map(|out| Pipe::new(out, over));
    let err = child.stderr.take().map(|err| Pipe::new(err, over));
    apart(move || {
        let told = tell(&BoxEvent::Started { plan, pid, log }).and_then(|()| {
            let remarks = std::thread::Builder::new().spawn(|| remarks(err))?;
            results(out, &mut parser)?;
            // Nobody else sets it.
            let _ = parser.missing().map(|why| short.set(why));
            remarks.join().unwrap_or(Ok(()))?;
            match parser.unanswered() {
                0 => Ok(()),
                ports => tell(&BoxEvent::Unanswered { ports }),
            }
        });
        let _ = to.send(read(told));
    })
}

/// What the end of the reading means for the run.
fn read(told: io::Result<()>) -> Word {
    match told {
        Ok(()) => Word::Told,
        Err(e) => Word::Cut(format!("stopped, nobody reads it: {e}")),
    }
}

type From<T> = Option<Pipe<T>>;

fn results(from: From<std::process::ChildStdout>, parser: &mut Parser) -> io::Result<()> {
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

/// Wait for the end of the program, or for a reason to stop it, unless there is one already. Also
/// gives back what is to be done about the rest of the output. Nothing is read or written here, except the one
/// line that opens the gate.
fn wait(
    limit: Option<(u64, DateTime<Utc>)>,
    inbox: &Receiver<Word>,
    mut gate: Option<ChildStdin>,
    mut why: Option<String>,
) -> (Option<String>, Rest) {
    let failed = why.is_some();
    let mut rest = if failed { Rest::Done } else { Rest::Slow };
    let started = Instant::now();
    while why.is_none() {
        match inbox.recv_timeout(TICK) {
            Ok(Word::Stop(asked)) => (why, rest) = (Some(asked), rest.min(Rest::Hurry)),
            Ok(Word::Cut(asked)) => (why, rest) = (Some(asked), Rest::Done),
            Ok(Word::Ended) => break,
            Ok(Word::Told) => rest = Rest::Done,
            Ok(Word::Go) => drop(gate.take().map(|mut gate| gate.write_all(b"\n"))),
            // Nothing for this loop was said, so it is a look at the clocks.
            _ => {
                let over = past(limit, started.elapsed(), Utc::now());
                why = over.then(|| "stopped, its time is over".into());
            }
        }
    }
    (why, rest)
}

/// Whether the time is over by either clock. The first does not advance while the machine
/// sleeps, the second can be set back.
fn past(limit: Option<(u64, DateTime<Utc>)>, ran: Duration, now: DateTime<Utc>) -> bool {
    limit.is_some_and(|(seconds, until)| ran.as_secs() >= seconds || now >= until)
}

/// Kill the program and everything in its group, also when the program ended by itself: its
/// children may go on. It is reaped after that, so its number is still its own.
fn kill(mut child: Child, wire: &UnixStream) -> (Option<i32>, Option<String>) {
    let group = Pid::from_child(&child);
    let killed = kill_process_group(group, Signal::KILL);
    // It could have moved to another group.
    let own = child.kill();
    // Its number is free once it is reaped, so nobody may kill by it after this.
    say(wire, "killed");
    let status = own.and_then(|()| child.wait());
    let trouble = trouble(killed, group, test_kill_process_group);
    (status.ok().and_then(|s| s.code()), trouble)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::io::Errno;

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

    /// Whether the reader is gone before the program or after it is a matter of time in a real run.
    #[test]
    fn a_reader_that_is_gone_or_done_leaves_nothing_to_read() {
        let (to, inbox) = channel();
        to.send(read(Err(io::ErrorKind::BrokenPipe.into())))
            .unwrap();
        let (why, rest) = wait(None, &inbox, None, None);
        assert!(why.unwrap().starts_with("stopped, nobody reads it: "));
        assert!(rest == Rest::Done);
        // It read everything before the program ended.
        to.send(read(Ok(()))).unwrap();
        to.send(Word::Ended).unwrap();
        let (why, rest) = wait(None, &inbox, None, None);
        assert!(why.is_none() && rest == Rest::Done);
    }

    /// A run that failed before it began waits for no word and leaves the output alone.
    #[test]
    fn a_run_that_failed_at_once_is_not_waited_for() {
        let (_to, inbox) = channel();
        let (why, rest) = wait(None, &inbox, None, Some("no turn".into()));
        assert!(why.as_deref() == Some("no turn") && rest == Rest::Done);
    }

    /// A real run hears some of these only when they come in time, so all of them are said here.
    #[test]
    fn a_word_opens_the_gate_and_a_word_or_the_time_ends_the_run() {
        let (to, inbox) = channel();
        let mut shell = Command::new("/bin/sh");
        shell.args(["-c", "read -r go"]).stdin(Stdio::piped());
        let mut child = shell.spawn().unwrap();
        to.send(Word::Go).unwrap();
        to.send(Word::Stop("stopped, asked".into())).unwrap();
        let (why, rest) = wait(None, &inbox, child.stdin.take(), None);
        assert_eq!(why.unwrap(), "stopped, asked");
        assert!(rest == Rest::Hurry);
        // Without the line, the shell would read the end and fail.
        assert!(child.wait().unwrap().success());
        // Nobody says anything.
        let (why, rest) = wait(Some((0, Utc::now())), &inbox, None, None);
        assert_eq!(why.unwrap(), "stopped, its time is over");
        assert!(rest == Rest::Slow);
        let (why, rest) = wait(None, &inbox, None, Some("not started".into()));
        assert!(why.is_some() && rest == Rest::Done);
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
        // The system knows the group a little longer than its processes.
        static ASKED: AtomicBool = AtomicBool::new(false);
        let late = |_| match ASKED.swap(true, Ordering::SeqCst) {
            true => Err(Errno::SRCH),
            false => Err(Errno::PERM),
        };
        assert_eq!(trouble(Err(Errno::PERM), me, late), None);
    }
}
