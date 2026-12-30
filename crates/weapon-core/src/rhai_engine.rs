//! Rhai is weapon's extensibility layer: pipelines that compose capabilities.
//!
//! [`FUNCTIONS`] is the small, safe API a script gets. A fresh engine is built per run; the
//! registry is shared read-only. [`check`] says where a script does not parse, [`run`] tells
//! what it does while it runs, ends at the bounds of the configuration and can be stopped,
//! [`run_script`] answers its value with what it printed, and [`run_saved`] does so for a script that is a capability.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rhai::{Array, Engine, EvalAltResult, Map, Position};
use serde::Serialize;
use serde_json::json;

use crate::audit::Audit;
use crate::capability::{execute_raw, Capability, InvokeResult};
use crate::config::{Config, Modes, ScriptLimits};
use crate::operations::{Desk, OPERATIONS};
use crate::registry::{Call, Registry};
use crate::request::{Invoke, Request, UNREAD};
use crate::secret::Shell;

/// One function weapon gives to a script.
#[derive(Debug, Clone, Serialize)]
pub struct Function {
    pub name: &'static str,
    pub signature: &'static str,
    pub about: &'static str,
}

/// The text of `operate`. It is built from [`OPERATIONS`], so a new one needs no second place.
const OPERATE: &str = {
    const HEAD: &str = "Run an operation of weapon: ";
    const LONG: usize = {
        let (mut n, mut i) = (HEAD.len() + 2 * (OPERATIONS.len() - 1), 0);
        while i < OPERATIONS.len() {
            n += OPERATIONS[i].name.len();
            i += 1;
        }
        n
    };
    const TEXT: [u8; LONG] = {
        let (mut text, mut n, mut i) = ([0; LONG], 0, 0);
        while i <= OPERATIONS.len() {
            let part = if i == 0 { HEAD } else { OPERATIONS[i - 1].name }.as_bytes();
            let mut k = 0;
            if i > 1 {
                (text[n], text[n + 1]) = (b',', b' ');
                n += 2;
            }
            while k < part.len() {
                text[n] = part[k];
                (n, k) = (n + 1, k + 1);
            }
            i += 1;
        }
        text
    };
    match std::str::from_utf8(&TEXT) {
        Ok(text) => text,
        Err(_) => panic!(),
    }
};

/// The API of a script, for editors, agents and the OpenAPI document.
pub const FUNCTIONS: [Function; 7] = [
    Function {
        name: "list",
        signature: "list() -> array",
        about: "The ids of all capabilities; introspect mode only",
    },
    Function {
        name: "count",
        signature: "count() -> int",
        about: "The number of capabilities; introspect mode only",
    },
    Function {
        name: "invoke",
        signature: "invoke(id, args = []) -> string",
        about: "Run a capability; answers its result as JSON text",
    },
    Function {
        name: "sh",
        signature: "sh(command) -> string",
        about: "Run a shell command; exec mode only",
    },
    Function {
        name: "operate",
        signature: "operate(name, input) -> value",
        about: OPERATE,
    },
    Function {
        name: "log",
        signature: "log(value)",
        about: "Write a line to the audit log",
    },
    Function {
        name: "print",
        signature: "print(value)",
        about: "Show a value in the output",
    },
];

/// What a script does while it runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Print {
        text: String,
    },
    Log {
        message: String,
    },
    Call {
        name: String,
        args: Vec<String>,
    },
    Done {
        name: String,
        exit: Option<i32>,
        duration_ms: u128,
    },
}

/// Why a script did not parse or did not finish, and where, counted from 1.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fault {
    pub message: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

impl Fault {
    fn new(error: &dyn std::fmt::Display, at: Position) -> Self {
        Self {
            message: error.to_string(),
            line: at.line(),
            column: at.position(),
        }
    }
}

/// A fault that has no place in the script.
impl From<String> for Fault {
    fn from(message: String) -> Self {
        Self::new(&message, Position::NONE)
    }
}

