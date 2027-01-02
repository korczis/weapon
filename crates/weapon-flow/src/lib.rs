//! Runs one program of the arsenal and tells what it does while it does it.
//!
//! Two processes of weapon take part, so that the end of one does not leave a scanner alone:
//!
//! - [`follow`] is the one a person started. It starts weapon again with the same arguments as
//!   the guard, passes the guard's output on, and tells it to stop when a signal comes. When the
//!   guard is killed or does not answer, it kills the program.
//! - [`guard`] judges the run itself, so starting it by hand opens no other way in. It owns the
//!   process group of the program, and kills it when the program ends, when its time is over and
//!   when the wire from the first process closes, whatever closed it.
//!
//! The wire is a socket of its own between the two. The program waits until the first process has
//! confirmed on it that it knows the group, so there is no moment with nobody to kill it.
//!
//! In both, reading and writing have threads of their own. A full pipe or a slow parser holds up
//! the output and never the end.

pub mod document;
pub mod flow;
mod front;
mod guard;
mod input;
mod keep;
pub mod local;
pub mod lookup;
mod memory;
mod pipe;
pub mod server;
pub mod steps;
pub mod store;
pub mod turn;

use std::io::{self, Write};
use std::process::Child;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use rustix::io::Errno;
use rustix::process::{waitid, Pid, WaitId, WaitIdOptions};
use serde::Serialize;
use tokio::signal::unix::{signal, SignalKind};
use weapon_arsenal::{Finding, Plan};

pub use front::{follow, follow_while_asked};
pub use guard::guard;
pub use input::{hand, handed, input, Input};
pub use keep::{ask, keep, leave_session, Go};

/// How long a run that was told to stop still passes on what is left.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// How often, and how far apart, a group is asked whether it is left. Together a second.
const QUESTIONS: u32 = 20;
const BETWEEN: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Stdout,
    Stderr,
}

/// What happens in a run, in order. The last one is [`BoxEvent::Exited`] or
/// [`BoxEvent::Failed`].
///
/// ```
/// use weapon_flow::{BoxEvent, Channel};
/// let line = BoxEvent::Line { channel: Channel::Stdout, text: "hello".into() };
/// let told = serde_json::to_value(&line).unwrap();
/// assert_eq!(told, serde_json::json!({ "event": "line", "channel": "stdout", "text": "hello" }));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum BoxEvent {
    /// The command line that was started, the number of its process and group, and that of its line
    /// in the audit log.
    Started {
        plan: Plan,
        pid: u32,
        log: serde_json::Value,
    },
    /// Something the output says, told before the line that says it.
    Finding { finding: Finding },
    /// One line as the program wrote it. It is untrusted text.
    Line { channel: Channel, text: String },
    /// How many ports gave no answer, so that nobody knows whether they are open. Told once, after
    /// all lines, when there are any.
    Unanswered { ports: u64 },
    /// The program ended. A signal leaves no code. Of a local program it is told what the code means.
    Exited {
        code: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        means: Option<&'static str>,
    },
    /// The program was not started, or was stopped.
    Failed { why: String },
}

/// What the threads of a process tell the one that decides.
enum Word {
    /// Stop, for this reason.
    Stop(String),
    /// The process that was started has ended. It is not reaped yet.
    Ended,
    /// All output is passed on.
    Told,
    /// Not all of it is, for this reason, and no more will be.
    Cut(String),
    /// From the first process: it knows the group, so the program may start.
    Go,
    /// From the guard: the line of the audit log that says that the run starts.
    Begun(serde_json::Value),
    /// From the guard: the process group of the program.
    Group(Option<(Pid, String)>),
    /// From the guard: the group is killed. Its number may soon belong to somebody else.
    Killed,
    /// From the guard: all output is passed on, or none was to come.
    Whole,
    /// From the guard: the end of the run, which is in the log.
    End(serde_json::Value),
    /// The guard says no more.
    HungUp,
}

pub use weapon_core::audit::line;

/// Print one event.
fn tell(event: &BoxEvent) -> io::Result<()> {
    pass_on(line(&serde_json::to_string(event)?).as_bytes())
}

fn pass_on(line: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(line)?;
    out.flush()
}

/// Why a program may still run after its group was killed. A group that had nobody left to kill is
/// no trouble: macOS says "not permitted" for it as long as its first process is not reaped, so it
/// is asked `again`. A busy system knows the group for a moment longer than its processes, so one
/// question is not enough.
fn trouble(killed: Result<(), Errno>, group: Pid, again: Asked) -> Option<String> {
    let why = killed.err()?;
    for _ in 0..QUESTIONS {
        if again(group) == Err(Errno::SRCH) {
            return None;
        }
        std::thread::sleep(BETWEEN);
    }
    Some(format!("it may still run, killing it failed: {why}"))
}

type Asked = fn(Pid) -> Result<(), Errno>;

/// Do something in a thread. Unlike `std::thread::spawn` it is no panic when there is none.
fn apart(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    std::thread::Builder::new().spawn(work).map(drop)
}

/// Every signal that asks a process to end, and that it can hear, becomes a word. They are
/// registered once and before anything is started, so none is lost in between.
///
/// That of a broken pipe is not among them: the guard gets it from its own writing when a program closes its
/// stdin early, which is no end. Whoever writes to nobody but a reader adds it with [`hear_one`].
fn hear_signals(to: &Sender<Word>) -> io::Result<()> {
    let mut all = [
        (SignalKind::hangup(), "HUP"),
        (SignalKind::interrupt(), "INT"),
        (SignalKind::quit(), "QUIT"),
        (SignalKind::user_defined1(), "USR1"),
        (SignalKind::user_defined2(), "USR2"),
        (SignalKind::terminate(), "TERM"),
    ]
    .into_iter();
    all.try_for_each(|(kind, name)| hear_one(kind, name, to))
}

fn hear_one(kind: SignalKind, name: &'static str, to: &Sender<Word>) -> io::Result<()> {
    let to = to.clone();
    signal(kind).map(|mut heard| {
        tokio::spawn(async move {
            loop {
                heard.recv().await;
                let _ = to.send(Word::Stop(format!("stopped by the signal {name}")));
            }
        });
    })
}

/// Tell when a child ends, and leave it unreaped: until then nobody else gets its number.
fn hear_end(child: &Child, to: Sender<Word>) -> io::Result<()> {
    let pid = Pid::from_child(child);
    let ended = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
    apart(move || {
        let _ = rustix::io::retry_on_intr(|| waitid(WaitId::Pid(pid), ended));
        let _ = to.send(Word::Ended);
    })
}

/// What is left of the output once a run is over.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rest {
    /// Nothing.
    Done,
    /// Something, and somebody asked for the end.
    Hurry,
    /// Something, and the reader may take its time.
    Slow,
}

/// Wait until all output is passed on. False when it was given up before.
fn settle(inbox: &Receiver<Word>, mut rest: Rest) -> bool {
    while rest != Rest::Done {
        let word = match rest {
            Rest::Hurry => inbox.recv_timeout(LAST_WORDS).ok(),
            _ => inbox.recv().ok(),
        };
        rest = match word {
            Some(Word::Told) => Rest::Done,
            Some(Word::Cut(_)) => return false,
            Some(Word::Stop(_)) => Rest::Hurry,
            Some(_) => rest,
            None => return false,
        };
    }
    true
}
