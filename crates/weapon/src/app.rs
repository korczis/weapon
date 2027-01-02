//! Shared application state and operations used by both the HTTP and MCP
//! surfaces, so the two front-ends stay DRY over one core.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::{OwnedSemaphorePermit, RwLock, Semaphore};
use tokio::task::JoinHandle;
use weapon_core::audit::{Audit, Start};
use weapon_core::capability::execute_raw;
use weapon_core::config::SHORT_TOKEN;
use weapon_core::operations::Desk;
use weapon_core::registry::{Call, Filter};
use weapon_core::request::{Invoke, Request, UNREAD};
use weapon_core::rhai_engine::{self, By, Event, Fault, Said};
use weapon_core::secret::{Known, Shell, Shown, Tries, NOT_SHOWN};
use weapon_core::Who;
use weapon_core::{scripts, Config, Registry};

use crate::door::Knocks;
use crate::token;

/// How long the answers of what was ended may take to reach their callers.
const LAST: Duration = Duration::from_millis(500);

/// How many refusals of strangers may wait for the log at once. Another process may hold it, and the
/// threads are for those who have shown a token.
const WAITING: usize = 4;

/// The scripts and operations whose callers wait for the answer.
#[derive(Default)]
struct Awaited {
    /// Nobody waits any more, so that a script which starts now ends at once.
    over: bool,
    stops: Vec<Weak<AtomicBool>>,
}

/// Held by the one who waits for a script or an operation. When the caller goes, the wait is dropped;
/// the script stops, a program that `lookup` asks is stopped, and an operation starts no scan any more.
pub(crate) struct Wait(Arc<AtomicBool>);

impl Wait {
    /// What is set when the caller goes.
    pub(crate) fn stop(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }
}

impl Drop for Wait {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    reg: Arc<RwLock<Arc<Registry>>>,
    pub audit: Audit,
    /// The jobs that all sockets together may still follow.
    pub follows: Arc<Semaphore>,
    /// The sockets that may still be opened, and how long one stays that shows no token and says
    /// nothing.
    pub sockets: Arc<Semaphore>,
    pub idle: Duration,
    /// How long a socket may take for one frame.
    pub reads: Duration,
    /// One count for each reason, so that a flood of one kind hides no other.
    knocks: Arc<Mutex<BTreeMap<String, Knocks>>>,
    strangers: Arc<Semaphore>,
    awaited: Arc<Mutex<Awaited>>,
    tries: Arc<Mutex<Tries>>,
    began: Instant,
}

/// How long a start waits until every text is judged. In a folder with many repositories that takes
/// longer than a client waits for a server.
const PATIENCE: Duration = Duration::from_secs(3);

/// Put the judged list in place of the first one. Who asked for a new list meanwhile has a later one.
fn late_one(now: &mut Arc<Registry>, first: &Arc<Registry>, judged: Registry) {
    if Arc::ptr_eq(now, first) {
        *now = Arc::new(judged);
    }
}

impl AppState {
    pub fn new(cfg: Config) -> Self {
        Self::within(cfg, PATIENCE)
    }

    /// Start with what is judged in time, or else with the names, which are high until they are judged.
    fn within(cfg: Config, patience: Duration) -> Self {
        let cfg = Arc::new(cfg);
        if cfg.exec_closed() == Some(SHORT_TOKEN) {
            tracing::warn!("{SHORT_TOKEN}");
        }
        let (done, judged) = mpsc::channel();
        let all = cfg.clone();
        std::thread::spawn(move || done.send(Registry::discover(&all)));
        let soon = judged.recv_timeout(patience).map(Arc::new).ok();
        let late = soon.is_none();
        let first = soon.unwrap_or_else(|| Arc::new(Registry::names(&cfg)));
        let reg = Arc::new(RwLock::new(first.clone()));
        if late {
            tracing::info!("the danger of what was found is still being judged");
            let reg = reg.clone();
            std::thread::spawn(move || {
                if let Ok(all) = judged.recv() {
                    late_one(&mut reg.blocking_write(), &first, all);
                }
            });
        }
        let audit = Audit::new(&cfg.audit_log).by(cfg.me.clone()).serving();
        Self {
            cfg,
            reg,
            audit,
            follows: Arc::new(Semaphore::new(crate::follow::MOST)),
            sockets: Arc::new(Semaphore::new(crate::live::MOST)),
            idle: crate::live::IDLE,
            reads: crate::live::READS,
            knocks: Arc::default(),
            strangers: Arc::new(Semaphore::new(WAITING)),
            awaited: Arc::default(),
            tries: Arc::default(),
            began: Instant::now(),
        }
    }

    /// Turn down a caller that has shown no token, and give back why. A flood of them is only
    /// counted.
    pub async fn turn_away(&self, asked: &str, caller: &str, why: &str) -> String {
        let minute = self.began.elapsed().as_secs() / 60;
        self.turn_away_in(minute, asked, caller, why).await
    }

    async fn turn_away_in(&self, minute: u64, asked: &str, caller: &str, why: &str) -> String {
        let turn = self.strangers.clone().try_acquire_owned().ok();
        let noted = self.knocks.lock().map_or(Some(0), |mut all| {
            all.entry(why.into())
                .or_default()
                .note(minute, turn.is_some())
        });
        let detail = match noted {
            Some(0) => json!({}),
            Some(n) => json!({ "not_logged_before": n }),
            None => return why.into(),
        };
        self.turn_down(asked, caller, detail, why, turn).await
    }

    pub(crate) fn wait(&self) -> Wait {
        let mut awaited = self.awaited.lock().unwrap_or_else(PoisonError::into_inner);
        let stop = Arc::new(AtomicBool::new(awaited.over));
        awaited.stops.retain(|s| s.strong_count() > 0);
        awaited.stops.push(Arc::downgrade(&stop));
        Wait(stop)
    }