type Answer = Result<String, Box<EvalAltResult>>;
type Value = Result<rhai::Dynamic, Box<EvalAltResult>>;

fn engine() -> Engine {
    let mut engine = Engine::new();
    engine.set_max_expr_depths(128, 128);
    engine
}

/// Parse a script without running it.
pub fn check(script: &str) -> Option<Fault> {
    let parsed = engine().compile(script);
    parsed.err().map(|e| Fault::new(&e, e.position()))
}

/// How many printed bytes an answer holds. A script that prints for ever fills no memory.
const MOST_PRINTED: usize = 1 << 20;

/// What a finished script leaves: its value, and the lines it printed on the way.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Said {
    pub result: String,
    pub printed: Vec<String>,
    /// Lines printed after the answer was full, which it leaves out.
    #[serde(skip_serializing_if = "none")]
    pub left_out: usize,
}

fn none(count: &usize) -> bool {
    *count == 0
}

impl Said {
    fn print(&mut self, text: String) {
        let held: usize = self.printed.iter().map(String::len).sum();
        if self.left_out > 0 || held + text.len() > MOST_PRINTED {
            self.left_out += 1;
        } else {
            self.printed.push(text);
        }
    }
}

/// Who starts a script, whether it may use the shell, and what stops it.
pub struct By<'a> {
    pub caller: &'a str,
    pub shell: Option<Shell>,
    pub stop: Arc<AtomicBool>,
}

impl<'a> By<'a> {
    /// A caller without a shell, whom nothing stops.
    pub fn new(caller: &'a str) -> Self {
        Self {
            caller,
            shell: None,
            stop: Arc::default(),
        }
    }
}

/// Run a Rhai pipeline to its end, or until it is stopped. Blocking; call from a blocking context.
pub fn run_script(
    cfg: &Config,
    reg: Arc<Registry>,
    audit: Audit,
    script: &str,
    by: By,
) -> anyhow::Result<Said> {
    let said = Rc::new(RefCell::new(Said::default()));
    let sink = said.clone();
    let hear = move |event| {
        if let Event::Print { text } = event {
            sink.borrow_mut().print(text);
        }
    };
    let value = run(cfg, reg, audit, script, by, hear);
    let result = value.map_err(|e| anyhow::anyhow!("rhai error: {}", e.message))?;
    let said = said.take();
    Ok(Said { result, ..said })
}

/// Run a script of the workspace by its place in the registry. It gets no shell, whoever calls,
/// and no arguments, because a script has no way to read them.
pub fn run_saved(
    cfg: &Config,
    reg: Arc<Registry>,
    audit: Audit,
    saved: &Capability,
    args: &[String],
    by: By,
) -> anyhow::Result<serde_json::Value> {
    anyhow::ensure!(
        args.is_empty(),
        "`{}` is a script and takes no arguments",
        saved.id
    );
    let script = std::fs::read_to_string(&saved.source)?;
    let by = By { shell: None, ..by };
    let mut told = json!(run_script(cfg, reg, audit, &script, by)?);
    told["kind"] = json!(saved.kind);
    Ok(told)
}

/// Why a run may not go on.
#[derive(Clone)]
struct End {
    stop: Arc<AtomicBool>,
    began: Instant,
    limits: ScriptLimits,
}

impl End {
    fn reached(&self) -> Option<String> {
        if self.stop.load(Ordering::Relaxed) {
            return Some("stopped".into());
        }
        let seconds = self.limits.seconds;
        let over = self.began.elapsed() >= Duration::from_secs(seconds.get());
        over.then(|| format!("it ran longer than {seconds} seconds (script.seconds)"))
    }

    /// The fault of a run. Rhai's own text of an end leaves out which one it was.
    fn fault(&self, error: &EvalAltResult) -> Fault {
        let why = match error.unwrap_inner() {
            EvalAltResult::ErrorTerminated(why, _) => why.to_string(),
            EvalAltResult::ErrorTooManyOperations(_) => {
                let most = self.limits.operations;
                format!("it took more than {most} steps (script.operations)")
            }
            _ => return Fault::new(error, error.position()),
        };
        let told = format!("Script terminated: {why}");
        Fault::new(&told, error.position())
    }
}

