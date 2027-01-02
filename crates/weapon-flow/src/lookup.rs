//! A passive program of the arsenal, asked by a caller who waits for its answer.
//!
//! Nothing here starts the program. weapon is started again as `weapon arsenal run`, so the run has
//! the same gate, guard, environment and lines in the log as one that a person starts.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use chrono::Utc;
use rustix::process::{kill_process, Pid, Signal};
use serde_json::{json, Value};
use weapon_arsenal::{catalog, clear, Asked, Mode};
use weapon_core::audit::Own;
use weapon_core::lookup::Question;

use crate::apart;
use crate::server::{fingerprint, Again, Keeping};

/// The longest a caller waits for a program.
pub const LONGEST: Duration = Duration::from_secs(60);
/// The most bytes of its events that are read. An answer is held in memory, and an archive can know very many pages.
const LARGEST: u64 = 1 << 20;
/// The most bytes of stderr that are passed on when a run ends without its last event.
const REASON: u64 = 2048;
/// How often it is asked whether somebody still waits.
const LOOK: Duration = Duration::from_millis(100);
/// How long a run has to end, by itself after its last event or when it was told to stop.
const TO_STOP: Duration = Duration::from_secs(5);
/// When a run ends by itself, should the one that asked neither wait nor go.
pub const AT_LAST: Duration = Duration::from_secs(LONGEST.as_secs() + TO_STOP.as_secs());

/// Run it and give what it says. All of `findings` and `lines` is untrusted text. An answer that is
/// not whole says why in `cut`.
pub fn look_up(again: &Again, question: &Question, longest: Duration) -> Result<Value, String> {
    let Question {
        cfg, audit, caller, ..
    } = question;
    let asked = Asked {
        tool: question.asked.tool.clone(),
        target: question.asked.target.clone(),
        limits: None,
        given: None,
    };
    let tool = catalog::get(&asked.tool)?;
    let waits = || match question.gone.load(Ordering::SeqCst) {
        true => Err(String::from("nobody waits for the answer any more")),
        false => Ok(()),
    };
    waits()?;
    // Only a mode that is named as open is asked, so a new one is refused here.
    if !tool.mode.answers_callers() {
        let why = match tool.mode {
            Mode::Active => "sends packets to its target; a scan runs it, inside the engagement",
            _ => "runs only from the command line of this machine",
        };
        let why = format!("`{}` {why}", tool.id);
        return Err(audit.refuse("lookup", caller, json!(asked), why));
    }
    // Judged here too, so that a refusal is told and names its caller. The guard judges it itself.
    let cleared = clear(
        cfg,
        (*audit).clone(),
        caller,
        &asked,
        Utc::now(),
        again.vars.clone(),
    )?;
    let mut run = again.command(&Keeping {
        caller: caller.to_string(),
        label: None,
        config: fingerprint(cfg),
        waits: true,
    });
    // As it was judged, and not as it was written.
    let target = cleared.plan().target.iter().map(ToString::to_string);
    let target: String = target.collect();
    run.args(["arsenal", "run", "--", &asked.tool, &target]);
    // The child holds its end of stdin, and hears by it when this process is gone.
    run.stdin(Stdio::piped()).stdout(Stdio::piped());
    waits()?;
    let failed = |e: std::io::Error| format!("`{}` was not started: {e}", tool.id);
    let (mut child, own) = audit.own(run.stderr(Stdio::piped())).map_err(failed)?;
    let answer = listen(&mut child)
        .map_err(failed)
        .and_then(|heard| gather(&heard, question, longest));
    let whole = matches!(&answer, Ok(answer) if answer["cut"].is_null());
    let ended = end(&mut child, &own, whole);
    let mut answer = answer?;
    doubted(&mut answer, ended);
    answer["target"] = json!(target);
    Ok(answer)
}

/// Killed after the last event of the program, the run had no time to say whether that was all.
fn doubted(answer: &mut Value, ended: bool) {
    if !ended && answer["cut"].is_null() {
        answer["cut"] = json!("not all of the output was read");
    }
}