    /// Stop every script that somebody waits for, and each that would still start.
    pub fn stop_scripts(&self) {
        let mut awaited = self.awaited.lock().unwrap_or_else(PoisonError::into_inner);
        awaited.over = true;
        for stop in awaited.stops.iter().filter_map(Weak::upgrade) {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Do `work` until it is over, or until somebody has `told` weapon to stop. Then everything that runs is
    /// ended and gets its line in the log, which takes about four seconds at most, and the work has a moment
    /// to tell its answers. None when it did not come to an end.
    pub async fn until_told<T>(
        &self,
        work: impl Future<Output = T>,
        told: impl Future<Output = ()>,
    ) -> Option<T> {
        let mut work = std::pin::pin!(work);
        tokio::select! {
            done = &mut work => return Some(done),
            () = told => self.stop_scripts(),
        }
        let (audit, programs) = (self.audit.clone(), self.cfg.programs.clone());
        let (say, over) = tokio::sync::oneshot::channel();
        // Not one of the threads for calls: all of them may be busy with what has to be ended.
        std::thread::spawn(move || {
            // Each joined program writes its own end meanwhile, with what weapon knows of its group.
            std::thread::scope(|both| {
                both.spawn(|| programs.end());
                audit.leave();
            });
            let _ = say.send(());
        });
        let mut over = std::pin::pin!(over);
        tokio::select! {
            done = &mut work => {
                let _ = over.await;
                Some(done)
            }
            _ = &mut over => tokio::time::timeout(LAST, work).await.ok(),
        }
    }

    /// End the joined programs, and wait until everything that began has its end in the log.
    pub async fn idle(&self) {
        let programs = self.cfg.programs.clone();
        let _ = tokio::task::spawn_blocking(move || programs.end()).await;
        while !self.audit.idle() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    pub async fn registry(&self) -> Arc<Registry> {
        self.reg.read().await.clone()
    }

    /// Record a request that is turned down, and give back why. Another process may hold the log for
    /// seconds, so this waits on no thread that answers requests.
    pub async fn refuse(&self, asked: &str, caller: &str, detail: Value, why: &str) -> String {
        self.turn_down(asked, caller, detail, why, None).await
    }

    /// The same. A `turn` is given back when the line is written, also when the caller has gone.
    async fn turn_down(
        &self,
        asked: &str,
        caller: &str,
        detail: Value,
        why: &str,
        turn: Option<OwnedSemaphorePermit>,
    ) -> String {
        let audit = self.audit.clone();
        let [asked, caller, told] = [asked, caller, why].map(String::from);
        let write = move || {
            let _turn = turn;
            audit.refuse(&asked, &caller, detail, told)
        };
        let told = tokio::task::spawn_blocking(write).await;
        told.unwrap_or(why.into())
    }

    /// The same server, whose lines in the log and in the cases name this caller.
    pub fn by(&self, who: Option<Who>) -> Self {
        Self {
            audit: self.audit.by(who),
            ..self.clone()
        }
    }

    /// Refuse a caller of the server that does not show its local token. A server without one
    /// lets nobody in.
    pub async fn knows(&self, shown: &Shown, asked: &str, caller: &str) -> Result<Known, String> {
        match self.cfg.knows(shown) {
            Some(known) => Ok(known),
            None => Err(self.turn_away(asked, caller, token::NEEDED).await),
        }
    }

    pub async fn may_look(&self, asked: &str, caller: &str) -> Result<(), String> {
        let Err(why) = self.cfg.may_look() else {
            return Ok(());
        };
        Err(match caller {
            // Reads of the server ask for no token, so anybody may send them.
            "http" | "live" if asked != "discover" => self.turn_away(asked, caller, &why).await,
            _ => self.refuse(asked, caller, json!({}), &why).await,
        })
    }

    pub async fn may_orchestrate(
        &self,
        asked: &str,
        caller: &str,
        detail: Value,
    ) -> Result<(), String> {
        let may = self.cfg.in_force(self.audit.who());
        match may.and_then(|()| self.cfg.may_run()) {
            Ok(()) => Ok(()),
            Err(why) => Err(self.refuse(asked, caller, detail, &why).await),
        }
    }

    /// Re-run discovery for a caller, who learns the new count.
    pub async fn discover(&self, caller: &str) -> Result<Value, String> {
        self.may_look("discover", caller).await?;
        Ok(json!({ "capabilities": self.rediscover().await }))
    }

    /// Re-run discovery and swap the registry. Returns the new count.
    pub async fn rediscover(&self) -> usize {
        let cfg = self.cfg.clone();
        let fresh = tokio::task::spawn_blocking(move || Registry::discover(&cfg))
            .await
            .expect("discovery task panicked");
        let n = fresh.len();
        *self.reg.write().await = Arc::new(fresh);
        n
    }

    /// The version and the modes; what there is to see only when introspect mode is on.
    pub async fn summary(&self) -> Value {
        let mut told = json!({
            "name": "weapon",
            "version": env!("CARGO_PKG_VERSION"),
            "modes": {
                "introspect": self.cfg.modes.introspect,
                "orchestrate": self.cfg.modes.orchestrate,
                "exec": self.cfg.exec_allowed(),
                "elevated": self.cfg.modes.elevated,
            },
        });
        if self.cfg.may_look().is_err() {
            return told;
        }
        let reg = self.registry().await;
        let kinds: Vec<Value> = reg
            .kind_counts()
            .into_iter()
            .map(|(k, n)| json!({ "kind": k, "count": n }))
            .collect();
        told["root"] = json!(self.cfg.root);
        told["capabilities"] = json!(reg.len());
        told["kinds"] = json!(kinds);
        told["federation"] = json!(self.cfg.federation);
        // The sources of a program would say which one it is.
        for (entry, shown) in self
            .cfg
            .federation
            .iter()
            .zip(told["federation"].as_array_mut().into_iter().flatten())
        {
            if !entry.command.is_empty() {
                shown["sources"] = json!([]);
            }
        }
        told
    }

    /// The capabilities a caller asks for in words: `kind`, `tag` and `query`.
    pub async fn list_json<'a>(
        &self,
        word: impl Fn(&str) -> Option<&'a str>,
        caller: &str,
    ) -> Result<Value, String> {
        self.may_look("list", caller).await?;
        let filter = Filter::read(word)?;
        let reg = self.registry().await;
        Ok(json!(reg.list(&filter)))
    }

    pub async fn describe_json(&self, id: &str, caller: &str) -> Result<Option<Value>, String> {
        self.may_look("describe", caller).await?;
        let reg = self.registry().await;
        Ok(reg.get(id).map(|c| json!(c)))
    }

    /// Run a capability. The input is an [`Invoke`], and the log holds it once it is read. The token
    /// opens the words that a runner would put into a shell. What is turned down is logged as refused,
    /// and only a call that is really made as `invoke`.
    pub async fn invoke(
        &self,
        input: &Value,
        token: &Shown,
        caller: &str,
    ) -> Result<Value, String> {
        let read = Invoke::read(input);
        let detail = read
            .as_ref()
            .map_or_else(|_| json!({}), |asked| json!(asked));
        self.may_orchestrate("invoke", caller, detail.clone())
            .await?;
        let asked = match read {
            Ok(asked) => asked,
            Err(why) => {
                self.refuse("invoke", caller, json!({}), UNREAD).await;
                return Err(why);
            }
        };
        let shell = self.shell(token, "invoke", caller, &detail).await?;
        let (reg, cfg) = (self.registry().await, self.cfg.clone());
        let (audit, caller) = (self.audit.clone(), caller.to_string());
        let wait = self.wait();
        let stop = wait.0.clone();
        tokio::task::spawn_blocking(move || {
            let caller = caller.as_str();
            let call = match reg.judge(&cfg.modes, &asked, shell.as_ref()) {
                Ok(call) => call,
                Err(why) => return Err(audit.refuse("invoke", caller, detail, why)),
            };
            let begun = audit.begin(Start::Invoke, caller, call.logged(detail));
            let begun = begun.map_err(message)?;
            match call {
                Call::Program(program) => {
                    begun.around(|with| program.run(with)).map(|ran| json!(ran))
                }
                // A saved script gets no shell, whoever calls it.
                Call::Script(saved) => {
                    let by = By {
                        caller,
                        shell: None,
                        without: None,
                        stop,
                    };
                    rhai_engine::run_saved(&cfg, reg.clone(), audit, &saved, by, begun)
                }
            }
            .map_err(message)
        })
        .await
        .map_err(message)?
    }

    /// Run a script to its end, or until its caller no longer waits for it. Its `sh()` works only for
    /// a caller that knows the exec token.
    pub async fn rhai(&self, script: String, token: &Shown, caller: &str) -> Result<Said, String> {
        self.may_orchestrate("rhai", caller, json!({})).await?;
        let shell = self.shell(token, "rhai", caller, &json!({})).await?;
        let (reg, cfg) = (self.registry().await, self.cfg.clone());
        let audit = self.audit.clone();
        let caller = caller.to_string();
        let wait = self.wait();
        let stop = wait.0.clone();
        tokio::task::spawn_blocking(move || {
            let caller = caller.as_str();
            let by = By {
                caller,
                shell,
                without: None,
                stop,
            };
            rhai_engine::run_script(&cfg, reg, audit, &script, by)
        })
        .await
        .map_err(message)?
        .map_err(message)
    }

    /// The faults of a script. It asks for no token, so it holds none of the threads that answer
    /// requests, and it ends when its caller goes, as a run does.
    pub async fn check(&self, script: String) -> Vec<Fault> {
        let (cfg, wait) = (self.cfg.clone(), self.wait());
        let stop = wait.0.clone();
        let look = move || rhai_engine::check(&cfg.script, &script, stop);
        let found = tokio::task::spawn_blocking(look).await;
        let found = found.map_err(message).map_err(Fault::from);
        found.unwrap_or_else(Some).into_iter().collect()
    }

    /// Run one of weapon's own operations (`weapon_core::operations`). When its caller goes before a
    /// scan was started, none is.
    pub async fn operate(
        &self,
        name: &'static str,
        input: Value,
        caller: &'static str,
    ) -> Result<Value, String> {
        let (cfg, audit) = (self.cfg.clone(), self.audit.clone());
        let wait = self.wait();
        let gone = wait.0.clone();
        tokio::task::spawn_blocking(move || {
            let desk = Desk {
                cfg: &cfg,
                audit,
                caller,
                gone,
                until: None,
            };
            desk.run(name, input)
        })
        .await
        .map_err(message)?
    }

    /// Start a script of `/live` that tells what it does and can be stopped. Its `sh()` works only
    /// for a caller that knows the exec token.
    pub async fn rhai_run(
        &self,
        _: &Known,
        script: String,
        token: &Shown,
        stop: Arc<AtomicBool>,
        tell: impl Fn(Event) + Send + 'static,
    ) -> Result<JoinHandle<Result<String, Fault>>, String> {
        self.may_orchestrate("rhai", "live", json!({})).await?;
        let shell = self.shell(token, "rhai", "live", &json!({})).await?;
        let cfg = self.cfg.clone();
        let (reg, audit) = (self.registry().await, self.audit.clone());
        Ok(tokio::task::spawn_blocking(move || {
            let caller = "live";
            let by = By {
                caller,
                shell,
                without: None,
                stop,
            };
            rhai_engine::run(&cfg, reg, audit, &script, by, tell)
        }))
    }

    /// Save a script of the workspace; it is a capability from then on.
    pub async fn save_script(&self, _: &Known, name: &str, script: &str) -> Result<(), String> {
        let detail = json!({ "name": name });
        self.may_orchestrate("rhai.save", "live", detail.clone())
            .await?;
        let audit = self.audit.clone();
        let write = move || audit.write("rhai.save", "live", detail);
        tokio::task::spawn_blocking(write)
            .await
            .map_err(message)?
            .map_err(message)?;
        scripts::save(&self.cfg, name, script).map_err(message)?;
        self.rediscover().await;
        Ok(())
    }

    /// The shell for whoever shows the exec token. Too many wrong ones are refused and logged, whatever
    /// was asked with them.
    async fn shell(
        &self,
        token: &Shown,
        asked: &str,
        caller: &str,
        detail: &Value,
    ) -> Result<Option<Shell>, String> {
        let now = self.began.elapsed().as_millis() as u64;
        let found = {
            let mut tries = self.tries.lock().unwrap_or_else(PoisonError::into_inner);
            self.cfg.shell(token, self.audit.who(), &mut tries, now)
        };
        match found {
            Ok(shell) => Ok(shell),
            Err(wait) => {
                let why = wait.to_string();
                Err(self.refuse(asked, caller, detail.clone(), &why).await)
            }
        }
    }

    pub async fn exec(
        &self,
        command: String,
        token: &Shown,
        caller: &str,
    ) -> Result<Value, String> {
        let detail = json!({ "command": command });
        if let Err(why) = self.cfg.in_force(self.audit.who()) {
            return Err(self.refuse("exec", caller, detail, &why).await);
        }
        if let Some(why) = self.cfg.exec_closed() {
            return Err(self.refuse("exec", caller, detail, why).await);
        }
        let Some(shell) = self.shell(token, "exec", caller, &detail).await? else {
            return Err(self.refuse("exec", caller, detail, NOT_SHOWN).await);
        };
        let (audit, caller) = (self.audit.clone(), caller.to_string());
        let (root, hidden) = (self.cfg.root.clone(), self.cfg.secrets());
        // Both lines are written there: a caller who leaves takes this function along, and another
        // process may hold the log.
        let run = move || {
            let begun = audit.begin(Start::Exec, &caller, detail)?;
            begun.around(|with| Ok(execute_raw(&shell, &command, &root, &hidden, with)?))
        };
        let result = tokio::task::spawn_blocking(run)
            .await
            .map_err(message)?
            .map_err(message)?;
        serde_json::to_value(result).map_err(message)
    }
}

/// Ends when somebody tells weapon to stop: the system, or Ctrl-C at the terminal. It listens from the moment
/// it is first waited for; before that a signal ends weapon at once, which has begun nothing yet.
pub async fn told_to_stop() {
    // One that could not be told would lose the ends of what it runs, so it stops at once.
    let told = signalled().await;
    let _ = told.inspect_err(deaf);
}

fn deaf(e: &std::io::Error) {
    tracing::warn!("weapon cannot be told to stop: {e}");
}

#[cfg(unix)]
async fn signalled() -> std::io::Result<()> {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    tokio::select! {
        _ = term.recv() => {}
        _ = int.recv() => {}
    }
    Ok(())
}

#[cfg(not(unix))]
async fn signalled() -> std::io::Result<()> {
    tokio::signal::ctrl_c().await
}

/// What an error says, for a caller that gets text.
pub(crate) fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use weapon_core::config::RemoteMcp;
    use weapon_core::{Danger, Modes};

    pub(crate) const TOKEN: &str = "exec-token-of-thirty-two-letters";

    /// A server that cannot be told goes on to its end, and only says so.
    #[test]
    fn a_signal_that_cannot_be_heard_is_no_panic() {
        deaf(&std::io::Error::other("no signals here"));
    }

    /// A state with the library `l`, which answers 7 to every question.
    pub(crate) fn with_library() -> AppState {
        let bytes = b"\0asm\x01\0\0\0\
            \x01\x11\x03\x60\x01\x7f\x01\x7f\x60\x02\x7f\x7f\0\x60\x02\x7f\x7f\x01\x7f\
            \x03\x04\x03\0\x01\x02\
            \x05\x03\x01\0\x01\
            \x07\x16\x04\x06memory\x02\0\x01a\0\0\x01f\0\x01\x01q\0\x02\
            \x0a\x0f\x03\x05\0\x41\x80\x08\x0b\x02\0\x0b\x04\0\x41\0\x0b\
            \x0b\x12\x01\0\x41\0\x0b\x0c\x08\0\0\0{\"ok\":7}";
        let root = empty_root();
        let path = root.join("l.wasm");
        std::fs::write(&path, bytes).unwrap();
        let entry = json!({ "name": "l", "path": path, "entry": "q", "alloc": "a", "free": "f",
            "sha256": weapon_core::library::hash(bytes) });
        AppState::new(Config {
            audit_log: root.join("audit.jsonl"),
            local_token: "local".into(),
            root,
            libraries: vec![serde_json::from_value(entry).unwrap()],
            ..Config::default()
        })
    }

    #[tokio::test]
    async fn a_script_runs_an_operation() {
        let ask = "operate(\"library\", #{ name: \"l\", questions: [1, 2] })[1]";
        let told = with_library().rhai(ask.into(), &"".into(), "t").await;
        assert_eq!(told.unwrap().result, "7");
    }

    pub(crate) fn empty_root() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "weapon-app-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A call by a caller without a token.
    async fn run(state: &AppState, input: Value) -> Result<Value, String> {
        state.invoke(&input, &"".into(), "http").await
    }

    fn state_with(modes: Modes, exec_token: &str) -> AppState {
        AppState::new(Config {
            root: empty_root(),
            modes,
            exec_token: exec_token.into(),
            ..Config::default()
        })
    }

    #[tokio::test]
    async fn a_program_that_leaves_waits_for_the_ends_of_what_began() {
        use weapon_core::audit::{Ending, Start};
        let state = with_a_recipe();
        let begun = state.audit.begin(Start::Call, "test", json!({})).unwrap();
        let mut idle = std::pin::pin!(state.idle());
        let soon = tokio::time::timeout(Duration::from_millis(50), &mut idle);
        assert!(soon.await.is_err());
        begun.end(Ending::done());
        idle.await;
    }

    #[tokio::test]
    async fn introspect_disabled_shows_only_the_modes() {
        let modes = Modes {
            introspect: false,
            ..Modes::default()
        };
        let s = state_with(modes, "");
        assert!(s.discover("t").await.is_err());
        assert!(s.list_json(|_| None, "t").await.is_err());
        assert!(s.describe_json("x", "t").await.is_err());
        let told = s.summary().await;
        assert_eq!(told["modes"]["introspect"], false);
        let mut keys: Vec<_> = told.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["modes", "name", "version"]);
    }