/// How many steps pass between two looks at the clock.
const STEPS: u64 = 256;

/// What the functions of one run share.
struct Host {
    reg: Arc<Registry>,
    audit: Audit,
    caller: String,
    shell: Option<Shell>,
    end: End,
    tell: Box<dyn Fn(Event)>,
}

impl Host {
    fn goes_on(&self) -> Result<(), Box<EvalAltResult>> {
        let end = self.end.reached().map(rhai::Dynamic::from);
        end.map_or(Ok(()), |why| {
            Err(EvalAltResult::ErrorTerminated(why, Position::NONE).into())
        })
    }

    /// Rhai's own `sleep` would wait past every end.
    fn sleep(&self, seconds: f64) -> Result<(), Box<EvalAltResult>> {
        const SLICE: Duration = Duration::from_millis(50);
        let wanted = Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX);
        let began = Instant::now();
        while let Some(left) = wanted.checked_sub(began.elapsed()) {
            self.goes_on()?;
            std::thread::sleep(left.min(SLICE));
        }
        Ok(())
    }

    /// Record a call, tell it, run it and tell its end. A stopped run starts nothing more.
    fn call(
        &self,
        action: &str,
        detail: serde_json::Value,
        name: &str,
        args: &[String],
        work: impl FnOnce() -> anyhow::Result<InvokeResult>,
    ) -> Answer {
        self.goes_on()?;
        self.audit
            .write(action, &self.caller, detail)
            .map_err(|e| e.to_string())?;
        (self.tell)(Event::Call {
            name: name.into(),
            args: args.to_vec(),
        });
        let r = work().map_err(|e| e.to_string())?;
        (self.tell)(Event::Done {
            name: name.into(),
            exit: r.exit,
            duration_ms: r.duration_ms,
        });
        Ok(json!(r).to_string())
    }

    /// The error of a call that is not made; the log keeps it.
    fn refuse(&self, asked: &str, detail: serde_json::Value, why: String) -> Box<EvalAltResult> {
        self.audit.refuse(asked, &self.caller, detail, why).into()
    }

    fn invoke(&self, modes: &Modes, id: &str, args: &[String]) -> Answer {
        self.goes_on()?;
        let detail = json!({ "id": id, "args": args });
        let open = modes.orchestrate.then_some(());
        let judged = open
            .ok_or_else(|| "orchestrate mode is disabled".to_string())
            .and_then(|()| self.reg.judge(modes, id, args, self.shell.as_ref()))
            .and_then(|call| match call {
                Call::Program(program) => Ok(program),
                Call::Script(_) => Err(format!("`{id}` is a script and no script runs another")),
            });
        let program = judged.map_err(|why| self.refuse("rhai.invoke", detail.clone(), why))?;
        self.call("rhai.invoke", detail, id, args, || program.run())
    }
}

/// Rhai's own `to_json` writes a control character as `\u{0}`, which is no JSON, and a banner of
/// a scanned host holds such characters.
pub(crate) fn write_real_json(engine: &mut Engine) {
    engine.register_fn("to_json", |map: Map| -> Answer {
        let told = serde_json::to_string(&rhai::Dynamic::from_map(map));
        Ok(told.as_ref().map_err(ToString::to_string).cloned()?)
    });
}

