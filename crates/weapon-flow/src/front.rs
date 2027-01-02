//! The process in front of the guard: the one a person started, or the one that keeps a job.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustix::process::{kill_process_group, test_kill_process_group, Pid, Signal};
use serde_json::{json, Value};
use tokio::signal::unix::SignalKind;
use weapon_core::audit::{After, Audit, Ending};

use crate::input::{hand, Input};
use crate::turn::{started, touch, Turn};
use crate::{apart, hear_end, hear_one, hear_signals, line, pass_on, settle, trouble, Rest, Word};

/// How long a guard that was told to stop may take. It needs [`crate::LAST_WORDS`] at most,
/// unless something stopped or stalled it.
const PATIENCE: Duration = Duration::from_secs(3);
/// How long to wait for a word when nothing is due.
const LONG: Duration = Duration::from_secs(3600);

/// How often it is looked whether somebody asked for the end.
const LOOK: Duration = Duration::from_millis(200);
/// How many looks lie between two touches of the locks, about an hour.
const LOOKS: u32 = 18_000;

/// What is told last: what the guard said on its error output, and the end of the run.
type Last = (Vec<u8>, String);

/// Where the output of the guard goes.
pub(crate) trait Sink: Send + 'static {
    /// One whole event. After an error nothing more comes but the last words.
    fn event(&mut self, line: &[u8]) -> io::Result<()>;
    fn last(&mut self, said: &[u8], end: &str) -> io::Result<()>;
}

/// The output of the process itself.
struct Terminal;

impl Sink for Terminal {
    fn event(&mut self, line: &[u8]) -> io::Result<()> {
        pass_on(line)
    }

    fn last(&mut self, said: &[u8], end: &str) -> io::Result<()> {
        io::stderr().write_all(said)?;
        pass_on(end.as_bytes())
    }
}

/// How a run went.
pub(crate) struct Went {
    /// The end, unless the guard refused the run.
    pub end: Option<Value>,
    /// What the guard said on its error output.
    pub said: Vec<u8>,
    pub code: i32,
    /// Why a part of the output did not reach the sink, whatever the end says.
    pub cut: Option<String>,
}

/// Run the guard and pass on what it tells, until it ends. The exit code of the run is given
/// back. Must be called inside a tokio runtime with threads. The turn of an active program is held
/// until its guard has killed it, or this process has.
///
/// The output and the words of the guard come on two ways. A reader can hold up the first; the
/// second says which process group to kill, that it is killed and that the end is logged. The `input` of a
/// local program is handed to the guard.
pub fn follow(
    guard: Command,
    audit: &Audit,
    caller: &str,
    turn: Option<Turn>,
    input: Option<Input>,
) -> Result<i32, String> {
    watch(guard, audit, caller, turn, input, Terminal, || false).map(code)
}

/// As [`follow`], for somebody who holds the other end of stdin. The run ends when that end closes,
/// whatever closed it, and after `longest`, so that a program which says nothing outlives nobody.
pub fn follow_while_asked(
    guard: Command,
    audit: &Audit,
    caller: &str,
    turn: Option<Turn>,
    input: Option<Input>,
    longest: Duration,
) -> Result<i32, String> {
    let until = Instant::now() + longest;
    let gone = Arc::new(AtomicBool::new(false));
    let left = Arc::clone(&gone);
    apart(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        left.store(true, Ordering::SeqCst);
    })
    .map_err(failed)?;
    let stop = move || gone.load(Ordering::SeqCst) || Instant::now() >= until;
    let went = watch(guard, audit, caller, turn, input, Terminal, stop)?;
    // The code cannot say it when the program ended with another one than 0.
    tell_cut(&went);
    Ok(code(went))
}

/// Tell after the end that output is missing. Whoever does not read any more misses this as well.
fn tell_cut(went: &Went) {
    if let Some(why) = &went.cut {
        let _ = pass_on(line(&json!({ "event": "cut", "why": why }).to_string()).as_bytes());
    }
}

fn failed(e: io::Error) -> String {
    format!("the guard: {e}")
}