    #[tokio::test]
    async fn orchestrate_disabled_blocks_invoke_and_rhai() {
        let s = state_with(
            Modes {
                introspect: true,
                orchestrate: false,
                exec: false,
                elevated: false,
            },
            "",
        );
        assert!(run(&s, json!({ "id": "x" })).await.is_err());
        assert!(s.rhai("count()".into(), &"".into(), "t").await.is_err());
    }

    #[tokio::test]
    async fn exec_disabled_and_bad_token_and_success() {
        // disabled
        let s = state_with(
            Modes {
                introspect: true,
                orchestrate: true,
                exec: false,
                elevated: false,
            },
            "",
        );
        let why = s.exec("echo x".into(), &"".into(), "t").await;
        assert_eq!(
            why.unwrap_err(),
            "exec mode is disabled; it takes `exec = true` under `[modes]` of the configuration or WEAPON_EXEC=1, and a token in WEAPON_EXEC_TOKEN"
        );
        // enabled but wrong token
        let s = state_with(
            Modes {
                introspect: true,
                orchestrate: true,
                exec: true,
                elevated: false,
            },
            TOKEN,
        );
        assert!(s.exec("echo x".into(), &"wrong".into(), "t").await.is_err());
        // enabled, right token
        let ok = s
            .exec("printf ok".into(), &TOKEN.into(), "t")
            .await
            .unwrap();
        assert_eq!(ok["stdout"], "ok");
    }