/// What the run says.
enum Heard {
    Event(String),
    /// There was no room for more.
    Full,
    /// It ended, and this is what it said on stderr.
    Over(String),
}

/// Read its output in threads, so that a pipe nobody reads never holds it up.
fn listen(child: &mut Child) -> std::io::Result<Receiver<Heard>> {
    let out = child.stdout.take().expect("it is piped");
    let err = child.stderr.take().expect("it is piped");
    let (to, heard) = channel();
    let (say, said) = channel();
    let first = apart(move || {
        let (mut err, mut why) = (err, Vec::new());
        let _ = err.by_ref().take(REASON).read_to_end(&mut why);
        let _ = say.send(String::from_utf8_lossy(&why).trim().to_string());
        let _ = std::io::copy(&mut err, &mut std::io::sink());
    });
    let second = apart(move || {
        let mut out = BufReader::new(out.take(LARGEST));
        let whole = out.by_ref().lines().map_while(Result::ok);
        for line in whole {
            if to.send(Heard::Event(line)).is_err() {
                return;
            }
        }
        let last = match out.get_ref().limit() {
            0 => Heard::Full,
            _ => Heard::Over(said.recv().unwrap_or_default()),
        };
        let _ = to.send(last);
    });
    first.and(second).map(|_| heard)
}

/// Read events until the last one, the end of the time or of the room.
fn gather(
    heard: &Receiver<Heard>,
    question: &Question,
    longest: Duration,
) -> Result<Value, String> {
    let until = Instant::now() + longest;
    let (mut findings, mut lines) = (Vec::new(), Vec::new());
    let (asked, mut code) = (question.asked, None);
    // The log would only say that the run was told to stop.
    let stopped = |why: String| {
        let detail = json!({ "tool": asked.tool, "target": asked.target, "why": why });
        question
            .audit
            .record("arsenal.cut", question.caller, detail);
        why
    };
    let cut = loop {
        if question.gone.load(Ordering::SeqCst) {
            return Err(stopped("nobody waits for the answer any more".into()));
        }
        if Instant::now() >= until {
            let why = format!("it took longer than {} seconds", longest.as_secs());
            break Some(stopped(why));
        }
        let line = match heard.recv_timeout(LOOK) {
            Ok(Heard::Event(line)) => line,
            Ok(Heard::Full) => break Some(stopped("it said more than one answer holds".into())),
            Ok(Heard::Over(_)) if code.is_some() => break None,
            Ok(Heard::Over(why)) => return Err(refused(&asked.tool, &why)),
            Err(_) => continue,
        };
        // The last line that fits may be a part of one.
        let mut event: Value = serde_json::from_str(&line).unwrap_or_default();
        match event["event"].as_str() {
            Some("finding") => findings.push(event["finding"].take()),
            Some("line") => {
                lines.push(json!({ "channel": event["channel"], "text": event["text"] }))
            }
            // Whether that was all comes after it.
            Some("exited") => code = Some(event["code"].take()),
            Some("cut") => break event["why"].as_str().map(String::from),
            Some("failed") => {
                let why = event["why"].as_str().unwrap_or_default();
                return Err(format!("`{}`: {why}", asked.tool));
            }
            _ => {}
        }
    };
    Ok(json!({
        "tool": asked.tool, "findings": findings, "lines": lines,
        "code": code, "cut": cut,
    }))
}

/// The error output of weapon can quote its configuration, and a token stands there. So it goes to whoever
/// runs weapon and never to the caller.
fn refused(tool: &str, why: &str) -> String {
    let _ = writeln!(std::io::stderr(), "{why}");
    format!("`{tool}` was not asked: weapon did not start again, and its error output says why")
}

