//! Shared application state and operations used by both the HTTP and MCP
//! surfaces, so the two front-ends stay DRY over one core.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::{RwLock, Semaphore};
use tokio::task::JoinHandle;
use weapon_core::audit::Audit;
use weapon_core::capability::{execute_raw, CapabilityKind};
use weapon_core::operations::Desk;
use weapon_core::registry::Filter;
use weapon_core::request::{Invoke, Request};
use weapon_core::rhai_engine::{self, By, Event, Fault, Said};
use weapon_core::secret::{Known, Shown};
use weapon_core::{scripts, Config, Registry};

use crate::door::Knocks;
use crate::token;

/// The scripts whose callers wait for the answer.
#[derive(Default)]
struct Awaited {
    /// Nobody waits any more, so that a script which starts now ends at once.
    over: bool,
    stops: Vec<Weak<AtomicBool>>,
}

/// Held by the one who waits for a script. When the caller goes, the wait is dropped, and the script
/// stops.
struct Wait(Arc<AtomicBool>);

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
    awaited: Arc<Mutex<Awaited>>,
    began: Instant,
}

impl AppState {
    pub fn new(cfg: Config) -> Self {
        let reg = Arc::new(Registry::discover(&cfg));
        let audit = Audit::new(&cfg.audit_log);
        Self {
            cfg: Arc::new(cfg),
            reg: Arc::new(RwLock::new(reg)),
            audit,
            follows: Arc::new(Semaphore::new(crate::follow::MOST)),
            sockets: Arc::new(Semaphore::new(crate::live::MOST)),
            idle: crate::live::IDLE,
            reads: crate::live::READS,
            knocks: Arc::default(),
            awaited: Arc::default(),
            began: Instant::now(),
        }
    }

    /// Turn down a caller that has shown no token, and give back why. A flood of them is only
    /// counted.
    pub fn turn_away(&self, asked: &str, caller: &str, why: &str) -> String {
        self.turn_away_in(self.began.elapsed().as_secs() / 60, asked, caller, why)
    }

    fn turn_away_in(&self, minute: u64, asked: &str, caller: &str, why: &str) -> String {
        let noted = self.knocks.lock().map_or(Some(0), |mut all| {
            all.entry(why.into()).or_default().note(minute)
        });
        match noted {
            Some(0) => self.refuse(asked, caller, json!({}), why),
            Some(n) => self.refuse(asked, caller, json!({ "not_logged_before": n }), why),
            None => why.into(),
        }
    }

    fn wait(&self) -> Wait {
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

    pub async fn registry(&self) -> Arc<Registry> {
        self.reg.read().await.clone()
    }

    /// Record a request that is turned down, and give back why.
    pub fn refuse(&self, asked: &str, caller: &str, detail: Value, why: &str) -> String {
        self.audit.refuse(asked, caller, detail, why)
    }

    /// Refuse a caller of the server that does not show its local token. A server without one
    /// lets nobody in.
    pub fn knows(&self, shown: &Shown, asked: &str, caller: &str) -> Result<Known, String> {
        let known = self.cfg.knows(shown);
        known.ok_or_else(|| self.turn_away(asked, caller, token::NEEDED))
    }

    pub fn may_look(&self, asked: &str, caller: &str) -> Result<(), String> {
        let looked = self.cfg.may_look();
        looked.map_err(|why| match caller {
            // Reads of the server ask for no token, so anybody may send them.
            "http" | "live" if asked != "discover" => self.turn_away(asked, caller, &why),
            _ => self.refuse(asked, caller, json!({}), &why),
        })
    }

    pub fn may_orchestrate(&self, asked: &str, caller: &str, detail: Value) -> Result<(), String> {
        let ran = self.cfg.may_run();
        ran.map_err(|why| self.refuse(asked, caller, detail, &why))
    }

    /// Re-run discovery for a caller, who learns the new count.
    pub async fn discover(&self, caller: &str) -> Result<Value, String> {
        self.may_look("discover", caller)?;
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
        told
    }

    /// The capabilities a caller asks for in words: `kind`, `tag` and `query`.
    pub async fn list_json<'a>(
        &self,
        word: impl Fn(&str) -> Option<&'a str>,
        caller: &str,
    ) -> Result<Value, String> {
        self.may_look("list", caller)?;
        let filter = Filter::read(word)?;
        let reg = self.registry().await;
        Ok(json!(reg.list(&filter)))
    }

    pub async fn describe_json(&self, id: &str, caller: &str) -> Result<Option<Value>, String> {
        self.may_look("describe", caller)?;
        let reg = self.registry().await;
        Ok(reg.get(id).map(|c| json!(c)))
    }

