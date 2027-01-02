//! The process that owns the program.

use std::io::{self, BufReader, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use rustix::process::{kill_process_group, test_kill_process_group, Pid, Signal};
use serde_json::json;
use tokio::signal::unix::{signal, SignalKind};
use weapon_arsenal::gate::MCP_LONGEST;
use weapon_arsenal::{catalog, Cleared, Door, Mode, Parser, Plan, Run};
use weapon_core::audit::{After, Ending};

use crate::input::{feed, take, Input};
use crate::memory;
use crate::pipe::{self, line, Pipe};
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

/// The same for a local program. What comes after the line is its input, and it gets no environment, not
/// even what the shell adds.
const LOCAL: &str = r#"read -r go && exec /usr/bin/env -i "$@""#;

/// What stands before [`LOCAL`] for a caller over MCP: a bound on the processor time, and no file with its
/// memory when it ends badly. A shell that cannot set them ends, and nothing starts.
fn bounded() -> String {
    format!("ulimit -c 0 && ulimit -t {MCP_LONGEST} || kill -KILL $$; {LOCAL}")
}

/// The longest line of a program over MCP. A value that came in two pieces would be read as two, and the
/// answer holds less than this (`crate::local`).
const MCP_LINE: u64 = 1 << 19;

/// Run what was cleared and print what happens. The end is in the log before this returns the
/// exit code. Must be called inside a tokio runtime with threads, and with the wire of
/// [`crate::follow`] as its input. The turn of an active program is held until
/// the program is killed.
pub fn guard(cleared: Cleared, turn: Option<Turn>) -> Result<i32, String> {
    let (to, inbox) = channel();
    let fed = cleared.plan().input.is_some();
    let (wire, home, input) = prepare(&to, fed).map_err(|e| format!("not started: {e}"))?;
    let bytes = input.as_ref().and_then(|input| input.bytes);
    let run = cleared.fed(bytes).begin(Utc::now())?;
    // Whoever has to write the end in the place of this process names that line.
    say(&wire, &format!("begun {}", run.begun.line()));
    let (over, short) = (Arc::default(), Arc::default());
    let left = Arc::new(AtomicU64::new(run.most.unwrap_or(u64::MAX)));
    let (mut child, (open, opened)) = (None, channel());
    let started = start(
        &run,
        &home,
        &mut child,
        (opened, input),
        (&over, &short, &left),
        (&wire, to),
        turn.as_ref(),
    );
    let early = started.err().as_ref().map(ToString::to_string);
    let group = child.as_ref().map(Pid::from_child);
    let bound = group.zip(run.memory);
    let look = || bound.and_then(|(group, most)| memory::passed(group, most));
    let (why, rest) = wait(run.limit, &inbox, Some(open), early, &look);
    let (code, trouble) = child.map_or((None, None), |child| kill(child, &wire));
    if let (None, Some(turn)) = (&trouble, &turn) {
        // Left there, it names a process that is gone, which holds nobody back.
        let _ = turn.forget();
    }
    // The next run need not wait until somebody has read what is left of the output.
    drop(turn);
    over.store(true, Ordering::SeqCst);
    let end = match (why, trouble) {
        (None, None) => BoxEvent::Exited {
            code,
            means: means(&run.plan, code),
        },
        (why, trouble) => {
            let all: Vec<_> = why.into_iter().chain(trouble).collect();
            let why = all.join("; ");
            BoxEvent::Failed { why }
        }
    };
    let line = run.begun.line().clone();
    let mut how = Ending::told(&json!(end));
    let mut settled = None;
    if run.door == Door::Mcp {
        // Its end tells how much it wrote, so all of that is read first, and for a second at most.
        settled = Some(settle(&inbox, rest.min(Rest::Hurry)));
        let wrote = run.most.unwrap_or_default() - left.load(Ordering::SeqCst);
        how = how.count("output_bytes", wrote as i64);
    }
    run.begun.end(how);
    // The first process prints it, after the output. The reader may be slow or gone.
    say(&wire, &format!("end {}", json!(end)));
    // The end is told already, so this is a word of its own. Whoever hears neither, because this
    // process is killed now, takes the output for cut.
    let read = settled.unwrap_or_else(|| settle(&inbox, rest));
    // One that failed says why, and that its output is short as well is no news.
    let ended = matches!(end, BoxEvent::Exited { code: Some(0), .. });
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
        BoxEvent::Exited { code, .. } => code.unwrap_or(1),
        _ => 1,
    })
}

