//! A run that outlives whoever asked for it.
//!
//! [`ask`] starts weapon again as the keeper and gets the id of the job from it. [`keep`] is that
//! process: it leaves the session of the one that asked, makes the job, tells its id and is then the
//! first process of the run, as [`crate::follow`] is, with the job as the place of the output.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use rustix::process::setsid;
use serde_json::{json, Value};
use weapon_core::audit::{Audit, GO};

use crate::front::{watch, Sink, Went};
use crate::store::{Job, Kept, Request, Store};
use crate::turn::Turn;
use crate::{apart, line};

/// The most bytes the events of one job may take. The run is stopped at that.
const LARGEST: u64 = 64 << 20;

/// How the line of a finding begins.
const FINDING: &[u8] = b"{\"event\":\"finding\"";
/// How the line of the ports without an answer begins. Their number follows.
const UNANSWERED: &[u8] = b"{\"event\":\"unanswered\",\"ports\":";

/// The events of a job, up to a size. Nothing is written after the first failure, so that no event
/// follows a part of another on the same line.
pub(crate) struct Events {
    to: Box<dyn Write + Send>,
    left: u64,
    found: Arc<AtomicU64>,
    unanswered: Arc<AtomicU64>,
}

impl Sink for Events {
    fn event(&mut self, line: &[u8]) -> io::Result<()> {
        let left = self.left.checked_sub(line.len() as u64);
        self.left = left.ok_or_else(|| io::Error::other("the job has too many events"))?;
        self.to.write_all(line).inspect_err(|_| self.left = 0)?;
        if line.starts_with(FINDING) {
            self.found.fetch_add(1, Ordering::SeqCst);
        }
        if let Some(rest) = line.strip_prefix(UNANSWERED) {
            let digits = rest.iter().take_while(|b| b.is_ascii_digit());
            let ports = digits.fold(0, |n: u64, b| {
                n.saturating_mul(10).saturating_add(u64::from(b - b'0'))
            });
            self.unanswered.store(ports, Ordering::SeqCst);
        }
        Ok(())
    }

    /// The end has a place of its own, see [`crate::store::Job::finish`].
    fn last(&mut self, _: &[u8], _: &str) -> io::Result<()> {
        Ok(())
    }
}

/// Why a keeper ends that did not get its word.
const LEFT: &str = "not started: weapon was told to stop, or the one that asked is gone";

/// The word of the one that asked, which a keeper waits for before it begins.
pub struct Go(Receiver<()>);

impl Go {
    /// Leave the session of the one that asked and listen for the word. When that one is told to stop, or
    /// ends, before the word is given, this process ends too, with a line for everything it had begun.
    pub fn awaited(audit: &Audit) -> Result<Self, String> {
        // A signal of the terminal, or the end of the server, is not meant for the job.
        or_say("no session for the job", setsid())?;
        let (say, heard) = channel();
        let audit = audit.clone();
        let listen = move || {
            let mut word = String::new();
            let _ = io::stdin().lock().read_line(&mut word);
            if word.trim_end() == GO {
                let _ = say.send(());
                return;
            }
            audit.leave();
            let _ = writeln!(io::stderr(), "Error: {LEFT}");
            std::process::exit(1);
        };
        or_say("nobody would hear the word", apart(listen))?;
        Ok(Self(heard))
    }

    /// Say that all is judged, and wait for the word.
    pub fn given(self) -> Result<(), String> {
        let mut out = io::stdout().lock();
        let said = out
            .write_all(b"{\"ready\":true}\n")
            .and_then(|()| out.flush());
        or_say("nobody waits for the job", said)?;
        self.0.recv().or(Err(LEFT.into()))
    }
}

/// The result, or what could not be done and why.
fn or_say<T, E: std::fmt::Display>(what: &str, done: Result<T, E>) -> Result<T, String> {
    done.map_err(|e| format!("{what}: {e}"))
}

/// Make a job of a run that was asked for and keep it to its end. `guard` is the command that starts
/// the guard. The one that asked reads the id, or why there is none, as one line of the output;
/// after that this process has no output any more.
pub fn keep(
    guard: Command,
    audit: &Audit,
    store: &Store,
    request: &Request,
    turn: Option<Turn>,
) -> Result<(), String> {
    hold(store, request, |sink, job| {
        let stop = move || job.asked_to_stop();
        // The end of the program is in the log already. Without room for it here the job counts as lost.
        end(watch(guard, audit, &request.caller, turn, &[], sink, stop))
    })
}

