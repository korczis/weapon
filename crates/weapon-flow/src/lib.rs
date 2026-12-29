//! Runs one program of the arsenal and tells what it does while it does it.
//!
//! Two processes of weapon take part, so that the end of one does not leave a scanner alone:
//!
//! - [`follow`] is the one a person started. It starts weapon again with the same arguments as
//!   the guard, passes the guard's output on, and tells it to stop when a signal comes.
//! - [`guard`] judged the run itself, so starting it by hand opens no other way in. It owns the
//!   process group of the program, and kills it when the program ends, when its time is over and
//!   when the pipe from the first process closes, whatever closed it.
//!
//! In both, reading and writing have threads of their own. A full pipe or a slow parser holds up
//! the output and never the end.

mod front;
mod guard;
mod pipe;

use std::io::{self, Write};
use std::process::Child;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use rustix::process::{waitid, Pid, WaitId, WaitIdOptions};
use serde::Serialize;
use tokio::signal::unix::{signal, SignalKind};
use weapon_arsenal::{Finding, Plan};

pub use front::follow;
pub use guard::guard;

/// How long a run that was told to stop still passes on what is left.
const LAST_WORDS: Duration = Duration::from_secs(1);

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
    /// The command line that was started, and the number of its process and group.
    Started { plan: Plan, pid: u32 },
    /// Something the output says, told before the line that says it.
    Finding { finding: Finding },
    /// One line as the program wrote it. It is untrusted text.
    Line { channel: Channel, text: String },
    /// The program ended. A signal leaves no code.
    Exited { code: Option<i32> },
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
    /// The process group of the program.
    Group(Pid),
}

/// Print one event. JSON escapes the control characters up to U+001F only, and a terminal
/// obeys some of the others too.
fn tell(event: &BoxEvent) -> io::Result<()> {
    let mut line = String::new();
    for c in serde_json::to_string(event)?.chars() {
        match c {
            '\u{7f}'..='\u{9f}' => line.push_str(&format!("\\u{:04x}", c as u32)),
            _ => line.push(c),
        }
    }
    line.push('\n');
    pass_on(line.as_bytes())
}

fn pass_on(line: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(line)?;
    out.flush()
}

/// Do something in a thread. Unlike `std::thread::spawn` it is no panic when there is none.
fn apart(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    std::thread::Builder::new().spawn(work).map(drop)
}

/// Every signal that asks a process to end, and that it can hear, becomes a word. They are
/// registered once and before anything is started, so none is lost in between.
fn hear_signals(to: &Sender<Word>) -> io::Result<()> {
    for (kind, name) in [
        (SignalKind::hangup(), "HUP"),
        (SignalKind::interrupt(), "INT"),
        (SignalKind::quit(), "QUIT"),
        (SignalKind::user_defined1(), "USR1"),
        (SignalKind::user_defined2(), "USR2"),
        (SignalKind::pipe(), "PIPE"),
        (SignalKind::terminate(), "TERM"),
    ] {
        let (mut heard, to) = (signal(kind)?, to.clone());
        tokio::spawn(async move {
            loop {
                heard.recv().await;
                let _ = to.send(Word::Stop(format!("stopped by the signal {name}")));
            }
        });
    }
    Ok(())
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

/// Wait until all output is passed on. A reader may take its time, but not once the run was
/// told to stop.
fn settle(inbox: &Receiver<Word>, mut stopped: bool) {
    loop {
        let word = match stopped {
            true => inbox.recv_timeout(LAST_WORDS).ok(),
            false => inbox.recv().ok(),
        };
        match word {
            Some(Word::Stop(_)) if !stopped => stopped = true,
            Some(Word::Ended | Word::Group(_)) => {}
            _ => return,
        }
    }
}