    /// Run a capability. The input is an [`Invoke`], and the log holds it as it was asked.
    pub async fn invoke(&self, input: &Value, caller: &str) -> Result<Value, String> {
        let detail = Invoke::asked(input);
        self.may_orchestrate("invoke", caller, detail.clone())?;
        let refused = |why: String| self.refuse("invoke", caller, detail.clone(), &why);
        let Invoke { id, args } = Invoke::read(input).map_err(refused)?;
        let reg = self.registry().await;
        reg.permitted(&self.cfg.modes, &id).map_err(refused)?;
        self.audit
            .write("invoke", caller, detail)
            .map_err(message)?;

        // A Rhai pipeline capability runs its script through the engine rather
        // than spawning a process.
        if let Some(cap) = reg.get(&id) {
            if cap.kind == CapabilityKind::RhaiPipeline {
                let (cfg, audit, saved) = (self.cfg.clone(), self.audit.clone(), cap.clone());
                let (reg, caller) = (reg.clone(), caller.to_string());
                let wait = self.wait();
                let stop = wait.0.clone();
                return tokio::task::spawn_blocking(move || {
                    let (caller, shell) = (caller.as_str(), None);
                    let by = By {
                        caller,
                        shell,
                        stop,
                    };
                    rhai_engine::run_saved(&cfg, reg, audit, &saved, &args, by)
                })
                .await
                .map_err(message)?
                .map_err(message);
            }
        }

        let cfg = self.cfg.clone();
        let result = tokio::task::spawn_blocking(move || reg.invoke(&cfg.modes, &id, &args))
            .await
            .map_err(message)?
            .map_err(message)?;
        serde_json::to_value(result).map_err(message)
    }