/// Make a job, tell its id, and keep it while something runs. What runs gives the last event.
pub(crate) fn hold(
    store: &Store,
    request: &Request,
    run: impl FnOnce(Events, Job) -> Value,
) -> Result<(), String> {
    let Kept { job, events, _lock } = store.create(request)?;
    let answered = answer(&json!({ "job": job.id }));
    let asked = job.clone();
    let (found, unanswered) = (Arc::default(), Arc::default());
    let sink = Events {
        to: Box::new(events),
        left: LARGEST,
        found: Arc::clone(&found),
        unanswered: Arc::clone(&unanswered),
    };
    let mut end = match answered {
        Ok(()) => run(sink, asked),
        Err(e) => failed(&format!("nobody waits for the job: {e}")),
    };
    // So that nobody has to read all events to count them.
    end["found"] = found.load(Ordering::SeqCst).into();
    // A flow says it itself, since only some scanners can tell.
    if end.get("unanswered").is_none() {
        end["unanswered"] = unanswered.load(Ordering::SeqCst).into();
    }
    job.finish(&end)
}

fn failed(why: &str) -> Value {
    json!({ "event": "failed", "why": why })
}

/// The end of a job. One whose events are not all there has failed, whatever the program said:
/// for a scan, what is missing would read as nothing found. The number of its program can be among
/// them, so `left` is null when nobody told whether that one may still run.
fn end(went: Result<Went, String>) -> Value {
    match went {
        Err(why) => failed(&why),
        Ok(Went {
            cut: Some(why),
            end,
            ..
        }) => {
            let mut told = failed(&format!("events are missing: {why}"));
            told["left"] = end.map_or(Value::Null, |end| end["left"].clone());
            told
        }
        Ok(Went { end: Some(end), .. }) => end,
        Ok(Went { said, .. }) => failed(String::from_utf8_lossy(&said).trim()),
    }
}

/// Say one line and close the output.
fn answer(told: &Value) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let said = out.write_all(line(&told.to_string()).as_bytes());
    let said = said.and_then(|()| out.flush());
    let nowhere = File::options().read(true).write(true).open("/dev/null")?;
    rustix::stdio::dup2_stdin(&nowhere)?;
    rustix::stdio::dup2_stdout(&nowhere)?;
    rustix::stdio::dup2_stderr(&nowhere)?;
    said
}

