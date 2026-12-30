//! Rhai is weapon's extensibility layer: pipelines that compose capabilities.
//!
//! [`FUNCTIONS`] is the small, safe API a script gets. A fresh engine is built per run; the
//! registry is shared read-only. Every engine of weapon, the reactor's too, comes from [`engine`], so
//! none is without a bound. [`check`] says where a script does not parse, [`run`] tells
//! what it does while it runs, ends at the bounds of the configuration and can be stopped,
//! [`run_script`] answers its value with what it printed, and [`run_saved`] does so for a script that is a capability.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rhai::module_resolvers::DummyModuleResolver;
use rhai::{Array, Engine, EvalAltResult, ImmutableString, LexError, Map, OptimizationLevel};
use rhai::{ParseErrorType, Position, Token, AST};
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

/// How deep a script nests and how deep its functions call each other. They are no settings: more
/// would not fit the stack of a thread, and that ends the whole program.
const DEPTH: usize = 64;
const CALLS: usize = 16;
/// The most arguments of one call. Each is a value of its own, and no variable.
const ARGUMENTS: usize = 32;
const NO_IMPORT: &str =
    "`import` is refused: a script runs no other file, because it could name any file \
    that the user of weapon can read";

/// The bounds of one engine.
#[derive(Debug, Clone)]
pub struct Bounds {
    /// How long it goes on, reading the script and waiting included.
    pub time: Duration,
    /// The most steps, as Rhai counts them.
    pub operations: u64,
    text_bytes: usize,
    items: usize,
    variables: usize,
    /// What the settings of the first two are called.
    named: [&'static str; 2],
}

impl Bounds {
    fn too_large(&self) -> String {
        format!(
            "a value holds more than {} bytes of text (script.text_bytes) \
            or {} entries (script.items)",
            self.text_bytes, self.items
        )
    }
}

impl ScriptLimits {
    fn bounds(&self, seconds: u64, operations: u64, named: [&'static str; 2]) -> Bounds {
        Bounds {
            time: Duration::from_secs(seconds),
            operations,
            text_bytes: self.text_bytes.get(),
            items: self.items.get(),
            variables: self.variables.get(),
            named,
        }
    }

    /// The bounds of a script that somebody starts, and of looking for its faults.
    pub fn of_a_run(&self) -> Bounds {
        let named = ["script.seconds", "script.operations"];
        self.bounds(self.seconds.get(), self.operations.get(), named)
    }

    /// The bounds of one handler and one event, and of loading the handlers.
    pub fn of_a_reaction(&self) -> Bounds {
        let named = ["script.reaction_seconds", "script.reaction_operations"];
        let operations = self.reaction_operations.get();
        self.bounds(self.reaction_seconds.get(), operations, named)
    }
}

/// The one way to an engine. It carries every bound, and a `sleep` that keeps to them: Rhai's own would
/// wait past every end.
pub(crate) fn engine(end: &End) -> Engine {
    let bounds = &end.bounds;
    let mut engine = Engine::new();
    // Folding the constants of a script runs it while it is read: a few lines made a gigabyte of
    // text, and each `switch` in another doubled the time.
    engine.set_optimization_level(OptimizationLevel::None);
    engine.set_max_expr_depths(DEPTH, DEPTH);
    engine.set_max_call_levels(CALLS);
    engine.set_max_operations(bounds.operations);
    engine.set_max_variables(bounds.variables);
    engine.set_max_string_size(bounds.text_bytes);
    engine.set_max_array_size(bounds.items);
    engine.set_max_map_size(bounds.items);
    // Rhai's own resolver opens files. The parser refuses the word already, and says why.
    engine.set_module_resolver(DummyModuleResolver::new());
    write_real_json(&mut engine);

    let at = end.clone();
    engine.on_progress(move |step| {
        let looks = step % STEPS == 0 || at.stop.load(Ordering::Relaxed);
        looks.then(|| at.reached()).flatten().map(Into::into)
    });
    let (at, open) = (end.clone(), RefCell::new(Vec::new()));
    let read = move |token, _, _: &_| {
        if at.reached().is_some() {
            return cut_off();
        }
        if token == Token::Import {
            return Token::LexError(LexError::Runtime(NO_IMPORT.into()).into());
        }
        if crowded(&mut open.borrow_mut(), &token) {
            let why = format!("a call takes at most {ARGUMENTS} arguments");
            return Token::LexError(LexError::Runtime(why).into());
        }
        token
    };
    // Rhai calls a hook deprecated that may change with a version, and says so itself.
    #[expect(deprecated)]
    engine.on_parse_token(read);

    let at = end.clone();
    engine.register_fn("sleep", move |seconds: i64| at.sleep(seconds as f64));
    let at = end.clone();
    engine.register_fn("sleep", move |seconds: f64| at.sleep(seconds));
    let most = bounds.text_bytes;
    let filled = move |text: &mut ImmutableString, len: i64, with: &str| pad(text, len, with, most);
    engine.register_fn("pad", filled);
    engine
}

/// Rhai's own never ends when there is nothing to pad with, and no bound reaches into it.
fn pad(
    text: &mut ImmutableString,
    len: i64,
    with: &str,
    most: usize,
) -> Result<(), Box<EvalAltResult>> {
    let wanted = usize::try_from(len).unwrap_or(0);
    if wanted <= most {
        let missing = wanted.saturating_sub(text.chars().count());
        *text += with.chars().cycle().take(missing).collect::<String>();
    }
    if wanted.max(text.len()) > most {
        let what = "Length of string".into();
        return Err(EvalAltResult::ErrorDataTooLarge(what, Position::NONE).into());
    }
    Ok(())
}

/// What the parser gets for a word once it has to end. After the inside of a text such as `\`${1}\`` it
/// takes only a fault of that text, and panics at any other.
fn cut_off() -> Token {
    Token::LexError(LexError::UnterminatedString.into())
}

/// Whether this word begins an argument too many. `open` has the brackets that are open, and for a round
/// one how many commas came.
fn crowded(open: &mut Vec<Option<usize>>, token: &Token) -> bool {
    match token {
        Token::LeftParen => open.push(Some(0)),
        Token::LeftBracket | Token::QuestionBracket | Token::LeftBrace | Token::MapStart => {
            open.push(None);
        }
        Token::RightParen | Token::RightBracket | Token::RightBrace => {
            open.pop();
        }
        Token::Comma => {
            if let Some(Some(commas)) = open.last_mut() {
                *commas += 1;
                return *commas >= ARGUMENTS;
            }
        }
        _ => {}
    }
    false
}

/// Read a script. It ends like a run does, because the parser asks at each word.
pub(crate) fn compile(engine: &Engine, end: &End, script: &str) -> Result<AST, Fault> {
    let read = engine.compile(script);
    read.map_err(|e| match end.reached() {
        Some(why) => Fault::new(&terminated(&why), e.position()),
        None if literal_too_large(&e.0) => {
            Fault::new(&terminated(&end.bounds.too_large()), e.position())
        }
        None => Fault::new(&e, e.position()),
    })
}

fn literal_too_large(error: &ParseErrorType) -> bool {
    matches!(error, ParseErrorType::LiteralTooLarge(..))
}

/// Parse a script without running it, until `stop` is set. Blocking.
pub fn check(limits: &ScriptLimits, script: &str, stop: Arc<AtomicBool>) -> Option<Fault> {
    let end = End::new(limits.of_a_run(), stop);
    compile(&engine(&end), &end, script).err()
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

/// Why a script may not go on.
#[derive(Clone)]
pub(crate) struct End {
    stop: Arc<AtomicBool>,
    began: Rc<Cell<Instant>>,
    bounds: Bounds,
}

fn terminated(why: &str) -> String {
    format!("Script terminated: {why}")
}

impl End {
    pub(crate) fn new(bounds: Bounds, stop: Arc<AtomicBool>) -> Self {
        Self {
            stop,
            began: Rc::new(Cell::new(Instant::now())),
            bounds,
        }
    }

    /// The time counts from now, for everything that holds this end.
    pub(crate) fn begin(&self) {
        self.began.set(Instant::now());
    }

    fn reached(&self) -> Option<String> {
        if self.stop.load(Ordering::Relaxed) {
            return Some("stopped".into());
        }
        let Bounds { time, named, .. } = &self.bounds;
        let over = self.began.get().elapsed() >= *time;
        over.then(|| {
            format!(
                "it ran longer than {} seconds ({})",
                time.as_secs(),
                named[0]
            )
        })
    }

    fn goes_on(&self) -> Result<(), Box<EvalAltResult>> {
        let end = self.reached().map(rhai::Dynamic::from);
        end.map_or(Ok(()), |why| {
            Err(EvalAltResult::ErrorTerminated(why, Position::NONE).into())
        })
    }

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

    /// The fault of a run. Rhai's own text leaves out which bound it was, and what to set.
    pub(crate) fn fault(&self, error: &EvalAltResult) -> Fault {
        let Bounds {
            operations,
            variables,
            named,
            ..
        } = &self.bounds;
        let why = match error.unwrap_inner() {
            EvalAltResult::ErrorTerminated(why, _) => why.to_string(),
            EvalAltResult::ErrorTooManyOperations(_) => {
                format!("it took more than {operations} steps ({})", named[1])
            }
            EvalAltResult::ErrorTooManyVariables(_) => {
                format!("it has more than {variables} variables (script.variables)")
            }
            EvalAltResult::ErrorStackOverflow(_) => {
                format!("its functions call each other more than {CALLS} deep")
            }
            EvalAltResult::ErrorDataTooLarge(..) => self.bounds.too_large(),
            // The script is read when `eval` reads it.
            EvalAltResult::ErrorParsing(e, _) if literal_too_large(e) => self.bounds.too_large(),
            _ => return Fault::new(error, error.position()),
        };
        Fault::new(&terminated(&why), error.position())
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
    /// Record a call, tell it, run it and tell its end. A stopped run starts nothing more.
    fn call(
        &self,
        action: &str,
        detail: serde_json::Value,
        name: &str,
        args: &[String],
        work: impl FnOnce() -> anyhow::Result<InvokeResult>,
    ) -> Answer {
        self.end.goes_on()?;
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
        self.end.goes_on()?;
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
fn write_real_json(engine: &mut Engine) {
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
    let end = End::new(cfg.script.of_a_run(), stop);
    let mut engine = engine(&end);
    let host = Rc::new(Host {
        reg,
        audit,
        caller: caller.into(),
        shell,
        end: end.clone(),
        tell: Box::new(tell),
    });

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
        h.end.goes_on()?;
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
        h.end.goes_on()?;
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

    let read = compile(&engine, &end, script)?;
    let value = engine.eval_ast::<rhai::Dynamic>(&read);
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
            end: End::new(
                ScriptLimits::default().of_a_run(),
                Arc::new(AtomicBool::new(true)),
            ),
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
        let look = |script| check(&ScriptLimits::default(), script, Arc::default());
        assert_eq!(look("let a = 1;\na + 1"), None);
        let fault = look("let a = 1;\nlet = 2;").unwrap();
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

    /// How a script ends under these lines of `[script]`.
    fn bounded(bounds: &str, script: &str) -> Result<String, String> {
        let cfg: Config = toml::from_str(&format!("[script]\n{bounds}")).unwrap();
        let end = run_script(&cfg, echo_registry(), audit(), script, "test");
        end.map(|s| s.result).map_err(|e| e.to_string())
    }

    #[test]
    fn reading_a_script_takes_no_longer_than_it_is_long() {
        let begun = Instant::now();
        let nested = format!("{}1{}", "switch 1 { _ => ".repeat(24), "}".repeat(24));
        assert_eq!(bounded("seconds = 60", &nested).unwrap(), "1");
        assert!(
            begun.elapsed() < Duration::from_secs(5),
            "{:?}",
            begun.elapsed()
        );
    }

    /// Folding constants made a gigabyte of 459 bytes, before the first step of the script.
    #[test]
    fn a_value_has_a_largest_size() {
        let chain = (1..20).map(|i| format!("const A{i} = A{0} + A{0};", i - 1));
        let folded = format!(
            "const A0 = \"xxxxxxxx\";{} A19.len()",
            chain.collect::<String>()
        );
        for script in [
            &*folded,
            r#"let s = "xxxxxxxx"; for i in 0..18 { s += s } s.len()"#,
            r#"let s = "x"; s.pad(2000000, "x"); 1"#,
            r#"let s = "x"; s.pad(1000000, "č"); 1"#,
            r#"let s = "x"; s.pad(9000, "x"); let a = []; loop { a.push(s) }"#,
            "let b = blob(2000000); 1",
        ] {
            let why = bounded("", script).unwrap_err();
            assert!(
                why.contains("script.text_bytes") && why.contains("script.items"),
                "{why}"
            );
        }
        for script in [
            "[1, 2, 3, 4, [5, 6]]",
            "[1, 2, 3, 4, 5, 6]",
            "eval(`[1, 2, 3, 4, 5, 6]`)",
        ] {
            let why = bounded("items = 5", script).unwrap_err();
            assert!(why.contains("5 entries (script.items)"), "{script}: {why}");
        }
        let wide = r#"let s = "x"; s.pad(2000000, "x"); s.len()"#;
        assert_eq!(bounded("text_bytes = 4000000", wide).unwrap(), "2000000");
    }

    /// Rhai's own `pad` went round for good with nothing to pad with, and held its thread.
    #[test]
    fn a_text_is_padded_and_padding_ends() {
        for (padded, wanted) in [
            (r#"s.pad(5, "")"#, "ab"),
            (r#"s.pad(-1, "x")"#, "ab"),
            (r#"s.pad(1, "x")"#, "ab"),
            (r#"s.pad(7, "čd")"#, "abčdčdč"),
        ] {
            let (told, end) = std::sync::mpsc::channel();
            let script = format!(r#"let s = "ab"; {padded}; s"#);
            std::thread::spawn(move || told.send(bounded("seconds = 5", &script)));
            let end = end.recv_timeout(Duration::from_secs(20)).expect(padded);
            assert_eq!(end.unwrap(), wanted, "{padded}");
        }
    }

    /// The parser asks at each word, so a script ends while it is read as well.
    #[test]
    fn reading_a_script_ends_when_it_has_to() {
        let long = "let a = 1;".repeat(100);
        let stopped = Arc::new(AtomicBool::new(true));
        let why = check(&ScriptLimits::default(), &long, stopped).unwrap();
        assert_eq!(why.message, "Script terminated: stopped");
        let mut bounds = ScriptLimits::default().of_a_run();
        bounds.time = Duration::ZERO;
        let end = End::new(bounds, Arc::default());
        let why = compile(&engine(&end), &end, &long).unwrap_err();
        assert!(why.message.contains("(script.seconds)"), "{}", why.message);
    }

    /// Wherever the parser is, it ends with a fault and does not panic.
    #[test]
    fn a_script_may_be_cut_off_at_every_word() {
        let odd = r#"let a = #{ b: [1, -2, !true], c: `x${1 + a?.b?[0]}y${"z"}` }; const D = 0x1f;
            switch a { 1 | 2 if true => 3, 4..5 => {}, _ => { throw 1 } }
            fn f(x) { do { x += 1; continue; } until x > 2; return x ?? 4; }
            for (v, i) in 0..=3 { while f.call(|y| y) { break } } if a { } else if b { } else { }
            try { a.b[0] = f(); } catch (e) { loop { } } import "m" as m; export a as z; m::g();"#;
        let example = include_str!("../../../examples/pipelines/compare-scans.rhai");
        for script in [odd, example] {
            for most in 0.. {
                let mut engine = engine(&End::new(
                    ScriptLimits::default().of_a_run(),
                    Arc::default(),
                ));
                let seen = Rc::new(Cell::new(0));
                let count = seen.clone();
                #[expect(deprecated)]
                engine.on_parse_token(move |token, _, _| {
                    count.set(count.get() + 1);
                    if count.get() > most {
                        cut_off()
                    } else {
                        token
                    }
                });
                let read = engine.compile(script);
                if seen.get() <= most {
                    assert!(read.is_ok(), "{read:?}");
                    break;
                }
                assert!(read.is_err(), "{most}");
            }
        }
    }

    /// The most a script holds is its variables, times the functions that run, times one value.
    #[test]
    fn what_a_script_holds_has_an_end() {
        let small = "variables = 4\ntext_bytes = 1000";
        let big = &*format!("\"{}\"", "x".repeat(900));
        let deep = format!("fn f() {{ let a = {big}; let b = {big}; f() }} f()");
        let wide = format!("fn f() {{ let a = {big}; let b = {big}; {{ let c = {big}; let d = {big}; let e = 1; }} }} f()");
        let list = format!("let a = []; loop {{ a.push({big}) }}");
        let many = format!("let a = 1; a.f({})", [big; ARGUMENTS + 1].join(", "));
        let text = format!(
            "let a = 1; a.f(`${{{big}}}`, {})",
            [big; ARGUMENTS].join(", ")
        );
        let hidden = format!(
            "let a = 1; eval(`a.f({})`)",
            ["a"; ARGUMENTS + 1].join(", ")
        );
        for (script, wanted) in [
            (deep, "more than 16 deep"),
            (wide, "4 variables (script.variables)"),
            (list, "1000 bytes of text (script.text_bytes)"),
            (many, "at most 32 arguments"),
            (text, "at most 32 arguments"),
            (hidden, "at most 32 arguments"),
        ] {
            let why = bounded(small, &script).unwrap_err();
            assert!(why.contains(wanted), "{script}: {why}");
        }
    }

    /// Too deep a script is refused by the parser. A deeper stack would end the program itself.
    #[test]
    fn the_deepest_script_fits_the_stack_of_a_thread() {
        for (open, close) in [
            ("(", ")"),
            ("[", "]"),
            ("{", "}"),
            ("#{a:", "}"),
            ("if true {", "}"),
            ("if ", "{ true }"),
            ("switch 1 { _ => ", "}"),
            ("try { ", "} catch {}"),
            ("(|x| { ", " }).call(1)"),
            ("`${", "}`"),
            ("- ", ""),
        ] {
            let look = |script: &str| check(&ScriptLimits::default(), script, Arc::default());
            let nested = |inner, n| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
            assert!(look(&nested("1", 4000)).is_some(), "{open}");
            // A function that calls itself has as many of these on the stack as it may.
            let own = |n| format!("fn f(n) {{ {} }} f(1000)", nested("f(n - 1)", n));
            let deepest = (1..=DEPTH)
                .rev()
                .find(|n| look(&own(*n)).is_none())
                .unwrap();
            assert!(deepest >= 4, "{open}: {deepest}");
            let script = own(deepest);
            assert!(bounded("", &script).is_err(), "{open}");
        }
    }

    #[test]
    fn a_script_has_a_largest_number_of_variables() {
        let script = (0..9)
            .map(|i| format!("let a{i} = {i};"))
            .collect::<String>();
        let why = bounded("variables = 8", &script).unwrap_err();
        assert!(why.contains("8 variables (script.variables)"), "{why}");
        assert!(bounded("variables = 9", &script).is_ok());
    }

    /// `import` ran any script file that the user can read, also for a caller over HTTP and MCP.
    #[test]
    fn a_script_runs_no_other_file() {
        let folder = std::env::temp_dir().join(format!("weapon-import-{}", std::process::id()));
        let root = folder.join("workspace");
        std::fs::create_dir_all(&root).unwrap();
        for held in [&folder, &root] {
            std::fs::write(held.join("other.rhai"), "fn told() { 7 }").unwrap();
        }
        let up = "../".repeat(std::env::current_dir().unwrap().components().count() - 1);
        let relative = format!(
            "{up}{}",
            folder.display().to_string().trim_start_matches('/')
        );
        let inside = root.display().to_string();
        let cfg = Config {
            root,
            ..Config::default()
        };
        let mut ran = Vec::new();
        for place in [folder.display().to_string(), inside, relative] {
            let import = format!("import \"{place}/other\" as o; o::told()");
            let text = format!("`${{{import}}}`");
            for script in [format!("eval({import:?})"), import, text] {
                let end = run_script(&cfg, echo_registry(), audit(), &script, "test");
                let told = end.map_or_else(|e| e.to_string(), |s| s.result);
                if !told.contains("a script runs no other file") {
                    ran.push((script, told));
                }
            }
        }
        std::fs::remove_dir_all(folder).unwrap();
        assert!(ran.is_empty(), "{ran:#?}");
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