    /// Run a script to its end, or until its caller no longer waits for it. Its `sh()` works only for
    /// a caller that knows the exec token.
    pub async fn rhai(&self, script: String, token: &Shown, caller: &str) -> Result<Said, String> {
        self.may_orchestrate("rhai", caller, json!({}))?;
        let reg = self.registry().await;
        let (cfg, shell) = (self.cfg.clone(), self.cfg.shell(token));
        let audit = self.audit.clone();
        let caller = caller.to_string();
        let wait = self.wait();
        let stop = wait.0.clone();
        tokio::task::spawn_blocking(move || {
            let caller = caller.as_str();
            let by = By {
                caller,
                shell,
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
        let found = found.unwrap_or_else(|e| Some(Fault::from(e.to_string())));
        found.into_iter().collect()
    }

    /// Run one of weapon's own operations (`weapon_core::operations`).
    pub async fn operate(
        &self,
        name: &'static str,
        input: Value,
        caller: &'static str,
    ) -> Result<Value, String> {
        let (cfg, audit) = (self.cfg.clone(), self.audit.clone());
        tokio::task::spawn_blocking(move || {
            let cfg = &cfg;
            Desk { cfg, audit, caller }.run(name, input)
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
        self.may_orchestrate("rhai", "live", json!({}))?;
        let (cfg, shell) = (self.cfg.clone(), self.cfg.shell(token));
        let (reg, audit) = (self.registry().await, self.audit.clone());
        Ok(tokio::task::spawn_blocking(move || {
            let caller = "live";
            let by = By {
                caller,
                shell,
                stop,
            };
            rhai_engine::run(&cfg, reg, audit, &script, by, tell)
        }))
    }

    /// Save a script of the workspace; it is a capability from then on.
    pub async fn save_script(&self, _: &Known, name: &str, script: &str) -> Result<(), String> {
        self.may_orchestrate("rhai.save", "live", json!({ "name": name }))?;
        self.audit
            .write("rhai.save", "live", json!({ "name": name }))
            .map_err(message)?;
        scripts::save(&self.cfg, name, script).map_err(message)?;
        self.rediscover().await;
        Ok(())
    }

    pub async fn exec(
        &self,
        command: String,
        token: &Shown,
        caller: &str,
    ) -> Result<Value, String> {
        let detail = json!({ "command": command });
        if !self.cfg.exec_allowed() {
            let why = "exec mode is disabled (set modes.exec and an exec token)";
            return Err(self.refuse("exec", caller, detail, why));
        }
        let Some(shell) = self.cfg.shell(token) else {
            return Err(self.refuse("exec", caller, detail, "invalid or missing exec token"));
        };
        self.audit.write("exec", caller, detail).map_err(message)?;
        let (root, hidden) = (self.cfg.root.clone(), self.cfg.secrets());
        let result =
            tokio::task::spawn_blocking(move || execute_raw(&shell, &command, &root, &hidden))
                .await
                .map_err(message)?
                .map_err(message)?;
        serde_json::to_value(result).map_err(message)
    }
}

/// What an error says, for a caller that gets text.
fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use weapon_core::Modes;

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

    fn empty_root() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "weapon-app-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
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
        assert!(s.invoke(&json!({ "id": "x" }), "t").await.is_err());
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
        assert!(s.exec("echo x".into(), &"".into(), "t").await.is_err());
        // enabled but wrong token
        let s = state_with(
            Modes {
                introspect: true,
                orchestrate: true,
                exec: true,
                elevated: false,
            },
            "secret",
        );
        assert!(s.exec("echo x".into(), &"wrong".into(), "t").await.is_err());
        // enabled, right token
        let ok = s
            .exec("printf ok".into(), &"secret".into(), "t")
            .await
            .unwrap();
        assert_eq!(ok["stdout"], "ok");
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
        assert!(s.invoke(&json!({ "id": "nope" }), "t").await.is_err());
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
        let counter = json!({ "id": "rhai-counter" });
        let out = s.invoke(&counter, "t").await.unwrap();
        assert_eq!(out["kind"], "rhai_pipeline");
        assert_eq!(out["printed"], json!(["5"]));
        let more = json!({ "id": "rhai-counter", "args": ["x"] });
        let extra = s.invoke(&more, "t").await;
        assert!(extra.unwrap_err().contains("no arguments"));
        assert!(out["result"].as_str().unwrap().parse::<i64>().unwrap() >= 1);
    }

    #[test]
    fn a_flood_of_strangers_leaves_a_line_with_its_count() {
        let mut cfg = Config::default();
        let name = format!("weapon-flood-{}.jsonl", std::process::id());
        cfg.audit_log = std::env::temp_dir().join(name);
        cfg.root = std::env::temp_dir().join("weapon-flood-none");
        let _ = std::fs::remove_file(&cfg.audit_log);
        let s = AppState::new(cfg);
        for minute in [1; 70].into_iter().chain([2]) {
            assert_eq!(s.turn_away_in(minute, "run", "live", "no"), "no");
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
            assert!(blind.may_look("list", "http").is_err());
        }
        assert_eq!(lines(), 61 + 60);
        assert!(blind.may_look("discover", "http").is_err());
        assert!(blind.knows(&"guess".into(), "run", "live").is_err());
        for _ in 0..70 {
            assert!(blind.may_look("list", "mcp").is_err());
        }
        assert_eq!(lines(), 61 + 60 + 2 + 70);
        std::fs::remove_file(&s.cfg.audit_log).unwrap();
    }

    #[tokio::test]
    async fn a_capability_marked_high_waits_for_elevated_mode() {
        let cap = json!([{ "id": "h", "kind": "plugin", "name": "h", "description": "", "source": "",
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
            let told = s.invoke(&json!({ "id": "h" }), "t").await;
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
        let out = s.invoke(&asked, "t").await.unwrap();
        assert_eq!(out["stdout"], "said x\n");
    }

    /// The site's labs answer these cases with their own models of the log and the two doors.
    #[tokio::test]
    async fn the_audit_and_doors_labs_agree() {
        let all: Value =
            serde_json::from_str(include_str!("../../../tests/lab-vectors.json")).unwrap();
        // The id of a recipe carries the name of its folder, and the lab shows it as `root`.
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
            let s = state(true, "t");
            let id = s.registry().await.all()[0].id.clone();
            match case["in"].as_str().unwrap() {
                "invoke" => drop(s.invoke(&json!({ "id": id }), "http").await),
                "unknown" => drop(s.invoke(&json!({ "id": "no-such-id" }), "http").await),
                "script" => drop(
                    s.rhai(format!("invoke(\"{id}\")"), &"".into(), "http")
                        .await,
                ),
                "exec_ok" => drop(s.exec("uname".into(), &"t".into(), "http").await),
                "exec_bad" => drop(s.exec("uname".into(), &"x".into(), "http").await),
                _ => drop(s.list_json(|_| None, "http").await),
            }
            let lines = std::fs::read_to_string(&log).unwrap_or_default();
            let actions: Vec<Value> = lines
                .lines()
                .map(|l| serde_json::from_str::<Value>(l).unwrap())
                .map(|l| json!([l["action"], l["detail"]]))
                .collect();
            assert_eq!(json!(actions), case["out"], "{case}");
        }
        for case in all["doors"].as_array().unwrap() {
            let set = |key: &str| case["in"][key] == true;
            let s = state(set("on"), if set("set") { "t" } else { "" });
            let sent = if set("sent") { "t" } else { "" };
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

    /// The last line of a log, which must be the refusal of `asked`.
    pub(crate) fn last_refusal(state: &AppState, asked: &str) -> Value {
        let log = std::fs::read_to_string(&state.cfg.audit_log).unwrap();
        let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
        assert_eq!(last["action"], "refused", "{last}");
        assert_eq!(last["detail"]["asked"], asked, "{last}");
        last["detail"]["request"].clone()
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