/// What the code of a local program means. The others say it by what they found.
fn means(plan: &Plan, code: Option<i32>) -> Option<&'static str> {
    let tool = catalog::get(plan.tool).ok();
    let tool = tool.filter(|_| plan.mode == Mode::Local);
    tool.zip(code).and_then(|(tool, code)| tool.means(code))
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
/// process with the input that a program is `fed`, and an empty home for the program, so that it finds no
/// configuration.
fn prepare(to: &Sender<Word>, fed: bool) -> io::Result<(UnixStream, Home, Option<Input>)> {
    hear_signals(to)?;
    // A guard that stands still would guard nothing. Listening replaces the signal's effect.
    for quiet in [Signal::TSTP, Signal::TTIN, Signal::TTOU] {
        let _ = signal(SignalKind::from_raw(quiet.as_raw()))?;
    }
    let wire = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    // Anything else, such as a terminal, could not answer.
    wire.peer_addr()?;
    // It lies there already, before anything that the thread below reads.
    let input = fed.then(|| take(&wire)).transpose()?;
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
    Ok((wire, Home(home), input))
}

/// Start the gate of the program and the threads around it.
fn start(
    run: &Run,
    home: &Home,
    child: &mut Option<Child>,
    (opened, input): (Receiver<()>, Option<Input>),
    (over, short, left): (
        &Arc<AtomicBool>,
        &Arc<OnceLock<&'static str>>,
        &Arc<AtomicU64>,
    ),
    (wire, to): (&UnixStream, Sender<Word>),
    turn: Option<&Turn>,
) -> io::Result<()> {
    let mut command = Command::new("/bin/sh");
    let gate = match (run.plan.mode, run.door) {
        (Mode::Local, Door::Mcp) => bounded(),
        (Mode::Local, Door::Hand) => LOCAL.into(),
        _ => GATE.into(),
    };
    command.args(["-c", &gate, "sh", &run.plan.program]);
    command.args(&run.plan.argv).current_dir(&home.0);
    command
        .env_clear()
        .envs(run.env.iter().map(|(n, v)| (n, v)));
    command.env("HOME", &home.0).env("XDG_CONFIG_HOME", &home.0);
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let child = child.insert(command.stderr(Stdio::piped()).process_group(0).spawn()?);
    hear_end(child, to.clone())?;
    // It waits behind the gate, so the program has the bound from its first moment or does not start.
    let bound = |most| memory::bound(Pid::from_child(child), most);
    run.memory.map_or(Ok(()), bound)?;
    let (gate, stop) = (child.stdin.take(), to.clone());
    let give = move || {
        // Without the word nothing is written, and the shell reads the end.
        let mut gate = gate.filter(|_| opened.recv().is_ok());
        let fed = gate.as_mut().map_or(Ok(()), |gate| {
            let _ = gate.write_all(b"\n");
            input.map_or(Ok(()), |mut input| feed(&mut input.file, input.bytes, gate))
        });
        // Told before the program sees an end that is none.
        let why = fed
            .err()
            .map(|e| format!("stopped, its input cannot be read: {e}"));
        let _ = why.map(|why| stop.send(Word::Stop(why)));
    };
    let tell_turn = |()| turn.map_or(Ok(()), |turn| turn.tell(Pid::from_child(child)));
    apart(give).and_then(tell_turn)?;
    // With its start: a number can belong to another program by the time somebody reads this.
    let born = started(Pid::from_child(child))?.ok_or(io::ErrorKind::NotFound)?;
    say(wire, &format!("group {} {born}", child.id()));
    let (mut plan, pid, log) = (run.plan.clone(), child.id(), run.begun.line().clone());
    let (mut parser, short) = (Parser::of(&plan), Arc::clone(short));
    let mut line = pipe::LONGEST;
    if run.door == Door::Mcp {
        // The values of the caller are told to nobody, and the command line is made of them.
        plan.argv.clear();
        line = MCP_LINE;
    }
    let room = Room {
        left: Arc::clone(left),
        most: run.most.unwrap_or(u64::MAX),
        line,
        to: to.clone(),
    };
    let out = child.stdout.take().map(|out| Pipe::new(out, over));
    let err = child.stderr.take().map(|err| Pipe::new(err, over));
    apart(move || {
        let told = tell(&BoxEvent::Started { plan, pid, log }).and_then(|()| {
            let room = Arc::new(room);
            let same = Arc::clone(&room);
            let remarks = std::thread::Builder::new().spawn(move || remarks(err, &same))?;
            results(out, &mut parser, &room)?;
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

/// How much a program may still write, on both ways together.
struct Room {
    left: Arc<AtomicU64>,
    most: u64,
    /// The longest line.
    line: u64,
    to: Sender<Word>,
}

impl Room {
    fn take(&self, text: &str) -> io::Result<()> {
        // Its end of the line counts as well.
        let more = text.len() as u64 + 1;
        let less = |left: u64| left.checked_sub(more);
        let took = self
            .left
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, less);
        took.map(drop).map_err(|_| {
            let why = format!("it wrote more than {} MiB", self.most >> 20);
            // Said here, since the thread that fails may be the one nobody waits for yet.
            let _ = self.to.send(Word::Cut(format!("stopped, {why}")));
            io::Error::other(why)
        })
    }
}

fn results(
    from: From<std::process::ChildStdout>,
    parser: &mut Parser,
    room: &Room,
) -> io::Result<()> {
    let mut from = BufReader::new(from.ok_or(io::ErrorKind::NotFound)?);
    while let Some(text) = line(&mut from, room.line)? {
        room.take(&text)?;
        for finding in parser.push(&text) {
            tell(&BoxEvent::Finding { finding })?;
        }
        let channel = Channel::Stdout;
        tell(&BoxEvent::Line { channel, text })?;
    }
    Ok(())
}

fn remarks(from: From<std::process::ChildStderr>, room: &Room) -> io::Result<()> {
    let mut from = BufReader::new(from.ok_or(io::ErrorKind::NotFound)?);
    while let Some(text) = line(&mut from, room.line)? {
        room.take(&text)?;
        let channel = Channel::Stderr;
        tell(&BoxEvent::Line { channel, text })?;
    }
    Ok(())
}

/// Wait for the end of the program, or for a reason to stop it, unless there is one already. Also
/// gives back what is to be done about the rest of the output. Nothing is read or written here; a word opens
/// the gate, and `look` says with the clocks why the program has to end.
fn wait(
    limit: Option<(u64, DateTime<Utc>)>,
    inbox: &Receiver<Word>,
    mut gate: Option<Sender<()>>,
    mut why: Option<String>,
    look: &dyn Fn() -> Option<String>,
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
            Ok(Word::Go) => drop(gate.take().map(|gate| gate.send(()))),
            // Nothing for this loop was said, so it is a look at the clocks.
            _ => {
                let over = past(limit, started.elapsed(), Utc::now());
                let over = over.then(|| "stopped, its time is over".into());
                why = over.or_else(look);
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

    fn wait(
        limit: Option<(u64, DateTime<Utc>)>,
        inbox: &Receiver<Word>,
        gate: Option<Sender<()>>,
        why: Option<String>,
    ) -> (Option<String>, Rest) {
        super::wait(limit, inbox, gate, why, &|| None)
    }

    #[test]
    fn a_program_that_took_too_much_is_stopped_at_the_next_look() {
        let (_to, inbox) = channel();
        let look = || Some("stopped, too much".into());
        let (why, rest) = super::wait(None, &inbox, None, None, &look);
        assert!(why.as_deref() == Some("stopped, too much") && rest == Rest::Slow);
    }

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
        let (open, opened) = channel();
        to.send(Word::Go).unwrap();
        to.send(Word::Stop("stopped, asked".into())).unwrap();
        let (why, rest) = wait(None, &inbox, Some(open), None);
        assert_eq!(why.unwrap(), "stopped, asked");
        assert!(rest == Rest::Hurry);
        // Without the word it would hear only that nobody is left to say it.
        assert!(opened.recv().is_ok());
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