    #[tokio::test]
    async fn a_start_does_not_wait_for_the_judgement_and_shows_nothing_as_harmless() {
        let dir = empty_root();
        std::fs::write(dir.join("justfile"), "hello:\n\techo hi\n").unwrap();
        let cfg = Config {
            root: dir,
            ..Config::default()
        };
        let danger = |reg: Arc<Registry>| reg.get("local-root-just-hello").unwrap().danger;
        // Without any patience the first list is mostly that of the names, and the judged one follows.
        let s = AppState::within(cfg, Duration::ZERO);
        let until = Instant::now() + Duration::from_secs(20);
        let mut tick = tokio::time::interval(Duration::from_millis(5));
        let mut seen = Danger::High;
        while seen == Danger::High && Instant::now() < until {
            tick.tick().await;
            seen = danger(s.registry().await);
        }
        assert_eq!(danger(s.registry().await), Danger::Medium);
    }

    #[test]
    fn a_list_that_is_judged_late_replaces_no_later_one() {
        let empty = || Arc::new(Registry::new(Vec::new()));
        let (first, later) = (empty(), empty());
        let mut now = first.clone();
        late_one(&mut now, &first, Registry::new(Vec::new()));
        assert!(!Arc::ptr_eq(&now, &first));
        now = later.clone();
        late_one(&mut now, &first, Registry::new(Vec::new()));
        assert!(Arc::ptr_eq(&now, &later));
    }