/// Run a script and `tell` what it does. Setting `by.stop` ends it at its next step, and so do the
/// bounds of the configuration; a capability that already runs is waited for, never killed. Blocking.
pub fn run(
    cfg: &Config,
    reg: Arc<Registry>,
    audit: Audit,
    script: &str,
    by: By,
    tell: impl Fn(Event) + 'static,
) -> Result<String, Fault> {
    let By {
        caller,
        shell,
        stop,
    } = by;
    let mut engine = engine();
    write_real_json(&mut engine);
    let end = End {
        stop,
        began: Instant::now(),
        limits: cfg.script.clone(),
    };
    let host = Rc::new(Host {
        reg,
        audit,
        caller: caller.into(),
        shell,
        end: end.clone(),
        tell: Box::new(tell),
    });
    engine.set_max_operations(end.limits.operations.get());
    let at = end.clone();
    engine.on_progress(move |step| {
        let looks = step % STEPS == 0 || at.stop.load(Ordering::Relaxed);
        looks.then(|| at.reached()).flatten().map(Into::into)
    });

    let h = host.clone();
    engine.register_fn("sleep", move |seconds: i64| h.sleep(seconds as f64));
    let h = host.clone();
    engine.register_fn("sleep", move |seconds: f64| h.sleep(seconds));

    let h = host.clone();
    engine.on_print(move |text| (h.tell)(Event::Print { text: text.into() }));

    let look = cfg.may_look();
    let may_look = look.clone();
    let h = host.clone();
    engine.register_fn("list", move || -> Result<Array, Box<EvalAltResult>> {
        let look = may_look.clone();
        look.map_err(|why| h.refuse("rhai.list", json!({}), why))?;
        Ok(h.reg.all().iter().map(|c| c.id.clone().into()).collect())
    });

    let h = host.clone();
    engine.register_fn("count", move || -> Result<i64, Box<EvalAltResult>> {
        let look = look.clone();
        look.map_err(|why| h.refuse("rhai.count", json!({}), why))?;
        Ok(h.reg.len() as i64)
    });

    let modes = Rc::new(cfg.modes.clone());
    let (h, m) = (host.clone(), modes.clone());
    engine.register_fn("invoke", move |id: &str| -> Answer {
        h.invoke(&m, id, &[])
    });

    let h = host.clone();
    engine.register_fn("invoke", move |id: &str, args: Array| -> Answer {
        let args: serde_json::Value = rhai::serde::from_dynamic(&args.into())?;
        let input = json!({ "id": id, "args": args });
        let asked = Invoke::read(&input).inspect_err(|_| {
            drop(h.refuse("rhai.invoke", json!({ "id": id }), UNREAD.into()));
        })?;
        h.invoke(&modes, &asked.id, &asked.args)
    });

    let (root, hidden) = (cfg.root.clone(), cfg.secrets());
    let h = host.clone();
    engine.register_fn("sh", move |command: &str| -> Answer {
        h.goes_on()?;
        let detail = json!({ "command": command });
        let Some(shell) = &h.shell else {
            let why = "exec mode is disabled (set modes.exec and an exec token)".into();
            return Err(h.refuse("rhai.sh", detail, why));
        };
        h.call("rhai.sh", detail, "sh", &[command.into()], || {
            Ok(execute_raw(shell, command, &root, &hidden)?)
        })
    });

    let (h, whole) = (host.clone(), cfg.clone());
    engine.register_fn("operate", move |name: &str, input: Map| -> Value {
        h.goes_on()?;
        let input = rhai::serde::from_dynamic(&input.into())?;
        (h.tell)(Event::Call {
            name: name.into(),
            args: vec![],
        });
        let desk = Desk {
            cfg: &whole,
            audit: h.audit.clone(),
            caller: &h.caller,
            gone: h.end.stop.clone(),
        };
        rhai::serde::to_dynamic(desk.run(name, input)?)
    });

    engine.register_fn("log", move |value: rhai::Dynamic| {
        let message = value.to_string();
        host.audit
            .record("rhai.log", &host.caller, json!({ "message": message }));
        (host.tell)(Event::Log { message });
    });

    let value = engine.eval::<rhai::Dynamic>(script);
    value.map(|v| v.to_string()).map_err(|e| end.fault(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{Capability, CapabilityKind, Danger, Invocation};
    use crate::secret::tests::with_shell;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// As the command line runs one: nobody stops it, and the mode alone opens the shell.
    fn run_script(
        cfg: &Config,
        reg: Arc<Registry>,
        audit: Audit,
        script: &str,
        caller: &str,
    ) -> anyhow::Result<Said> {
        let shell = cfg.operators_shell();
        let by = By::new(caller);
        super::run_script(cfg, reg, audit, script, By { shell, ..by })
    }

    fn echo_registry() -> Arc<Registry> {
        Arc::new(Registry::new(vec![Capability {
            id: "echo".into(),
            kind: CapabilityKind::Script,
            name: "echo".into(),
            description: "echo".into(),
            source: PathBuf::from("/x"),
            module: None,
            tags: vec![],
            danger: Danger::Low,
            invocation: Some(Invocation {
                program: "/bin/echo".into(),
                args: vec!["hi".into()],
                cwd: std::env::temp_dir(),
                max_extra: None,
            }),
        }]))
    }

    fn audit() -> Audit {
        Audit::new(std::env::temp_dir().join(format!("weapon-rhai-{}.jsonl", std::process::id())))
    }

    #[test]
    fn a_script_sees_no_capabilities_when_introspect_is_off() {
        let mut cfg = Config::default();
        cfg.modes.introspect = false;
        for script in ["count()", "list()"] {
            let end = run_script(&cfg, echo_registry(), audit(), script, "test");
            let why = end.unwrap_err().to_string();
            assert!(why.contains("introspect mode is disabled"), "{why}");
        }
        let known = r#"invoke("echo")"#;
        assert!(run_script(&cfg, echo_registry(), audit(), known, "test").is_ok());
    }

    #[test]
    fn count_and_list_work() {
        let cfg = Config::default();
        let out = run_script(&cfg, echo_registry(), audit(), "count()", "test").unwrap();
        assert_eq!(out.result, "1");
    }

    #[test]
    fn an_answer_holds_what_was_printed_up_to_a_limit() {
        let cfg = Config::default();
        let say =
            |script: &str| run_script(&cfg, echo_registry(), audit(), script, "test").unwrap();
        let said = say(r#"print("a"); print(#{ b: 1 }); log(42); 7"#);
        let whole = json!({ "result": "7", "printed": ["a", "#{\"b\": 1}"] });
        assert_eq!(json!(said), whole);
        let said =
            say(r#"let s = "x"; s.pad(400000, 'x'); for i in 0..5 { print(s); } print("y")"#);
        assert_eq!(
            (said.printed.len(), json!(said)["left_out"].as_u64()),
            (2, Some(4))
        );
    }

    #[test]
    fn a_saved_script_gets_no_shell_and_no_arguments() {
        let source = std::env::temp_dir().join(format!("weapon-saved-{}.rhai", std::process::id()));
        std::fs::write(
            &source,
            r#"print("hello"); let end = "ran"; try { sh("true"); } catch(why) { end = why; } end"#,
        )
        .unwrap();
        let saved = Capability {
            kind: CapabilityKind::RhaiPipeline,
            source: source.clone(),
            ..echo_registry().all()[0].clone()
        };
        let cfg = with_shell();
        let ask = |args: &[String]| {
            let (shell, by) = (cfg.operators_shell(), By::new("test"));
            let by = By { shell, ..by };
            run_saved(&cfg, echo_registry(), audit(), &saved, args, by)
        };
        let told = ask(&[]).unwrap();
        assert_eq!(
            (&told["kind"], &told["printed"]),
            (&json!("rhai_pipeline"), &json!(["hello"]))
        );
        let refused = told["result"].as_str().unwrap();
        assert!(refused.contains("exec mode is disabled"), "{told}");
        assert!(ask(&["x".into()])
            .unwrap_err()
            .to_string()
            .contains("no arguments"));
        std::fs::remove_file(source).unwrap();
        assert!(ask(&[]).is_err());
    }

    #[test]
    fn a_call_that_cannot_be_logged_is_not_made() {
        let (cfg, deaf) = (Config::default(), Audit::new("src"));
        let end = run_script(&cfg, echo_registry(), deaf, r#"invoke("echo")"#, "test");
        assert!(end.unwrap_err().to_string().contains("directory"));
    }

    #[test]
    fn invoke_runs_capability() {
        let cfg = Config::default();
        let out = run_script(&cfg, echo_registry(), audit(), r#"invoke("echo")"#, "test").unwrap();
        assert!(out.result.contains("\"stdout\"") && out.result.contains("hi"));
    }

    #[test]
    fn the_text_of_operate_names_every_operation() {
        let names = OPERATIONS.map(|o| o.name).join(", ");
        assert_eq!(OPERATE, format!("Run an operation of weapon: {names}"));
    }

    #[test]
    fn operate_runs_the_operations_and_can_be_stopped() {
        let cfg = Config::default();
        let ask = r#"operate("tools", #{ remote: "nobody" })"#;
        let end = run_script(&cfg, echo_registry(), audit(), ask, "test");
        assert!(end.unwrap_err().to_string().contains("nobody"));
        let by = By::new("test");
        by.stop.store(true, Ordering::Relaxed);
        let end = run(&cfg, echo_registry(), audit(), ask, by, drop);
        assert!(end.unwrap_err().message.contains("terminated"));
    }

    #[test]
    fn a_refused_call_of_a_script_is_logged_and_told_why() {
        let path = std::env::temp_dir().join(format!("weapon-rhai-no-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut high = echo_registry().all()[0].clone();
        high.danger = Danger::High;
        let reg = Arc::new(Registry::new(vec![high]));
        let mut cfg = Config::default();
        cfg.modes.introspect = false;
        for (orchestrate, script, wanted) in [
            (true, r#"invoke("echo")"#, "elevated mode"),
            (false, r#"invoke("echo")"#, "orchestrate mode"),
            (true, r#"sh("true")"#, "exec mode"),
            (true, "list()", "introspect mode"),
            (true, "count()", "introspect mode"),
        ] {
            cfg.modes.orchestrate = orchestrate;
            let end = run_script(&cfg, reg.clone(), Audit::new(&path), script, "test");
            let why = end.unwrap_err().to_string();
            assert!(why.contains(wanted), "{why}");
            let log = std::fs::read_to_string(&path).unwrap();
            let last = log.lines().last().unwrap();
            assert!(last.contains("\"refused\"") && last.contains(wanted));
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 5);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn sh_blocked_without_exec() {
        let cfg = Config::default(); // exec off
        let err = run_script(&cfg, echo_registry(), audit(), r#"sh("echo x")"#, "test");
        assert!(err.is_err(), "sh must be blocked when exec is off");
    }

    #[test]
    fn sh_runs_with_exec() {
        let mut cfg = Config::default();
        cfg.modes.exec = true;
        cfg.exec_token = "t".into();
        cfg.root = std::env::temp_dir();
        let out = run_script(&cfg, echo_registry(), audit(), r#"sh("printf ok")"#, "test").unwrap();
        assert!(out.result.contains("ok"));
    }

    #[test]
    fn list_log_and_invoke_with_arguments() {
        let script = r#"log("note"); list()[0] + invoke("echo", ["there"])"#;
        let out = run_script(&Config::default(), echo_registry(), audit(), script, "test").unwrap();
        let said = out.result;
        assert!(said.starts_with("echo{") && said.contains("hi there"));
    }

    #[test]
    fn invoke_is_refused_when_orchestration_is_off() {
        let mut cfg = Config::default();
        cfg.modes.orchestrate = false;
        let err = run_script(&cfg, echo_registry(), audit(), r#"invoke("echo")"#, "test")
            .unwrap_err()
            .to_string();
        assert!(err.contains("orchestrate mode is disabled"), "got: {err}");
    }

    #[test]
    fn a_failed_run_is_an_error_of_the_script() {
        let mut cfg = Config::default();
        cfg.modes.exec = true;
        cfg.exec_token = "t".into();
        cfg.root = PathBuf::from("/does/not/exist");
        for script in [r#"sh("true")"#, r#"invoke("nope")"#] {
            assert!(run_script(&cfg, echo_registry(), audit(), script, "test").is_err());
        }
    }

    fn told(cfg: &Config, script: &str) -> (Result<String, Fault>, Vec<Event>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (sink, mut by) = (seen.clone(), By::new("test"));
        by.shell = cfg.operators_shell();
        let flag = by.stop.clone();
        let said = run(cfg, echo_registry(), audit(), script, by, move |e| {
            // The script itself says when the reader presses Stop.
            let halt = e
                == Event::Log {
                    message: "halt".into(),
                };
            flag.fetch_or(halt, Ordering::Relaxed);
            sink.lock().unwrap().push(e);
        });
        let seen = seen.lock().unwrap().clone();
        (said, seen)
    }

    #[test]
    fn a_run_tells_what_it_does() {
        let script = r#"print(41 + 1); log("note"); invoke("echo", ["there"]); 7"#;
        let (value, seen) = told(&Config::default(), script);
        assert_eq!(value.unwrap(), "7");
        assert_eq!(seen[0], Event::Print { text: "42".into() });
        assert_eq!(json!(seen[1]), json!({ "type": "log", "message": "note" }));
        let call = json!({ "type": "call", "name": "echo", "args": ["there"] });
        assert_eq!(json!(seen[2]), call);
        assert_eq!(json!(seen[3])["exit"], 0);
        assert_eq!(seen.len(), 4);
    }

    #[test]
    fn a_stopped_run_ends_and_starts_nothing_more() {
        for script in [
            r#"log("halt"); loop {}"#,
            r#"try { log("halt"); invoke("echo") } catch { } loop {}"#,
        ] {
            let (value, seen) = told(&Config::default(), script);
            let why = value.unwrap_err().message;
            assert!(why.contains("terminated"), "got: {why}");
            assert_eq!(seen.len(), 1, "{seen:?}");
        }
        // The flag alone refuses a call, whatever the engine's own check does.
        let host = Host {
            reg: echo_registry(),
            audit: audit(),
            caller: "test".into(),
            shell: None,
            end: End {
                stop: Arc::new(AtomicBool::new(true)),
                began: Instant::now(),
                limits: ScriptLimits::default(),
            },
            tell: Box::new(|_| {}),
        };
        (host.tell)(Event::Print { text: "".into() });
        assert!(host.invoke(&Modes::default(), "echo", &[]).is_err());
    }

    #[test]
    fn what_a_script_writes_as_json_is_json() {
        let text = "\0 \u{1b}[0m ' \" \\ \n \u{fffd} č";
        let map = json!({ "text": text, "none": null, "list": [1, true, { "deep": text }] });
        let quoted = serde_json::to_string(&map.to_string()).unwrap();
        let (value, _) = told(
            &Config::default(),
            &format!("parse_json({quoted}).to_json()"),
        );
        let read: serde_json::Value = serde_json::from_str(&value.unwrap()).unwrap();
        assert_eq!(read, map);
    }

    #[test]
    fn a_fault_says_where() {
        assert_eq!(check("let a = 1;\na + 1"), None);
        let fault = check("let a = 1;\nlet = 2;").unwrap();
        assert_eq!((fault.line, fault.column), (Some(2), Some(5)));
        let (value, _) = told(&Config::default(), "let a = 1;\nnope(a)");
        assert_eq!(value.unwrap_err().line, Some(2));
        assert_eq!(Fault::from("lost".to_string()).line, None);
    }

    #[test]
    fn every_function_named_for_a_script_is_there() {
        for f in FUNCTIONS {
            let args = match f.signature {
                s if s.contains("()") => "",
                s if s.contains("input") => "\"nothing\", #{}",
                _ => "\"echo\"",
            };
            let mut cfg = Config::default();
            cfg.modes.exec = true;
            cfg.exec_token = "t".into();
            cfg.root = std::env::temp_dir();
            let (value, _) = told(&cfg, &format!("{}({args})", f.name));
            let refused = value.is_err_and(|why| !why.message.contains("no operation"));
            assert!(!refused, "{}", f.name);
            assert!(f.signature.starts_with(f.name) && !f.about.is_empty());
        }
    }

    #[test]
    fn an_argument_that_is_no_text_is_refused_and_not_logged() {
        let path = std::env::temp_dir().join(format!("weapon-rhai-args-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let ask = r#"invoke("echo", ["--ports", 80, "x"])"#;
        let cfg = Config::default();
        let end = run_script(&cfg, echo_registry(), Audit::new(&path), ask, "test");
        let why = end.unwrap_err().to_string();
        assert!(why.contains("80"), "{why}");
        let log = std::fs::read_to_string(&path).unwrap();
        let line: serde_json::Value = serde_json::from_str(&log).unwrap();
        assert_eq!(line["action"], "refused");
        assert_eq!(line["detail"]["request"], json!({ "id": "echo" }));
        assert_eq!(line["detail"]["why"], UNREAD);
        std::fs::remove_file(path).unwrap();
    }

    /// What `invoke` turns down is a refusal in the log and no call, and a recipe gets no word that
    /// its shell would read as more, unless the script itself has a shell.
    #[test]
    fn a_script_gives_a_recipe_plain_words_and_its_refusals_are_logged_as_such() {
        let path = std::env::temp_dir().join(format!("weapon-rhai-plain-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let recipe = Capability {
            id: "recipe".into(),
            kind: CapabilityKind::JustRecipe,
            ..echo_registry().all()[0].clone()
        };
        let saved = Capability {
            id: "saved".into(),
            kind: CapabilityKind::RhaiPipeline,
            ..recipe.clone()
        };
        let reg = Arc::new(Registry::new(vec![recipe, saved]));
        let ask = |cfg: &Config, script: &str| {
            let end = run_script(cfg, reg.clone(), Audit::new(&path), script, "test");
            let log = std::fs::read_to_string(&path).unwrap();
            let last: serde_json::Value =
                serde_json::from_str(log.lines().last().unwrap()).unwrap();
            (end.map_err(|e| e.to_string()), last["action"].clone())
        };
        let shut = Config::default();
        for (script, wanted) in [
            (r#"invoke("recipe", ["x; id"])"#, "puts it into a shell"),
            (r#"invoke("saved")"#, "no script runs another"),
            (r#"invoke("nobody")"#, "unknown capability"),
        ] {
            let (end, action) = ask(&shut, script);
            assert!(end.unwrap_err().contains(wanted), "{script}");
            assert_eq!(action, "refused", "{script}");
        }
        for (cfg, word) in [(shut, "x"), (with_shell(), "x; id")] {
            let (end, action) = ask(&cfg, &format!("invoke(\"recipe\", [\"{word}\"])"));
            assert!(end.unwrap().result.contains(&format!("hi {word}")));
            assert_eq!(action, "rhai.invoke");
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_script_has_an_end_by_time_and_by_steps() {
        let ends = |bounds: &str, script: &str| {
            let cfg: Config = toml::from_str(&format!("[script]\n{bounds}")).unwrap();
            let end = run_script(&cfg, echo_registry(), audit(), script, "test");
            end.unwrap_err().to_string()
        };
        let long = "seconds = 1\noperations = 1000000000000";
        for script in [
            "loop {}",
            "sleep(60)",
            "sleep(60.5)",
            r#"loop { sleep(0.01); invoke("echo") }"#,
        ] {
            let why = ends(long, script);
            assert!(why.contains("1 seconds (script.seconds)"), "{why}");
        }
        let why = ends("operations = 1000", "try { loop {} } catch { 1 }");
        assert!(why.contains("1000 steps (script.operations)"), "{why}");
        // A bound of nothing would be none for the engine, so the configuration refuses it.
        for none in ["seconds = 0", "operations = 0"] {
            let read = toml::from_str::<Config>(&format!("[script]\n{none}"));
            assert!(read.unwrap_err().to_string().contains("nonzero"));
        }
        let short = "sleep(0); sleep(-1); sleep(0.001); 7";
        let end = run_script(&Config::default(), echo_registry(), audit(), short, "test");
        assert_eq!(end.unwrap().result, "7");
    }
}