fn code(went: Went) -> i32 {
    // The end that was printed can say otherwise, and a script reads the code.
    match went.cut {
        Some(why) => {
            // Whoever is left to read it learns why the code is not that of the program.
            let _ = writeln!(io::stderr(), "{why}");
            went.code.max(1)
        }
        None => went.code,
    }
}

/// Run the guard and hand its output on until it ends, or until `stop` says so.
pub(crate) fn watch(
    mut guard: Command,
    audit: &Audit,
    caller: &str,
    mut turn: Option<Turn>,
    input: Option<Input>,
    mut sink: impl Sink,
    stop: impl Fn() -> bool + Send + 'static,
) -> Result<Went, String> {
    let (to, inbox) = channel();
    let heard = hear_signals(&to).and_then(|()| hear_one(SignalKind::pipe(), "PIPE", &to));
    heard.map_err(failed)?;
    let with = |(wire, theirs)| {
        let handed = input.map_or(Ok(()), |input| hand(&wire, &input));
        handed.map(|()| (wire, theirs))
    };
    let (wire, theirs) = UnixStream::pair().and_then(with).map_err(failed)?;
    guard.stdin(OwnedFd::from(theirs));
    guard.stdout(Stdio::piped()).stderr(Stdio::piped());
    // A group of its own: what a terminal sends, Ctrl-Z among it, reaches this process only. It
    // has the pipes, since a terminal may stop a group in the background that writes to it.
    let mut child = guard.process_group(0).spawn().map_err(failed)?;
    // It still holds the guard's end of the wire.
    drop(guard);
    hear_end(&child, to.clone()).map_err(failed)?;
    let (last, end) = channel::<Last>();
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
    let files = turn
        .iter()
        .flat_map(|t| t.files.clone())
        .collect::<Vec<_>>();
    let asked = to.clone();
    // Whoever is gone before the run begins ends it at once.
    let mut over = stop();
    let look = move || {
        for n in 1u32.. {
            if over && asked.send(Word::Stop("asked to stop".into())).is_ok() {
                break;
            }
            std::thread::sleep(LOOK);
            if n % LOOKS == 1 {
                touch(&files);
            }
            over = stop();
        }
    };
    apart(look).map_err(failed)?;
    let (failed_with, cut) = channel();
    let print = move || {
        let done = out.map_or(Ok(()), |out| copy(out, &mut sink));
        let done = done.and_then(|()| {
            let (said, end) = end.recv().unwrap_or_default();
            sink.last(&said, &end)
        });
        // Nobody reads any more, or there is no room.
        let gone = done.err().map(|e| e.to_string());
        let _ = gone
            .iter()
            .try_for_each(|why| failed_with.send(why.clone()));
        let gone = gone.map(Word::Stop);
        for word in gone.into_iter().chain([Word::Told]) {
            let _ = to.send(word);
        }
    };
    apart(print).map_err(failed)?;

    let (mut group, mut killed, mut end) = (None, false, None);
    let (mut ended, mut hung_up, mut lost) = (false, false, None);
    let (mut all, mut begun) = (false, Value::Null);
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
                if group.is_some() {
                    let _ = (&wire).write_all(b"\n");
                }
            }
            Ok(Word::Begun(line)) => begun = line,
            Ok(Word::Killed) => {
                killed = true;
                turn = None;
            }
            Ok(Word::End(told)) => end = Some(told),
            // Before the end is printed only when nobody reads.
            Ok(Word::Told) => rest = Rest::Done,
            Ok(Word::Whole) => all = true,
            Ok(Word::Cut(why)) => lost = Some(why),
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
    let logged = lost.is_some();
    if end.is_some() && !all && lost.is_none() {
        lost = Some("the guard was killed before it had told all of the output".into());
    }
    let status = child.wait().map_err(failed)?;
    if end.is_none() && (group.is_some() || status.code().is_none()) {
        // The guard is gone, so this process does the last of its work, before anything waits.
        let told = finish(group.filter(|_| !killed));
        let how = Ending::failed("the guard of the program was killed");
        audit.ended(After::Arsenal, caller, &begun, how);
        end = Some(told);
    }
    let line = end.as_ref().map(|end| line(&end.to_string()));
    let said = said.join().unwrap_or_default();
    let _ = last.send((said.clone(), line.unwrap_or_default()));
    drop(turn);
    let whole = settle(&inbox, rest);
    let given_up = (!whole).then_some(String::from("not all of the output was read"));
    let cut = cut.try_recv().ok().or(lost).or(given_up);
    if cut.is_some() && !logged && end.is_some() {
        // The guard logs what it sees itself, and this is what it could not see.
        let how = Ending::failed("not all of the output was passed on").cut(true);
        audit.ended(After::ArsenalCut, caller, &begun, how);
    }
    // A run without an end was refused, and its guard says so with its own code.
    let code = end.as_ref();
    let code = code.map_or(status.code().map(i64::from), |end| end["code"].as_i64());
    let code = code.unwrap_or(1) as i32;
    Ok(Went {
        end,
        said,
        code,
        cut,
    })
}

