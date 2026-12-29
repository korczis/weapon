//! The process a person started.

use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::process::{ChildStdout, Command, Stdio};
use std::sync::mpsc::{channel, Sender};

use rustix::process::{kill_process_group, Pid, Signal};
use serde_json::{json, Value};
use weapon_core::audit::Audit;

use crate::{apart, hear_end, hear_signals, pass_on, settle, Word};

/// Run the guard and pass on what it tells, until it ends. Its exit code is given back. Must be
/// called inside a tokio runtime with threads.
pub fn follow(mut guard: Command, audit: &Audit, caller: &str) -> Result<i32, String> {
    let (to, inbox) = channel();
    let failed = |e| format!("the guard: {e}");
    hear_signals(&to).map_err(failed)?;
    guard.stdin(Stdio::piped()).stdout(Stdio::piped());
    // A group of its own: what a terminal sends, Ctrl-Z among it, reaches this process only.
    let mut guard = guard.process_group(0).spawn().map_err(failed)?;
    let mut pipe = guard.stdin.take();
    let out = guard.stdout.take().map(BufReader::new);
    hear_end(&guard, to.clone()).map_err(failed)?;
    apart(move || {
        if let Err(e) = out.map_or(Ok(()), |out| copy(out, &to)) {
            let _ = to.send(Word::Stop(e.to_string()));
        }
        let _ = to.send(Word::Told);
    })
    .map_err(failed)?;
    let (mut group, mut told) = (None, false);
    while let Ok(word) = inbox.recv() {
        match word {
            // Closing the pipe is what tells the guard.
            Word::Stop(_) => pipe = None,
            Word::Group(program) => group = Some(program),
            Word::Told => told = true,
            Word::Ended => break,
        }
    }
    let status = guard.wait().map_err(failed)?;
    if !told {
        settle(&inbox, pipe.is_none());
    }
    if let Some(code) = status.code() {
        return Ok(code);
    }
    // The guard was killed, so this process does the last of its work.
    let killed = group.map(|group| kill_process_group(group, Signal::KILL).is_ok());
    let why = "the guard of the program was killed, and the program after it";
    audit.record(
        "arsenal.end",
        caller,
        json!({ "end": { "event": "failed", "why": why, "killed": killed } }),
    );
    Err(why.into())
}

/// Pass the lines on. The first one names the process group of the program.
fn copy(mut from: BufReader<ChildStdout>, to: &Sender<Word>) -> std::io::Result<()> {
    let mut line = Vec::new();
    while from.read_until(b'\n', &mut line)? > 0 {
        if line.starts_with(b"{\"event\":\"started\"") {
            let told: Value = serde_json::from_slice(&line)?;
            let pid = told["pid"].as_i64().and_then(|p| Pid::from_raw(p as i32));
            let _ = pid.map(|pid| to.send(Word::Group(pid)));
        }
        pass_on(&line)?;
        line.clear();
    }
    Ok(())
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
}