    #[tokio::test]
    async fn invoke_and_rhai_and_describe_happy_paths() {
        let dir = empty_root();
        std::fs::write(dir.join("justfile"), "hello:\n\techo hi\n").unwrap();
        let s = AppState::new(Config {
            root: dir,
            ..Config::default()
        });
        let n = s.rediscover().await;
        assert!(n >= 1);
        let out = s.rhai("count()".into(), &"".into(), "t").await.unwrap();
        assert!(out.result.parse::<i64>().unwrap() >= 1);
        assert!(s.describe_json("does-not-exist", "t").await == Ok(None));
        // invoke an unknown id surfaces an error through the orchestrate path
        assert!(run(&s, json!({ "id": "nope" })).await.is_err());
    }

    #[tokio::test]
    async fn invoke_rhai_pipeline_runs_script() {
        let dir = empty_root();
        let scripts = dir.join(".weapon/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("counter.rhai"), "print(5); count()").unwrap();
        let s = AppState::new(Config {
            root: dir,
            ..Config::default()
        });
        let out = run(&s, json!({ "id": "rhai-counter" })).await.unwrap();
        assert_eq!(out["kind"], "rhai_pipeline");
        assert_eq!(out["printed"], json!(["5"]));
        let more = json!({ "id": "rhai-counter", "args": ["x"] });
        let extra = run(&s, more).await;
        assert!(extra.unwrap_err().contains("no arguments"));
        assert!(out["result"].as_str().unwrap().parse::<i64>().unwrap() >= 1);
    }

    /// The test runs on one thread. While a line waits for another process, that thread goes on.
    #[tokio::test]
    async fn a_log_that_another_process_holds_stops_no_thread_that_answers() {
        let state = with_a_recipe();
        state.refuse("exec", "http", json!({}), "x").await;
        let held = std::fs::File::open(&state.cfg.audit_log).unwrap();
        for _ in 0..4 {
            held.lock().unwrap();
            let free = async { held.unlock().unwrap() };
            let (stranger, look) = ("x".into(), TOKEN.into());
            let known = state.knows(&stranger, "run", "live");
            let (_, exec, ()) = tokio::join!(known, state.exec("true".into(), &look, "http"), free);
            assert_eq!(exec.unwrap()["exit"], 0);
        }
        // A thread that waited itself would have given up after five seconds, without the line.
        let log = std::fs::read_to_string(&state.cfg.audit_log).unwrap();
        assert_eq!(log.matches("\"refused\"").count(), 5, "{log}");
    }

    /// Six threads for all that waits, and forty strangers while another process holds the log.
    #[test]
    fn strangers_do_not_use_up_the_threads_of_the_others() {
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        let runtime = runtime.enable_all().max_blocking_threads(6).build();
        runtime.unwrap().block_on(async {
            let state = with_a_recipe();
            state.refuse("exec", "http", json!({}), "x").await;
            let held = std::fs::File::open(&state.cfg.audit_log).unwrap();
            held.lock().unwrap();
            let strangers: Vec<_> = (0..40)
                .map(|_| {
                    let state = state.clone();
                    tokio::spawn(async move {
                        let shown = "x".into();
                        state.knows(&shown, "run", "live").await.is_err()
                    })
                })
                .collect();
            tokio::task::yield_now().await;
            let began = Instant::now();
            assert_eq!(state.check("1 +".into()).await.len(), 1);
            assert!(began.elapsed() < Duration::from_secs(4), "it waited");
            held.unlock().unwrap();
            for turned_down in strangers {
                assert!(turned_down.await.unwrap());
            }
            // The next one tells how many had no line.
            state.turn_away("run", "live", token::NEEDED).await;
            let left = last(&state)["detail"]["request"]["not_logged_before"].clone();
            assert_eq!(left, 40 - WAITING);
        });
    }

    #[tokio::test]
    async fn a_flood_of_strangers_leaves_a_line_with_its_count() {
        let mut cfg = Config::default();
        let name = format!("weapon-flood-{}.jsonl", std::process::id());
        cfg.audit_log = std::env::temp_dir().join(name);
        cfg.root = std::env::temp_dir().join("weapon-flood-none");
        let _ = std::fs::remove_file(&cfg.audit_log);
        let s = AppState::new(cfg);
        for minute in [1; 70].into_iter().chain([2]) {
            assert_eq!(s.turn_away_in(minute, "run", "live", "no").await, "no");
        }
        let log = || std::fs::read_to_string(&s.cfg.audit_log).unwrap();
        let lines = || log().lines().count();
        assert_eq!(lines(), 61);
        assert!(log().contains(r#""not_logged_before":10"#));
        // The flood hides no refusal of another kind, and an agent's are never only counted.
        let mut blind = (*s.cfg).clone();
        blind.modes.introspect = false;
        let blind = AppState::new(blind);
        for _ in 0..70 {
            assert!(blind.may_look("list", "http").await.is_err());
        }
        assert_eq!(lines(), 61 + 60);
        assert!(blind.may_look("discover", "http").await.is_err());
        assert!(blind.knows(&"guess".into(), "run", "live").await.is_err());
        for _ in 0..70 {
            assert!(blind.may_look("list", "mcp").await.is_err());
        }
        assert_eq!(lines(), 61 + 60 + 2 + 70);
        std::fs::remove_file(&s.cfg.audit_log).unwrap();
    }

    #[tokio::test]
    async fn a_capability_marked_high_waits_for_elevated_mode() {
        let cap = json!([{ "id": "h", "kind": "exec", "name": "h", "description": "", "source": "",
            "tags": [], "danger": "high",
            "invocation": { "program": "/bin/echo", "args": ["ran"], "cwd": "/" } }]);
        for elevated in [false, true] {
            let modes = Modes {
                elevated,
                ..Modes::default()
            };
            let s = state_with(modes, "");
            let caps = serde_json::from_value(cap.clone()).unwrap();
            *s.reg.write().await = Arc::new(Registry::new(caps));
            let told = run(&s, json!({ "id": "h" })).await;
            assert_eq!(told.is_ok(), elevated, "{told:?}");
            assert_eq!(s.summary().await["modes"]["elevated"], elevated);
        }
    }

    #[tokio::test]
    async fn invoke_runs_a_discovered_script() {
        let dir = empty_root();
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(dir.join("scripts/say.sh"), "echo \"said $1\"\n").unwrap();
        let s = AppState::new(Config {
            root: dir,
            ..Config::default()
        });
        let asked = json!({ "id": "local-say-sh", "args": ["x"] });
        let out = run(&s, asked).await.unwrap();
        assert_eq!(out["stdout"], "said x\n");
    }

    /// The site's labs answer these cases with their own models of the log and the two doors.
    #[tokio::test]
    async fn the_audit_and_doors_labs_agree() {
        let all: Value =
            serde_json::from_str(include_str!("../../../tests/lab-vectors.json")).unwrap();
        // A recipe in the root itself carries `root` in its id, as the lab shows it.
        let root = empty_root().join("root");
        std::fs::create_dir_all(&root).unwrap();
        let log = root.join("lab-audit.jsonl");
        std::fs::write(root.join("justfile"), "test:\n\ttrue\n").unwrap();
        let state = |exec: bool, token: &str| {
            AppState::new(Config {
                root: root.clone(),
                audit_log: log.clone(),
                exec_token: token.into(),
                modes: Modes {
                    exec,
                    ..Modes::default()
                },
                ..Config::default()
            })
        };
        for case in all["audit"].as_array().unwrap() {
            let _ = std::fs::remove_file(&log);
            let s = state(true, TOKEN);
            let id = s.registry().await.all()[0].id.clone();
            match case["in"].as_str().unwrap() {
                "invoke" => drop(run(&s, json!({ "id": id })).await),
                "unknown" => drop(run(&s, json!({ "id": "no-such-id" })).await),
                "script" => drop(
                    s.rhai(format!("invoke(\"{id}\")"), &"".into(), "http")
                        .await,
                ),
                "exec_ok" => drop(s.exec("uname".into(), &TOKEN.into(), "http").await),
                "exec_bad" => drop(s.exec("uname".into(), &"x".into(), "http").await),
                _ => drop(s.list_json(|_| None, "http").await),
            }
            let lines = std::fs::read_to_string(&log).unwrap_or_default();
            let actions: Vec<Value> = lines
                .lines()
                .map(|l| serde_json::from_str::<Value>(l).unwrap())
                .map(|mut l| {
                    // How long it took is another number each time.
                    if let Some(detail) = l["detail"].as_object_mut() {
                        detail.remove("ms");
                    }
                    json!([l["action"], l["detail"]])
                })
                .collect();
            assert_eq!(json!(actions), case["out"], "{case}");
        }
        for case in all["doors"].as_array().unwrap() {
            let set = |key: &str| case["in"][key] == true;
            let s = state(set("on"), if set("set") { TOKEN } else { "" });
            let sent = if set("sent") { TOKEN } else { "" };
            let exec = s.exec("true".into(), &sent.into(), "http").await.is_ok();
            let sh = s
                .rhai("sh(\"true\")".into(), &sent.into(), "http")
                .await
                .is_ok();
            assert_eq!(json!({ "exec": exec, "sh": sh }), case["out"], "{case}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// What a caller mistypes, and the word of it that the answer names.
    pub(crate) fn mistyped(id: &str) -> [(Value, &'static str); 7] {
        [
            (json!({ "id": id, "args": ["--ports", 80, "x"] }), "80"),
            (json!({ "id": id, "args": "--dry-run" }), "--dry-run"),
            (json!({ "id": id, "args": null }), "null"),
            (json!({ "id": id, "arg": ["x"] }), "`arg`"),
            (json!({ "id": 7 }), "7"),
            (json!({ "args": ["x"] }), "`id`"),
            (json!([id, ["x"]]), "object"),
        ]
    }

    /// The last line of a log.
    pub(crate) fn last(state: &AppState) -> Value {
        let log = std::fs::read_to_string(&state.cfg.audit_log).unwrap();
        serde_json::from_str(log.lines().last().unwrap()).unwrap()
    }

    /// The last line of a log, which must be the refusal of `asked`.
    pub(crate) fn last_refusal(state: &AppState, asked: &str) -> Value {
        let last = last(state);
        assert_eq!(last["action"], "refused", "{last}");
        assert_eq!(last["detail"]["asked"], asked, "{last}");
        last["detail"]["request"].clone()
    }

    /// A workspace with a recipe that gives its argument to a shell, a script that prints what it
    /// gets, and a neighbour that is only described. Exec mode is on, with the token [`TOKEN`].
    pub(crate) fn with_a_recipe() -> AppState {
        let dir = empty_root();
        let root = dir.join("root");
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(
            root.join("justfile"),
            "greet name:\n\t@echo hello {{name}}\n",
        )
        .unwrap();
        std::fs::write(root.join("scripts/say.sh"), "echo \"said $1\"\n").unwrap();
        let mut cfg = Config {
            root,
            audit_log: dir.join("audit.jsonl"),
            local_token: "local".into(),
            exec_token: TOKEN.into(),
            federation: vec![RemoteMcp {
                name: "masscan".into(),
                ..RemoteMcp::default()
            }],
            ..Config::default()
        };
        cfg.modes.exec = true;
        AppState::new(cfg)
    }

    /// Show wrong exec tokens in every way there is, until the next one has to wait.
    pub(crate) async fn guessed(state: &AppState) {
        for n in 0..weapon_core::secret::WRONG {
            let wrong = Shown::from(format!("wrong {n}").as_str());
            let said = match n % 3 {
                0 => state.exec("true".into(), &wrong, "test").await,
                1 => state.invoke(&json!({ "id": "none" }), &wrong, "test").await,
                _ => {
                    let said = state.rhai("sh(\"true\")".into(), &wrong, "test").await;
                    said.map(|said| json!(said))
                }
            };
            assert!(!said.unwrap_err().contains("too many"), "{n}");
        }
    }

    pub(crate) const MANY: &str = "too many wrong exec tokens; try again in ";

    #[tokio::test]
    async fn wrong_tokens_count_together_and_the_wait_is_logged() {
        let state = with_a_recipe();
        guessed(&state).await;
        let token = Shown::from(TOKEN);
        let exec = state.exec("true".into(), &token, "test").await;
        assert!(exec.unwrap_err().starts_with(MANY));
        assert_eq!(last_refusal(&state, "exec")["command"], "true");
        let why = last(&state)["detail"]["why"].clone();
        assert!(why.as_str().unwrap().starts_with(MANY), "{why}");
        let greet = json!({ "id": "local-root-just-greet", "args": ["you"] });
        let run = state.invoke(&greet, &token, "test").await;
        assert!(run.unwrap_err().starts_with(MANY));
        let script = state.rhai("1".into(), &token, "test").await;
        assert!(script.unwrap_err().starts_with(MANY));
        // Without a token both are what they were.
        assert!(state.invoke(&greet, &"".into(), "test").await.is_ok());
        assert!(state.rhai("1".into(), &"".into(), "test").await.is_ok());
        std::fs::remove_dir_all(&state.cfg.root).unwrap();
    }

    #[tokio::test]
    async fn a_short_token_opens_to_nobody() {
        let mut cfg = (*with_a_recipe().cfg).clone();
        cfg.exec_token = "short".into();
        let state = AppState::new(cfg);
        let why = state.exec("true".into(), &"short".into(), "test").await;
        assert_eq!(why.unwrap_err(), SHORT_TOKEN);
        std::fs::remove_dir_all(&state.cfg.root).unwrap();
    }

    /// What the program says, or a part of the refusal.
    type Wanted = Result<&'static str, &'static str>;

    /// What each door is asked of [`with_a_recipe`]: the input, the token shown, and what comes of
    /// it: what the program said, or why it was refused.
    pub(crate) fn asked_of_a_recipe() -> [(Value, &'static str, Wanted); 9] {
        let greet = |args: Value| json!({ "id": "local-root-just-greet", "args": args });
        let say = json!({ "id": "local-say-sh", "args": ["x; echo injected"] });
        let nobody = |id: &str| json!({ "id": id });
        [
            (greet(json!(["world-1.2"])), "", Ok("hello world-1.2\n")),
            (
                greet(json!(["x; echo injected"])),
                "",
                Err("puts it into a shell"),
            ),
            (greet(json!(["$(id)"])), "wrong", Err("holds '$'")),
            (greet(json!(["--dry-run"])), "", Err("starts with a dash")),
            // Whoever may run any command may write one here too.
            (
                greet(json!(["x; echo injected"])),
                TOKEN,
                Ok("hello x\ninjected\n"),
            ),
            (say, "", Ok("said x; echo injected\n")),
            (greet(json!(["a", "b"])), "", Err("at most 1 argument(s)")),
            (nobody("mcp-masscan"), "", Err("descriptive only")),
            (nobody("nobody"), "", Err("unknown capability")),
        ]
    }

    /// Holds one answer to what [`asked_of_a_recipe`] says, and the log with it: a call that is made
    /// is `invoke`, one that is not is `refused`, and neither line holds the token.
    pub(crate) fn answers(
        state: &AppState,
        input: &Value,
        wanted: Wanted,
        told: Result<Value, String>,
    ) {
        match wanted {
            Ok(said) => {
                let log = std::fs::read_to_string(&state.cfg.audit_log).unwrap();
                let line: Value = log.lines().nth_back(1).unwrap().parse().unwrap();
                assert_eq!(last(state)["detail"]["exit"], 0, "{input}");
                assert_eq!(told.unwrap()["stdout"], said, "{input}");
                assert_eq!(
                    (&line["action"], &line["detail"]),
                    (&json!("invoke"), input)
                );
            }
            Err(why) => {
                let told = told.unwrap_err();
                assert!(told.contains(why), "{input}: {told}");
                let kept = &last_refusal(state, "invoke");
                assert_eq!((&kept["id"], kept["args"].is_array()), (&input["id"], true));
            }
        }
    }

    /// Whether the log keeps a word that the caller of a mistyped input sent.
    pub(crate) fn keeps(state: &AppState, word: &str) -> bool {
        let log = std::fs::read_to_string(&state.cfg.audit_log).unwrap();
        log.contains(word)
    }

    /// Mistyped inputs of operations, with introspect mode off and with it on. The secret in them
    /// stands in an unknown field and in a value of the wrong type.
    pub(crate) fn with_a_secret() -> [(&'static str, Value); 4] {
        [
            ("tools", json!({ "remote": "m", "token": "s3cret" })),
            ("jobs", json!("s3cret")),
            (
                "scan",
                json!({ "remote": "m", "action": { "token": "s3cret" } }),
            ),
            ("library", json!({ "name": "l", "questions": "s3cret" })),
        ]
    }

    #[tokio::test]
    async fn a_right_that_ended_opens_no_command_and_no_capability() {
        let mut cfg = (*with_a_recipe().cfg).clone();
        let ann = json!([{ "id": "ann", "kind": "person", "until": "2026-01-01T00:00:00Z" }]);
        cfg.principals = serde_json::from_value(ann).unwrap();
        let who = cfg.principals[0].who();
        let state = AppState::new(cfg).by(Some(who));
        let ran = state.exec("id".into(), &"t".into(), "mcp").await;
        let wrote = state.rhai("1".into(), &"t".into(), "mcp").await;
        for why in [ran.err().unwrap(), wrote.err().unwrap()] {
            assert!(why.contains("the right of `ann` ended"), "{why}");
        }
    }

    /// A state whose log begins with nothing, in one of the modes.
    pub(crate) fn looks(introspect: bool, orchestrate: bool) -> AppState {
        let mut cfg = (*with_a_recipe().cfg).clone();
        (cfg.modes.introspect, cfg.modes.orchestrate) = (introspect, orchestrate);
        AppState::new(cfg)
    }

    /// A scanner inside weapon that takes its time over a plan, and what it was asked.
    pub(crate) fn slow_scanner() -> (AppState, Arc<Mutex<Vec<String>>>) {
        use weapon_core::transport::{Locals, Transport};
        struct Slow(Arc<Mutex<Vec<String>>>);
        impl Transport for Slow {
            fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
                let name = params["name"].as_str().unwrap_or(method).to_string();
                self.0.lock().unwrap().push(name.clone());
                if name == "tools/list" {
                    let whole = include_str!("../../../tests/scanner.json");
                    let whole: Value = serde_json::from_str(whole).unwrap();
                    return Ok(json!({ "tools": whole["tools"] }));
                }
                let mut told = json!({ "ranges": ["192.0.2.0/28"], "ports": "80", "rate": 100.0,
                    "transmits": true, "fingerprint": "f", "refusal": null });
                if name == "masscan_scan_plan" {
                    std::thread::sleep(Duration::from_millis(700));
                } else {
                    told = json!({ "id": "j-1", "plan": told });
                }
                Ok(json!({ "structuredContent": told }))
            }
        }
        let seen = Arc::<Mutex<Vec<String>>>::default();
        let (mut locals, asked) = (Locals::default(), seen.clone());
        let open = move |_: &RemoteMcp, _: &str, _: &Audit| -> Result<Box<dyn Transport>, String> {
            Ok(Box::new(Slow(asked.clone())))
        };
        locals.add("slow", Arc::new(open));
        let root = empty_root();
        let engagement = root.join("engagement.toml");
        let grant = "reference = 'r'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
                     seconds = 60\nexpires = '2999-01-01T00:00:00Z'";
        std::fs::write(&engagement, grant).unwrap();
        let scan = toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap();
        let state = AppState::new(Config {
            engagement,
            locals,
            audit_log: root.join("audit.jsonl"),
            local_token: "local".into(),
            root,
            federation: vec![RemoteMcp {
                name: "masscan".into(),
                url: "local:slow".into(),
                allow: vec!["masscan_scan_start".into()],
                scan: Some(scan),
                ..RemoteMcp::default()
            }],
            ..Config::default()
        });
        (state, seen)
    }

    /// The scan that [`slow_scanner`] is asked for.
    pub(crate) fn a_scan() -> Value {
        json!({ "remote": "masscan", "action": {
            "targets": ["192.0.2.0/28"], "ports": "80", "rate": 100, "seconds": 60 } })
    }

    /// Wait until the scanner was asked for the plan, so that the caller goes in the middle of it.
    pub(crate) async fn plans(seen: &Mutex<Vec<String>>) {
        let asked = || {
            seen.lock()
                .unwrap()
                .iter()
                .any(|s| s == "masscan_scan_plan")
        };
        while !asked() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The caller of the scan went while the scanner planned: nothing was started, and the log says so.
    pub(crate) async fn nothing_started(state: &AppState, seen: &Mutex<Vec<String>>) {
        let refused = || last(state)["action"] == "refused";
        let mut looks = 0;
        while !refused() && looks < 100 {
            looks += 1;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!seen
            .lock()
            .unwrap()
            .iter()
            .any(|s| s == "masscan_scan_start"));
        let kept = last_refusal(state, "remote.call");
        assert_eq!(kept["tool"], "masscan_scan_start");
        let why = last(state)["detail"]["why"].to_string();
        assert!(why.contains("the scan was not started"), "{why}");
    }

    #[tokio::test]
    async fn a_scan_whose_caller_waits_is_started_and_its_job_is_in_the_log() {
        let (state, seen) = slow_scanner();
        let job = state.operate("scan", a_scan(), "http").await.unwrap();
        assert_eq!(job["id"], "j-1");
        assert_eq!(seen.lock().unwrap().last().unwrap(), "masscan_scan_start");
        let log = std::fs::read_to_string(&state.cfg.audit_log).unwrap();
        let line: Value = log.lines().nth_back(1).unwrap().parse().unwrap();
        assert_eq!(last(&state)["action"], "end");
        let named = (&line["action"], &line["detail"]["job"]);
        assert_eq!(named, (&json!("remote.emit.started"), &json!("j-1")));
    }

    /// Whether a log that a script writes to all the time has come to rest.
    pub(crate) async fn rests(state: &AppState) -> bool {
        let size = || std::fs::metadata(&state.cfg.audit_log).map_or(0, |m| m.len());
        let pause = || tokio::time::sleep(std::time::Duration::from_millis(400));
        let (mut before, mut rests, mut looks) = (size(), false, 0);
        while !rests && looks < 5 {
            pause().await;
            let now = size();
            (rests, before, looks) = (now == before && now > 0, now, looks + 1);
        }
        rests
    }

    /// Writes to the log for ten seconds, unless something ends it.
    pub(crate) const BUSY: &str = "for i in 0..500 { log(i); sleep(0.02); }";
}
