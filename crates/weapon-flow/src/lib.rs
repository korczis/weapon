//! Runs one program of the arsenal and tells what it does while it does it.
//!
//! [`stream`] spends a [`Cleared`], the only thing it takes, so a program that was not judged
//! has no way in. The run is a task of its own: its time limit holds also while nobody reads,
//! and when the reader goes away the program is killed.

use std::io;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::{channel, Receiver, Sender};
use tokio::task::JoinHandle;
use weapon_arsenal::{Cleared, Finding, Parser, Plan, Run};

/// The most events that wait for the reader. The program waits when there are more.
const WAITING: usize = 256;
/// The longest line; a longer one is told in pieces.
const LONGEST: u64 = 1 << 20;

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
    /// The command line that starts now.
    Started { plan: Plan },
    /// Something the output says, told before the line that says it.
    Finding { finding: Finding },
    /// One line as the program wrote it. It is untrusted text.
    Line { channel: Channel, text: String },
    /// The program ended. A signal leaves no code.
    Exited { code: Option<i32> },
    /// The program was not started, or was stopped.
    Failed { why: String },
}

/// A run that goes on by itself.
#[derive(Debug)]
pub struct Live {
    pub events: Receiver<BoxEvent>,
    task: JoinHandle<()>,
}

impl Live {
    /// Stop the program if it still runs, and wait until its end is in the log. A process that
    /// exits without this may leave the program running.
    pub async fn stop(self) {
        drop(self.events);
        let _ = self.task.await;
    }
}

/// Run what was cleared. Must be called inside a tokio runtime.
pub fn stream(cleared: Cleared) -> Live {
    stream_as(cleared, own)
}

/// The command line as it was judged. No shell reads it.
fn own(plan: &Plan) -> Command {
    let mut command = Command::new(plan.program);
    command.args(&plan.argv);
    command
}

/// [`stream`], where a test says which program stands in for the real one.
fn stream_as(cleared: Cleared, command: fn(&Plan) -> Command) -> Live {
    let (to, events) = channel(WAITING);
    let task = tokio::spawn(async move {
        let end = match cleared.begin(chrono::Utc::now()) {
            Ok(mut run) => {
                let end = bounded(&run, command(&run.plan), &to).await;
                run.end = json!(end);
                end
            }
            Err(why) => BoxEvent::Failed { why },
        };
        let _ = to.send(end).await;
    });
    Live { events, task }
}

/// Run to the end, to the time limit or until nobody reads, whichever is first.
async fn bounded(run: &Run, command: Command, to: &Sender<BoxEvent>) -> BoxEvent {
    let limit = async {
        match run.seconds {
            Some(seconds) => tokio::time::sleep(Duration::from_secs(seconds)).await,
            None => std::future::pending().await,
        }
    };
    let why = tokio::select! {
        ended = drive(run, command, to) => match ended {
            Ok(code) => return BoxEvent::Exited { code },
            Err(e) => format!("{}: {e}", run.plan.program),
        },
        () = limit => "stopped, its time is over".into(),
        () = to.closed() => "stopped, nobody reads it any more".into(),
    };
    BoxEvent::Failed { why }
}

/// A process group that is killed when it is dropped: a program behind a wrapper script would
/// outlive the script.
struct Group(Option<u32>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            let group = format!("-{id}");
            let kill = std::process::Command::new("/bin/kill")
                .args(["-KILL", "--", &group])
                .status();
            drop(kill);
        }
    }
}