/// Wait for its end, and tell whether it ended by itself. One that has not told its last event is asked to stop, which
/// tells the guard. When it has to be killed, the guard sees the wire close and kills the program.
fn end(child: &mut Child, own: &Own, told: bool) -> bool {
    own.ends();
    let until = Instant::now() + TO_STOP;
    if !told {
        let _ = kill_process(Pid::from_child(child), Signal::TERM);
    }
    while matches!(child.try_wait(), Ok(None)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    child.wait().is_ok_and(|status| status.code().is_some())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use weapon_core::audit::Audit;
    use weapon_core::lookup::Lookup;
    use weapon_core::Config;

    use super::*;

    /// What becomes of these events, when the run ends after them.
    fn gathered(events: &[Value], gone: bool) -> Result<Value, String> {
        let (to, heard) = channel();
        for event in events {
            to.send(Heard::Event(event.to_string())).unwrap();
        }
        to.send(Heard::Over("exec_token = 'secret'".into()))
            .unwrap();
        listened(&heard, gone, LONGEST)
    }

    fn listened(heard: &Receiver<Heard>, gone: bool, longest: Duration) -> Result<Value, String> {
        let asked = Lookup {
            tool: "whois".into(),
            target: "example.com".into(),
        };
        let question = Question {
            cfg: &Config::default(),
            audit: &Audit::new("/nowhere/audit"),
            caller: "test",
            asked: &asked,
            gone: &AtomicBool::new(gone),
        };
        gather(heard, &question, longest)
    }

    #[test]
    fn an_answer_that_is_not_whole_says_so_whatever_the_program_ended_with() {
        for code in [json!(0), json!(3), Value::Null] {
            let exited = json!({ "event": "exited", "code": code });
            let all = gathered(std::slice::from_ref(&exited), false).unwrap();
            assert_eq!((&all["code"], &all["cut"]), (&code, &Value::Null));
            let cut = json!({ "event": "cut", "why": "some is lost" });
            let some = gathered(&[exited, cut], false).unwrap();
            assert_eq!(
                (&some["code"], &some["cut"]),
                (&code, &json!("some is lost"))
            );
        }
    }

    #[test]
    fn what_weapon_says_on_its_error_output_is_not_for_the_caller() {
        let why = gathered(&[], false).unwrap_err();
        let kept = why.contains("was not asked") && !why.contains("secret");
        assert!(kept, "{why}");
    }

    #[test]
    fn a_run_that_goes_on_is_cut_and_what_it_said_is_kept() {
        let (to, heard) = channel();
        for event in [
            json!({ "event": "finding", "finding": { "name": "a.example" } }),
            json!({ "event": "line", "channel": "stdout", "text": "one" }),
            json!({ "event": "started" }),
        ] {
            to.send(Heard::Event(event.to_string())).unwrap();
        }
        // Nothing more comes, so the time ends it.
        let told = listened(&heard, false, LOOK * 2).unwrap();
        assert_eq!(told["findings"][0]["name"], "a.example");
        assert_eq!(told["lines"][0]["text"], "one");
        assert!(told["cut"].as_str().unwrap().contains("longer than"));
        to.send(Heard::Full).unwrap();
        let told = listened(&heard, false, LONGEST).unwrap();
        assert_eq!(told["cut"], "it said more than one answer holds");
        let failed = json!({ "event": "failed", "why": "it is not installed" });
        let why = gathered(&[failed], false).unwrap_err();
        assert_eq!(why, "`whois`: it is not installed");
    }

    #[test]
    fn a_caller_who_went_while_it_ran_gets_no_answer() {
        let why = gathered(&[], true).unwrap_err();
        assert!(why.contains("nobody waits"), "{why}");
    }

    #[test]
    fn a_run_that_had_to_be_killed_leaves_the_answer_in_doubt() {
        let cut = |before: Value, ended: bool| {
            let mut answer = json!({ "cut": before });
            doubted(&mut answer, ended);
            answer["cut"].take()
        };
        assert_eq!(cut(Value::Null, true), Value::Null);
        assert_eq!(cut(Value::Null, false), "not all of the output was read");
        assert_eq!(cut(json!("too long"), false), "too long");
    }
}