/// Kill the program of a guard that did not, and say how that went. A program whose group was
/// not told was not allowed to start. `left` is 1 when it may still run: its number may be told nowhere
/// else.
fn finish(program: Option<(Pid, String)>) -> Value {
    ended(program.and_then(|(group, born)| end(group, &born, patiently(|| started(group)))))
}

fn ended(left: Option<String>) -> Value {
    let some = u32::from(left.is_some());
    let program = left.unwrap_or("no program is left".into());
    let why = format!("the guard of the program was killed; {program}");
    json!({ "event": "failed", "why": why, "left": some })
}

/// Ask again for about a second: a busy system may have no room for a moment.
fn patiently<T>(mut ask: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 1..crate::QUESTIONS {
        if let Ok(told) = ask() {
            return Ok(told);
        }
        std::thread::sleep(crate::BETWEEN);
    }
    ask()
}

/// Kill a group whose first process started when the guard says, and tell why it may still run.
/// When this process stood still for long, the number may belong to another program `now`.
fn end(group: Pid, born: &str, now: io::Result<Option<String>>) -> Option<String> {
    match now {
        Err(e) => Some(format!("the process group {group} was left alone: {e}")),
        Ok(Some(now)) if now != born => None,
        // What the first process of a group started can go on without it.
        Ok(_) => {
            let killed = kill_process_group(group, Signal::KILL);
            trouble(killed, group, test_kill_process_group)
        }
    }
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
        Some(("group", told)) => Word::Group(told.split_once(' ').and_then(|(id, born)| {
            let group = id.parse().ok().and_then(Pid::from_raw);
            group.map(|group| (group, born.into()))
        })),
        Some(("cut", why)) => Word::Cut(why.into()),
        Some(("begun", line)) => Word::Begun(serde_json::from_str(line).unwrap_or_default()),
        Some((_, end)) => Word::End(serde_json::from_str(end).unwrap_or(Value::Null)),
        None if line == "whole" => Word::Whole,
        None => Word::Killed,
    }
}

