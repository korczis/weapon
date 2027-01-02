//! A local program of the arsenal, run for a caller over MCP who sends the input itself (ADR 0030).
//!
//! weapon is started again as `weapon arsenal local`, as [`crate::lookup`] does it, so the run has the same
//! gate and guard. Three things differ. The input is text and crosses by a pipe, whose reading end is
//! handed over the socket that is the child's stdin; what follows on that socket is only its being open,
//! which says that somebody waits. The answer is small. And nothing that the caller wrote or that the
//! program said reaches the log or the error output of the server.

use std::fs::File;
use std::io::{PipeReader, PipeWriter, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde_json::{json, Value};
use weapon_arsenal::gate::MCP_LONGEST;
use weapon_arsenal::{Asked, Door};
use weapon_core::audit::{Audit, Own};
use weapon_core::Config;

use crate::apart;
use crate::input::{hand, Input};
use crate::lookup::{doubted, end, listen, Listener, TO_STOP};
use crate::server::{fingerprint, Again, Keeping};
use crate::turn::Turn;

/// The most bytes of an input.
pub const MOST_INPUT: usize = 256 << 10;
/// The most bytes of an answer, as the client gets it.
pub const MOST_ANSWER: usize = 256 << 10;
/// What of that is kept for everything but the lines of the program.
const AROUND: usize = 2 << 10;
/// The most bytes of the events of a run. An empty line takes about fifty, and the answer is cut long before.
const EVENTS: u64 = 64 << 20;
/// How long the run may take with the start of the two processes before it, which a busy machine delays. The
/// guard stops the program itself after [`MCP_LONGEST`].
const LONGEST: Duration = Duration::from_secs(MCP_LONGEST + 5);
/// When such a run ends by itself, should the server neither wait nor go.
pub const AT_LAST: Duration = Duration::from_secs(LONGEST.as_secs() + TO_STOP.as_secs());

/// One run that was judged, and who waits for it.
pub struct Work<'a> {
    pub cfg: &'a Config,
    pub audit: &'a Audit,
    pub caller: &'a str,
    pub asked: &'a Asked,
    pub input: String,
    /// Set when nobody waits for the answer any more.
    pub gone: &'a AtomicBool,
    /// Held until the run is over, whoever still waits for it.
    pub place: Turn,
}

/// Run it and give what the program wrote, all of it untrusted text. An answer that is not whole says why in
/// `cut`.
pub fn work(again: &Again, work: Work) -> Result<Value, String> {
    let tool = &work.asked.tool;
    let mut run = again.command(&Keeping {
        caller: work.caller.to_string(),
        label: None,
        config: fingerprint(work.cfg),
        waits: true,
        door: Door::Mcp,
    });
    let seconds = MCP_LONGEST.to_string();
    run.args(["arsenal", "local", "--seconds", &seconds, "--", tool]);
    let given = work.asked.given.iter().flat_map(|given| &given.values);
    run.args(given.map(|(name, value)| format!("{name}={value}")));
    let listener = Listener {
        tool,
        detail: work.asked.logged(),
        audit: work.audit,
        caller: work.caller,
        gone: work.gone,
        longest: LONGEST,
        room: MOST_ANSWER - AROUND,
        loud: false,
    };
    let failed = |e: std::io::Error| format!("`{tool}` was not started: {e}");
    // The socket is held until the run is over: by its end the child hears that nobody waits.
    let (mut child, own, _wire) = start(run, work.input, work.audit).map_err(failed)?;
    let heard = listen(&mut child, EVENTS).map_err(failed);
    let told = heard.and_then(|heard| listener.gather(&heard));
    let whole = matches!(&told, Ok(told) if told.cut.is_none());
    let ended = end(&mut child, &own, whole);
    drop(work.place);
    let told = told?;
    let of = |channel: &str| -> Vec<Value> {
        let lines = told.lines.iter().filter(|line| line["channel"] == channel);
        lines.map(|line| line["text"].clone()).collect()
    };
    let mut answer = json!({
        "stdout": of("stdout"), "stderr": of("stderr"),
        "code": told.code, "means": told.means, "cut": told.cut,
    });
    doubted(&mut answer, ended);
    killed(&mut answer);
    Ok(answer)
}

/// A program without a code was ended by a signal, and what it wrote is not all that it would have written.
fn killed(answer: &mut Value) {
    if answer["code"].is_null() && answer["cut"].is_null() {
        let why = "a signal ended the program, as the system does when its processor time or its memory is used up";
        answer["cut"] = json!(why);
    }
}

/// Start weapon with its end of a socket as stdin, and the reading end of a pipe in it.
fn start(
    mut run: Command,
    input: String,
    audit: &Audit,
) -> std::io::Result<(Child, Own, UnixStream)> {
    let bytes = Some(input.len() as u64);
    let pipe = |wires| std::io::pipe().map(|pipe| (wires, pipe));
    let sent =
        |((ours, theirs), (from, to)): ((UnixStream, UnixStream), (PipeReader, PipeWriter))| {
            let file = File::from(OwnedFd::from(from));
            hand(&ours, &Input { file, bytes }).map(|()| (ours, theirs, to))
        };
    let sent = UnixStream::pair().and_then(pipe).and_then(sent);
    sent.and_then(|(ours, theirs, mut to)| {
        run.stdin(OwnedFd::from(theirs)).stdout(Stdio::piped());
        let (child, own) = audit.own(run.stderr(Stdio::piped()))?;
        // More than a pipe holds, so this waits for the program. It ends when nobody has the other end.
        let writes = apart(move || drop(to.write_all(input.as_bytes())));
        writes.map(|()| (child, own, ours))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_a_signal_ended_did_not_say_all() {
        let cut = |code: Value, cut: Value| {
            let mut answer = json!({ "code": code, "cut": cut });
            killed(&mut answer);
            answer["cut"].take()
        };
        assert_eq!(cut(json!(0), Value::Null), Value::Null);
        assert_eq!(cut(Value::Null, json!("no room")), "no room");
        let why = cut(Value::Null, Value::Null);
        assert!(why.as_str().unwrap().starts_with("a signal ended"));
    }

    #[test]
    fn a_weapon_that_is_gone_is_an_error() {
        let run = Command::new("/nowhere/weapon");
        let audit = Audit::new("/nowhere/audit");
        assert!(start(run, "{}".into(), &audit).is_err());
    }
}