async fn drive(run: &Run, mut command: Command, to: &Sender<BoxEvent>) -> io::Result<Option<i32>> {
    for name in &run.hidden {
        command.env_remove(name);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    command.stderr(Stdio::piped()).process_group(0);
    let mut child = command.kill_on_drop(true).spawn()?;
    let mut group = Group(child.id());
    let plan = run.plan.clone();
    let mut parser = Parser::new(plan.tool, plan.target.clone());
    let _ = to.send(BoxEvent::Started { plan }).await;
    let mut out = BufReader::new(child.stdout.take().expect("piped"));
    let mut err = BufReader::new(child.stderr.take().expect("piped"));
    let results = async {
        while let Some(text) = line(&mut out).await? {
            for finding in parser.push(&text) {
                let _ = to.send(BoxEvent::Finding { finding }).await;
            }
            let channel = Channel::Stdout;
            let _ = to.send(BoxEvent::Line { channel, text }).await;
        }
        io::Result::Ok(())
    };
    let remarks = async {
        while let Some(text) = line(&mut err).await? {
            let channel = Channel::Stderr;
            let _ = to.send(BoxEvent::Line { channel, text }).await;
        }
        io::Result::Ok(())
    };
    tokio::try_join!(results, remarks)?;
    let status = child.wait().await?;
    group.0 = None;
    Ok(status.code())
}

/// The next line without its end. Bytes that are no UTF-8 are replaced, since a registry may
/// answer in any encoding.
async fn line(from: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Option<String>> {
    let mut bytes = Vec::new();
    if from.take(LONGEST).read_until(b'\n', &mut bytes).await? == 0 {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(Some(text.trim_end_matches(['\r', '\n']).into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::path::PathBuf;
    use std::time::Instant;
    use weapon_arsenal::{clear, Asked, Limits};
    use weapon_core::audit::Audit;
    use weapon_core::Config;

    /// A run that is permitted for `seconds`, and the folder with its log.
    fn cleared(name: &str, seconds: u64) -> (PathBuf, Cleared) {
        let dir = std::env::temp_dir().join(format!("weapon-flow-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let grant = "reference = 'letter'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
                     seconds = 60\nexpires = '2999-01-01T00:00:00Z'";
        std::fs::write(dir.join("engagement.toml"), grant).unwrap();
        let mut cfg = Config {
            engagement: dir.join("engagement.toml"),
            ..Config::default()
        };
        cfg.modes.elevated = true;
        let limits = Limits {
            ports: "80".into(),
            rate: 10,
            seconds,
            exclude: vec![],
        };
        let asked = Asked {
            tool: "naabu".into(),
            target: "192.0.2.0/28".into(),
            limits: Some(limits),
        };
        let audit = Audit::new(dir.join("audit.jsonl"));
        let cleared = clear(&cfg, audit, "test", &asked, Utc::now()).unwrap();
        (dir, cleared)
    }

    /// A shell stands in for the scanner, so nothing is ever sent.
    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    async fn all(mut live: Live) -> Vec<BoxEvent> {
        let mut out = Vec::new();
        while let Some(event) = live.events.recv().await {
            out.push(event);
        }
        out
    }

    /// Wait for something that happens soon. Not generic, so that every line is run in one place.
    async fn until(done: &dyn Fn() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed().as_secs() < 30, "it did not happen");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The line of the log that tells the end of the run, once it is there.
    async fn end(dir: &std::path::Path) -> String {
        let line = || {
            let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap_or_default();
            let mut lines = log.lines().map(String::from);
            lines.find(|l| l.contains("arsenal.end"))
        };
        until(&|| line().is_some()).await;
        line().unwrap()
    }

    fn alive(pid: &str) -> bool {
        let asked = std::process::Command::new("/bin/kill")
            .args(["-0", pid])
            .output();
        asked.unwrap().status.success()
    }

    #[tokio::test]
    async fn a_finding_is_told_before_its_line_and_the_end_last() {
        let (dir, cleared) = cleared("whole", 60);
        let script = |_: &Plan| shell(r"printf '192.0.2.1:80\r\n\377\n'; echo slow >&2; exit 3");
        let events = all(stream_as(cleared, script)).await;
        let told: Vec<_> = events.iter().map(|e| json!(e)).collect();
        assert_eq!(told[0]["event"], "started");
        assert_eq!(told[0]["plan"]["networks"][0], "192.0.2.0/28");
        let place = |wanted: serde_json::Value| told.iter().position(|e| *e == wanted).unwrap();
        let found = json!({ "kind": "open-port", "target": "192.0.2.1", "title": "80/tcp" });
        let found = place(json!({ "event": "finding", "finding": found }));
        let line = |channel, text| json!({ "event": "line", "channel": channel, "text": text });
        assert!(found < place(line("stdout", "192.0.2.1:80")));
        place(line("stdout", "\u{fffd}"));
        place(line("stderr", "slow"));
        assert_eq!(events.last(), Some(&BoxEvent::Exited { code: Some(3) }));
        assert!(end(&dir).await.contains(r#""code":3"#));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_program_that_is_missing_or_a_log_that_cannot_be_written_is_a_failure() {
        let (dir, ready) = cleared("missing", 60);
        let events = all(stream_as(ready, |_| Command::new("/nowhere/naabu"))).await;
        assert_eq!(events.len(), 1);
        assert!(json!(events[0])["why"]
            .as_str()
            .unwrap()
            .contains("naabu: "));
        end(&dir).await;
        let (dir, ready) = cleared("missing", 60);
        // The log's place is taken by a folder after the run was judged.
        std::fs::create_dir(dir.join("audit.jsonl")).unwrap();
        let events = all(stream(ready)).await;
        assert_eq!(events.len(), 1);
        let why = json!(events[0])["why"].to_string();
        assert!(why.contains("not started"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn the_time_limit_holds_while_nobody_reads() {
        let (dir, cleared) = cleared("limit", 1);
        let started = Instant::now();
        // More lines than may wait, so the run stands still behind its reader.
        let mut live = stream_as(cleared, |_| shell("sleep 60 & echo $!; yes"));
        assert!(end(&dir).await.contains("its time is over"));
        assert!(started.elapsed().as_secs() < 30);
        live.events.recv().await.unwrap();
        let child = json!(live.events.recv().await.unwrap())["text"].clone();
        let events = all(live).await;
        assert!(json!(events.last())["why"]
            .as_str()
            .unwrap()
            .contains("time"));
        // What the program started is dead as well.
        until(&|| !alive(child.as_str().unwrap())).await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_reader_that_leaves_stops_the_program() {
        let (dir, cleared) = cleared("left", 60);
        let mut live = stream_as(cleared, |_| shell("echo on; sleep 60"));
        live.events.recv().await.unwrap();
        live.stop().await;
        // The end is in the log when `stop` returns, not some time later.
        let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
        assert!(log.contains("nobody reads"), "{log}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn the_judged_command_line_is_run_and_a_question_has_no_limit() {
        let dir = cleared("plain", 60).0;
        let asked = Asked {
            tool: "whois".into(),
            target: "localhost".into(),
            limits: None,
        };
        let audit = Audit::new(dir.join("audit.jsonl"));
        let ready = clear(&Config::default(), audit, "test", &asked, Utc::now()).unwrap();
        assert_eq!(own(ready.plan()).as_std().get_program(), "whois");
        // `echo` answers in its place, with the same words.
        let events = all(stream_as(ready, |plan| {
            let mut echo = Command::new("/bin/echo");
            echo.args(own(plan).as_std().get_args());
            echo
        }))
        .await;
        let text = "localhost".into();
        let channel = Channel::Stdout;
        assert_eq!(events[1], BoxEvent::Line { channel, text });
        std::fs::remove_dir_all(dir).unwrap();
    }
}