/// Pass the whole lines on. A guard that is killed may leave a part of one.
fn copy(mut from: BufReader<ChildStdout>, sink: &mut impl Sink) -> io::Result<()> {
    let mut line = Vec::new();
    while from.read_until(b'\n', &mut line)? > 0 {
        if line.ends_with(b"\n") {
            sink.event(&line)?;
        }
        line.clear();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Takes so many events and has no room for the next.
    struct Room(usize);

    impl Sink for Room {
        fn event(&mut self, _: &[u8]) -> io::Result<()> {
            self.0 = self.0.checked_sub(1).ok_or(io::Error::other("no room"))?;
            Ok(())
        }

        fn last(&mut self, _: &[u8], _: &str) -> io::Result<()> {
            Ok(())
        }
    }

    /// A shell in the place of the guard. Its input is the wire.
    async fn went(script: &str, room: usize) -> Went {
        let mut guard = Command::new("/bin/sh");
        guard.args(["-c", script]);
        let audit = Audit::new("/nowhere/audit");
        watch(guard, &audit, "test", None, None, Room(room), || false).unwrap()
    }

    #[tokio::test]
    async fn output_that_was_cut_is_told_whatever_the_end_says() {
        let good = r#"echo 1; echo 2; echo 3; echo killed >&0; echo 'end {"event":"exited","code":0}' >&0; echo whole >&0"#;
        let all = went(good, 3).await;
        assert_eq!((all.code, all.cut), (0, None));
        // A part of a line is no event.
        let part = went(&good.replace("echo 3", "echo 3; printf 4"), 3).await;
        assert_eq!(part.cut, None);
        for room in [0, 2] {
            let some = went(good, room).await;
            assert_eq!(some.cut.as_deref(), Some("no room"));
        }
        // The guard gave up what this process never saw.
        let guard = went(&good.replace("whole", "cut it was not read"), 3).await;
        assert_eq!(guard.cut.as_deref(), Some("it was not read"));
        // It told the end and was killed before it had told the rest.
        let killed = went(&good.replace("; echo whole >&0", ""), 3).await;
        let why = killed.cut.unwrap();
        assert!(why.contains("the guard was killed"), "{why}");
    }

    /// Takes no event for as long as the other side is held.
    struct Stuck(std::sync::mpsc::Receiver<()>);

    impl Sink for Stuck {
        fn event(&mut self, _: &[u8]) -> io::Result<()> {
            let _ = self.0.recv();
            Ok(())
        }

        fn last(&mut self, _: &[u8], _: &str) -> io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_reader_that_stands_still_is_left_once_the_end_is_asked_for() {
        let mut guard = Command::new("/bin/sh");
        let told = r#"echo 1; echo 'end {"event":"exited","code":0}' >&0; echo whole >&0"#;
        guard.args(["-c", told]);
        let (held, wait) = channel();
        let audit = Audit::new("/nowhere/audit");
        let went = watch(guard, &audit, "test", None, None, Stuck(wait), || true).unwrap();
        assert_eq!(went.cut.as_deref(), Some("not all of the output was read"));
        assert_eq!(went.code, 0);
        drop(held);
    }

    #[test]
    fn a_cut_is_an_event_of_its_own() {
        tell_cut(&Went {
            end: None,
            said: Vec::new(),
            code: 0,
            cut: Some("it was not read".into()),
        });
    }

    #[tokio::test]
    async fn a_guard_that_does_not_start_is_told() {
        let guard = Command::new("/nowhere/weapon");
        let told = follow(guard, &Audit::new("/nowhere/audit"), "test", None, None);
        assert!(told.unwrap_err().starts_with("the guard: "));
    }

    fn none_is_left(end: Value) {
        assert_eq!(end["left"], 0);
        assert!(end["why"].as_str().unwrap().ends_with("no program is left"));
    }

    #[test]
    fn a_program_that_was_not_allowed_to_start_is_not_left() {
        none_is_left(finish(None));
    }

    #[test]
    fn a_number_that_belongs_to_another_program_is_left_alone() {
        let mut other = Command::new("/bin/sleep");
        let mut other = other.arg("60").process_group(0).spawn().unwrap();
        let group = Pid::from_child(&other);
        let born = started(group).unwrap().unwrap();
        none_is_left(finish(Some((group, "earlier".into()))));
        // Nor is one killed whose start cannot be read, and that is told.
        let told = end(group, &born, Err(io::ErrorKind::NotFound.into())).unwrap();
        assert!(told.contains("was left alone"), "{told}");
        let told = ended(Some(told));
        assert!(told["left"] == 1 && told["why"].as_str().unwrap().contains("left alone"));
        assert!(other.try_wait().unwrap().is_none());
        finish(Some((group, born)));
        assert!(!other.wait().unwrap().success());
    }

    #[test]
    fn a_question_is_asked_again_for_a_while() {
        let mut asked = 0;
        let mut until = |good: u32| {
            asked = 0;
            let told = patiently(|| {
                asked += 1;
                let told = (asked == good).then_some(good);
                told.ok_or_else(|| io::ErrorKind::WouldBlock.into())
            });
            (told.ok(), asked)
        };
        assert_eq!(until(3), (Some(3), 3));
        assert_eq!(until(crate::QUESTIONS + 1), (None, crate::QUESTIONS));
    }

    #[test]
    fn a_group_that_cannot_be_read_is_none() {
        for line in ["group 12", "group x Wed", "group 0 Wed"] {
            assert!(matches!(word(line), Word::Group(None)), "{line}");
        }
        assert!(
            matches!(word("group 12 Wed Dec"), Word::Group(Some((_, born))) if born == "Wed Dec")
        );
    }
}