/// Start the keeper of a job and wait until the job is made. The answer is its id, or why it was
/// refused. Blocks until the run is judged. The keeper gets its word once it has judged the run. When weapon is
/// told to stop before that, nothing begins; from then on the job goes on without weapon.
pub fn ask(mut keeper: Command, audit: &Audit) -> Result<String, String> {
    let failed = |e: io::Error| format!("the keeper of the job: {e}");
    keeper.stdout(Stdio::piped()).stderr(Stdio::piped());
    let (mut child, waiting) = audit.start(&mut keeper).map_err(failed)?;
    let out = child.stdout.take().map(BufReader::new);
    let mut said = out.into_iter().flat_map(BufRead::lines);
    let mut hear = || {
        let line = said.next().and_then(Result::ok).unwrap_or_default();
        serde_json::from_str::<Value>(&line).unwrap_or_default()
    };
    let mut told = hear();
    if told["ready"] == true {
        waiting.go();
        told = hear();
    }
    if let Some(id) = told["job"].as_str() {
        // Somebody has to notice its end, or it stays as a zombie of a server that lives on. The job
        // runs either way, so the answer is its id.
        let _ = apart(move || drop(child.wait()));
        return Ok(id.into());
    }
    let out = child.wait_with_output().map_err(failed)?;
    let why = String::from_utf8_lossy(&out.stderr);
    let why = why.trim();
    Err(match why.strip_prefix("Error: ").unwrap_or(why) {
        "" => format!(
            "the keeper of the job ended before it answered: {}",
            out.status
        ),
        why => why.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn what_could_not_be_done_is_said_with_its_reason() {
        assert_eq!(or_say("no session", Ok::<_, String>(1)), Ok(1));
        let why = or_say::<(), _>("no session", Err("not now"));
        assert_eq!(why.unwrap_err(), "no session: not now");
    }

    /// Takes some bytes and is then full, in the middle of a line.
    #[derive(Clone)]
    struct Disk(Arc<Mutex<Vec<u8>>>, usize);

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut held = self.0.lock().unwrap();
            let room = self.1 - held.len();
            if room == 0 {
                return Err(io::Error::other("full"));
            }
            let some = &bytes[..room.min(bytes.len())];
            held.extend_from_slice(some);
            Ok(some.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn events(room: usize, left: u64) -> (Events, Disk) {
        let disk = Disk(Arc::default(), room);
        let (to, found) = (Box::new(disk.clone()), Arc::default());
        let unanswered = Arc::default();
        (
            Events {
                to,
                left,
                found,
                unanswered,
            },
            disk,
        )
    }

    #[test]
    fn nothing_follows_a_part_of_an_event() {
        let (mut events, disk) = events(6, 100);
        events.event(b"one\n").unwrap();
        assert!(events.event(b"two\n").is_err());
        events.to.flush().unwrap();
        disk.0.lock().unwrap().clear();
        assert!(events.event(b"three\n").is_err());
        assert!(disk.0.lock().unwrap().is_empty());
    }

    #[test]
    fn a_job_has_a_largest_size() {
        let (mut events, disk) = events(100, 5);
        events.event(b"one\n").unwrap();
        let why = events.event(b"two\n").unwrap_err();
        assert!(why.to_string().contains("too many events"));
        // The end is not one of them, so it needs no room here.
        events.last(b"said", "end").unwrap();
        assert_eq!(*disk.0.lock().unwrap(), b"one\n");
    }

    #[test]
    fn a_keeper_that_does_not_answer_is_told() {
        let audit = Audit::new("/nowhere/audit");
        let why = ask(Command::new("/nowhere/weapon"), &audit).unwrap_err();
        assert!(why.starts_with("the keeper of the job: "), "{why}");
        let mut keeper = Command::new("/bin/sh");
        keeper.args(["-c", "echo 'Error: not today' >&2; exit 1"]);
        assert_eq!(ask(keeper, &audit).unwrap_err(), "not today");
        let mut keeper = Command::new("/bin/sh");
        keeper.args(["-c", "echo '{\"job\":\"n-1-1\"}'"]);
        assert_eq!(ask(keeper, &audit).unwrap(), "n-1-1");
        let mut keeper = Command::new("/bin/sh");
        keeper.args(["-c", "exit 7"]);
        let why = ask(keeper, &audit).unwrap_err();
        let told = why.contains("before it answered") && why.contains('7');
        assert!(told, "{why}");
    }

    fn shell(line: &str) -> Command {
        let mut keeper = Command::new("/bin/sh");
        keeper.args(["-c", line]);
        keeper
    }

    #[test]
    fn a_keeper_gets_its_word_once_it_is_ready_and_none_when_weapon_stops() {
        let audit = Audit::new("/nowhere/audit");
        let ready =
            shell("echo '{\"ready\":true}'; read word; echo \"{\\\"job\\\":\\\"$word\\\"}\"");
        assert_eq!(ask(ready, &audit).unwrap(), GO);
        let on = std::env::temp_dir().join(format!("weapon-word-{}", std::process::id()));
        let judges = shell(&format!(
            "touch {on:?}; read word; echo \"$word\" >&2; exit 1"
        ));
        let asking = audit.clone();
        let asked = std::thread::spawn(move || ask(judges, &asking));
        // It gives way before it looks, so this line runs whichever is the first.
        let is_on = || {
            std::thread::yield_now();
            on.exists()
        };
        while !is_on() {}
        audit.leave();
        assert_eq!(asked.join().unwrap().unwrap_err(), "stop");
        std::fs::remove_file(&on).unwrap();
        let late = shell(&format!("touch {on:?}"));
        let why = ask(late, &audit).unwrap_err();
        assert!(why.contains("weapon is stopping") && !on.exists(), "{why}");
    }

    #[test]
    fn a_job_with_missing_events_has_failed() {
        let good = json!({ "event": "exited", "code": 0 });
        let went = |end: Option<&Value>, cut: Option<&str>| {
            Ok(Went {
                end: end.cloned(),
                said: b" Error: no\n".into(),
                code: 0,
                cut: cut.map(String::from),
            })
        };
        assert_eq!(end(went(Some(&good), None)), good);
        let mut cut = failed("events are missing: full");
        cut["left"] = Value::Null;
        assert_eq!(end(went(Some(&good), Some("full"))), cut);
        cut["left"] = 1.into();
        let left = json!({ "event": "failed", "why": "x", "left": 1 });
        assert_eq!(end(went(Some(&left), Some("full"))), cut);
        assert_eq!(end(went(None, None)), failed("Error: no"));
        assert_eq!(end(Err("x".into())), failed("x"));
    }
}
