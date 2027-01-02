//! A joined server that weapon starts by a command, and asks over its standard input and output: one
//! JSON text a line, as MCP says for such servers.
//!
//! It is one more [`Transport`] and judges nothing: [`crate::remote`] has decided before the question
//! comes here. What this file holds is the program itself. Everybody who asks through one
//! configuration shares one process ([`Programs`]). It starts at the first question, gets the
//! variables its entry names and no others, and its output is bounded.
//!
//! A caller who leaves ends its own question and nothing else: the start goes on without it, and a
//! program that still says something is left to those who have work there ([`Talk::verdict`]).
//!
//! A second process, the watcher, leads the group that the program is put into, and waits for the end
//! of a pipe that only weapon holds. However weapon ends, the pipe ends with it, and the watcher ends
//! the group. While weapon runs, it ends the program itself. The watcher is reaped last, so until then
//! the number of the group belongs to nobody else.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::Builder;
use std::time::{Duration, Instant};

use rustix::io::{retry_on_intr, Errno};
use rustix::process::{kill_process, kill_process_group, test_kill_process_group};
use rustix::process::{waitid, Pid, Signal, WaitId, WaitIdOptions};
use serde_json::{json, Value};

use crate::audit::{Audit, Begun, Ending, Start as Starting};
use crate::config::RemoteMcp;
use crate::federation::lies_in;
use crate::guard::{Guard, Verdict};
use crate::transport::{outcome, Clock, Transport, MAX_REPLY};

/// How often one program is started within [`WINDOW_MINUTES`].
pub const STARTS: usize = 5;
/// The time that [`STARTS`] counts in.
pub const WINDOW_MINUTES: u64 = 10;
/// The most lines within [`WHILE`] that answer nobody. Their bytes are bounded too, by [`MAX_REPLY`].
pub const MOST_LINES: u64 = 10_000;
/// The time those are counted in. A server that tells of its work now and then may do so for ever.
const WHILE: Duration = Duration::from_secs(60);
/// The number of a `ping` among the lines that wait. No question gets so far.
const PING: u64 = u64::MAX;
/// The most lines that wait until the program reads them.
const MOST_UNREAD: usize = 1024;
/// The most bytes that wait so, a few times the largest request that `weapon serve` takes.
pub const MOST_UNREAD_BYTES: usize = 8 << 20;
/// How much is written at once. Each piece that the program took shows that it reads.
const PIECE: usize = 64 * 1024;
/// What is kept of its error output, in bytes.
const LAST_WORDS: usize = 2048;
/// How long the rest of the output is read after the program ended.
const REST: Duration = Duration::from_secs(1);
/// How long a killed group may take to go. The system reaps what the program left behind, and a busy one
/// takes its time.
const FADE: Duration = Duration::from_secs(5);
/// How long the group has to end by itself. The watcher has the same.
const POLITE: Duration = Duration::from_secs(2);
/// How long weapon waits for the end of its programs when it ends itself: as long as the end of one that
/// heeds nothing and leaves something behind can take.
const PARTING: Duration = Duration::from_secs(9);
/// Who asked, in the log, when it was the server.
const SERVER: &str = "joined server";
/// One start at a time. Where a system cannot open a pipe and keep it from other programs in one step,
/// such as macOS, a program started meanwhile would get an end of it, and this one would not see it
/// close.
static ONE_START: Mutex<()> = Mutex::new(());
/// Why a program ends that did nothing wrong.
const NO_MORE: &str = "weapon needs it no more";

/// What the watcher does when its input ends, which is when weapon does. Nothing of the configuration
/// is put into this text.
const WATCH: &str = "trap '' TERM INT HUP; read -r _; kill -TERM 0; /bin/sleep 2; kill -KILL 0";

/// The programs of one configuration, shared by its copies. The last copy that goes ends them.
#[derive(Clone, Default)]
pub struct Programs(Arc<Mutex<All>>);

#[derive(Default)]
struct All {
    places: BTreeMap<Key, Arc<Place>>,
    /// weapon ends, so nothing starts any more.
    over: bool,
}

/// What makes two entries the same program: the name, the command, the folder and the variables.
type Key = (String, Vec<String>, PathBuf, Vec<String>, Vec<String>);

impl Programs {
    /// The way to the program of this entry. Nothing is started here.
    pub(crate) fn way(
        &self,
        cfg: &RemoteMcp,
        trees: &[PathBuf],
        audit: &Audit,
        caller: &str,
    ) -> Piped {
        let key = (
            cfg.name.clone(),
            cfg.command.clone(),
            cfg.folder.clone(),
            cfg.pass_env.clone(),
            cfg.secret_env.clone(),
        );
        let mut all = held(&self.0);
        let over = all.over;
        let place = all.places.entry(key).or_default().clone();
        drop(all);
        if over {
            place.leave();
        }
        let order = Order {
            cfg: cfg.clone(),
            trees: trees.into(),
            log: Log {
                remote: cfg.name.clone(),
                audit: audit.clone(),
                caller: caller.into(),
                begun: None,
            },
        };
        Piped {
            place,
            clock: Clock::of(cfg),
            order,
            live: None,
            sent: true,
        }
    }

    /// End every program and wait for that, because weapon ends. Each has its line in the log then.
    /// Nothing starts any more. Blocking, for a few seconds at most.
    pub fn end(&self) {
        let mut all = held(&self.0);
        all.over = true;
        let places: Vec<_> = all.places.values().cloned().collect();
        drop(all);
        places.iter().for_each(|place| place.leave());
        let until = Instant::now() + PARTING;
        places.iter().for_each(|place| place.empty(until));
    }
}

impl fmt::Debug for Programs {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let all = held(&self.0);
        f.debug_set()
            .entries(all.places.keys().map(|k| &k.0))
            .finish()
    }
}

