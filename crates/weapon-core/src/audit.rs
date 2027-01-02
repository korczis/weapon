//! Append-only JSONL audit log. Every invocation, raw exec and refusal is recorded.
//!
//! What starts something writes its line first ([`Audit::begin`]) and a second one when it ended
//! ([`Begun`]). In a file each line carries a number and the hash of the line before ([`crate::chain`]).
//! Each line also has a random `salt`, which no answer hands out: without it a caller who is told the
//! hash of a line could try what may stand in it until the hash fits.
//!
//! A line is handed to the system and not forced to the disk, so the last ones can be lost with the power.

use std::collections::{BTreeSet, VecDeque};
use std::fs::{File, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Map, Value};
use weapon_cases::Who;

use crate::capability::InvokeResult;
use crate::chain::{self, Last, Line, MOST_LINE};
use crate::providers::AllSeen;
pub use crate::running::GO;
use crate::running::{Running, Writing};

/// Names each kind of line once: a new one has its name and stands in `ALL`, or it does not compile.
macro_rules! kinds {
    ($(#[$all:meta])* $name:ident: $($(#[$about:meta])* $kind:ident = $action:literal,)+) => {
        $(#[$all])*
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub enum $name { $($(#[$about])* $kind,)+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$kind,)+];

            /// The action of the line.
            pub fn action(self) -> &'static str {
                match self { $(Self::$kind => $action,)+ }
            }
        }
    };
}

kinds! {
    /// A line that tells what became of something the log already holds. The topic of the site
    /// about the log names every one, and a test compares the two (`tests/docs.rs`).
    After:
    /// Something of [`Start`] ended that has no end of its own below.
    End = "end",
    /// A flow ended.
    Flow = "flow.end",
    /// A program of the arsenal ended.
    Arsenal = "arsenal.end",
    /// A part of the output of such a program is missing.
    ArsenalCut = "arsenal.cut",
    /// A joined server that is a program ended or could not be started, and whether something of its
    /// process group was left.
    Server = "remote.end",
    /// A follow of a job over `/live` ended.
    Follow = "follow.end",
    /// A handler of `weapon react` ran, with its error.
    Reaction = "reaction",
    /// A scan has its job.
    ScanStarted = "remote.emit.started",
    /// The job is not what was planned.
    ScanDiffers = "remote.emit.differs",
    /// The answer was lost, and the job was found by its label.
    ScanFound = "remote.emit.found",
    /// The answer was lost, and no job was found.
    ScanLost = "remote.emit.lost",
}

kinds! {
    /// A line that says that something starts. Each gets a second line that names it in `of` once it
    /// is over, and the check of the log lists those that have none.
    Start:
    /// A capability, a saved script among them.
    Invoke = "invoke",
    /// A command line of the exec mode.
    Exec = "exec",
    /// A capability that a script calls.
    ScriptInvoke = "rhai.invoke",
    /// A command line of a script.
    ScriptShell = "rhai.sh",
    /// A joined server is asked for its tools.
    Tools = "remote.tools",
    /// A tool of a joined server.
    Call = "remote.call",
    /// The request that starts a scan. It ends with the answer; the job goes on at its scanner.
    Scan = "remote.emit",
    /// A question to a library.
    Library = "library.call",
    /// A joined server that is a program, with [`After::Server`]. It runs until weapon needs it no more.
    Server = "remote.start",
    /// A rehearsal of handlers that a caller sent.
    React = "react",
    /// A flow, with [`After::Flow`].
    Flow = "flow.start",
    /// A program of the arsenal, with [`After::Arsenal`].
    Arsenal = "arsenal.run",
    /// A change of a case.
    Case = "case",
    /// A measure is sent to a management system.
    Measure = "measure",
    /// A witness is asked to sign how far the log itself stands, or what it signed is taken.
    Witness = "witness",
    /// A follow of a job, with [`After::Follow`].
    Follow = "follow",
}

impl Start {
    pub(crate) fn named(action: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.action() == action)
    }

    /// The kind of line that says that it ended.
    pub fn over(self) -> After {
        match self {
            Self::Flow => After::Flow,
            Self::Arsenal => After::Arsenal,
            Self::Follow => After::Follow,
            Self::Server => After::Server,
            _ => After::End,
        }
    }
}

impl After {
    /// The kind of a line that says that something ended, for [`crate::chain`].
    pub(crate) fn end(action: &str) -> Option<Self> {
        Start::ALL
            .iter()
            .map(|s| s.over())
            .find(|a| a.action() == action)
    }
}

/// How something ended, in words of weapon's own or of the system's, exit codes and counts. Neither its
/// output nor the text of its error goes into the log, because either may hold anything. Who needs the
/// text finds it in the answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Ending {
    #[serde(skip_serializing_if = "Option::is_none")]
    exit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    /// Whether a part of the output is missing. Left out where nobody looked.
    #[serde(skip_serializing_if = "Option::is_none")]
    cut: Option<bool>,
    #[serde(flatten)]
    more: Map<String, Value>,
}

impl Ending {
    /// The beginnings of reasons that are weapon's own words, the longest first.
    const REASONS: [&str; 2] = ["stopped, its time is over", "stopped"];

    /// It gave its answer. Only a program has an exit code.
    pub fn done() -> Self {
        Self::default()
    }

    pub fn failed(kind: &'static str) -> Self {
        Self::done().because(kind)
    }

    /// Of a program.
    pub fn of(ran: &anyhow::Result<InvokeResult>) -> Self {
        match ran {
            Ok(ran) => Self::exited(ran.exit.map(i64::from)),
            Err(e) => Self {
                error: Some(match e.downcast_ref::<std::io::Error>() {
                    Some(e) => e.kind().to_string(),
                    None => "failed".into(),
                }),
                ..Self::default()
            },
        }
    }

    fn exited(exit: Option<i64>) -> Self {
        Self {
            exit,
            error: exit.is_none().then(|| "ended by a signal".into()),
            ..Self::default()
        }
    }

    /// Of a run or a follow, from the last event that its reader was told: whether it exited, failed or
    /// was stopped, and its numbers. Everything else in the event is left out.
    pub fn told(end: &Value) -> Self {
        let kind = end["event"].as_str().or(end["type"].as_str());
        let why = end["why"].as_str().unwrap_or_default();
        let known = Self::REASONS.iter().find(|known| why.starts_with(**known));
        let mut how = match kind {
            Some("exited") => Self::exited(end["code"].as_i64()),
            Some("followed") => Self::done(),
            _ => Self::failed(known.unwrap_or(&"failed")),
        };
        let all = end.as_object().into_iter().flatten();
        let counts =
            all.filter(|(name, v)| name.as_str() != "code" && (v.is_number() || v.is_boolean()));
        how.more
            .extend(counts.map(|(name, v)| (name.clone(), v.clone())));
        how
    }

    /// The same with another reason.
    pub fn because(self, kind: &'static str) -> Self {
        Self {
            error: Some(kind.into()),
            ..self
        }
    }

    /// Whether a part of the output is missing, for somebody who looked.
    pub fn cut(self, cut: bool) -> Self {
        Self {
            cut: Some(cut),
            ..self
        }
    }

    /// With the name that weapon gave to a job.
    pub fn job(mut self, id: &str) -> Self {
        self.more.insert("job".into(), id.into());
        self
    }

    /// With a fact in weapon's own words.
    pub(crate) fn with(mut self, what: &'static str, fact: impl Into<Value>) -> Self {
        self.more.insert(what.into(), fact.into());
        self
    }

    pub fn count(mut self, what: &'static str, n: i64) -> Self {
        self.more.insert(what.into(), n.into());
        self
    }
}

/// Something that started and whose line is written. It ends with [`Begun::end`]. One that is dropped
/// before that, by a panic or on another way that nobody thought of, is told as such, and so is one that
/// a server leaves behind ([`Audit::leave`]). Only one whose process was killed has no end.
#[derive(Debug)]
#[must_use = "its end belongs in the log"]
pub struct Begun {
    audit: Audit,
    id: u64,
    line: Value,
}

/// What the end of a beginning needs.
#[derive(Debug)]
struct Run {
    what: Start,
    caller: String,
    line: Value,
    since: Instant,
}

/// Starts programs that a server which is told to stop can end.
#[derive(Debug, Clone, Default)]
pub struct Programs(Running<Run>);

impl Programs {
    /// Start a program without an input and wait for its end. Blocking.
    pub(crate) fn output(&self, command: &mut Command) -> io::Result<Output> {
        self.0.output(command)
    }
}

/// A process of weapon that writes its own lines.
pub struct Own(Running<Run>, u32, #[allow(dead_code)] Writing<Run>);

impl Own {
    /// To be said before it is reaped: a stop of the server does not look for it any more.
    pub fn ends(&self) {
        self.0.forget(self.1);
    }
}

impl Begun {
    /// The hash of the line it belongs to, for another process that may have to write the end. Null when
    /// the line could not be written.
    pub fn line(&self) -> &Value {
        &self.line
    }

    /// Run a program and write how it ended.
    pub fn around(
        self,
        work: impl FnOnce(&Programs) -> anyhow::Result<InvokeResult>,
    ) -> anyhow::Result<InvokeResult> {
        let ran = work(&Programs(self.audit.running.clone()));
        self.end(Ending::of(&ran));
        ran
    }

    pub fn end(self, how: Ending) {
        self.over(how);
    }

    /// The same where several hold it. The first end stays.
    pub(crate) fn over(&self, how: Ending) {
        self.tell(how, PATIENCE);
    }

    /// Nothing where the end is written already.
    fn tell(&self, how: Ending, patience: Duration) {
        if let Some((run, _writing)) = self.audit.running.over(self.id) {
            self.audit.over(&run, how, patience);
        }
    }
}

impl Drop for Begun {
    fn drop(&mut self) {
        let why = match std::thread::panicking() {
            true => "weapon panicked",
            false => "nobody told how it ended",
        };
        self.tell(Ending::failed(why), HURRY);
    }
}

/// How long a line waits for another process that writes to the same log.
const PATIENCE: Duration = Duration::from_secs(5);
/// The same before a stop is sent, which nothing may hold up.
const HURRY: Duration = Duration::from_millis(500);
/// How long the programs of a server that is told to stop have to end by themselves, and how long after
/// they were killed their ends are waited for.
const LEAVE: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(1)];
/// How long between two tries.
const BETWEEN: Duration = Duration::from_micros(200);

/// The most bytes that a pipe takes whole, so that the lines of several writers do not mix.
#[cfg(unix)]
const AT_ONCE: usize = rustix::pipe::PIPE_BUF;
#[cfg(not(unix))]
const AT_ONCE: usize = 4096;

/// The most ends that are kept while the log cannot be written.
const MOST_LATE: usize = 64;

/// How far from its end a log is read for its last line, at first and at most. Past that a new chain
/// begins, and the check says so.
const NEAR: u64 = 4 << 10;
const FAR: u64 = 4 * MOST_LINE as u64;

/// The most bytes of a reason that stand in the line of a request that was too long.
const MOST_WHY: usize = 1000;
/// The same for the reason and the name of the caller where a line is as short as in a pipe.
const SHORT: [usize; 2] = [150, 60];

/// A thin writer around the audit log path.
#[derive(Debug, Clone)]
pub struct Audit {
    path: PathBuf,
    /// Where the path led when the log was named. Lines go only there: a link that somebody plants
    /// on the way later is refused and not followed.
    place: PathBuf,
    /// It was a device or a pipe when it was named, such as /dev/null or /dev/stderr. On Linux the
    /// second leads to `pipe:[7]`, which only the system can open, so it is opened by its name.
    device: bool,
    /// Held by the thread that writes to a device, which may take a line in pieces.
    pours: Arc<Mutex<()>>,
    late: Arc<Mutex<Late>>,
    /// Held by the one check that may run at a time.
    checks: Arc<Mutex<()>>,
    running: Running<Run>,
    /// Whose lines these are, if they showed who they are. The clones that write for them share the rest.
    who: Option<Arc<Who>>,
    /// Whether a script writes them, and not the one who started it.
    script: bool,
}

/// Ends that the log did not take when they came. They are written before the next line.
#[derive(Debug, Default)]
struct Late {
    ends: VecDeque<End>,
    /// How many more there were than are kept.
    lost: u64,
}

/// The action, the caller, the detail and the line it belongs to.
type End = (String, String, Value, Value);

/// A process that was started to go on without weapon and waits for its word, [`GO`]. It is told to end
/// when weapon stops before that, and also when this is dropped.
#[derive(Debug)]
pub struct Waiting(Running<Run>, u32);

impl Waiting {
    pub fn go(&self) {
        self.0.word(self.1, true);
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.word(self.1, false);
    }
}

impl Audit {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let known = std::fs::metadata(&path);
        let device = known.is_ok_and(|m| !m.is_file() && !m.is_dir());
        let (_, place) = crate::config::follow(&path);
        Self {
            path,
            place,
            device,
            pours: Arc::default(),
            late: Arc::default(),
            checks: Arc::default(),
            running: Running::default(),
            who: None,
            script: false,
        }
    }

    /// The same log, written for this caller.
    pub fn by(&self, who: Option<Who>) -> Self {
        let who = who.map(Arc::new);
        Self {
            who,
            ..self.clone()
        }
    }

    /// The same log for what a script does.
    pub fn by_a_script(&self) -> Self {
        Self {
            script: true,
            ..self.clone()
        }
    }

    pub fn is_a_script(&self) -> bool {
        self.script
    }

    pub fn who(&self) -> Option<&Who> {
        self.who.as_deref()
    }

    /// The same for a server, which ends the programs it started before it stops.
    pub fn serving(self) -> Self {
        self.running.serve();
        self
    }

    /// Whether everything that began has its end.
    pub fn idle(&self) -> bool {
        self.running.idle()
    }

    /// End what runs, with a line for each, because the server was told to stop. Nothing begins any more.
    /// Programs are asked to end and then killed; what still has no end then gets it here. Blocking, for
    /// about four seconds at most.
    pub fn leave(&self) {
        self.end_all();
        self.catch_up(Instant::now() + HURRY);
    }

    fn end_all(&self) {
        self.running.leave();
        for (hard, long) in LEAVE.into_iter().enumerate() {
            self.running.stop(hard == 1);
            if self.running.idle_by(Instant::now() + long) {
                return;
            }
        }
        let until = Instant::now() + HURRY;
        let mut idle = false;
        while !idle {
            for run in self.running.rest() {
                let left = until.saturating_duration_since(Instant::now());
                self.over(&run, Ending::failed("weapon was stopped"), left);
            }
            // A line that is just being written, and a beginning that comes of one.
            idle = self.running.idle_by(until.min(Instant::now() + BETWEEN));
            idle |= Instant::now() >= until;
        }
    }

    /// Start a process that goes on without weapon. It waits for its word on its input, and it is not started
    /// once weapon stops.
    pub fn start(&self, command: &mut Command) -> io::Result<(Child, Waiting)> {
        let child = self.running.start(command)?;
        let id = child.id();
        Ok((child, Waiting(self.running.clone(), id)))
    }

    /// Start weapon again for a run that writes its own lines, and whose answer somebody waits for. A server
    /// that is told to stop asks it to end and waits until [`Own`] is dropped.
    pub fn own(&self, command: &mut Command) -> io::Result<(Child, Own)> {
        let (child, writing) = self.running.own(command)?;
        let id = child.id();
        Ok((child, Own(self.running.clone(), id, writing)))
    }

    /// Write the end of a beginning.
    fn over(&self, run: &Run, how: Ending, patience: Duration) {
        let ms = run.since.elapsed().as_millis();
        let how = json!(how.count("ms", ms.try_into().unwrap_or(i64::MAX)));
        let what = run.what.over().action();
        let _ = self.append(what, &run.caller, how, Some(&run.line), patience);
    }

    /// Record an event. Failures to write are logged but never fatal.
    pub fn record(&self, action: &str, caller: &str, detail: Value) {
        let _ = self.write(action, caller, detail);
    }

    /// Record what comes before a stop, which is sent whether or not the line can be written, and soon.
    pub fn record_and_go(&self, action: &str, caller: &str, detail: Value) {
        let _ = self.append(action, caller, detail, None, HURRY);
    }

    /// Record what became of something that is in the log already.
    pub fn after(&self, what: After, caller: &str, detail: Value) {
        self.record(what.action(), caller, detail);
    }

    /// Record that something starts, before it does: the caller does not start it on an error.
    pub fn begin(&self, what: Start, caller: &str, detail: Value) -> std::io::Result<Begun> {
        let writing = self.running.enter()?;
        let line = self.append(what.action(), caller, detail, None, PATIENCE)?;
        Ok(self.begun(what, caller, line, writing))
    }

    /// The same for a stop, which is sent whether or not its line can be written.
    pub fn begin_anyway(&self, what: Start, caller: &str, detail: Value) -> Begun {
        let writing = self.running.enter_anyway();
        let line = self.append(what.action(), caller, detail, None, HURRY);
        self.begun(what, caller, line.unwrap_or_default(), writing)
    }

    /// `writing` ends once it is among those that are open.
    fn begun(&self, what: Start, caller: &str, line: Value, _writing: Writing<Run>) -> Begun {
        let id = self.running.opened(Run {
            what,
            caller: caller.into(),
            line: line.clone(),
            since: Instant::now(),
        });
        Begun {
            audit: self.clone(),
            id,
            line,
        }
    }

    /// Record the end of what the line `of` began, null when nobody knows it any more.
    pub fn ended(&self, what: After, caller: &str, of: &Value, how: Ending) {
        let _ = self.append(what.action(), caller, json!(how), Some(of), PATIENCE);
    }

    /// Record a request that weapon turned down, and give back the reason for the caller. It is
    /// refused whether or not the line can be written.
    pub fn refuse(
        &self,
        asked: &str,
        caller: &str,
        detail: Value,
        why: impl Into<String>,
    ) -> String {
        let why = why.into();
        let detail = json!({ "asked": asked, "why": why, "request": detail });
        let told = self.put("refused", caller, detail, None, PATIENCE);
        if let Err(No::Long(bytes, most)) = told {
            self.too_long(asked, caller, &why, bytes, most);
        }
        why
    }

    /// Record an event that must not happen unrecorded: the caller stops on an error.
    pub fn write(&self, action: &str, caller: &str, detail: Value) -> std::io::Result<()> {
        self.append(action, caller, detail, None, PATIENCE)
            .map(drop)
    }

    /// The line of a request whose own line would be too long. It holds the length and not the request.
    fn too_long(&self, asked: &str, caller: &str, why: &str, bytes: usize, most: usize) {
        let room = if most < MOST_LINE {
            SHORT
        } else {
            [MOST_WHY; 2]
        };
        let (why, caller) = (within(why, room[0]), within(caller, room[1]));
        let detail = json!({ "asked": asked, "why": why, "request": { "bytes": bytes } });
        let _ = self.put("refused", &caller, detail, None, PATIENCE);
    }

    /// Write one line and give back its hash. What is too long for a line leaves a refusal in its place, and an
    /// end that is too long is cut to its reason. An end that the log does not take is kept for later.
    fn append(
        &self,
        action: &str,
        caller: &str,
        detail: Value,
        of: Option<&Value>,
        patience: Duration,
    ) -> std::io::Result<Value> {
        let end = of.map(|of| (of, detail.clone()));
        let told = self.put(action, caller, detail, of, patience);
        match (&told, end) {
            (Err(No::Long(..)), Some((of, detail))) if detail["shortened"].is_null() => {
                let mut short = json!({ "shortened": true });
                for name in ["exit", "error"] {
                    if let Some(kept) = detail.get(name) {
                        short[name] = kept.clone();
                    }
                }
                return self.append(action, &within(caller, SHORT[1]), short, Some(of), patience);
            }
            (Err(No::Long(bytes, most)), _) => {
                let why = No::Long(*bytes, *most).to_string();
                self.too_long(action, caller, &why, *bytes, *most);
            }
            (Err(No::Io(_)), Some((of, detail))) => {
                self.keep((action.into(), caller.into(), detail, of.clone()));
            }
            _ => {}
        }
        Ok(told?)
    }

    fn late(&self) -> MutexGuard<'_, Late> {
        // Whoever held it left whole ends behind.
        self.late.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn keep(&self, end: End) {
        let mut late = self.late();
        match late.ends.len() < MOST_LATE {
            true => late.ends.push_back(end),
            false => late.lost += 1,
        }
    }

    /// Write the ends that are kept, each with the word that it is late, and the first with the number of
    /// those that were not kept.
    fn catch_up(&self, until: Instant) {
        loop {
            let (end, lost) = {
                let mut late = self.late();
                let Some(end) = late.ends.pop_front() else {
                    return;
                };
                (end, std::mem::take(&mut late.lost))
            };
            let (action, caller, mut detail, of) = end;
            let kept = detail.clone();
            detail["late"] = true.into();
            if lost > 0 {
                detail["ends_lost"] = lost.into();
            }
            match self.try_put(&action, &caller, detail, Some(&of), until) {
                Ok(_) => {}
                // It does not fit with the word, so it goes without.
                Err(No::Long(..)) => {
                    self.late().lost += lost;
                    let _ = self.try_put(&action, &caller, kept, Some(&of), until);
                }
                Err(No::Io(_)) => {
                    let mut late = self.late();
                    late.ends.push_front((action, caller, kept, of));
                    late.lost += lost;
                    return;
                }
            }
        }
    }

    /// A line that cannot be written is told to the operator, with the place of the log. Whoever asked for
    /// the call learns the reason alone.
    fn put(
        &self,
        action: &str,
        caller: &str,
        detail: Value,
        of: Option<&Value>,
        patience: Duration,
    ) -> Result<Value, No> {
        let until = Instant::now() + patience;
        self.catch_up(until);
        let told = self.try_put(action, caller, detail, of, until);
        told.inspect_err(|e| {
            tracing::warn!(error = %e, path = %self.path.display(), "audit write failed");
        })
    }

    fn try_put(
        &self,
        action: &str,
        caller: &str,
        detail: Value,
        of: Option<&Value>,
        until: Instant,
    ) -> Result<Value, No> {
        let salt = salt()?;
        let mut entry =
            json!({ "action": action, "caller": caller, "detail": detail, "salt": salt });
        // An end names its beginning, which says who it was. It may be written late, by somebody else's turn.
        match (of, &self.who) {
            (Some(of), _) => entry["of"] = of.clone(),
            (None, Some(who)) => entry["who"] = json!(**who),
            (None, None) => {}
        }
        if self.device {
            let line = text(entry)?;
            self.pour(line.as_bytes(), until)?;
            return Ok(chain::hash_of(&line).into());
        }
        self.stays()?;
        // The place is a whole path, so only the root of the system has no folder above it.
        std::fs::create_dir_all(self.place.parent().unwrap_or(&self.place))?;
        // From the last line to the end of this one nobody else may write.
        let held = loop {
            let file = open(&self.place)?;
            // Once more, for a link that was planted between the first look and the opening.
            self.stays()?;
            let held = hold(file, File::try_lock, until, &|| true)?;
            // Somebody may have moved the file away while this waited, and what is written there is lost.
            if stands(&held.0, &self.place)? {
                break held;
            }
        };
        let mut file = &held.0;
        let (last, whole) = tail(file, FAR)?;
        let link = last.next();
        (entry["n"], entry["prev"]) = (link.n.into(), link.prev.into());
        let line = text(entry)?;
        // One write for the record and its line break, and for the break that a cut line lacks.
        let end = if whole { "" } else { "\n" };
        file.write_all(format!("{end}{line}").as_bytes())?;
        Ok(chain::hash_of(&line).into())
    }

    /// Write to a device or a pipe, as long as somebody takes it. A pipe takes a line whole or not at all,
    /// so a longer one is refused.
    fn pour(&self, line: &[u8], until: Instant) -> Result<(), No> {
        const DEAF: &str = "nobody reads the pipe that is the audit log";
        let _turn = turn(&self.pours, until, DEAF)?;
        let file = loop {
            match open_device(&self.path) {
                // A pipe that nobody has opened for reading.
                Err(e) if nobody_reads(&e) => again(until, DEAF)?,
                file => break file?,
            }
        };
        if line.len() > AT_ONCE && is_pipe(&file)? {
            return Err(No::Long(line.len(), AT_ONCE));
        }
        Ok(push(&file, line, until, DEAF)?)
    }

    /// Read the log to its end and say whether its chain is whole. `noted` is the hash of a line that
    /// somebody kept. Nothing is written. What is written meanwhile is not read.
    pub fn check(
        &self,
        noted: Option<&str>,
        waited: &dyn Fn() -> bool,
    ) -> std::io::Result<chain::Told> {
        self.check_at(noted, &BTreeSet::new(), waited)
    }

    /// The same, with the hashes of these lines for [`chain::Told::hashes`].
    pub(crate) fn check_at(
        &self,
        noted: Option<&str>,
        lines: &BTreeSet<u64>,
        waited: &dyn Fn() -> bool,
    ) -> io::Result<chain::Told> {
        self.read(waited, |file| chain::check(file, noted, lines, waited))
    }

    /// The last ends of what was asked, by who was asked.
    pub fn seen(&self, waited: &dyn Fn() -> bool) -> io::Result<AllSeen> {
        if !self.device && !self.place.exists() {
            return Ok(AllSeen::new());
        }
        self.read(waited, |file| crate::providers::seen(file, waited))
    }

    /// Reads the log as far as it goes now, without a line that is only half written.
    fn read<T>(
        &self,
        waited: &dyn Fn() -> bool,
        with: impl FnOnce(io::Take<File>) -> io::Result<T>,
    ) -> io::Result<T> {
        let no = |why: &str| Err(std::io::Error::other(why));
        // Reading a long log is work, and whoever may look could ask for it many times at once.
        let Ok(_one) = self.checks.try_lock() else {
            return no("another reading of it is running; ask again when that is over");
        };
        if self.device {
            return no("it is a device or a pipe, which keeps no line");
        }
        self.stays()?;
        // Asked before the opening, which would wait at a pipe.
        if !std::fs::metadata(&self.place)?.is_file() {
            return no("it is no file");
        }
        let file = File::open(&self.place)?;
        // Without a line that is only half written.
        let held = hold(
            file,
            File::try_lock_shared,
            Instant::now() + PATIENCE,
            waited,
        )?;
        let (long, file) = (held.0.metadata()?.len(), held.0.try_clone()?);
        drop(held);
        with(file.take(long))
    }

    /// Refuses a link on the way to the log. There was none when it was named.
    fn stays(&self) -> std::io::Result<()> {
        match crate::config::follow(&self.place).0.first() {
            None => Ok(()),
            Some(link) => {
                tracing::warn!(link = %link.display(), "not followed");
                Err(io::Error::other(
                    "a link was put on the way of the audit log",
                ))
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The text of a line, with the time it is written at. The times stand in the order of the lines as long as
/// nobody sets the clock back, and the check counts where that happened.
fn text(mut entry: Value) -> Result<String, No> {
    entry["ts"] = chrono::Utc::now().to_rfc3339().into();
    let line = line(&entry.to_string());
    let fits = line.len() <= MOST_LINE;
    fits.then_some(()).ok_or(No::Long(line.len(), MOST_LINE))?;
    Ok(line)
}

/// A line of JSON for a terminal. JSON escapes the control characters up to U+001F only, and a terminal obeys
/// some of the others too.
pub fn line(json: &str) -> String {
    // The first byte of each of them in UTF-8. Most lines have none, and an output can be long.
    if ![0x7f, 0xc2].iter().any(|b| json.as_bytes().contains(b)) {
        return format!("{json}\n");
    }
    let mut line = String::new();
    for c in json.chars() {
        match c {
            '\u{7f}'..='\u{9f}' => line.push_str(&format!("\\u{:04x}", c as u32)),
            _ => line.push(c),
        }
    }
    line.push('\n');
    line
}

/// The beginning of a text that takes at most so many bytes in JSON.
fn within(text: &str, most: usize) -> String {
    let mut left = most;
    let fits = |c: &char| {
        // Its two quotes are not counted.
        let long = json!(c.to_string()).to_string().len() - 2;
        let rest = left.checked_sub(long);
        left = rest.unwrap_or_default();
        rest.is_some()
    };
    text.chars().take_while(fits).collect()
}

/// 128 bits that nobody can guess, from the system.
fn salt() -> std::io::Result<String> {
    let mut bytes = [0; 16];
    getrandom::getrandom(&mut bytes).map_err(unguessed)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn unguessed(e: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::other(format!("no random number: {e}"))
}

/// Why a line was not written.
#[derive(Debug)]
enum No {
    /// It would have so many bytes, and at most so many fit.
    Long(usize, usize),
    Io(std::io::Error),
}

impl std::fmt::Display for No {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Long(bytes, most) => write!(
                to,
                "a line of the audit log holds at most {most} bytes, and this one would have {bytes}"
            ),
            Self::Io(e) => e.fmt(to),
        }
    }
}

impl From<std::io::Error> for No {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<No> for std::io::Error {
    fn from(no: No) -> Self {
        match no {
            No::Io(e) => e,
            long => Self::new(ErrorKind::FileTooLarge, long.to_string()),
        }
    }
}

/// A log that is locked until this is dropped. Said aloud, since a process that is just being started
/// may have a copy of the open file for a moment.
struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        // Closing the file does it as well.
        let _ = self.0.unlock();
    }
}

type Try = fn(&File) -> Result<(), TryLockError>;

/// Lock the log against other processes, and against other threads of this one, for as long as somebody
/// `waits` for it.
fn hold(file: File, ask: Try, until: Instant, waits: &dyn Fn() -> bool) -> io::Result<Held> {
    loop {
        match ask(&file) {
            Ok(()) => return Ok(Held(file)),
            Err(TryLockError::WouldBlock) if !waits() => {
                return Err(io::Error::other(chain::ALONE));
            }
            Err(TryLockError::WouldBlock) => {
                again(until, "another process holds the audit log for too long")?;
            }
            Err(TryLockError::Error(e)) => {
                let why = format!(
                    "the audit log cannot be locked ({e}); name a file on another file system in `audit_log`"
                );
                return Err(std::io::Error::new(e.kind(), why));
            }
        }
    }
}

/// Wait a moment before the next try, or give up with the reason.
fn again(until: Instant, why: &'static str) -> io::Result<()> {
    if Instant::now() >= until {
        return Err(io::Error::new(ErrorKind::WouldBlock, why));
    }
    std::thread::sleep(BETWEEN);
    Ok(())
}

/// Write all of `rest`, if it is taken in time.
fn push(mut file: &File, mut rest: &[u8], until: Instant, why: &'static str) -> io::Result<()> {
    while !rest.is_empty() {
        let some = takes(file, rest.len());
        let went = match some {
            0 => Err(ErrorKind::WouldBlock.into()),
            some => file.write(&rest[..some]),
        };
        match went {
            Ok(n) => rest = &rest[n..],
            Err(e) if e.kind() == ErrorKind::WouldBlock => again(until, why)?,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// The turn of a thread of this process.
fn turn<'a, T>(
    of: &'a Mutex<T>,
    until: Instant,
    why: &'static str,
) -> io::Result<MutexGuard<'a, T>> {
    loop {
        match of.try_lock() {
            Err(std::sync::TryLockError::WouldBlock) => again(until, why)?,
            Err(std::sync::TryLockError::Poisoned(held)) => return Ok(held.into_inner()),
            Ok(held) => return Ok(held),
        }
    }
}

/// Whether an open file is still the one that has its name.
#[cfg(unix)]
fn stands(file: &File, place: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let known = file.metadata()?;
    match std::fs::symlink_metadata(place) {
        Ok(now) => Ok((now.dev(), now.ino()) == (known.dev(), known.ino())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// The last line of a log that can be read, with what follows it, and whether the last line has its
/// break. In a log without such a line it is everything that stands there.
fn tail(mut file: &File, far: u64) -> std::io::Result<(Last, bool)> {
    let long = file.seek(SeekFrom::End(0))?;
    let (mut near, mut bytes) = (NEAR, Vec::new());
    loop {
        let from = long.saturating_sub(near);
        file.seek(SeekFrom::Start(from))?;
        bytes.clear();
        file.take(near).read_to_end(&mut bytes)?;
        let whole = bytes.is_empty() || bytes.ends_with(b"\n");
        if !whole {
            bytes.push(b'\n');
        }
        // From the last one back, where each line begins. The first piece may be the rest of a line.
        let breaks = (1..bytes.len()).rev().filter(|at| bytes[at - 1] == b'\n');
        let begins = breaks.chain((from == 0).then_some(0));
        let mut end = bytes.len();
        for at in begins {
            if let Some(line) = Line::read(&bytes[at..end]) {
                let mut last = Last::default();
                last.line(&line, &bytes[at..end]);
                last.cut(&bytes[end..]);
                return Ok((last, whole));
            }
            end = at;
        }
        if from == 0 || near >= far {
            let mut last = Last::default();
            if from == 0 {
                last.cut(&bytes);
            }
            return Ok((last, whole));
        }
        near *= 4;
    }
}

/// Open the log for its owner alone, and not through a link. An older log that others may read is
/// closed to them, and refused where that cannot be done.
#[cfg(unix)]
fn open(place: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut options = std::fs::OpenOptions::new();
    options.read(true).create(true).append(true).mode(0o600);
    options.custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    let file = options.open(place)?;
    let known = file.metadata()?;
    if known.is_file() && known.permissions().mode() & 0o077 != 0 {
        let shut = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        closed(place, known.permissions().mode(), shut)?;
    }
    Ok(file)
}

/// Why a log is not written that stays open to others.
#[cfg(unix)]
fn closed(place: &Path, mode: u32, shut: std::io::Result<()>) -> std::io::Result<()> {
    shut.map_err(|e| {
        let why = format!(
            "the audit log is open to other users (mode {:o}), and weapon may not close it to them, \
            because it belongs to somebody else ({e}). Make it your own, or name another file in \
            `audit_log`",
            mode & 0o777
        );
        tracing::warn!(place = %place.display(), "open to other users");
        std::io::Error::new(e.kind(), why)
    })
}

/// Open a device or a pipe as it is, without waiting for a reader. A file that somebody put in its place
/// is refused.
fn open_device(path: &Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        rustix::fs::OFlags::NONBLOCK.bits() as i32,
    );
    let file = options.open(path)?;
    if file.metadata()?.is_file() {
        let why = "the audit log was a device and is a file now";
        return Err(std::io::Error::other(why));
    }
    Ok(file)
}

#[cfg(unix)]
fn is_pipe(file: &File) -> io::Result<bool> {
    use std::os::unix::fs::FileTypeExt;
    Ok(file.metadata()?.file_type().is_fifo())
}

#[cfg(unix)]
fn nobody_reads(e: &io::Error) -> bool {
    e.raw_os_error() == Some(rustix::io::Errno::NXIO.raw_os_error())
}

/// How much of `most` bytes can be written without waiting. A pipe that weapon opened says so itself. One
/// that it was given, such as /dev/stderr on macOS, would wait, so it is asked first.
#[cfg(unix)]
fn takes(file: &File, most: usize) -> usize {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    let flags = rustix::fs::fcntl_getfl(file);
    if flags.is_ok_and(|f| f.contains(rustix::fs::OFlags::NONBLOCK)) {
        return most;
    }
    let mut asked = [PollFd::new(file, PollFlags::OUT)];
    let now = Timespec::default();
    // An error is told by the write that follows.
    let full = poll(&mut asked, Some(&now)).is_ok_and(|_| asked[0].revents().is_empty());
    if full {
        0
    } else {
        most.min(AT_ONCE)
    }
}

#[cfg(not(unix))]
fn stands(_: &File, _: &Path) -> io::Result<bool> {
    Ok(true)
}

#[cfg(not(unix))]
fn is_pipe(_: &File) -> io::Result<bool> {
    Ok(false)
}

#[cfg(not(unix))]
fn nobody_reads(_: &io::Error) -> bool {
    false
}

#[cfg(not(unix))]
fn takes(_: &File, most: usize) -> usize {
    most
}

#[cfg(not(unix))]
fn open(place: &Path) -> std::io::Result<File> {
    std::fs::OpenOptions::new()
        .read(true)
        .create(true)
        .append(true)
        .open(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_waited_for_and_survives_a_panic() {
        let one = Mutex::new(1);
        let soon = Instant::now() + std::time::Duration::from_secs(60);
        let held = turn(&one, soon, "held").unwrap();
        assert!(turn(&one, Instant::now(), "held").is_err());
        drop(held);
        let lost = std::thread::scope(|s| {
            let work = || {
                let _held = turn(&one, soon, "held").unwrap();
                panic!("its holder is lost");
            };
            s.spawn(work).join().is_err()
        });
        assert!(lost && one.is_poisoned());
        assert_eq!(*turn(&one, soon, "held").unwrap(), 1);
        assert_eq!(unguessed("none").to_string(), "no random number: none");
    }

    #[test]
    fn records_jsonl_lines() {
        let path = std::env::temp_dir().join(format!("weapon-audit-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let audit = Audit::new(&path);
        audit.record("invoke", "test", json!({"id": "x"}));
        audit.record("exec", "test", json!({"command": "ls"}));
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["action"], "invoke");
        assert_eq!(first["detail"]["id"], "x");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_refusal_says_what_was_asked_and_why() {
        let path = std::env::temp_dir().join(format!("weapon-audit-no-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let why = Audit::new(&path).refuse("exec", "test", json!({ "command": "ls" }), "closed");
        assert_eq!(why, "closed");
        let line: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(line["action"], "refused");
        let detail = json!({ "asked": "exec", "why": "closed", "request": { "command": "ls" } });
        assert_eq!(line["detail"], detail);
        std::fs::remove_file(&path).unwrap();
        // Without a log the answer is the same.
        assert_eq!(
            Audit::new("src").refuse("exec", "test", json!({}), "closed"),
            "closed"
        );
    }

    #[test]
    fn a_failed_write_is_not_fatal() {
        // Neither the empty path nor a directory can be opened for appending.
        for path in ["", "src"] {
            let audit = Audit::new(path);
            assert!(audit.write("invoke", "test", json!({})).is_err());
            audit.record("invoke", "test", json!({}));
            assert_eq!(audit.path(), Path::new(path));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_log_is_its_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("weapon-audit-own-{}", std::process::id()));
        let mode = || std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let _ = std::fs::remove_file(&path);
        Audit::new(&path).record("invoke", "test", json!({}));
        assert_eq!(mode(), 0o600);
        // One of an older weapon is closed with the next line, and keeps what it holds.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        Audit::new(&path).record("invoke", "test", json!({}));
        assert_eq!(mode(), 0o600);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
        std::fs::remove_file(&path).unwrap();
        // What is no file keeps its mode; weapon would not be allowed to change it.
        let null = Audit::new("/dev/null");
        null.write("invoke", "test", json!({})).unwrap();
        assert!(null.check(None, &|| true).is_err());
    }

    /// On Linux the name of a pipe leads to `pipe:[7]`, which is no place in the file system.
    #[cfg(unix)]
    #[test]
    fn a_pipe_is_a_log_for_as_long_as_it_is_one() {
        use std::io::{BufRead, BufReader};
        use std::os::fd::AsRawFd;
        let (reads, writes) = std::io::pipe().unwrap();
        let audit = Audit::new(format!("/dev/fd/{}", writes.as_raw_fd()));
        let begun = audit.begin(Start::Exec, "test", json!({})).unwrap();
        begun.end(Ending::done());
        drop(writes);
        let lines = BufReader::new(reads).lines().map(Result::unwrap);
        let lines: Vec<String> = lines.collect();
        let told: Vec<Value> = lines.iter().map(|l| l.parse().unwrap()).collect();
        // Its lines cannot be read back, so they have no number, and an end names a hash.
        assert_eq!(
            (&told[0]["action"], &told[0]["n"]),
            (&json!("exec"), &Value::Null)
        );
        assert_eq!(told[1]["of"], chain::hash_of(&lines[0]));
        // A file in its place is not written.
        let path = std::env::temp_dir().join(format!("weapon-audit-pipe-{}", std::process::id()));
        std::fs::write(&path, "").unwrap();
        let why = open_device(&path).unwrap_err().to_string();
        assert!(why.contains("was a device and is a file now"), "{why}");
        std::fs::remove_file(&path).unwrap();
    }

    /// Only its owner may close a file, so a test cannot make one that weapon may not.
    #[cfg(unix)]
    #[test]
    fn a_log_that_stays_open_to_others_is_refused_with_the_reason() {
        let no = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let why = closed(Path::new("/var/log/weapon"), 0o100_660, Err(no)).unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied);
        let why = why.to_string();
        for part in ["mode 660", "somebody else", "audit_log"] {
            assert!(why.contains(part), "{part}: {why}");
        }
        // Whoever asked for a call does not learn where the log is.
        assert!(!why.contains("/var/log"), "{why}");
    }

    /// The operator's own link leads to the log for as long as it was there first.
    #[cfg(unix)]
    #[test]
    fn a_link_planted_after_the_start_is_not_followed() {
        use std::os::unix::fs::symlink;
        let top = std::env::temp_dir().join(format!("weapon-audit-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        for dir in ["logs/deep", "loot/deep"] {
            std::fs::create_dir_all(top.join(dir)).unwrap();
        }
        symlink(top.join("logs"), top.join("mine")).unwrap();
        let audit = Audit::new(top.join("mine/deep/audit.jsonl"));
        let write = || audit.write("invoke", "test", json!({}));
        write().unwrap();
        let real = top.join("logs/deep/audit.jsonl");
        assert_eq!(std::fs::read_to_string(&real).unwrap().lines().count(), 1);
        // The file itself, to one that is there and to one that is not, and then its folder.
        std::fs::remove_file(&real).unwrap();
        for (kept, to) in [
            ("logs/deep/audit.jsonl", "loot/victim"),
            ("logs/deep/audit.jsonl", "loot/none"),
            ("logs/deep", "loot/deep"),
        ] {
            std::fs::write(top.join("loot/victim"), "").unwrap();
            let at = top.join(kept);
            let _ = std::fs::remove_dir(&at);
            symlink(top.join(to), &at).unwrap();
            let why = write().unwrap_err().to_string();
            assert!(why.contains("a link was put on the way"), "{why}");
            // The system refuses the last step by itself too.
            assert!(open(&at).is_err(), "{kept}");
            std::fs::remove_file(&at).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(top.join("loot/victim")).unwrap(),
            ""
        );
        assert!(!top.join("loot/none").exists());
        assert_eq!(std::fs::read_dir(top.join("loot/deep")).unwrap().count(), 0);
        // Without the link the log goes on, in a folder that is made again.
        write().unwrap();
        assert!(real.exists());
        std::fs::remove_dir_all(&top).unwrap();
    }

    #[test]
    fn records_written_at_once_never_share_a_line() {
        let path = std::env::temp_dir().join(format!("weapon-audit-many-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let audit = Audit::new(&path);
        std::thread::scope(|all| {
            for _ in 0..16 {
                all.spawn(|| (0..100).for_each(|i| audit.record("invoke", "test", json!(i))));
            }
        });
        let text = std::fs::read_to_string(&path).unwrap();
        let whole = |l: &str| serde_json::from_str::<serde_json::Value>(l).is_ok();
        assert_eq!(text.lines().filter(|l| whole(l)).count(), 1600);
        assert_eq!(text.lines().count(), 1600);
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.state, told.lines), (chain::State::Whole, 1600));
        std::fs::remove_file(&path).unwrap();
    }

    fn fresh(name: &str) -> (PathBuf, Audit) {
        let path = std::env::temp_dir().join(format!("weapon-audit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let audit = Audit::new(&path);
        (path, audit)
    }

    fn lines(path: &Path) -> Vec<Value> {
        let text = std::fs::read_to_string(path).unwrap();
        text.lines().map(|l| l.parse().unwrap()).collect()
    }

    #[test]
    fn every_beginning_gets_an_end_that_names_it() {
        let (path, audit) = fresh("ends");
        let begin = || {
            audit
                .begin(Start::Exec, "test", json!({ "command": "x" }))
                .unwrap()
        };
        let ran = |exit| {
            move |_: &Programs| {
                Ok(InvokeResult {
                    exit,
                    stdout: "s3cret".into(),
                    stderr: String::new(),
                    duration_ms: 0,
                })
            }
        };
        begin().around(ran(Some(3))).unwrap();
        begin().around(ran(None)).unwrap();
        let lost = std::io::Error::new(ErrorKind::NotFound, "s3cret");
        assert!(begin().around(|_| Err(lost.into())).is_err());
        assert!(begin().around(|_| anyhow::bail!("s3cret")).is_err());
        begin().end(Ending::done().cut(true));
        let flow = audit.begin(Start::Flow, "test", json!({})).unwrap();
        let said = json!({ "event": "failed", "why": "s3cret", "left": 2, "steps": ["s3cret"] });
        flow.end(Ending::told(&said).job("j"));
        // One whose process is killed has none.
        std::mem::forget(begin());
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.open.count, told.open.first[0].n), (1, 13));
        assert_eq!(told.stray.count, 0);
        let hashes: Vec<Value> = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(|line| chain::hash_of(line).into())
            .collect();
        let mut all = lines(&path);
        for (at, wanted) in [
            json!({ "exit": 3 }),
            json!({ "error": "ended by a signal" }),
            json!({ "error": "entity not found" }),
            json!({ "error": "failed" }),
            json!({ "cut": true }),
            json!({ "error": "failed", "left": 2, "job": "j" }),
        ]
        .into_iter()
        .enumerate()
        {
            let end = &mut all[2 * at + 1];
            let detail = end["detail"].as_object_mut().unwrap();
            assert!(detail.remove("ms").unwrap().is_u64());
            assert_eq!((&end["detail"], &end["of"]), (&wanted, &hashes[2 * at]));
            assert_eq!(end["action"], if at == 5 { "flow.end" } else { "end" });
        }
        // Neither the output nor the text of an error.
        assert!(!std::fs::read_to_string(&path).unwrap().contains("s3cret"));
        std::fs::remove_file(&path).unwrap();
        // A stop begins also where nothing can be written.
        let begun = Audit::new("src").begin_anyway(Start::Call, "test", json!({}));
        assert_eq!(begun.line(), &Value::Null);
        begun.end(Ending::failed("lost"));
        assert!(Audit::new("src")
            .begin(Start::Call, "test", json!({}))
            .is_err());
    }

    /// A line in the shell of the system.
    fn shell(line: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", line]);
        command
    }

    /// Every beginning has its end when a server was told to stop: of a program that obeys, of one that does
    /// not, with what it started, and of something that weapon cannot end.
    #[cfg(unix)]
    #[test]
    fn a_server_that_stops_ends_what_runs_and_writes_a_line_for_each() {
        let (path, audit) = fresh("leave");
        let audit = audit.serving();
        let on = |n: usize| path.with_extension(format!("on{n}"));
        let ran: Vec<_> = ["", "trap '' TERM; "]
            .into_iter()
            .enumerate()
            .map(|(n, first)| {
                let begun = audit.begin(Start::Exec, "test", json!(n)).unwrap();
                let line = format!("{first}sleep 300 & touch {:?}; wait; sleep 300", on(n));
                std::thread::spawn(move || {
                    begun.around(|with| {
                        let out = with.output(&mut shell(&line))?;
                        Ok(InvokeResult {
                            exit: out.status.code(),
                            stdout: String::new(),
                            stderr: String::new(),
                            duration_ms: 0,
                        })
                    })
                })
            })
            .collect();
        for n in 0..2 {
            while !on(n).exists() {
                std::thread::yield_now();
            }
            std::fs::remove_file(on(n)).unwrap();
        }
        let neighbour = audit.begin(Start::Call, "test", json!({})).unwrap();
        assert!(!audit.idle());
        audit.leave();
        assert!(audit.idle());
        for one in ran {
            assert_eq!(one.join().unwrap().unwrap().exit, None, "a signal ended it");
        }
        let why = audit.begin(Start::Exec, "test", json!({})).unwrap_err();
        assert!(why.to_string().contains("weapon is stopping"), "{why}");
        let late = Programs(audit.running.clone()).output(&mut shell("true"));
        assert!(late.is_err(), "nothing starts any more");
        // Its end is there. When the answer comes after all, no second one is written.
        neighbour.end(Ending::done());
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.lines, told.open.count, told.stray.count), (6, 0, 0));
        let log = std::fs::read_to_string(&path).unwrap();
        assert_eq!(log.matches("weapon was stopped").count(), 1, "{log}");
        assert_eq!(log.matches("ended by a signal").count(), 2, "{log}");
        std::fs::remove_file(&path).unwrap();
    }

    /// What a server started may not hear that weapon stops: the program that was asked to end is gone, and
    /// its child goes on with an output of its own.
    #[cfg(unix)]
    #[test]
    fn a_child_that_does_not_hear_the_stop_is_ended_with_its_parent() {
        let (path, audit) = fresh("orphan");
        let audit = audit.serving();
        let (pid, on) = (path.with_extension("pid"), path.with_extension("on"));
        let line = format!(
            "(trap '' TERM; echo > {on:?}; while :; do sleep 0.1; done) >/dev/null 2>&1 & echo $! > {pid:?}; wait"
        );
        let begun = audit.begin(Start::Exec, "test", json!({})).unwrap();
        let ran = std::thread::spawn(move || {
            begun.around(|with| {
                with.output(&mut shell(&line))?;
                anyhow::bail!("over")
            })
        });
        while !on.exists() || !pid.exists() {
            std::thread::yield_now();
        }
        audit.leave();
        assert!(ran.join().unwrap().is_err());
        let child = std::fs::read_to_string(&pid).unwrap();
        // It is dead, or it waits for its new parent to notice.
        let gone = shell(&format!("ps -o stat= -p {} | grep -v Z", child.trim())).output();
        assert_eq!(String::from_utf8(gone.unwrap().stdout).unwrap(), "");
        for file in [path, pid, on] {
            std::fs::remove_file(file).unwrap();
        }
    }

    /// Another process holds the log for longer than an end waits.
    #[test]
    fn an_end_that_the_log_did_not_take_is_written_before_the_next_line() {
        let (path, audit) = fresh("late");
        let begin = |n: usize| audit.begin(Start::Exec, "test", json!(n)).unwrap();
        let begun: Vec<_> = (0..MOST_LATE + 3).map(begin).collect();
        let last = begin(MOST_LATE + 3);
        let held = File::open(&path).unwrap();
        held.lock().unwrap();
        for one in &begun {
            one.tell(Ending::done(), Duration::ZERO);
        }
        assert!(audit.write("note", "test", json!({})).is_err());
        held.unlock().unwrap();
        audit.record("note", "test", json!("next"));
        let all = lines(&path);
        let ends = &all[begun.len() + 1..];
        assert_eq!(ends.len(), MOST_LATE + 1);
        assert!(ends[..MOST_LATE]
            .iter()
            .all(|e| e["detail"]["late"] == true));
        assert_eq!(ends[0]["detail"]["ends_lost"], 3);
        assert_eq!(ends[1]["detail"]["ends_lost"], Value::Null);
        assert_eq!(ends[MOST_LATE]["detail"], "next");
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.state, told.open.count), (chain::State::Whole, 4));
        // A server that stops writes them as well.
        held.lock().unwrap();
        last.tell(Ending::done(), Duration::ZERO);
        held.unlock().unwrap();
        audit.leave();
        assert_eq!(audit.check(None, &|| true).unwrap().open.count, 3);
        std::fs::remove_file(&path).unwrap();
    }

    /// A pipe that nobody reads, or that is full, holds a call up for a moment and not for ever, and what
    /// it takes are whole lines.
    #[cfg(unix)]
    #[test]
    fn a_pipe_without_a_reader_is_given_up() {
        let (path, _) = fresh("fifo");
        let made = Command::new("mkfifo").arg(&path).status().unwrap();
        assert!(made.success());
        let audit = Audit::new(&path);
        let why = audit
            .try_put("exec", "test", json!({}), None, Instant::now())
            .unwrap_err();
        assert!(why.to_string().contains("nobody reads"), "{why}");
        let mut options = std::fs::OpenOptions::new();
        let options = std::os::unix::fs::OpenOptionsExt::custom_flags(
            options.read(true),
            rustix::fs::OFlags::NONBLOCK.bits() as i32,
        );
        let mut reads = options.open(&path).unwrap();
        let mut wrote = 0;
        let full = loop {
            match audit.try_put("exec", "test", json!(wrote), None, Instant::now()) {
                Ok(_) => wrote += 1,
                Err(why) => break why.to_string(),
            }
        };
        assert!(wrote > 0 && full.contains("nobody reads"), "{full}");
        let mut text = Vec::new();
        // It says that there is no more for now, or that nobody writes any more.
        let _ = reads.read_to_end(&mut text);
        let text = String::from_utf8(text).unwrap();
        let read: Vec<Value> = text.lines().map(|l| l.parse().unwrap()).collect();
        assert_eq!(read.len(), wrote);
        std::fs::remove_file(&path).unwrap();
    }

    /// Several processes may write to one pipe, and it keeps only short lines apart.
    #[cfg(unix)]
    #[test]
    fn a_line_that_a_pipe_would_mix_is_refused_before_the_call_and_an_end_is_shortened() {
        use std::os::fd::AsRawFd;
        let (mut reads, writes) = std::io::pipe().unwrap();
        let audit = Audit::new(format!("/dev/fd/{}", writes.as_raw_fd()));
        let odd = "\u{1b}".repeat(AT_ONCE);
        let why = audit.begin(Start::Exec, &odd, json!({})).unwrap_err();
        let most = format!("holds at most {AT_ONCE} bytes");
        assert!(why.to_string().contains(&most), "{why}");
        audit.refuse(
            "exec",
            "test",
            json!({ "command": odd }),
            "no".repeat(AT_ONCE),
        );
        let begun = audit.begin(Start::Flow, "test", json!({})).unwrap();
        let of = begun.line().clone();
        begun.end(Ending::failed("stopped").job(&"j".repeat(AT_ONCE)));
        drop(writes);
        let mut text = String::new();
        reads.read_to_string(&mut text).unwrap();
        assert!(text.lines().all(|line| line.len() < AT_ONCE), "{text}");
        let all: Vec<Value> = text.lines().map(|l| l.parse().unwrap()).collect();
        let actions: Vec<_> = all.iter().map(|l| l["action"].as_str().unwrap()).collect();
        assert_eq!(actions, ["refused", "refused", "flow.start", "flow.end"]);
        assert!(all[0]["detail"]["request"]["bytes"].as_u64() > Some(AT_ONCE as u64));
        assert_eq!(all[1]["detail"]["why"], "no".repeat(SHORT[0] / 2));
        assert_eq!(
            all[3]["detail"],
            json!({ "shortened": true, "error": "stopped" })
        );
        assert_eq!(all[3]["of"], of);
    }

    /// The end of a line that just fits has no room for the word that it is late.
    #[cfg(unix)]
    #[test]
    fn a_late_end_that_has_no_room_for_that_word_goes_without() {
        use std::os::fd::AsRawFd;
        let (mut reads, writes) = std::io::pipe().unwrap();
        let audit = Audit::new(format!("/dev/fd/{}", writes.as_raw_fd()));
        let end = |job: usize| json!({ "job": "j".repeat(job) });
        let of = json!("f".repeat(64));
        let room = AT_ONCE
            - text(json!({ "action": "end", "caller": "test", "detail": end(0),
            "salt": "s".repeat(32), "of": of }))
            .unwrap()
            .len();
        // The time has as many digits as the clock gives it.
        audit.keep(("end".into(), "test".into(), end(room - 9), of));
        audit.late().lost = 2;
        audit.catch_up(Instant::now() + PATIENCE);
        let left = audit.late().ends.len();
        assert_eq!((left, audit.late().lost), (0, 2));
        drop(writes);
        let mut text = String::new();
        reads.read_to_string(&mut text).unwrap();
        let told: Value = text.parse().unwrap();
        assert_eq!(told["detail"], end(room - 9));
    }

    /// One that weapon was given, such as /dev/stderr on macOS, would wait in the write itself.
    #[cfg(unix)]
    #[test]
    fn a_pipe_that_waits_gets_what_fits_and_says_when_it_is_full() {
        let (reads, writes) = std::io::pipe().unwrap();
        let writes = File::from(std::os::fd::OwnedFd::from(writes));
        let asked = (takes(&writes, 2 * AT_ONCE), takes(&writes, 7));
        assert_eq!(asked, (AT_ONCE, 7));
        let long = vec![b'x'; 4 << 20];
        let why = push(&writes, &long, Instant::now(), "full").unwrap_err();
        assert_eq!((why.to_string(), takes(&writes, 7)), ("full".into(), 0));
        drop(reads);
        // Another test may start a program, which holds a copy of the other end for a moment.
        let why = push(&writes, &long, Instant::now() + PATIENCE, "full").unwrap_err();
        assert_eq!(why.kind(), ErrorKind::BrokenPipe);
    }

    /// Whoever moves the log away under its lock finds nothing in it later that came after.
    #[cfg(unix)]
    #[test]
    fn a_log_that_was_moved_away_gets_no_line_any_more() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (path, audit) = fresh("moved");
        audit.record("invoke", "test", json!({}));
        let done = Arc::new(AtomicBool::new(false));
        let writers: Vec<_> = (0..3)
            .map(|_| {
                let (audit, done) = (audit.clone(), done.clone());
                std::thread::spawn(move || {
                    let mut wrote = 0;
                    while !done.load(Ordering::Relaxed) {
                        audit.write("invoke", "test", json!({})).unwrap();
                        wrote += 1;
                    }
                    wrote
                })
            })
            .collect();
        let mut moved = Vec::new();
        for n in 0..100 {
            let far = Instant::now() + 10 * PATIENCE;
            let held = hold(open(&path).unwrap(), File::try_lock, far, &|| true).unwrap();
            // The writers loop without a pause, so within this time they have opened the file and wait for
            // its lock. Moved at once, it may be a file that nobody has open, and no writer has to notice.
            std::thread::sleep(Duration::from_millis(5));
            let to = path.with_extension(format!("moved{n}"));
            std::fs::rename(&path, &to).unwrap();
            assert!(!stands(&held.0, &path).unwrap());
            moved.push((to, held.0.metadata().unwrap().len()));
        }
        done.store(true, Ordering::Relaxed);
        let wrote: usize = writers.into_iter().map(|w| w.join().unwrap()).sum();
        audit.write("invoke", "test", json!({})).unwrap();
        let mut found = lines(&path).len();
        for (to, long) in moved {
            assert_eq!(std::fs::metadata(&to).unwrap().len(), long);
            found += std::fs::read_to_string(&to).unwrap().lines().count();
            std::fs::remove_file(to).unwrap();
        }
        assert_eq!(found, wrote + 2);
        assert!(stands(&File::open(&path).unwrap(), &path.join("x")).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    /// A terminal takes some characters for commands that JSON leaves as they are.
    #[test]
    fn a_line_holds_no_character_that_a_terminal_obeys() {
        let (path, audit) = fresh("c1");
        let asked = json!("a\u{9b}31m\u{7f}\u{85}\u{1b}b\u{a0}é");
        audit.write("invoke", "test", asked.clone()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let obeyed = |c: char| c.is_control() && c != '\n';
        assert!(!text.contains(obeyed), "{text:?}");
        assert_eq!(lines(&path)[0]["detail"], asked);
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!(told.state, chain::State::Whole);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_second_check_at_the_same_time_is_told_that_one_runs() {
        let (path, audit) = fresh("one");
        audit.record("invoke", "test", json!({}));
        let (second, why) = (audit.clone(), std::cell::OnceCell::new());
        let asks = || {
            why.get_or_init(|| second.check(None, &|| true).unwrap_err().to_string());
            true
        };
        assert_eq!(audit.check(None, &asks).unwrap().lines, 1);
        assert!(why.get().unwrap().contains("another reading"), "{why:?}");
        assert!(audit.check(None, &|| true).is_ok(), "it is over now");
        std::fs::remove_file(&path).unwrap();
    }

    /// Its caller unwinds and nobody says how it ended.
    #[test]
    fn a_panic_leaves_an_end_too() {
        let (path, audit) = fresh("panic");
        let begun = audit.begin(Start::Arsenal, "test", json!({})).unwrap();
        let ran = std::thread::spawn(|| begun.around(|_| panic!("s3cret"))).join();
        assert!(ran.is_err());
        drop(audit.begin(Start::Exec, "test", json!({})).unwrap());
        let all = lines(&path);
        assert_eq!(all[1]["action"], "arsenal.end");
        assert_eq!(all[1]["detail"]["error"], "weapon panicked");
        assert_eq!(all[3]["detail"]["error"], "nobody told how it ended");
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.open.count, told.stray.count), (0, 0));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("s3cret"));
        std::fs::remove_file(&path).unwrap();
    }

    /// What a reader was told may hold the words of a scanner. The log keeps numbers and its own words.
    #[test]
    fn an_end_keeps_no_text_of_others() {
        for (told, kept) in [
            (
                json!({ "event": "exited", "code": 4 }),
                json!({ "exit": 4 }),
            ),
            (
                json!({ "event": "exited", "code": null }),
                json!({ "error": "ended by a signal" }),
            ),
            (
                json!({ "event": "failed", "why": "stopped, x" }),
                json!({ "error": "stopped" }),
            ),
            (
                json!({ "event": "failed", "why": "stopped, its time is over; x" }),
                json!({ "error": "stopped, its time is over" }),
            ),
            (
                json!({ "type": "followed", "state": "x", "records": 8, "partial": false, "id": "x" }),
                json!({ "records": 8, "partial": false }),
            ),
            (
                json!({ "type": "error", "message": "x", "cursor": 3 }),
                json!({ "error": "failed", "cursor": 3 }),
            ),
            (json!("x"), json!({ "error": "failed" })),
        ] {
            assert_eq!(json!(Ending::told(&told)), kept, "{told}");
        }
        let how = Ending::told(&json!({ "event": "failed" })).because("the guard was killed");
        assert_eq!(json!(how), json!({ "error": "the guard was killed" }));
    }

    /// A caller who learns the hash of a line, its number, action and time cannot try out its detail.
    #[test]
    fn the_hash_of_a_line_does_not_give_away_what_stands_in_it() {
        let (path, audit) = fresh("salt");
        let begin = || {
            audit
                .begin(Start::Exec, "test", json!({ "pin": 4711 }))
                .unwrap()
        };
        std::mem::forget((begin(), begin()));
        let all = lines(&path);
        let salt = |at: usize| all[at]["salt"].as_str().unwrap().to_string();
        // Nothing that counts or that a process keeps: two of 32 random digits are alike in about two places.
        let many: Vec<String> = (0..20)
            .map(|_| super::salt().unwrap())
            .chain([salt(0), salt(1)])
            .collect();
        for (at, one) in many.iter().enumerate() {
            assert_eq!(one.len(), 32);
            for other in &many[..at] {
                let alike = one
                    .bytes()
                    .zip(other.bytes())
                    .filter(|(a, b)| a == b)
                    .count();
                assert!(alike < 16, "{one} {other}");
            }
        }
        let told = json!(audit.check(None, &|| true).unwrap()).to_string();
        assert!(!told.contains(&salt(0)) && !told.contains(&salt(1)) && !told.contains("pin"));
        // All that the answer lacks, the detail guessed right, and still another hash.
        let mut guess = all[1].clone();
        guess.as_object_mut().unwrap().remove("salt");
        assert!(!told.contains(&chain::hash_of(&guess.to_string())));
        assert!(told.contains(&chain::hash_of(&all[1].to_string())));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_log_from_before_the_chain_goes_on_and_a_cut_line_holds_nothing_up() {
        let (path, audit) = fresh("old");
        // More than one look back, and a line that a crash cut.
        let old = format!(
            "{{\"action\":\"exec\",\"detail\":\"{}\"}}\n",
            "x".repeat(20_000)
        );
        std::fs::write(&path, format!("{old}{{\"act")).unwrap();
        audit.record("invoke", "test", json!({}));
        audit.record("invoke", "test", json!({}));
        let text = std::fs::read_to_string(&path).unwrap();
        let all: Vec<&str> = text.split_inclusive('\n').collect();
        let read = |at: usize| all[at].parse::<Value>().unwrap();
        // The next line answers for the last one that can be read and for the cut one after it.
        let before = format!("{old}{{\"act\n");
        assert_eq!((all[1], &read(2)["n"]), ("{\"act\n", &json!(1)));
        assert_eq!(read(2)["prev"], crate::library::hash(before.as_bytes()));
        assert_eq!(read(3)["prev"], chain::hash_of(all[2]));
        assert_eq!(read(3)["n"], 2);
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.state, told.before), (chain::State::Whole, 2));
        assert_eq!((told.cut.count, told.cut.lines), (1, vec![2]));
        // A log whose last line is not found begins a new chain, and the check says so.
        let file = File::open(&path).unwrap();
        let near = |far| tail(&file, far).unwrap().0.next().n;
        assert_eq!(near(FAR), 3);
        std::fs::write(&path, format!("{}{}", all[2], "x".repeat(20_000))).unwrap();
        let file = File::open(&path).unwrap();
        assert_eq!(tail(&file, NEAR).unwrap().0.next(), Last::default().next());
        assert_eq!(tail(&file, FAR).unwrap().0.next().n, 2);
        // Where no line can be read, the first one answers for all that stands there.
        std::fs::write(&path, "hello\n\nw").unwrap();
        audit.record("invoke", "test", json!({}));
        let text = std::fs::read_to_string(&path).unwrap();
        let first: Value = text.lines().last().unwrap().parse().unwrap();
        assert_eq!(first["prev"], crate::library::hash(b"hello\n\nw\n"));
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.state, told.cut.count), (chain::State::Whole, 3));
        std::fs::write(&path, text.replace("hello", "hallo")).unwrap();
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!(
            (told.state, told.breaks.first[0].line),
            (chain::State::Broken, 4)
        );
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_line_that_is_too_long_is_refused_and_the_refusal_is_told_without_it() {
        let (path, audit) = fresh("long");
        let long = json!("x".repeat(MOST_LINE));
        let why = audit.write("invoke", "test", long.clone()).unwrap_err();
        assert_eq!(why.kind(), ErrorKind::FileTooLarge);
        assert_eq!(audit.refuse("invoke", "test", long, "closed"), "closed");
        audit.refuse("invoke", "test", json!({}), "x".repeat(MOST_LINE));
        let all = lines(&path);
        assert_eq!((all.len(), &all[2]["n"]), (3, &json!(3)));
        // The call left a refusal with its length, and so did the refusal with its own reason.
        let bytes = |at: usize| all[at]["detail"]["request"]["bytes"].as_u64().unwrap();
        assert!(bytes(0) > MOST_LINE as u64 && bytes(1) > MOST_LINE as u64);
        let told = |at: usize| {
            (
                all[at]["action"].clone(),
                all[at]["detail"]["asked"].clone(),
            )
        };
        assert_eq!(told(0), ("refused".into(), "invoke".into()));
        let why = |at: usize| all[at]["detail"]["why"].to_string();
        assert!(why(0).contains("holds at most"), "{}", why(0));
        assert_eq!(all[1]["detail"]["why"], "closed");
        assert_eq!(all[2]["detail"]["why"].as_str().unwrap().len(), MOST_WHY);
        std::fs::remove_file(&path).unwrap();
        // Nothing of that stops weapon where nothing can be written.
        let deaf = Audit::new("src");
        assert!(deaf
            .write("invoke", "test", json!("x".repeat(MOST_LINE)))
            .is_err());
    }

    #[test]
    fn a_log_that_cannot_be_locked_says_what_to_do() {
        let file = || File::open("Cargo.toml").unwrap();
        let soon = Instant::now();
        let no: Try = |_| Err(TryLockError::Error(ErrorKind::Unsupported.into()));
        let why = hold(file(), no, soon, &|| true).err().unwrap();
        assert_eq!(why.kind(), ErrorKind::Unsupported);
        assert!(why.to_string().contains("`audit_log`"), "{why}");
        // Nor is it waited for when nobody wants the answer.
        let held: Try = |_| Err(TryLockError::WouldBlock);
        let why = hold(file(), held, soon + PATIENCE, &|| false)
            .err()
            .unwrap();
        assert_eq!(why.to_string(), chain::ALONE);
    }

    #[test]
    fn only_a_file_can_be_checked() {
        let why = |at: &str| Audit::new(at).check(None, &|| true).unwrap_err();
        assert!(why("src").to_string().contains("no file"));
        assert_eq!(why("src/none").kind(), ErrorKind::NotFound);
    }

    /// What the tests below do in a process of their own, which is this test once more.
    const PART: &str = "WEAPON_TEST_LOG_PART";

    fn process(part: &str, log: &Path) -> std::process::Command {
        let mut again = std::process::Command::new(std::env::current_exe().unwrap());
        again.args([
            "--exact",
            "--nocapture",
            "audit::tests::a_part_of_another_process",
        ]);
        again.env(PART, part).env("WEAPON_TEST_LOG", log);
        again
    }

    #[test]
    fn a_part_of_another_process() {
        let part = std::env::var(PART).unwrap_or_default();
        let log = std::env::var_os("WEAPON_TEST_LOG").unwrap_or_default();
        if part == "write" {
            let audit = Audit::new(log);
            for i in 0..100 {
                let begun = audit.begin(Start::Invoke, "test", json!(i)).unwrap();
                begun.end(Ending::done());
            }
        } else if part == "hold" {
            let file = open(Path::new(&log)).unwrap();
            let held = hold(file, File::try_lock, Instant::now() + PATIENCE, &|| true).unwrap();
            // Half a line, and then it is killed.
            let _ = (&held.0)
                .write_all(b"{\"action\":\"inv")
                .map(|()| println!("\nheld"));
            let _ = std::io::stdin().read(&mut [0]);
        }
    }

    #[test]
    fn the_chain_is_whole_when_processes_write_at_once() {
        let (path, audit) = fresh("processes");
        let all: Vec<_> = (0..6)
            .map(|_| {
                process("write", &path)
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut one in all {
            assert!(one.wait().unwrap().success());
        }
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.state, told.lines), (chain::State::Whole, 1200));
        assert_eq!((told.cut.count, told.open.count), (0, 0));
        assert_eq!((told.stray.count, told.back.count), (0, 0));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_process_that_is_killed_with_the_lock_leaves_it_free() {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;
        let (path, audit) = fresh("killed");
        audit.record("invoke", "test", json!({}));
        let mut other = process("hold", &path);
        let mut other = other
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut told = BufReader::new(other.stdout.take().unwrap()).lines();
        assert!(told.any(|line| line.unwrap() == "held"));
        // While it lives nobody else writes, and a stop does not wait for long.
        audit.record_and_go("arsenal.stop", "test", json!({}));
        let begun = audit.begin_anyway(Start::Call, "test", json!({}));
        assert_eq!(begun.line(), &Value::Null);
        let file = File::open(&path).unwrap();
        let why = hold(file, File::try_lock, Instant::now(), &|| true)
            .err()
            .unwrap();
        assert!(why.to_string().contains("another process holds"), "{why}");
        other.kill().unwrap();
        other.wait().unwrap();
        audit.write("invoke", "test", json!({})).unwrap();
        let told = audit.check(None, &|| true).unwrap();
        assert_eq!((told.state, told.lines), (chain::State::Whole, 3));
        assert_eq!(told.cut.lines, [2]);
        std::fs::remove_file(&path).unwrap();
        // One that ends by itself frees it the same way.
        let gone = process("hold", &path).stdin(Stdio::null()).output();
        assert!(gone.unwrap().status.success());
        audit.write("invoke", "test", json!({})).unwrap();
        assert_eq!(audit.check(None, &|| true).unwrap().cut.lines, [1]);
        std::fs::remove_file(&path).unwrap();
    }

    /// A thread waits for its turn no longer than it may, and one that panicked is no reason to.
    #[test]
    fn a_turn_ends_with_its_time_and_outlives_a_panic() {
        let of = Mutex::new(1);
        let held = of.lock().unwrap();
        assert!(turn(&of, Instant::now(), "it is held").is_err());
        drop(held);
        let panics = || {
            let _held = of.lock().unwrap();
            panic!("on purpose");
        };
        assert!(std::thread::scope(|s| s.spawn(panics).join()).is_err());
        assert_eq!(*turn(&of, Instant::now(), "it is held").unwrap(), 1);
    }
}