/// Wait until something is no longer there, and tell whether that came before `until`.
fn faded(there: impl Fn() -> bool, until: Instant) -> bool {
    while there() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// A lock whose last holder panicked still guards whole values here.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A thread with a name. That the system has none left is an error and no panic.
fn thread(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), String> {
    let made = Builder::new().name(format!("joined-{name}")).spawn(work);
    made.map(drop).map_err(no_thread)
}

fn no_thread(e: std::io::Error) -> String {
    format!("no thread for it: {e}")
}

/// What to start, and whose log tells of it.
#[derive(Clone)]
struct Order {
    cfg: RemoteMcp,
    /// The trees that weapon examines. Nothing in them is taken for the program by its name alone.
    trees: Vec<PathBuf>,
    log: Log,
}

/// Where the end of a program and its refused requests are written.
#[derive(Clone)]
struct Log {
    remote: String,
    audit: Audit,
    caller: String,
    /// The line of the start, once there is one.
    begun: Option<Arc<Begun>>,
}

impl Log {
    /// A start that weapon turned down.
    fn refuse(&self, why: String) -> String {
        let detail = json!({ "remote": self.remote });
        let asked = Starting::Server.action();
        self.audit.refuse(asked, &self.caller, detail, why)
    }

    /// What a caller hears when the reason names a path, a folder or a variable. The operator finds that
    /// in the log and on weapon's error output.
    fn hide(&self, why: String) -> String {
        tracing::warn!(remote = ?self.remote, %why, "a joined program cannot be started");
        format!(
            "the program of `{}` cannot be started; the log of weapon says why",
            self.remote
        )
    }

    /// The end of what `remote.start` told. `left` is the number of its group when something in it
    /// still ran.
    fn over(&self, why: &str, left: Option<i32>) {
        let how = Ending::done()
            .with("remote", &*self.remote)
            .with("why", why)
            .with("group_gone", left.is_none());
        let how = match left {
            Some(group) => how.with("group", group),
            None => how,
        };
        if let Some(begun) = &self.begun {
            begun.over(how);
        }
    }
}

/// A running program, and what it answered to `initialize`, which a server hears once.
type Met = (Arc<Live>, Value);

/// Where the process of one entry is, or was.
struct Place {
    state: Mutex<Starts>,
    changed: Condvar,
    since: Instant,
}

struct Starts {
    /// The bound of the reactor, which `lean/Weapon/Guard.lean` proves.
    guard: Guard,
    /// A thread is starting it. Everybody else waits for that, so two never start two.
    starting: bool,
    /// How the last start went.
    last: Result<Met, String>,
    /// The process that was started last, also when it was not met.
    process: Option<Arc<Live>>,
    /// weapon ends.
    over: bool,
}

impl Default for Place {
    fn default() -> Self {
        let state = Starts {
            guard: Guard::new(0, STARTS, WINDOW_MINUTES * 60_000),
            starting: false,
            last: Err("it was not started".into()),
            process: None,
            over: false,
        };
        Self {
            state: Mutex::new(state),
            changed: Condvar::new(),
            since: Instant::now(),
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.leave();
        self.empty(Instant::now() + PARTING);
    }
}

/// The turn to start a program. However it ends, also by a panic, the next caller may try.
struct Turn(Arc<Place>);

impl Drop for Turn {
    fn drop(&mut self) {
        held(&self.0.state).starting = false;
        self.0.changed.notify_all();
    }
}

impl Place {
    /// Let the program end, and start none any more.
    fn leave(&self) {
        let mut state = held(&self.state);
        state.over = true;
        if let Some(live) = &state.process {
            live.close(NO_MORE);
        }
    }

    /// Wait until nothing starts or runs here.
    fn empty(&self, until: Instant) {
        let left = || until.saturating_duration_since(Instant::now());
        let state = held(&self.state);
        let waited = self
            .changed
            .wait_timeout_while(state, left(), |s| s.starting);
        let state = waited.unwrap_or_else(PoisonError::into_inner).0;
        let process = state.process.clone();
        drop(state);
        process.map(|live| live.buried(left()));
    }

    /// The running program and its greeting. A start has the time of the entry and a thread of its own,
    /// so it goes on when this caller, who waits for `patience`, has left.
    fn meet(
        self: &Arc<Self>,
        order: &Order,
        params: Value,
        patience: Duration,
    ) -> Result<Met, String> {
        let running = |s: &Starts| {
            let met = s.last.as_ref().ok();
            met.filter(|(live, _)| live.closed().is_none()).cloned()
        };
        let mut state = held(&self.state);
        if let Some(met) = running(&state) {
            return Ok(met);
        }
        if !state.starting {
            state.starting = true;
            state.last = Err("its start broke off".into());
            // A thread that is not made gives the turn back, which takes this lock.
            drop(state);
            let (turn, order) = (Turn(self.clone()), order.clone());
            let made = thread("start", move || {
                let told = turn.0.start(&order, params);
                held(&turn.0.state).last = told;
            });
            made?;
            state = held(&self.state);
        }
        let waited = self
            .changed
            .wait_timeout_while(state, patience, |s| s.starting);
        let state = waited.unwrap_or_else(PoisonError::into_inner).0;
        match state.starting {
            true => Err("it is still starting, and goes on with that; ask again".into()),
            false => state.last.clone(),
        }
    }

    fn start(&self, order: &Order, params: Value) -> Result<Met, String> {
        let own = Duration::from_secs(order.cfg.timeout_seconds);
        let until = Instant::now() + own;
        let left = || until.saturating_duration_since(Instant::now());
        // Two of them at once could disturb each other.
        let Order { cfg, log, .. } = order;
        let old = held(&self.state).process.clone();
        let gone = old.map_or(Ok(()), |old| old.gone(left()));
        gone.map_err(|why| log.refuse(why))?;
        let start = Start::of(&order.cfg, &order.trees).map_err(|why| log.hide(log.refuse(why)))?;
        let now = self.since.elapsed().as_millis() as u64;
        self.may_start(now).map_err(|why| log.refuse(why))?;
        let mut env = cfg.pass_env.clone();
        env.extend(cfg.secret_env.clone());
        let detail = json!({ "remote": cfg.name, "program": start.program,
            "arguments": cfg.command.len() - 1, "folder": cfg.folder, "variables": env });
        let begun = log.audit.begin(Starting::Server, &log.caller, detail);
        let begun =
            begun.map_err(|e| format!("not started, the audit log cannot be written: {e}"))?;
        let log = &Log {
            begun: Some(Arc::new(begun)),
            ..log.clone()
        };
        let live = start.go(log.clone(), own).map_err(|why| {
            log.over(&why, None);
            log.hide(why)
        })?;
        self.hold(&live);
        let (hello, _) = live.ask("initialize", params, left());
        let hello = hello.and_then(|hello| outcome("initialize", &hello));
        let hello = hello.inspect_err(|_| live.end("it did not greet"))?;
        live.tell(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        Ok((live, hello))
    }

    /// This one runs here now. weapon may have ended while it started, and then it ends too.
    fn hold(&self, live: &Arc<Live>) {
        let mut state = held(&self.state);
        state.process = Some(live.clone());
        if state.over {
            live.close(NO_MORE);
        }
    }

    /// Whether one more start is allowed, `now` milliseconds after the first question.
    fn may_start(&self, now: u64) -> Result<(), String> {
        let mut state = held(&self.state);
        if state.over {
            return Err("not started, weapon ends".into());
        }
        match state.guard.admit(0, None, now) {
            Verdict::Run => Ok(()),
            _ => Err(format!(
                "it was started {STARTS} times in {WINDOW_MINUTES} minutes and did not stay, so weapon waits; see on weapon's error output what it said last, mend it, and ask again later"
            )),
        }
    }
}

/// Everything a start needs, looked up before the line in the log.
struct Start<'a> {
    program: String,
    cfg: &'a RemoteMcp,
    vars: Vec<(&'a String, OsString)>,
}

/// Whether the program of an entry could be started now. Nothing is started, and the reason names no
/// path and no variable, as for every caller.
pub(crate) fn ready(cfg: &RemoteMcp, trees: &[PathBuf]) -> Result<(), String> {
    let found = Start::of(cfg, trees).map(drop);
    found.map_err(|_| {
        "its program, its folder or a variable it needs is missing or not accepted; the first call says which on weapon's error output".into()
    })
}

impl<'a> Start<'a> {
    fn of(cfg: &'a RemoteMcp, trees: &[PathBuf]) -> Result<Self, String> {
        let own = std::env::var("PATH").unwrap_or_default();
        let program = find(&cfg.command[0], &own)?;
        // The examined tree would choose what runs, under a name the operator trusts.
        let by_name = !cfg.command[0].contains('/');
        if by_name && lies_in(Path::new(&program), trees) {
            return Err(format!(
                "PATH finds `{}` in the folder that weapon examines ({program}); write its whole path into `command` if you mean it",
                cfg.command[0]
            ));
        }
        if !cfg.folder.as_os_str().is_empty() && !cfg.folder.is_dir() {
            return Err(format!(
                "its `folder` {} is not there",
                cfg.folder.display()
            ));
        }
        // A launcher such as `npx` takes programs from the folder it starts in.
        let (none, here) = (cfg.folder.as_os_str().is_empty(), Path::new("."));
        let folder = if none { here } else { &cfg.folder };
        if (none || cfg.folder_left_out) && lies_in(folder, trees) {
            return Err(format!(
                "it would start in {}, which weapon examines, because its entry names no `folder`; write `folder` with the one you mean",
                folder.display()
            ));
        }
        // Nor would it choose what the program itself looks up by its name.
        let path = |all: &OsString| {
            let all = absolute(&all.to_string_lossy());
            let folders = all.split(':');
            let own = folders.filter(|f| !lies_in(Path::new(f), trees));
            own.collect::<Vec<_>>().join(":")
        };
        let value = |name: &'a String| match std::env::var_os(name) {
            Some(value) if name == "PATH" => Ok((name, path(&value).into())),
            Some(value) => Ok((name, value)),
            None => Err(format!(
                "its entry names the variable {name}, which is not set; set it or take it out"
            )),
        };
        let vars = cfg.pass_env.iter().chain(&cfg.secret_env).map(value);
        let vars = vars.collect::<Result<_, _>>()?;
        Ok(Self { program, cfg, vars })
    }

    /// Start the watcher, then the program in its group. weapon may be killed at any moment of this: a
    /// program that is started is in the group already.
    fn go(self, log: Log, own: Duration) -> Result<Arc<Live>, String> {
        let failed = |e| format!("{} cannot be started: {e}", self.program);
        let _one = held(&ONE_START);
        let mut watcher = Command::new("/bin/sh");
        watcher.args(["-c", WATCH]).env_clear().current_dir("/");
        watcher.stdin(Stdio::piped()).stdout(Stdio::null());
        watcher.stderr(Stdio::null()).process_group(0);
        let mut watcher = watcher.spawn().map_err(failed)?;
        let group = watcher.id() as i32;
        let lifeline = watcher.stdin.take().expect("it was asked for");
        let mut command = Command::new(&self.program);
        command.args(&self.cfg.command[1..]);
        let secret = self.vars.iter().skip(self.cfg.pass_env.len());
        let secrets = secret.flat_map(|(_, value)| forms(value)).collect();
        command.env_clear().envs(self.vars);
        if !self.cfg.folder.as_os_str().is_empty() {
            command.current_dir(&self.cfg.folder);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        command.stderr(Stdio::piped()).process_group(group);
        let program = command.spawn().map_err(|e| {
            let _ = watcher.kill();
            let _ = watcher.wait();
            failed(e)
        })?;
        Ok(Live::over(program, watcher, lifeline, (own, secrets), log))
    }
}

/// The absolute entries of a `PATH`. An empty or relative one means the folder weapon was started in,
/// which may be anybody's.
pub fn absolute(path: &str) -> String {
    let entries: Vec<_> = path.split(':').filter(|e| e.starts_with('/')).collect();
    entries.join(":")
}

/// The program under this name: a whole path, or a name in an absolute folder of `path`.
pub(crate) fn find(program: &str, path: &str) -> Result<String, String> {
    let whole = Path::new(program).is_absolute();
    let folders = if whole { "/".into() } else { absolute(path) };
    // A name with a folder in it is no name: the configuration makes a whole path of it.
    let folders = folders
        .split(':')
        .filter(|f| !f.is_empty() && (whole || !program.contains('/')));
    for file in folders.map(|f| Path::new(f).join(program)) {
        if startable(&file)? {
            return Ok(file.display().to_string());
        }
    }
    Err(match whole {
        true => format!("{program} is no program that can be started"),
        false => format!("`{program}` is in no absolute folder of PATH; name the program in full"),
    })
}

/// Whether a file is a program. One that runs as another user is refused.
pub fn startable(file: &Path) -> Result<bool, String> {
    let Ok(about) = std::fs::metadata(file) else {
        return Ok(false);
    };
    let mode = about.permissions().mode();
    if !about.is_file() || mode & 0o111 == 0 {
        return Ok(false);
    }
    if mode & 0o6000 != 0 {
        return Err(format!(
            "{} runs as another user, so weapon could not stop it",
            file.display()
        ));
    }
    Ok(true)
}

/// One process, from its start to its end.
struct Live {
    talk: Mutex<Talk>,
    changed: Condvar,
    /// The `timeout_seconds` of the entry, whatever a single caller waits.
    own: Duration,
    program: Pid,
    group: Pid,
    /// The values of its `secret_env`, which are taken out of what is told of its error output.
    secrets: Vec<Vec<u8>>,
}

/// A question whether the program lives.
struct Ping {
    /// When the program was given the whole of it. Before that its silence says nothing.
    sent: Option<Instant>,
    /// The time it has at most, once its own is over.
    last: Option<Instant>,
}

#[derive(Default)]
struct Talk {
    /// The questions without an answer, by their number, and when each was asked.
    waiting: BTreeMap<u64, (Sender<Value>, Instant)>,
    asked: u64,
    /// How many lines and bytes came that answer nobody, and since when they are counted.
    idle: Option<(Instant, u64, u64)>,
    /// The lines the program has not taken yet, with the number of a question or 0.
    unread: VecDeque<(u64, String)>,
    unread_bytes: usize,
    /// Since when the program has not taken the piece that is offered to it.
    offered: Option<Instant>,
    ping: Option<Ping>,
    /// Held until the program is reaped. When weapon is gone the watcher sees its end.
    lifeline: Option<ChildStdin>,
    /// Why it is asked nothing any more.
    why: Option<String>,
    /// weapon has killed the group, so the end of the watcher says nothing.
    killed: bool,
    /// The program is reaped, so its number may belong to another.
    reaped: bool,
    /// The end of its error output, and whether something came before it.
    words: Vec<u8>,
    cut: bool,
    /// The requests of the server that the log holds already.
    noted: BTreeSet<&'static str>,
    /// It has ended, and whether nothing of its group was left.
    gone: Option<bool>,
}

impl Talk {
    /// Whether the program is dead at this time, or when to look again. A question that ran out of time
    /// says little, so the program is asked with a `ping`. It is dead when it said nothing at all for its
    /// own time after that. The questions that are younger then still have theirs, but not those that
    /// come later, or a busy weapon would never let a dead program go. One that took no piece of what
    /// it is told for that long is dead too.
    fn verdict(&mut self, now: Instant, own: Duration) -> Result<Option<Instant>, &'static str> {
        let reads = self.offered.map(|since| since + own);
        if reads.is_some_and(|until| now >= until) {
            return Err("it read nothing in the time of a question");
        }
        let Some(Ping {
            sent: Some(since),
            last,
        }) = &mut self.ping
        else {
            return Ok(reads);
        };
        let mut until = last.unwrap_or(*since + own);
        if now >= until && last.is_none() {
            let asked = self.waiting.values().map(|(_, asked)| *asked + own);
            until = asked.max().unwrap_or(now);
            *last = Some(until);
        }
        if now >= until {
            return Err("it said nothing in the time of a question, and nothing to a ping");
        }
        Ok(Some(reads.map_or(until, |reads| reads.min(until))))
    }

    /// Put a line where the program will read it. `false` when too much waits there already.
    fn put(&mut self, id: u64, line: &Value) -> bool {
        let line = format!("{line}\n");
        let bytes = self.unread_bytes + line.len();
        let room = self.unread.len() < MOST_UNREAD && bytes <= MOST_UNREAD_BYTES;
        if room {
            self.unread_bytes = bytes;
            self.unread.push_back((id, line));
        }
        room
    }

    /// Take back a question that the program has not read. `false` when it may have.
    fn withdraw(&mut self, id: u64) -> bool {
        let at = self.unread.iter().position(|(own, _)| *own == id);
        let line = at.and_then(|at| self.unread.remove(at));
        self.unread_bytes -= line.as_ref().map_or(0, |(_, line)| line.len());
        line.is_some()
    }

    /// Ask whether it lives, unless it is being asked.
    fn doubt(&mut self) {
        if self.ping.is_none() {
            self.asked += 1;
            let ping = json!({ "jsonrpc": "2.0", "id": self.asked, "method": "ping" });
            // Without room for it nobody is asked. The next question that runs out tries again.
            let unsent = Ping {
                sent: None,
                last: None,
            };
            self.ping = self.put(PING, &ping).then_some(unsent);
        }
    }

    /// Count a line that answers nobody. `false` when there are too many.
    fn idles(&mut self, now: Instant, bytes: usize) -> bool {
        let counted = self.idle.filter(|(since, ..)| now - *since < WHILE);
        let (since, lines, all) = counted.unwrap_or((now, 0, 0));
        let (lines, all) = (lines + 1, all + bytes as u64);
        self.idle = Some((since, lines, all));
        lines <= MOST_LINES && all <= MAX_REPLY
    }
}

impl Live {
    fn new(
        program: Pid,
        group: Pid,
        lifeline: Option<ChildStdin>,
        (own, secrets): (Duration, Vec<Vec<u8>>),
    ) -> Arc<Self> {
        let talk = Talk {
            lifeline,
            ..Talk::default()
        };
        Arc::new(Self {
            talk: Mutex::new(talk),
            changed: Condvar::new(),
            own,
            program,
            group,
            secrets,
        })
    }

    /// Reads and writes have threads of their own, so a program that does neither holds up nobody
    /// for longer than the time of a question. Without one of them it is ended at once.
    fn over(
        mut program: Child,
        watcher: Child,
        lifeline: ChildStdin,
        own: (Duration, Vec<Vec<u8>>),
        log: Log,
    ) -> Arc<Self> {
        let live = Self::new(
            Pid::from_child(&program),
            Pid::from_child(&watcher),
            Some(lifeline),
            own,
        );
        let into = program.stdin.take().expect("it was asked for");
        let from = program.stdout.take().expect("it was asked for");
        let words = program.stderr.take().expect("it was asked for");
        let (done, read) = channel::<()>();
        let (noted, unburied) = (log.clone(), log.clone());
        let own = || live.clone();
        let (a, b, c, d, e, f) = (own(), own(), own(), own(), own(), own());
        let made = thread("bury", move || a.bury(program, watcher, &read, &log));
        let made = (live.or_noted(made, &unburied))
            .and_then(|()| thread("write", move || b.write(into)))
            .and_then(|()| thread("words", move || c.keep(words)))
            .and_then(|()| thread("watch", move || d.watch()))
            .and_then(|()| thread("guard", move || e.miss_the_watcher()))
            .and_then(|()| {
                thread("read", move || {
                    f.listen(BufReader::new(from), &noted);
                    drop(done);
                })
            });
        live.or_ended(made);
        live
    }

    /// Nobody waits for the end of the program when this thread was not made, so it is noted here.
    fn or_noted(&self, made: Result<(), String>, log: &Log) -> Result<(), String> {
        made.inspect_err(|why| log.over(why, Some(self.group.as_raw_nonzero().get())))
    }

    /// Without one of its threads nobody can ask it, so it does not stay.
    fn or_ended(&self, made: Result<(), String>) {
        let _ = made.inspect_err(|why| self.end(why));
    }

    /// Wait for the end of the program, take what it said last, and end what it left behind.
    fn bury(&self, mut program: Child, mut watcher: Child, read: &Receiver<()>, log: &Log) {
        ended(self.program);
        self.kill(Signal::KILL);
        // A child of it that left the group may hold the output open.
        let _ = read.recv_timeout(REST);
        let mut talk = held(&self.talk);
        (talk.reaped, talk.lifeline) = (true, None);
        drop(talk);
        let status = program.wait();
        self.close(&reason(status.ok()));
        // A process that was made while the first signal went round. The number of the group is still its
        // own, because the watcher is not reaped.
        ended(self.group);
        let _ = kill_process_group(self.group, Signal::KILL);
        let _ = watcher.wait();
        let gone = faded(|| self.left_behind(), Instant::now() + FADE);
        let talk = held(&self.talk);
        let why = talk.why.clone().unwrap_or_default();
        let last = without(&talk.words, talk.cut, &self.secrets);
        drop(talk);
        // What is left keeps the number from being given to another group.
        let left = (!gone).then_some(self.group.as_raw_nonzero().get());
        log.over(&why, left);
        // Quoted, because a terminal would obey what a program puts there. An end that weapon wanted is
        // no news; the log has it.
        let remote = &log.remote;
        if gone && why == NO_MORE {
            tracing::debug!(?remote, %why, ?last, "a joined program ended");
        } else {
            tracing::warn!(?remote, %why, ?last, gone, "a joined program ended");
        }
        held(&self.talk).gone = Some(gone);
        self.changed.notify_all();
    }

    /// Whether some process of the group still runs. It is asked after both children are reaped.
    fn left_behind(&self) -> bool {
        test_kill_process_group(self.group) != Err(Errno::SRCH)
    }

    /// Wait until its end is in the log, and tell whether its whole group is gone. `None` when it takes
    /// longer.
    fn buried(&self, left: Duration) -> Option<bool> {
        let talk = held(&self.talk);
        let waited = self
            .changed
            .wait_timeout_while(talk, left, |t| t.gone.is_none());
        waited.unwrap_or_else(PoisonError::into_inner).0.gone
    }

    /// Wait for the end of the whole group. Its number may belong to another one by now, so it is not
    /// named here.
    fn gone(&self, left: Duration) -> Result<(), String> {
        match self.buried(left) {
            None => Err("the one that was told to end still runs".into()),
            Some(false) if self.left_behind() => Err(
                "a process that the last one started still runs, perhaps as another user, and weapon cannot end it. Its group is not known for certain any more; `remote.end` in the log has the number it had. End the process yourself, then ask again".into(),
            ),
            Some(_) => Ok(()),
        }
    }

    fn closed(&self) -> Option<String> {
        held(&self.talk).why.clone()
    }

    /// Send a signal to the group, and to the program should it have left the group.
    fn kill(&self, signal: Signal) {
        let mut talk = held(&self.talk);
        if !talk.reaped {
            talk.killed |= signal == Signal::KILL;
            let _ = kill_process_group(self.group, signal);
            let _ = kill_process(self.program, signal);
        }
    }

    /// Ask it nothing more, and tell everybody who waits. The first reason stays. [`Live::watch`] then
    /// ends the group, which has a moment to do so by itself.
    fn close(&self, why: &str) {
        let mut talk = held(&self.talk);
        talk.why.get_or_insert_with(|| why.into());
        talk.waiting.clear();
        drop(talk);
        self.changed.notify_all();
    }

    /// As [`Live::close`], and at once.
    fn end(&self, why: &str) {
        self.close(why);
        self.kill(Signal::KILL);
    }

    /// Look after the program until it is asked nothing more, then end it.
    fn watch(&self) {
        let mut talk = held(&self.talk);
        while talk.why.is_none() {
            let now = Instant::now();
            talk = match talk.verdict(now, self.own) {
                Err(why) => {
                    drop(talk);
                    self.close(why);
                    held(&self.talk)
                }
                Ok(None) => (self.changed.wait(talk)).unwrap_or_else(PoisonError::into_inner),
                Ok(Some(until)) => {
                    let waited = self.changed.wait_timeout(talk, until - now);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
        drop(talk);
        self.kill(Signal::TERM);
        let talk = held(&self.talk);
        let waited = (self.changed).wait_timeout_while(talk, POLITE, |t| t.gone.is_none());
        drop(waited);
        self.kill(Signal::KILL);
    }

    /// Without its watcher the program would outlive a weapon that is killed, so it ends too.
    fn miss_the_watcher(&self) {
        ended(self.group);
        if !held(&self.talk).killed {
            self.end("the process that watches over it was ended");
        }
    }

    /// Hand over what waits, a piece at a time.
    fn write(&self, mut into: impl Write) {
        loop {
            let talk = held(&self.talk);
            let empty = |t: &mut Talk| t.unread.is_empty() && t.why.is_none();
            let waited = self.changed.wait_while(talk, empty);
            let mut talk = waited.unwrap_or_else(PoisonError::into_inner);
            let Some((id, line)) = talk.unread.pop_front().filter(|_| talk.why.is_none()) else {
                return;
            };
            talk.unread_bytes -= line.len();
            drop(talk);
            for piece in line.as_bytes().chunks(PIECE) {
                held(&self.talk).offered = Some(Instant::now());
                self.changed.notify_all();
                if into.write_all(piece).is_err() {
                    // It closed its input. What it said until now is still read.
                    return self.kill(Signal::KILL);
                }
            }
            let mut talk = held(&self.talk);
            talk.offered = None;
            if let Some(ping) = talk.ping.as_mut().filter(|_| id == PING) {
                ping.sent = Some(Instant::now());
            }
            drop(talk);
            self.changed.notify_all();
        }
    }

    /// Keep the end of its error output, with room for one secret more ([`without`]).
    fn keep(&self, mut words: impl Read) {
        let most = LAST_WORDS + longest(&self.secrets);
        let mut part = [0; 4096];
        while let Ok(n @ 1..) = words.read(&mut part) {
            let mut talk = held(&self.talk);
            talk.words.extend_from_slice(&part[..n]);
            let old = talk.words.len().saturating_sub(most);
            talk.cut |= old > 0;
            talk.words.drain(..old);
        }
    }

    /// Give it a line that nobody waits for. One that does not read misses it.
    fn tell(&self, line: &Value) {
        held(&self.talk).put(0, line);
        self.changed.notify_all();
    }

    /// Ask, and wait this long for the answer to this very question. Also says whether the question
    /// may have reached the program.
    fn ask(&self, method: &str, params: Value, left: Duration) -> (Result<Value, String>, bool) {
        let mut talk = held(&self.talk);
        if let Some(why) = &talk.why {
            return (Err(format!("{method}: not asked, {why}")), false);
        }
        talk.asked += 1;
        let id = talk.asked;
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if !talk.put(id, &body) {
            let why = "not asked, too much waits for the program already";
            return (Err(format!("{method}: {why}")), false);
        }
        let (tell, answer) = channel();
        talk.waiting.insert(id, (tell, Instant::now()));
        drop(talk);
        self.changed.notify_all();
        let (why, sent) = match answer.recv_timeout(left) {
            Ok(answer) => return (Ok(answer), true),
            Err(RecvTimeoutError::Disconnected) => (self.closed().unwrap_or_default(), true),
            Err(RecvTimeoutError::Timeout) => {
                let took = self.leave(id, method);
                (silence(took).into(), took)
            }
        };
        (Err(format!("{method}: {why}")), sent)
    }

    /// The caller of this question waits no more. Whether the program may have read it.
    fn leave(&self, id: u64, method: &str) -> bool {
        let mut talk = held(&self.talk);
        talk.waiting.remove(&id);
        let sent = !talk.withdraw(id);
        // MCP forbids to cancel the greeting.
        if sent && method != "initialize" {
            let gone = json!({ "requestId": id, "reason": "nobody waits any more" });
            let gone = json!({ "jsonrpc": "2.0", "method": "notifications/cancelled",
                "params": gone });
            talk.put(0, &gone);
        }
        talk.doubt();
        drop(talk);
        self.changed.notify_all();
        sent
    }

    /// Read its output to the end, or to the first thing that goes past a bound.
    fn listen(&self, mut from: impl BufRead, log: &Log) {
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = from
                .by_ref()
                .take(MAX_REPLY + 1)
                .read_until(b'\n', &mut line);
            if !matches!(read, Ok(1..)) {
                return self.kill(Signal::KILL);
            }
            let heard = match line.len() as u64 > MAX_REPLY {
                true => Err("it sent a line longer than 16 MiB".into()),
                false => self.hear(&line, log),
            };
            if let Err(why) = heard {
                return self.end(&why);
            }
        }
    }

    /// One line: an answer goes to who asked, a request of the server is refused, and the rest, be
    /// it a notice, an answer nobody asked for or no JSON at all, is counted and dropped. Any of them
    /// shows that the program lives.
    fn hear(&self, line: &[u8], log: &Log) -> Result<(), String> {
        let message: Value = serde_json::from_slice(line).unwrap_or_default();
        let mut talk = held(&self.talk);
        talk.ping = None;
        let (id, method) = (&message["id"], message["method"].as_str());
        let asker = id.as_u64().filter(|_| method.is_none());
        if let Some((asker, _)) = asker.and_then(|id| talk.waiting.remove(&id)) {
            // Who asked may have gone meanwhile.
            let _ = asker.send(message);
            return Ok(());
        }
        if !talk.idles(Instant::now(), line.len()) {
            return Err(format!(
                "it sent more than {MOST_LINES} lines or 16 MiB in a minute that answer nobody"
            ));
        }
        drop(talk);
        // An id is a number or a text; a very long one would come back as long.
        let known = id.is_number() || id.as_str().is_some_and(|id| id.len() <= 256);
        if let Some(method) = method.filter(|_| known) {
            self.refuse(id, method, log);
        }
        Ok(())
    }

    /// weapon told the server that it offers nothing, so whatever the server asks is refused with the
    /// code of MCP for that. Only `ping` is answered, as every side has to. The log holds each kind
    /// of request once for each start.
    fn refuse(&self, id: &Value, method: &str, log: &Log) {
        if method == "ping" {
            return self.tell(&json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
        }
        let known = ["sampling/createMessage", "roots/list", "elicitation/create"];
        let kind = known
            .into_iter()
            .find(|k| *k == method)
            .unwrap_or("another");
        let why = "weapon does nothing that a joined server asks for";
        if held(&self.talk).noted.insert(kind) {
            let detail = json!({ "remote": log.remote, "method": kind });
            log.audit.refuse("remote.request", SERVER, detail, why);
        }
        self.tell(&json!({ "jsonrpc": "2.0", "id": id,
            "error": { "code": -32601, "message": why } }));
    }
}

/// A secret as it stands, and as it stands inside a JSON text where that is another.
fn forms(secret: &OsString) -> Vec<Vec<u8>> {
    let text = json!(secret.to_string_lossy()).to_string();
    let mut forms = vec![secret.as_bytes().to_vec(), text[1..text.len() - 1].into()];
    forms.dedup();
    forms
}

fn longest(secrets: &[Vec<u8>]) -> usize {
    secrets.iter().map(Vec::len).max().unwrap_or_default()
}

/// The end of an error output with `[secret]` in the place of each secret. Where something was `cut` off
/// before it, the first bytes may be the rest of one, so they are left out.
fn without(words: &[u8], cut: bool, secrets: &[Vec<u8>]) -> String {
    let mut hidden = vec![false; words.len()];
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        for at in 0..words.len() {
            if words[at..].starts_with(secret) {
                hidden[at..at + secret.len()].fill(true);
            }
        }
    }
    let from = if cut { longest(secrets) } else { 0 };
    let mut told = Vec::new();
    for at in from..words.len() {
        match hidden[at] {
            false => told.push(words[at]),
            true if at == from || !hidden[at - 1] => told.extend(b"[secret]"),
            true => {}
        }
    }
    String::from_utf8_lossy(&told).into_owned()
}

/// What a caller hears whose time is over, whether the program took the question or not.
fn silence(took: bool) -> &'static str {
    match took {
        true => "no answer in the time it has",
        false => "the program did not take the question in time",
    }
}

/// Wait until this child has ended, and leave it to be reaped, so that its number stays its own.
fn ended(child: Pid) {
    let how = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
    let _ = retry_on_intr(|| waitid(WaitId::Pid(child), how));
}

fn reason(status: Option<ExitStatus>) -> String {
    match status.and_then(|s| s.code()) {
        Some(code) => format!("it ended with exit code {code}"),
        None => "it closed its input or output, or a signal ended it".into(),
    }
}

/// One caller's way to a program that others may ask at the same time.
pub(crate) struct Piped {
    place: Arc<Place>,
    order: Order,
    clock: Clock,
    /// The process whose tools were judged. A later one is met anew.
    live: Option<Arc<Live>>,
    sent: bool,
}

impl Transport for Piped {
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let left = self.clock.left(method)?;
        if method == "initialize" {
            // Whoever waits as long as the start itself hears how it went.
            let more = self.order.cfg.hurry.map_or(REST, |_| Duration::ZERO);
            let (live, hello) = self.place.meet(&self.order, params, left + more)?;
            self.live = Some(live);
            return Ok(hello);
        }
        let live = self.live.as_ref().ok_or("it was not greeted")?;
        let (answer, sent) = live.ask(method, params, left);
        self.sent = sent;
        outcome(method, &answer?)
    }

    fn lost(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.closed().is_some())
    }

    fn sent(&self) -> bool {
        self.sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: Duration = Duration::from_secs(60);

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn live(group: Pid) -> Arc<Live> {
        Live::new(group, group, None, (OWN, Vec::new()))
    }

    /// A log in which the program has its line already.
    fn log(path: impl Into<PathBuf>) -> Log {
        let audit = Audit::new(path);
        let begun = audit.begin(Starting::Server, "test", json!({})).unwrap();
        Log {
            remote: "own".into(),
            audit,
            caller: "test".into(),
            begun: Some(Arc::new(begun)),
        }
    }

    /// The end in this log, which names its beginning, and says how long it took.
    fn told(path: &Path) -> Value {
        let text = std::fs::read_to_string(path).unwrap();
        std::fs::remove_file(path).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2, "{text}");
        let end = &lines[1];
        assert_eq!(
            (&end["action"], &end["of"]),
            (&json!("remote.end"), &end["prev"])
        );
        let mut detail = end["detail"].clone();
        assert!(detail["ms"].take().is_u64(), "{text}");
        detail.as_object_mut().unwrap().remove("ms");
        detail
    }

    fn pinged(since: Instant) -> Option<Ping> {
        let (sent, last) = (Some(since), None);
        Some(Ping { sent, last })
    }

    /// A question that ran out of time is no sign of death. Silence after a ping is.
    #[test]
    fn a_program_is_dead_only_when_a_ping_too_meets_silence() {
        let (now, mut talk) = (Instant::now(), Talk::default());
        assert_eq!(talk.verdict(now, OWN), Ok(None));
        talk.doubt();
        // One ping at a time.
        talk.doubt();
        assert_eq!((talk.asked, talk.unread.len()), (1, 1));
        // It lies there and was not given to the program, so silence says nothing yet.
        assert_eq!(talk.verdict(now + at(500), OWN), Ok(None));
        talk.ping = pinged(now);
        assert_eq!(talk.verdict(now + at(59), OWN), Ok(Some(now + at(60))));
        assert!(talk
            .verdict(now + at(60), OWN)
            .unwrap_err()
            .contains("a ping"));
    }

    /// Who asked before the ping ran out keeps the whole time. Who asks later does not, else a weapon
    /// that is asked all the time would keep a dead program for ever.
    #[test]
    fn a_younger_question_has_its_time_and_a_later_one_does_not_prolong_it() {
        let (now, mut talk) = (Instant::now(), Talk::default());
        let ask = |talk: &mut Talk, id, seconds| {
            talk.waiting.insert(id, (channel().0, now + at(seconds)));
        };
        talk.ping = pinged(now);
        ask(&mut talk, 1, 50);
        assert_eq!(talk.verdict(now + at(60), OWN), Ok(Some(now + at(110))));
        ask(&mut talk, 2, 100);
        assert_eq!(talk.verdict(now + at(109), OWN), Ok(Some(now + at(110))));
        assert!(talk.verdict(now + at(110), OWN).is_err());
        // One word, whatever it is, and it lives.
        talk.ping = pinged(now);
        let live = live(Pid::INIT);
        *held(&live.talk) = talk;
        let log = log("/dev/null");
        live.hear(b"no JSON\n", &log).unwrap();
        assert_eq!(held(&live.talk).verdict(now + at(500), OWN), Ok(None));
    }

    #[test]
    fn a_program_that_reads_nothing_is_dead_whatever_it_says() {
        let now = Instant::now();
        let mut talk = Talk {
            offered: Some(now),
            ..Talk::default()
        };
        assert_eq!(talk.verdict(now + at(59), OWN), Ok(Some(now + at(60))));
        talk.ping = pinged(now + at(30));
        assert_eq!(talk.verdict(now + at(59), OWN), Ok(Some(now + at(60))));
        assert!(talk
            .verdict(now + at(60), OWN)
            .unwrap_err()
            .contains("read nothing"));
    }

    /// What waits for the program is bounded in lines and in bytes, and a question whose caller has
    /// left takes no room.
    #[test]
    fn what_waits_to_be_read_is_bounded() {
        let live = live(Pid::INIT);
        let long = json!({ "a": "x".repeat(MOST_UNREAD_BYTES / 2) });
        let ask = |params: &Value| live.ask("tools/call", params.clone(), Duration::ZERO);
        for _ in 0..3 {
            let (told, sent) = ask(&long);
            assert!(told.unwrap_err().contains("did not take the question") && !sent);
        }
        // The ping of the first of them.
        assert_eq!(held(&live.talk).unread.len(), 1);
        assert!(held(&live.talk).put(1, &long));
        let (told, sent) = ask(&long);
        assert!(told.unwrap_err().contains("too much waits") && !sent);
        assert!(held(&live.talk).withdraw(1) && !held(&live.talk).withdraw(1));
        for _ in 0..MOST_UNREAD {
            live.tell(&json!({}));
        }
        assert_eq!(held(&live.talk).unread.len(), MOST_UNREAD);
        // A ping that finds no room was not asked.
        held(&live.talk).ping = None;
        held(&live.talk).doubt();
        assert!(held(&live.talk).ping.is_none());
        assert!(ask(&json!({})).0.unwrap_err().contains("too much waits"));
        live.close("it is over");
        let (told, sent) = ask(&json!({}));
        assert!(told.unwrap_err().contains("not asked, it is over") && !sent);
    }

    /// The starts are counted in a window: a program that fell over now and then in a week still runs.
    #[test]
    fn starts_are_counted_in_a_window() {
        let place = Place::default();
        let window = WINDOW_MINUTES * 60_000;
        for n in 0..STARTS as u64 {
            place.may_start(n).unwrap();
        }
        let why = place.may_start(window - 1).unwrap_err();
        assert!(why.contains("5 times in 10 minutes"), "{why}");
        place.may_start(window).unwrap();
        assert!(place.may_start(window).is_err());
    }

    #[test]
    fn a_start_that_breaks_off_leaves_the_turn_to_the_next() {
        let place = Arc::new(Place::default());
        held(&place.state).starting = true;
        let turn = Turn(place.clone());
        let broken = std::thread::spawn(move || {
            let _turn = turn;
            panic!("on purpose");
        });
        assert!(broken.join().is_err());
        assert!(!held(&place.state).starting);
    }

    /// Something the last one started is out of reach, so nothing is started beside it. A process
    /// of another user cannot be made here; the group of a child of this test stands for it.
    #[test]
    fn nothing_starts_beside_what_could_not_be_ended() {
        let mut other = Command::new("/bin/sleep");
        let mut other = other.arg("600").process_group(0).spawn().unwrap();
        let live = live(Pid::from_child(&other));
        let why = live.gone(Duration::ZERO).unwrap_err();
        assert!(why.contains("told to end still runs"), "{why}");
        (held(&live.talk).gone, held(&live.talk).reaped) = (Some(false), true);
        live.kill(Signal::KILL);
        let place = Arc::new(Place::default());
        held(&place.state).process = Some(live.clone());
        let cfg = RemoteMcp {
            command: vec!["/bin/sh".into()],
            ..RemoteMcp::default()
        };
        let order = Programs::default()
            .way(&cfg, &[], &Audit::new("/dev/null"), "test")
            .order;
        let met = place.meet(&order, json!({}), at(60));
        let why = met.err().unwrap();
        assert!(why.contains("perhaps as another user"), "{why}");
        // The number may be another's by now.
        assert!(!why.contains(&other.id().to_string()), "{why}");
        other.kill().unwrap();
        other.wait().unwrap();
        live.gone(Duration::ZERO).unwrap();
    }

    /// Both ends, of a group that is gone and of one in which something still runs.
    #[test]
    fn the_end_names_the_group_that_is_left() {
        let place = std::env::temp_dir().join(format!("weapon-left-{}.jsonl", std::process::id()));
        for (left, gone) in [(None, true), (Some(42), false)] {
            let _ = std::fs::remove_file(&place);
            log(&place).over("it was told to", left);
            let end = told(&place);
            assert_eq!(
                (&end["group_gone"], end["group"].as_i64()),
                (&json!(gone), left.map(i64::from))
            );
        }
    }

    /// The system knows a group a little longer than its processes.
    #[test]
    fn what_fades_is_waited_for_and_not_for_ever() {
        let asked = std::cell::Cell::new(0);
        let ask = |rest, until| faded(|| asked.replace(asked.get() + 1) < rest, until);
        assert!(ask(2, Instant::now() + at(60)));
        assert!(!ask(u32::MAX, Instant::now()));
    }

    /// The question has its line, and the log fails between that and the start.
    #[test]
    fn nothing_starts_that_the_log_does_not_hold() {
        let folder = std::env::temp_dir();
        let cfg = RemoteMcp {
            command: vec!["/bin/sh".into()],
            folder: folder.clone(),
            ..RemoteMcp::default()
        };
        let order = Programs::default()
            .way(&cfg, &[], &Audit::new(folder), "test")
            .order;
        let place = Arc::new(Place::default());
        let why = place.meet(&order, json!({}), at(60)).err().unwrap();
        assert!(why.contains("not started, the audit log cannot"), "{why}");
        assert!(held(&place.state).process.is_none());
    }

    /// One notice a second is no flood, however long it goes on.
    #[test]
    fn notices_are_counted_in_a_window() {
        let (now, mut talk) = (Instant::now(), Talk::default());
        let all = 3 * MOST_LINES;
        assert!((0..all).all(|n| talk.idles(now + at(n), 100)));
        let later = now + at(all + 60);
        assert!((0..MOST_LINES).all(|_| talk.idles(later, 100)));
        assert!(!talk.idles(later, 100), "too many lines");
        let later = later + WHILE;
        assert!(talk.idles(later, MAX_REPLY as usize));
        assert!(!talk.idles(later, 1), "too many bytes");
    }

    /// The error output comes in pieces, and a secret may lie across two of them or across the cut.
    #[test]
    fn no_secret_is_told_with_the_last_words() {
        struct Pieces(Vec<Vec<u8>>);
        impl Read for Pieces {
            fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
                let piece = if self.0.is_empty() {
                    Vec::new()
                } else {
                    self.0.remove(0)
                };
                into[..piece.len()].copy_from_slice(&piece);
                Ok(piece.len())
            }
        }
        let secrets = vec![b"s3cret-value".to_vec(), Vec::new()];
        let told = |pieces: &[&[u8]]| {
            let live = Live::new(Pid::INIT, Pid::INIT, None, (OWN, secrets.clone()));
            live.keep(Pieces(pieces.iter().map(|p| p.to_vec()).collect()));
            let talk = held(&live.talk);
            without(&talk.words, talk.cut, &live.secrets)
        };
        let split: [&[u8]; 3] = [b"key s3cr", b"et-values3cret-value", b" no\n"];
        assert_eq!(told(&split), "key [secret] no\n");
        // A program that logs JSON writes it with other characters.
        let forms = forms(&"a\"b\\c".into());
        assert_eq!(forms, [b"a\"b\\c".to_vec(), b"a\\\"b\\\\c".to_vec()]);
        let line = json!({ "key": "a\"b\\c" }).to_string();
        assert_eq!(
            without(line.as_bytes(), false, &forms),
            "{\"key\":\"[secret]\"}"
        );
        assert_eq!(super::forms(&"plain".into()).len(), 1);
        // Wherever the cut falls, no part of it is left over.
        for more in LAST_WORDS - 20..LAST_WORDS + 40 {
            let more = b"x".repeat(more);
            let told = told(&[b"s3cret-value", &more]);
            let rest = told.trim_start_matches("[secret]");
            assert!(rest.bytes().all(|b| b == b'x'), "{rest}");
            assert!(rest.len() >= more.len().min(LAST_WORDS), "{}", rest.len());
        }
    }

    /// What is left of a group is named with its number, while that is still its own.
    #[test]
    fn the_end_names_a_group_that_is_not_gone() {
        let path = std::env::temp_dir().join(format!("weapon-left-{}", std::process::id()));
        let log = log(&path);
        log.over("it ended", Some(77));
        let said = json!({ "remote": "own", "why": "it ended", "group_gone": false, "group": 77 });
        assert_eq!(told(&path), said);
    }

    /// A system without a free thread is an error that is told and noted, and no program stays that nobody
    /// could ask.
    #[test]
    fn a_program_without_its_threads_does_not_stay() {
        let mut other = Command::new("/bin/sleep");
        let mut other = other.arg("600").process_group(0).spawn().unwrap();
        let live = live(Pid::from_child(&other));
        let path = std::env::temp_dir().join(format!("weapon-threads-{}", std::process::id()));
        let log = log(&path);
        let refused = Err(no_thread(std::io::Error::other("none is left")));
        let made = live.or_noted(refused, &log);
        let why = "no thread for it: none is left";
        let said = json!({ "remote": "own", "why": why, "group_gone": false, "group": other.id() });
        assert_eq!(told(&path), said);
        live.or_ended(made);
        assert_eq!(live.closed().as_deref(), Some(why));
        assert_eq!(other.wait().unwrap().code(), None, "a signal ended it");
    }

    /// weapon ended while the program started: it is not left running.
    #[test]
    fn a_program_that_comes_after_the_end_is_ended() {
        let place = Place::default();
        let (early, late) = (live(Pid::INIT), live(Pid::INIT));
        place.hold(&early);
        assert_eq!(early.closed(), None);
        place.leave();
        place.hold(&late);
        for live in [early, late] {
            assert_eq!(live.closed().as_deref(), Some(NO_MORE));
            // Nobody waits for the end of a process that this test did not make.
            held(&live.talk).gone = Some(true);
        }
    }

    /// Who waits gets the answer with the number of its question, or the reason why none comes any more.
    #[test]
    fn who_waits_hears_the_answer_or_the_end() {
        let live = live(Pid::INIT);
        let log = log("/dev/null");
        let ask = || live.ask("tools/list", json!({}), OWN);
        // It yields first, so each line runs however late the other thread is.
        let until_asked = |id| loop {
            std::thread::yield_now();
            if held(&live.talk).waiting.contains_key(&id) {
                break;
            }
        };
        std::thread::scope(|all| {
            let asked = all.spawn(ask);
            until_asked(1);
            live.hear(b"{\"id\":1,\"result\":7}\n", &log).unwrap();
            let (told, sent) = asked.join().unwrap();
            assert_eq!((told.unwrap()["result"].as_u64(), sent), (Some(7), true));
            let asked = all.spawn(ask);
            until_asked(2);
            live.close("it is over");
            let (told, sent) = asked.join().unwrap();
            assert_eq!(told.unwrap_err(), "tools/list: it is over");
            assert!(sent);
        });
    }

    #[test]
    fn a_caller_hears_whether_its_question_was_taken() {
        assert!(silence(true).contains("no answer"));
        assert!(silence(false).contains("did not take the question"));
    }

    /// weapon ends: what runs is ended, and nothing starts any more, not at a new entry either.
    #[test]
    fn nothing_starts_when_weapon_ends() {
        let programs = Programs::default();
        let cfg = RemoteMcp {
            command: vec!["/bin/sh".into()],
            ..RemoteMcp::default()
        };
        let audit = Audit::new("/dev/null");
        let ask = |cfg: &RemoteMcp| {
            let mut way = programs.way(cfg, &[], &audit, "test");
            way.request("initialize", json!({})).unwrap_err()
        };
        programs.way(&cfg, &[], &audit, "test");
        programs.end();
        let new = RemoteMcp {
            name: "new".into(),
            ..cfg.clone()
        };
        for cfg in [cfg, new] {
            assert_eq!(ask(&cfg), "not started, weapon ends");
        }
    }

    /// Nobody was met, so there is nobody to ask.
    #[test]
    fn a_way_without_a_greeting_asks_nobody() {
        let audit = Audit::new("/dev/null");
        let mut way = Programs::default().way(&RemoteMcp::default(), &[], &audit, "test");
        assert!(way.request("tools/call", json!({})).is_err() && !way.lost() && way.sent());
    }
}
