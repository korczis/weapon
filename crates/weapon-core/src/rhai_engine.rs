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
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rhai::module_resolvers::DummyModuleResolver;
use rhai::{Array, Engine, EvalAltResult, LexError, Map, OptimizationLevel};
use rhai::{NativeCallContext as Context, ParseErrorType, Position, Token, AST};
use serde::Serialize;
use serde_json::json;

use crate::audit::Audit;
use crate::capability::{execute_raw, Capability, InvokeResult};
use crate::config::{Config, Modes, ScriptLimits};
use crate::operations::{Desk, OPERATIONS};
use crate::registry::{Call, Registry};
use crate::request::{Invoke, Request, UNREAD};
use crate::rhai_room::{self, leaves, out, with_room, Room};
use crate::secret::Shell;
use crate::{memory, rhai_guards};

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
/// would not fit the stack of a script, and that ends the whole program.
const DEPTH: usize = 64;
const CALLS: usize = 16;
/// The most arguments of one call. Each is a value of its own, and no variable.
const ARGUMENTS: usize = 32;
const NO_CURRY: &str = "`curry` is refused: write `|x| ...` where the function is asked";
const NO_FN: &str = "`Fn` is refused, because it could name a function of Rhai: write `|x| f(x)`";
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
    memory_mib: usize,
    /// What the settings of the first two are called.
    named: [&'static str; 2],
}

impl Bounds {
    fn told(&self, why: Why) -> String {
        let [time, steps] = self.named;
        match why {
            Why::Stopped => "stopped".into(),
            Why::Memory => {
                let most = self.memory_mib;
                format!("it holds {most} MiB of memory (script.memory_mib)")
            }
            Why::Time => format!(
                "it ran longer than {} seconds ({time})",
                self.time.as_secs()
            ),
            Why::Steps => format!("it took more than {} steps ({steps})", self.operations),
            Why::Size => self.too_large(),
        }
    }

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
            memory_mib: self.memory_mib.get(),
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
/// wait past every end. A value has no more entries than the [`Room`] of the thread has a stack for.
/// What the script prints is given to `say`, also what it prints with `debug`: Rhai writes both to
/// stdout, where the answers of `weapon mcp` go.
pub(crate) fn engine(end: &End, say: impl Fn(&str) + 'static) -> Engine {
    let bounds = &end.bounds;
    let mut engine = Engine::new();
    // Folding the constants of a script runs it while it is read: a few lines made a gigabyte of
    // text, and each `switch` in another doubled the time.
    engine.set_optimization_level(OptimizationLevel::None);
    engine.set_max_expr_depths(DEPTH, DEPTH);
    engine.set_max_call_levels(CALLS);
    engine.set_max_variables(bounds.variables);
    engine.set_max_string_size(bounds.text_bytes);
    engine.set_max_array_size(bounds.items);
    engine.set_max_map_size(bounds.items);
    // What a text says is read as a script without a bound on how deep one lies in another, and each is
    // on the stack. With this off, the parser refuses the word and says so.
    engine.disable_symbol("eval");
    // Rhai's own resolver opens files. The parser refuses the word already, and says why.
    engine.set_module_resolver(DummyModuleResolver::new());
    real_json(&mut engine);
    rhai_guards::guard(&mut engine, &end.ended);
    rhai_room::no_bound_function(&mut engine);
    let say = Rc::new(say);
    let shown = say.clone();
    engine.on_print(move |text| memory::aside(|| say(text)));
    engine.on_debug(move |text, _, _| memory::aside(|| shown(text)));

    let at = end.clone();
    engine.on_progress(move |_| at.step().map(Into::into));
    let (at, open) = (end.clone(), RefCell::new(Vec::new()));
    let read = move |token, _, _: &_| taken(&at, &mut open.borrow_mut(), token);
    // Rhai calls a hook deprecated that may change with a version, and says so itself.
    #[expect(deprecated)]
    engine.on_parse_token(read);

    let at = end.clone();
    engine.register_fn("sleep", move |seconds: i64| at.sleep(seconds as f64));
    let at = end.clone();
    engine.register_fn("sleep", move |seconds: f64| at.sleep(seconds));
    end.begin();
    engine
}

/// What the parser gets for a word once it has to end. After the inside of a text such as `\`${1}\`` it
/// takes only a fault of that text, and panics at any other.
fn cut_off() -> Token {
    Token::LexError(LexError::UnterminatedString.into())
}

/// Why a script may not say this word.
fn refused(token: &Token) -> Option<&'static str> {
    let (Token::Identifier(name) | Token::Reserved(name)) = token else {
        return None;
    };
    match name.as_str() {
        "curry" => Some(NO_CURRY),
        "Fn" => Some(NO_FN),
        _ => None,
    }
}

/// A word of a script as the parser gets it: refused when the script is over, opens a file or gives a
/// call too many arguments.
fn taken(end: &End, open: &mut Vec<Option<usize>>, token: Token) -> Token {
    if end.reached().is_some() {
        return cut_off();
    }
    if token == Token::Import {
        return Token::LexError(LexError::Runtime(NO_IMPORT.into()).into());
    }
    if let Some(why) = refused(&token) {
        // After a dot the parser would say that it misses a name.
        end.refused.set(Some(why));
        return Token::LexError(LexError::Runtime(why.into()).into());
    }
    if crowded(open, &token) {
        let why = format!("a call takes at most {ARGUMENTS} arguments");
        return Token::LexError(LexError::Runtime(why).into());
    }
    token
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
    end.refused.set(None);
    let read = engine.compile(script);
    if let Some((why, at)) = read.as_ref().ok().and_then(rhai_room::kept) {
        return Err(Fault::new(&why, at));
    }
    read.map_err(|e| match end.reached() {
        Some(why) => Fault::new(&terminated(&why), e.position()),
        None if literal_too_large(&e.0) => {
            Fault::new(&terminated(&end.bounds.too_large()), e.position())
        }
        None => match end.refused.take() {
            Some(why) => Fault::new(&why, e.position()),
            None => Fault::new(&e, e.position()),
        },
    })
}

fn literal_too_large(error: &ParseErrorType) -> bool {
    matches!(error, ParseErrorType::LiteralTooLarge(..))
}

/// Parse a script without running it, until `stop` is set. Blocking.
pub fn check(limits: &ScriptLimits, script: &str, stop: Arc<AtomicBool>) -> Option<Fault> {
    let look = |room: &Room| {
        let end = End::new(limits.of_a_run(), stop, room);
        compile(&engine(&end, |_| ()), &end, script).map(drop)
    };
    let seen = with_room(limits.items.get(), look).map_err(Fault::from);
    seen.and_then(|seen| seen).err()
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

pub(crate) fn none(count: &usize) -> bool {
    *count == 0
}

impl Said {
    /// Keep a line, as long as all of them hold no more than `most` bytes.
    pub(crate) fn print(&mut self, text: &str, most: usize) {
        let held: usize = self.printed.iter().map(String::len).sum();
        if self.left_out > 0 || held + text.len() > most {
            self.left_out += 1;
        } else {
            self.printed.push(text.into());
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
    let said = Arc::new(Mutex::new(Said::default()));
    let sink = said.clone();
    let hear = move |event| {
        if let Event::Print { text } = event {
            sink.lock().unwrap().print(&text, MOST_PRINTED);
        }
    };
    let value = run(cfg, reg, audit, script, by, hear);
    let result = value.map_err(|e| anyhow::anyhow!("rhai error: {}", e.message))?;
    let said = std::mem::take(&mut *said.lock().unwrap());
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Why {
    Stopped,
    Memory,
    Time,
    Steps,
    /// A value was too large to be written as a text, where Rhai goes on without it.
    Size,
}

/// Why the script has ended, once it has. It stays so until the next begin: a script can catch the error of
/// a function that another function asked, and `sort` goes on after one.
pub(crate) type Ended = Rc<Cell<Option<Why>>>;

/// What ends a script.
#[derive(Clone)]
pub(crate) struct End {
    stop: Arc<AtomicBool>,
    began: Rc<Cell<Instant>>,
    /// What the thread held when it began, less what is `kept`.
    had: Rc<Cell<isize>>,
    /// What the script held when it last came to rest, in a variable that a handler keeps.
    kept: Rc<Cell<isize>>,
    /// The steps since it began. Rhai counts too, but what it counts in a function that another function
    /// asks is lost when that one has answered.
    steps: Rc<Cell<u64>>,
    ended: Ended,
    /// Why the parser was given a fault, where it does not say so itself.
    refused: Rc<Cell<Option<&'static str>>>,
    bounds: Bounds,
}

fn terminated(why: &str) -> String {
    format!("Script terminated: {why}")
}

impl End {
    /// A value has no more entries than the stack of this thread has room for. Every engine and every
    /// reading of a script asks for an end, and so for the room.
    pub(crate) fn new(mut bounds: Bounds, stop: Arc<AtomicBool>, room: &Room) -> Self {
        bounds.items = bounds.items.min(room.items());
        Self {
            stop,
            began: Rc::new(Cell::new(Instant::now())),
            had: Rc::new(Cell::new(memory::held())),
            kept: Rc::default(),
            steps: Rc::default(),
            ended: Rc::default(),
            refused: Rc::default(),
            bounds,
        }
    }

    /// The time counts from now, for everything that holds this end, and the memory goes on from what
    /// the script held when it came to rest.
    pub(crate) fn begin(&self) {
        self.began.set(Instant::now());
        self.steps.set(0);
        self.ended.set(None);
        self.refused.set(None);
        self.had.set(memory::held() - self.kept.get());
    }

    /// The script does nothing until it begins again. What the thread does until then is not its own.
    pub(crate) fn rest(&self) {
        self.kept.set(memory::held() - self.had.get());
    }

    /// Begin with nothing kept. Answers what was, for [`End::keeps`].
    pub(crate) fn begin_anew(&self) -> isize {
        let kept = self.kept.replace(0);
        self.begin();
        kept
    }

    pub(crate) fn keeps(&self, kept: isize) {
        self.kept.set(kept);
    }

    /// Whether it was the memory that ended the script.
    pub(crate) fn filled(&self) -> bool {
        self.ended.get() == Some(Why::Memory)
    }

    fn full(&self) -> bool {
        let more = memory::held().saturating_sub(self.had.get());
        usize::try_from(more).is_ok_and(|bytes| bytes >> 20 >= self.bounds.memory_mib)
    }

    /// Count a step, and say why there is no other. The clock is read at some of them only.
    fn step(&self) -> Option<String> {
        let steps = self.steps.get() + 1;
        self.steps.set(steps);
        let most = self.bounds.operations;
        if most > 0 && steps > most {
            self.ended.set(self.ended.get().or(Some(Why::Steps)));
        }
        let looks = steps % STEPS == 0
            || self.ended.get().is_some()
            || self.stop.load(Ordering::Relaxed)
            || self.full();
        looks.then(|| self.reached()).flatten()
    }

    fn reached(&self) -> Option<String> {
        let now = || {
            if self.stop.load(Ordering::Relaxed) {
                return Some(Why::Stopped);
            }
            if self.full() {
                return Some(Why::Memory);
            }
            let over = self.began.get().elapsed() >= self.bounds.time;
            over.then_some(Why::Time)
        };
        self.ended.set(self.ended.get().or_else(now));
        self.ended.get().map(|why| self.bounds.told(why))
    }

    /// The last step has no other after it that would ask.
    pub(crate) fn whole(&self) -> Result<(), Box<EvalAltResult>> {
        if self.ended.get().is_some() {
            self.goes_on()?;
        }
        Ok(())
    }

    pub(crate) fn goes_on(&self) -> Result<(), Box<EvalAltResult>> {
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
        let variables = self.bounds.variables;
        let why = match error.unwrap_inner() {
            EvalAltResult::ErrorTerminated(why, _) => why.to_string(),
            EvalAltResult::ErrorTooManyVariables(_) => {
                format!("it has more than {variables} variables (script.variables)")
            }
            EvalAltResult::ErrorStackOverflow(_) => {
                format!("its functions call each other more than {CALLS} deep")
            }
            EvalAltResult::ErrorDataTooLarge(..) => self.bounds.too_large(),
            EvalAltResult::ErrorRuntime(thrown, _)
                if !rhai_guards::fits(thrown, self.bounds.text_bytes, self.bounds.items) =>
            {
                self.bounds.too_large()
            }
            _ => return Fault::new(error, error.position()),
        };
        Fault::new(&terminated(&why), error.position())
    }
}

/// How many steps pass between two looks at the clock. Few, because a step over a very large value takes
/// some ten milliseconds. The engine counts them itself: a function that is asked about an entry begins
/// at Rhai's count of the call, so by that one each entry would look at the clock, or none.
const STEPS: u64 = 16;

/// Make what is not the script's, so that it is not counted. Why that failed is told to the script, and is
/// made again as its own: if the script dropped the first one, it would seem to hold less than it does.
pub(crate) fn give<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, Box<EvalAltResult>> {
    memory::aside(work).map_err(|why| {
        let own = why.as_str().into();
        memory::aside(|| drop(why));
        own
    })
}

/// What the functions of one run share.
struct Host {
    reg: Arc<Registry>,
    audit: Audit,
    caller: String,
    shell: Option<Shell>,
    end: End,
    hear: Box<dyn Fn(Event)>,
}

impl Host {
    /// The event is for others, who may keep it or let it go, so it is made where nothing is counted.
    fn tell(&self, event: impl FnOnce() -> Event) {
        memory::aside(|| (self.hear)(event()));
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
        self.end.goes_on()?;
        self.audit
            .write(action, &self.caller, detail)
            .map_err(|e| e.to_string())?;
        self.tell(|| Event::Call {
            name: name.into(),
            args: args.to_vec(),
        });
        // What the program says comes from other threads, and all of it goes before the next step.
        let r = give(|| work().map_err(|e| e.to_string()))?;
        self.tell(|| Event::Done {
            name: name.into(),
            exit: r.exit,
            duration_ms: r.duration_ms,
        });
        let told = json!(r).to_string();
        memory::aside(|| drop(r));
        Ok(told)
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
        self.call("rhai.invoke", detail, id, args, || {
            program.run(self.end.bounds.text_bytes)
        })
    }
}

/// Rhai's own `to_json` writes a control character as `\u{0}`, which is no JSON, and a banner of
/// a scanned host holds such characters. Its `parse_json` runs the text as a script: it calls functions,
/// passes by what is refused to a script, and one text in another is as deep on the stack as it is long.
fn real_json(engine: &mut Engine) {
    fn no_json(why: serde_json::Error) -> Box<EvalAltResult> {
        why.to_string().into()
    }
    engine.register_fn("parse_json", |text: &str| -> Value {
        serde_json::from_str(text).map_err(no_json)
    });
    engine.register_fn("to_json", |ctx: Context, map: Map| -> Answer {
        let map = map.into();
        leaves(ctx.engine(), &map)?;
        serde_json::to_string(&map).map_err(no_json)
    });
}

/// Run a script and `tell` what it does. Setting `by.stop` ends it at its next step, and so do the
/// bounds of the configuration. A capability that already runs is waited for, and stopped only when it says
/// more than a text may hold. Blocking.
pub fn run(
    cfg: &Config,
    reg: Arc<Registry>,
    audit: Audit,
    script: &str,
    by: By,
    tell: impl Fn(Event) + Send + 'static,
) -> Result<String, Fault> {
    let run = |room: &Room| run_here(room, cfg, reg, audit, script, by, tell);
    with_room(cfg.script.items.get(), run)?
}

fn run_here(
    room: &Room,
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
    let end = End::new(cfg.script.of_a_run(), stop, room);
    let host = Rc::new(Host {
        reg,
        audit,
        caller: caller.into(),
        shell,
        end: end.clone(),
        hear: Box::new(tell),
    });

    let h = host.clone();
    let mut engine = engine(&end, move |text| {
        h.tell(|| Event::Print { text: text.into() });
    });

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
    engine.register_fn(
        "invoke",
        move |ctx: Context, id: &str, args: Array| -> Answer {
            let args: serde_json::Value = out(ctx.engine(), &args.into())?;
            let input = json!({ "id": id, "args": args });
            let asked = Invoke::read(&input).inspect_err(|_| {
                drop(h.refuse("rhai.invoke", json!({ "id": id }), UNREAD.into()));
            })?;
            h.invoke(&modes, &asked.id, &asked.args)
        },
    );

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
            let most = h.end.bounds.text_bytes;
            Ok(execute_raw(shell, command, &root, &hidden, most)?)
        })
    });

    let (h, whole) = (host.clone(), cfg.clone());
    engine.register_fn(
        "operate",
        move |ctx: Context, name: &str, input: Map| -> Value {
            h.end.goes_on()?;
            let input = out(ctx.engine(), &input.into())?;
            h.tell(|| Event::Call {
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
        },
    );

    engine.register_fn("log", move |ctx: Context, value: rhai::Dynamic| {
        rhai_guards::measure(ctx.engine(), &value)?;
        let message = value.to_string();
        host.audit
            .record("rhai.log", &host.caller, json!({ "message": message }));
        host.tell(|| Event::Log {
            message: message.clone(),
        });
        Ok::<_, Box<EvalAltResult>>(())
    });

    let read = compile(&engine, &end, script)?;
    let value = engine.eval_ast::<rhai::Dynamic>(&read);
    let text = value.and_then(|v| {
        end.whole()?;
        rhai_guards::measure(&engine, &v)?;
        Ok(v.to_string())
    });
    text.map_err(|e| end.fault(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{Capability, CapabilityKind, Danger, Invocation};
    use crate::secret::tests::with_shell;
    use rhai::{FnPtr, ImmutableString};
    use std::any::TypeId;
    use std::collections::BTreeMap;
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

    fn inside(test: impl FnOnce(&Room) + Send) {
        with_room(100_000, test).unwrap();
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
        inside(a_stopped_run_ends_and_starts_nothing_more_in);
    }

    fn a_stopped_run_ends_and_starts_nothing_more_in(room: &Room) {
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
                room,
            ),
            hear: Box::new(|_| {}),
        };
        host.tell(|| Event::Print { text: "".into() });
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
        // Everything that a map may hold is written, as Rhai's own does.
        let script = "#{ d: blob(2), f: |x| x, r: 1..3, c: 'c', n: 1.5 }.to_json()";
        let (value, _) = told(&Config::default(), script);
        let read: serde_json::Value = serde_json::from_str(&value.unwrap()).unwrap();
        assert_eq!(
            (&read["d"], &read["c"], &read["n"]),
            (&json!([0, 0]), &json!("c"), &json!(1.5))
        );
        assert!(read["f"].is_string() && read["r"].is_string(), "{read}");
        let (value, _) = told(&Config::default(), "#{ t: timestamp() }.to_json()");
        assert!(value.unwrap().starts_with("{\"t\":\""));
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
        let took = begun.elapsed();
        assert!(took < Duration::from_secs(5), "{took:?}");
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
            assert!(why.contains("script.text_bytes"), "{why}");
            assert!(why.contains("script.items"), "{why}");
        }
        for script in ["[1, 2, 3, 4, [5, 6]]", "[1, 2, 3, 4, 5, 6]"] {
            let why = bounded("items = 5", script).unwrap_err();
            assert!(why.contains("5 entries (script.items)"), "{script}: {why}");
        }
        // What a map holds counts, and its names as well.
        let maps = |bounds: &str, map: &str| {
            bounded(bounds, &format!("let l = []; l.pad(10, #{map}); l.len()"))
        };
        assert_eq!(maps("items = 50", "{ a: 1 }").unwrap(), "10");
        let why = maps("items = 50", "{ a: [1, 2, 3, 4, 5, 6] }").unwrap_err();
        assert!(why.contains("script.items"), "{why}");
        let name = "n".repeat(30);
        let why = maps("text_bytes = 200", &format!("{{ {name}: 1 }}")).unwrap_err();
        assert!(why.contains("script.text_bytes"), "{why}");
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
        inside(reading_a_script_ends_when_it_has_to_in);
    }

    fn reading_a_script_ends_when_it_has_to_in(room: &Room) {
        let long = "let a = 1;".repeat(100);
        let stopped = Arc::new(AtomicBool::new(true));
        let why = check(&ScriptLimits::default(), &long, stopped).unwrap();
        assert_eq!(why.message, "Script terminated: stopped");
        let mut bounds = ScriptLimits::default().of_a_run();
        bounds.time = Duration::ZERO;
        let end = End::new(bounds, Arc::default(), room);
        let why = compile(&engine(&end, |_| ()), &end, &long).unwrap_err();
        assert!(why.message.contains("(script.seconds)"), "{}", why.message);
        // Why one text was refused is not said of the next.
        let end = End::new(ScriptLimits::default().of_a_run(), Arc::default(), room);
        let engine = engine(&end, |_| ());
        end.refused.set(Some(NO_CURRY));
        let why = compile(&engine, &end, "let = 2;").unwrap_err();
        assert_ne!(why.message, NO_CURRY);
        end.refused.set(Some(NO_CURRY));
        end.begin();
        assert_eq!(end.refused.get(), None);
    }

    /// Wherever the parser is, it ends with a fault and does not panic.
    #[test]
    fn a_script_may_be_cut_off_at_every_word() {
        inside(a_script_may_be_cut_off_at_every_word_in);
    }

    fn a_script_may_be_cut_off_at_every_word_in(room: &Room) {
        let odd = r#"let a = #{ b: [1, -2, !true], c: `x${1 + a?.b?[0]}y${"z"}` }; const D = 0x1f;
            switch a { 1 | 2 if true => 3, 4..5 => {}, _ => { throw 1 } }
            fn f(x) { do { x += 1; continue; } until x > 2; return x ?? 4; }
            for (v, i) in 0..=3 { while f.call(|y| y) { break } } if a { } else if b { } else { }
            try { a.b[0] = f(); } catch (e) { loop { } } import "m" as m; export a as z; m::g();"#;
        let example = include_str!("../../../examples/pipelines/compare-scans.rhai");
        for script in [odd, example] {
            for most in 0.. {
                let mut engine = engine(
                    &End::new(ScriptLimits::default().of_a_run(), Arc::default(), room),
                    |_| (),
                );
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

    /// One call made a terabyte of two texts of a megabyte. Here it would make 400 MB, 20 times.
    #[test]
    fn a_replacement_knows_its_size_before_it_is_made() {
        let script = r#"let s = "x"; s.pad(20000, "x"); let t = s; t.replace("x", s); 1"#;
        let begun = Instant::now();
        for _ in 0..20 {
            let why = bounded("", script).unwrap_err();
            assert!(why.contains("script.text_bytes"), "{why}");
        }
        let took = begun.elapsed();
        assert!(took < Duration::from_secs(1), "{took:?}");
        for (old, new) in [(r#""x""#, "'č'"), ("'x'", r#""yy""#), ("'x'", "'č'")] {
            let script = format!(r#"let s = "xxxxxx"; s.replace({old}, {new}); s"#);
            let why = bounded("text_bytes = 11", &script).unwrap_err();
            assert!(why.contains("11 bytes of text"), "{script}: {why}");
        }
    }

    /// The size went round past the largest number, and the list was made.
    #[test]
    fn a_list_is_padded_within_its_bound_only() {
        for by in [
            "4611686018427387904, [1, 2, 3]",
            "100001, 0",
            r#"99999, "0123456789ab""#,
        ] {
            let why = bounded("", &format!("let a = []; a.pad({by}); a.len()")).unwrap_err();
            assert!(why.contains("a value holds more than"), "{by}: {why}");
        }
        assert_eq!(
            bounded("", "let a = [1]; a.pad(100000, 0); a.len()").unwrap(),
            "100000"
        );
    }

    /// Each of these asks a function of the script about every entry. What that answers was kept, and
    /// what it did to `this` as well, and nothing was measured before the last entry.
    #[test]
    fn what_a_function_makes_of_many_entries_is_measured_after_each() {
        let cfg: Config = toml::from_str("[script]\nitems = 1000").unwrap();
        let grows = |call: &str| {
            let head = "let a = []; a.pad(100, 0); let m = #{}; for i in 0..100 { m[`k${i}`] = 0 }";
            let (value, seen) = told(&cfg, &format!("{head} {call}"));
            let why = value.expect_err(call).message;
            assert!(why.contains("1000 entries (script.items)"), "{call}: {why}");
            assert_eq!(seen.len(), 2, "{call}");
        };
        let made = "print(1); blob(900)";
        grows(&format!("a.map(|x| {{ {made} }})"));
        grows(&format!("a.zip(a, |x, y| {{ {made} }})"));
        grows(&format!("m.map(|k, v| {{ {made} }})"));
        for (of, name, says) in [
            ("a", "for_each", "()"),
            ("a", "map", "1"),
            ("a", "filter", "true"),
            ("a", "drain", "true"),
            ("a", "retain", "true"),
            ("a", "some", "false"),
            ("a", "all", "true"),
            ("a", "index_of", "false"),
            ("a", "find", "false"),
            ("a", "find_map", "()"),
            ("m", "map", "1"),
            ("m", "filter", "true"),
            ("m", "drain", "true"),
            ("m", "retain", "true"),
        ] {
            let args = if of == "m" { "k" } else { "" };
            grows(&format!(
                "{of}.{name}(|{args}| {{ print(1); this = blob(900); {says} }})"
            ));
        }
        for name in ["reduce", "reduce_rev"] {
            grows(&format!(
                "a.{name}(|sum| {{ print(1); this = blob(900); 1 }})"
            ));
        }
    }

    /// The functions that weapon has in place of Rhai's own answer what those answer.
    #[test]
    fn a_guarded_function_answers_as_rhais_own() {
        let cfg = Config::default();
        for script in [
            r#"let s = "a-b-c"; s.replace("-", "+++"); s"#,
            r#"let s = "a-b-c"; s.replace("", "."); s"#,
            r#"let s = ""; s.replace("", "."); s"#,
            r#"let s = "aaa"; s.replace('a', "bc"); s"#,
            r#"let s = "aaa"; s.replace("aa", 'b'); s"#,
            r#"let s = "aaa"; s.replace('a', 'b'); s"#,
            r#"let s = "ab"; s.pad(5, "xy"); s"#,
            "let a = [1]; a.pad(4, [2]); a",
            "let a = [1]; a.pad(-4, 2); a",
            "[1, 2, 3].map(|x| x * 2)",
            "[1, 2, 3].map(|x, i| x * i)",
            "[1, 2, 3].map(|| this + 1)",
            "const A = [1, 2, 3]; A.map(|x| x + 1)",
            "[].map(|x| x)",
            "[1, 2].map(|x| nope(x))",
            "[1, 2, 3].zip([4, 5], |x, y| x + y)",
            "[1, 2, 3].zip([4, 5], |x, y, i| [x, y, i])",
            "let a = [1, 2, 3]; a.for_each(|| this *= 2); a",
            "let a = [1, 2, 3]; a.for_each(|i| this *= i); a",
            "[1, 2, 3, 4].filter(|x| x % 2 == 0)",
            "[1, 2, 3, 4].filter(|x, i| x * i > 5)",
            "let a = [1, 2, 3, 4]; [a.drain(|x| x > 2), a]",
            "let a = [1, 2, 3, 4]; [a.retain(|x, i| i > 2), a]",
            "[[1, 2].some(|x| x > 1), [1, 2].some(|x| x > 2), [].some(|x| true)]",
            "[[1, 2].all(|x| x > 1), [1, 2].all(|x| x > 0), [].all(|x| false)]",
            "[[5, 6].index_of(|x| x > 5), [5, 6].index_of(|x| x > 6), [5, 6].index_of(6)]",
            "[[5, 6, 7].index_of(|x| x > 4, 1), [5, 6].index_of(|x| x > 4, -1), [5].index_of(|x| true, 9)]",
            "[[5, 6].index_of(|x| x > 4, -9), [5, 6, 7].find(|x| x > 5), [5].find(|x| x > 5)]",
            "[[5, 6, 7].find(|x| x > 4, 2), [5, 6].find(|x, i| i == 1)]",
            "[[5, 6].find_map(|x| if x > 5 { x * 2 }), [5].find_map(|x| ()), [5, 6].find_map(|x| x, -1)]",
            "[[1, 2, 3].reduce(|s, x| (s ?? 0) + x), [1, 2, 3].reduce(|s, x, i| s + x * i, 10)]",
            "[1, 2, 3].reduce_rev(|s, x| if s.type_of() == \"()\" { [x] } else { s + x })",
            "[1, 2, 3].reduce_rev(|s, x, i| s + x * i, 10)",
            "[].reduce(|s, x| s, 4)",
            r#"let s = " a  b-c-d "; [s.split(), s.split("-"), s.split(""), s.split("no"), s.split('-'), s.split("  "), s.split(3)]"#,
            r#"let s = "b-c-d"; [s.split("-", 2), s.split("-", 0), s.split("-", -1), s.split("-", 9), s.split('-', 2), s.split('-', 1)]"#,
            r#"let s = "b-c-d"; [s.split_rev("-"), s.split_rev(""), s.split_rev('-'), s.split_rev("-", 2), s.split_rev('-', 2), s.split_rev("-", 0)]"#,
            r#"let s = ""; [s.split(), s.split("-"), s.split(""), s.split('-', 3), s.split_rev("", 3), s.to_chars(), "  ".split()]"#,
            r#""añb".to_chars()"#,
            r#"[blob(2, 1).split(1), [1, 2].split(1)]"#,
            r#"let a = ["b", "c d", 3, "b"]; [a.index_of("b"), a.index_of("b", 1), a.index_of("c d"), a.index_of("e")]"#,
            "[[] == [], [1] == [1], [1] == [2], [1] == [1, 2], [1, [2]] == [1, [2]], [1] == [\"a\"], [1] == 1]",
            "[[1] != [1], [1] != [2], #{a: 1} != #{a: 1}, #{a: 1} != #{b: 1}, #{a: 1} != 3]",
            "[#{a: 1} == #{a: 1}, #{a: 1} == #{a: 2}, #{a: 1} == #{a: 1, b: 2}, #{a: [1]} == #{a: [1]}, #{} == #{}]",
            "[[1.0] == [1], [()] == [()], ['a'] == [\"a\"], [[1]] == [#{a: 1}], [blob(2)] == [blob(2)]]",
            "#{a: 1} == #{a: \"b\"}",
            "#{a: [1]} == #{a: 1}",
            "[|x| x] == [|x| x]",
            "[[1..3] == [1..=3], [1..3] == [1..3], [1..=3].index_of(1..3)]",
            "const A = [1, [2]]; [A == A, A.contains([2]), [2] in A, 3 in A, [] in [], A.index_of([2])]",
            "[[1, 2, 1].index_of(1, 1), [1, 2].index_of(1, 9), [1, [2]].index_of([2], -1), [].index_of(1)]",
            "let a = [[1], [1], 2, 2, #{a: 1}, #{a: 1}]; a.dedup(); a",
            r##"let a = [1, 2.5, "a\"b", 'c', true, (), [], [1], #{}, #{ "a b": [2], c: "d" }, |x| x]; let m = #{ a: a };
                [a.to_string(), a.to_debug(), m.to_string(), m.to_debug(), `${a} ${m}`, "" + a, a + "", m + ""]"##,
            "const A = [1, [2]]; [A.to_string(), blob(2).to_string(), [blob(2)].to_string(), [1..3].to_string()]",
            "let m = #{ a: 1, b: 2 }; [m.map(|k, v| k + v), m.map(|k| this * 2)]",
            "let m = #{ a: 1, b: 2 }; [m.filter(|k| this > 1), m.filter(|k, v| v < 2)]",
            "let m = #{ a: 1, b: 2 }; [m.drain(|k| k == \"a\"), m]",
            "let m = #{ a: 1, b: 2 }; [m.retain(|k, v| v > 1), m]",
        ] {
            let own = Engine::new().eval::<rhai::Dynamic>(script);
            let own = own.map(|v| v.to_string()).map_err(|e| Fault::new(&e, e.position()));
            assert_eq!(told(&cfg, script).0, own, "{script}");
        }
        // What fails in the middle leaves the list as it was.
        let kept =
            "let a = [1, 2]; try { a.drain(|x| if x == 2 { throw 1 } else { true }) } catch { } a";
        assert_eq!(told(&cfg, kept).0.unwrap(), "[1, 2]");
    }

    /// Every function that Rhai gives to a script, by what keeps its answer in bounds, with how many
    /// kinds of it there are. One that a new version of Rhai brings is in no line and fails the test.
    const JUDGED: [(&str, &str); 6] = [
        ("answers with a number, a yes or no, a part of what it was given, or nothing",
            "! 1, % 12, & 9, * 12, ** 11, - 22, -= 2, / 12, < 13, << 9, <= 13, > 13, >= 13, \
             >> 9, E 1, PI 1, ^ 9, | 9, abs 7, acos 1, acosh 1, asin 1, asinh 1, atan 2, atanh 1, bytes 1, \
             ceiling 1, chop 2, clear 4, cos 1, cosh 1, crop 4, elapsed 1, end 2, ends_with 2, \
             exit 2, exp 1, extract 8, floor 1, fraction 1, get 4, get$bits 1, get$bytes 1, get$ceiling 1, \
             get$elapsed 1, get$end 2, get$floor 1, get$fraction 1, get$int 1, get$is_anonymous 1, \
             get$is_empty 5, get$is_even 10, get$is_exclusive 2, get$is_finite 1, get$is_inclusive 2, \
             get$is_infinite 1, get$is_nan 1, get$is_odd 10, get$is_zero 12, get$len 3, get$name 1, \
             get$round 1, get$start 2, get$tag 1, get_bit 1, get_bits 3, hypot 1, int 1, is_anonymous 1, \
             is_empty 6, is_even 10, is_exclusive 2, is_finite 1, is_inclusive 2, is_infinite 1, is_nan 1, \
             is_odd 10, is_zero 12, len 4, ln 1, log 2, max 20, min 20, name 1, parse_be_float 3, \
             parse_be_int 3, parse_float 1, parse_int 2, parse_le_float 3, parse_le_int 3, pop 4, remove 5, \
             reverse 2, round 1, set 4, set$tag 1, set_bit 1, set_bits 3, set_tag 1, shift 2, sign 7, \
             sin 1, sinh 1, sqrt 1, start 2, starts_with 2, sub_string 4, tag 1, take 1, tan 1, tanh 1, \
             timestamp 1, to_degrees 1, to_float 12, to_int 13, to_radians 1, trim 1, truncate 3, \
             write_ascii 3, write_be 6, write_le 6, write_utf8 3"),
        ("joins what it was given, and no more",
            "+ 32, += 8, append 7, fill_with 1, insert 2, mixin 1, push 2, splice 6"),
        ("keeps, orders or drops the entries it was given, and hands out copies of them",
            "order 2, order_by 1, order_desc 1, sort_by 1, sort_desc 1"),
        ("writes each byte or entry anew, at a fixed most for each",
            "as_string 1, chars 5, get$chars 1, get_fn_metadata_list 3, keys 1, make_lower 2, \
             make_upper 2, to_array 1, to_binary 10, to_blob 1, to_hex 10, to_lower 2, to_octal 10, to_upper 2, values 1"),
        ("goes on step by step in a loop of the script, which counts the steps",
            "bits 5, range 32"),
        ("compares the number it was given with the bound first",
            "blob 3"),
    ];

    /// The kinds of a guarded function that stay Rhai's own, as they take no function of the script:
    /// they give a part of a list or a place in one, or keep and order its entries. `pad` with a letter and of a blob compare the
    /// length first. What compares or writes a value takes one that has no other inside.
    const LEFT: &str =
        "!= 13, == 13, contains 6, debug 9, dedup 2, drain 6, index_of 4, pad 2, print 8, retain 6, \
        sort 2, split 3, to_debug 8, to_string 7";

    #[test]
    fn no_function_of_rhai_is_unjudged() {
        inside(no_function_of_rhai_is_unjudged_in);
    }

    fn no_function_of_rhai_is_unjudged_in(room: &Room) {
        let kinds = |engine: &Engine, all: bool| {
            let kind = |f: rhai::FuncInfo| {
                Some((f.metadata.name.to_string(), f.metadata.param_types.clone()))
            };
            engine.collect_fn_metadata(None, kind, all)
        };
        let ours = engine(
            &End::new(ScriptLimits::default().of_a_run(), Arc::default(), room),
            |_| (),
        );
        let ours = kinds(&ours, false);
        let (mut found, mut left) = (BTreeMap::new(), BTreeMap::new());
        for (name, types) in kinds(&Engine::new(), true) {
            let guarded = ours.iter().any(|(n, _)| *n == name);
            if ours.contains(&(name.clone(), types)) {
                continue;
            }
            let into = if guarded { &mut left } else { &mut found };
            *into.entry(name).or_insert(0) += 1;
        }
        let read = |list: &str| -> BTreeMap<String, usize> {
            let each = list.split(", ").map(|one| one.rsplit_once(' ').unwrap());
            each.map(|(name, n)| (name.into(), n.parse().unwrap()))
                .collect()
        };
        let judged: BTreeMap<_, _> = JUDGED.iter().flat_map(|(_, list)| read(list)).collect();
        assert_eq!(found, judged);
        assert_eq!(left, read(LEFT));
    }

    /// Rhai writes `debug` to stdout, where `weapon mcp` answers and `weapon rhai` puts the value.
    #[test]
    fn debug_is_told_and_counted_like_print() {
        let cfg = Config::default();
        let script = r#"print("a"); debug("a"); debug(#{ b: 1 }); 7"#;
        let said = run_script(&cfg, echo_registry(), audit(), script, "test").unwrap();
        assert_eq!(said.printed, ["a", "\"a\"", "#{\"b\": 1}"]);
        let much = r#"let s = "x"; s.pad(400000, 'x'); for i in 0..5 { debug(s); }"#;
        let said = run_script(&cfg, echo_registry(), audit(), much, "test").unwrap();
        assert_eq!((said.printed.len(), said.left_out), (2, 3));
    }

    /// A list in a map in a list and so on: lists and maps are counted apart, so both together nest
    /// twice as deep as `script.items` says.
    fn deep(items: i64) -> rhai::Dynamic {
        (0..items).fold(rhai::Dynamic::UNIT, |a, _| {
            let map = Map::from([("a".into(), a)]);
            vec![rhai::Dynamic::from_map(map)].into()
        })
    }

    /// Run a script that may ask for a `deep` value, as [`run`] does: started from a thread as small as
    /// the server's, on one that has the room. A script needs minutes to nest a value so deep itself.
    fn deepest(bounds: &'static str, script: String) -> Result<String, String> {
        let run = move || {
            let limits: ScriptLimits = toml::from_str(bounds).unwrap();
            let on_it = |room: &Room| {
                let end = End::new(limits.of_a_run(), Arc::default(), room);
                let mut engine = engine(&end, |_| ());
                engine.register_fn("deep", deep);
                let read = compile(&engine, &end, &script).unwrap();
                let value = engine.eval_ast::<rhai::Dynamic>(&read);
                value
                    .map(|v| v.to_string())
                    .map_err(|e| end.fault(&e).message)
            };
            with_room(limits.items.get(), on_it).unwrap()
        };
        let server = std::thread::Builder::new().stack_size(2 << 20);
        server.spawn(run).unwrap().join().unwrap()
    }

    /// A stack that overflows ends the whole server, so every way through a value has to fit it.
    #[test]
    fn the_deepest_value_fits_the_stack_of_a_script() {
        for what in [
            "a",
            "print(a)",
            "a == b",
            "[b].index_of(a)",
            "`${a}`.len",
            "a = 1; b = 2",
        ] {
            let said = deepest(
                "items = 20000",
                format!("let a = deep(19990); let b = a; {what}"),
            );
            assert!(said.is_ok(), "{what}: {said:?}");
        }
        for grows in [
            "deep(20001)",
            "let a = deep(20000); [a]",
            "let a = deep(20000); a[0].b = a",
        ] {
            let why = deepest("items = 20000", grows.into()).unwrap_err();
            let named = why.contains("20000 entries (script.items)");
            assert!(named, "{grows}: {why}");
        }
    }

    /// A bound of time looks between two steps, so no step may take long: each looks at every part of a
    /// value once. Rhai's own needed minutes to compare or to write one so deep.
    #[test]
    fn a_step_over_the_deepest_value_is_short() {
        let began = Instant::now();
        let all = "let a = deep(99990); let b = a; a == b; a != b; a in [b]; [a].index_of(b); print(a); debug(a);
            let c = a.to_string(); let d = `${a}`; let e = [a[0], a[0].a == b[0].a]; e.len()";
        assert_eq!(deepest("seconds = 100", all.into()).unwrap(), "2");
        let pads = "let a = deep(99990); let l = []; l.pad(9, a);";
        let why = deepest("seconds = 100", pads.into()).unwrap_err();
        assert!(why.contains("(script.items)"), "{why}");
        let took = began.elapsed();
        assert!(took < Duration::from_secs(60), "{took:?}");
        let why =
            deepest("seconds = 1", "let a = deep(99990); loop { a == a }".into()).unwrap_err();
        assert!(why.contains("longer than 1 seconds"), "{why}");
    }

    /// Looking for a value goes over the list once, whatever the value is. Rhai's own `==` first looks
    /// into the whole second value, so to ask it for each entry took minutes in one call.
    #[test]
    fn looking_for_a_large_value_is_short() {
        let began = Instant::now();
        for what in [
            "a.contains(m)",
            "a.index_of(m) >= 0",
            "a.index_of(m, 1) >= 0",
            "m in a",
            "a == [m]",
            "n.contains(1)",
            "a.contains(#{ a: m })",
        ] {
            let lists = r#"let a = []; a.pad(60000, 1); let m = []; m.pad(60000, "x"); let n = []; n.pad(60000, []);"#;
            let said = bounded("seconds = 100", &format!("{lists} {what}"));
            assert_eq!(said.unwrap(), "false", "{what}");
        }
        let took = began.elapsed();
        assert!(took < Duration::from_secs(20), "{took:?}");
    }

    /// Rhai begins to count the steps anew in each function that a function asks, so the clock has a
    /// count of its own. By Rhai's it was read in all of these calls or in none.
    #[test]
    fn the_clock_is_read_also_in_a_function_that_is_asked() {
        inside(the_clock_is_read_also_in_a_function_that_is_asked_in);
    }

    fn the_clock_is_read_also_in_a_function_that_is_asked_in(room: &Room) {
        for before in 0..16 {
            let mut bounds = ScriptLimits::default().of_a_run();
            (bounds.time, bounds.operations) = (Duration::from_millis(100), u64::MAX);
            let end = End::new(bounds, Arc::default(), room);
            let mut engine = engine(&end, |_| ());
            engine.set_max_array_size(9000);
            let script = format!(
                "let a = []; a.pad(4000, 0); let b = a; {} a.all(|x| b.all(|y| true))",
                "1;".repeat(before)
            );
            let why = engine.eval::<bool>(&script).unwrap_err();
            let why = end.fault(&why).message;
            assert!(why.contains("(script.seconds)"), "{before}: {why}");
        }
    }

    /// Threads outside a script have an ordinary stack, so a deep value does not leave it.
    #[test]
    fn a_value_that_nests_deep_stays_in_the_script() {
        let nested = |n| format!("let a = 1; for i in 0..{n} {{ a = #{{a: a}}; }} ");
        for what in ["a.to_json()", "operate(\"scan\", a)", "invoke(\"x\", [a])"] {
            let why = bounded("", &format!("{}{what}", "let a = 1; for i in 0..500 { a = #{a: #{a: #{a: #{a: #{a: #{a: #{a: #{a: #{a: #{a: a}}}}}}}}}}; } ")).unwrap_err();
            assert!(why.contains("nests more than 128 deep"), "{what}: {why}");
        }
        let json = bounded("", &format!("{}a.to_json()", nested(127))).unwrap();
        assert!(serde_json::from_str::<serde_json::Value>(&json).is_ok());
        // What comes in as JSON nests no deeper, over every surface.
        let deep = format!("{}1{}", "[".repeat(128), "]".repeat(128));
        assert!(serde_json::from_str::<serde_json::Value>(&deep).is_err());
        let why = bounded(
            "",
            &format!("#{{a: 1}}; let s = `{{\"a\":{deep}}}`; s.parse_json()"),
        );
        let why = why.unwrap_err();
        assert!(why.contains("recursion limit exceeded"), "{why}");
    }

    /// Rhai's own ran the text: it called functions, and what the parser refuses to a script went by.
    #[test]
    fn json_is_read_as_data() {
        let read = |text: &str| {
            let quoted = serde_json::to_string(text).unwrap();
            bounded("", &format!("parse_json({quoted})"))
        };
        let told = read(r#"{"a": [1, 2.5, null, "x", true]}"#).unwrap();
        assert_eq!(told, r#"#{"a": [1, 2.5, (), "x", true]}"#);
        for text in [
            r#"{"a": 1 + 1}"#,
            r#"{"a": timestamp()}"#,
            r#"{"a": Fn("x").curry(1)}"#,
            r#"{"a": parse_json("{}")}"#,
        ] {
            let why = read(text).expect_err(text);
            assert!(why.contains("at line 1 column"), "{text}: {why}");
        }
    }

    /// A script could catch the end in a function that another function asked, and begin again. `sort` and
    /// its like drop the error of the function they ask, and went on for minutes.
    #[test]
    fn an_end_is_the_end() {
        let lists = "let b = []; b.pad(99999, 0); let a = []; a.pad(100000, 1);";
        let time = "seconds = 1\noperations = 1000000000000";
        let again =
            |work: &str| format!("loop {{ try {{ [1].map(|x| {{ {work} }}) }} catch {{}} }}");
        let fills = "let m = #{}; loop { m[s + m.len()] = 1 }";
        for (bounds, script, wanted) in [
            (time, again("loop {}"), "(script.seconds)"),
            (time, again("sleep(60)"), "(script.seconds)"),
            ("operations = 1000", again("loop {}"), "(script.operations)"),
            (
                "seconds = 60\nmemory_mib = 50",
                format!(r#"let s = "x"; s.pad(1000000, "x"); {}"#, again(fills)),
                "(script.memory_mib)",
            ),
            (
                time,
                format!("{lists} a.sort(|x, y| {{ b == b; 0 }})"),
                "(script.seconds)",
            ),
            (
                time,
                format!("{lists} a.sort_by(|x, y| {{ b == b; 0 }}); 1"),
                "(script.seconds)",
            ),
            (
                time,
                format!("{lists} a.order_by(|x, y| {{ b == b; 0 }})"),
                "(script.seconds)",
            ),
            (
                time,
                format!("{lists} a.dedup(|x, y| {{ b == b; false }})"),
                "(script.seconds)",
            ),
        ] {
            let began = Instant::now();
            let why = bounded(bounds, &script).unwrap_err();
            assert!(why.contains(wanted), "{script}: {why}");
            let took = began.elapsed();
            assert!(took < Duration::from_secs(20), "{script}: {took:?}");
        }
    }

    /// Rhai counts the steps of a function that is asked in a copy, and drops it with the answer.
    #[test]
    fn the_steps_of_a_function_that_is_asked_count() {
        let asks = "let a = []; a.pad(100, 0); for i in 0..100 { a.map(|x| { x + 1; x + 2 }); } 1";
        let why = bounded("operations = 20000", asks).unwrap_err();
        assert!(why.contains("20000 steps (script.operations)"), "{why}");
        assert_eq!(bounded("operations = 1000000", asks).unwrap(), "1");
    }

    /// The whole output of a program was held before anything was measured, and `yes` has no end.
    #[test]
    #[cfg(unix)]
    fn a_program_that_says_too_much_is_stopped() {
        let ask = |bounds: &str, script: &str| {
            let mut cfg = with_shell();
            cfg.root = std::env::temp_dir();
            cfg.script = toml::from_str(bounds).unwrap();
            let end = run_script(&cfg, echo_registry(), audit(), script, "test");
            end.map(|s| s.result).map_err(|e| e.to_string())
        };
        for command in ["yes", "yes >&2", "yes | cat"] {
            let began = Instant::now();
            let script = format!(r#"try {{ sh("{command}") }} catch (e) {{ return e; }} 1"#);
            let told = ask("text_bytes = 5000", &script).unwrap();
            assert!(told.contains("more than 5000 bytes"), "{command}: {told}");
            assert!(told.contains("(script.text_bytes)"), "{command}: {told}");
            assert!(began.elapsed() < Duration::from_secs(20), "{command}");
        }
        // What it said makes no room for more.
        let said = r#"for i in 0..20 { sh("yes | head -c 400000 >&2"); }"#;
        let holds =
            r#"let s = "x"; s.pad(1000000, "x"); let m = #{}; for i in 0..14 { m[s + i] = 1; } 1"#;
        let why = ask("memory_mib = 10", &format!("{said} {holds}")).unwrap_err();
        assert!(why.contains("(script.memory_mib)"), "{why}");
        assert_eq!(
            ask("memory_mib = 30", &format!("{said} {holds}")).unwrap(),
            "1"
        );
    }

    /// What Rhai counts nowhere is memory all the same: the names in a map, and many values at once.
    #[test]
    fn a_script_holds_no_more_memory_than_it_may() {
        let big = r#"let s = "x"; s.pad(1000000, "x");"#;
        for grows in [
            "let m = #{}; for i in 0..200 { m[s + i] = 1; }",
            "let a = [[], []]; for i in 0..200 { a[i % 2] = #{}; a[i % 2][s + i] = a; }",
        ] {
            let why = bounded("memory_mib = 50", &format!("{big} {grows}")).unwrap_err();
            let named = why.contains("50 MiB of memory (script.memory_mib)");
            assert!(named, "{why}");
        }
        let few = format!("{big} for i in 0..200 {{ let m = #{{}}; m[s + i] = 1; }} 1");
        assert_eq!(bounded("memory_mib = 50", &few).unwrap(), "1");
        // What it printed belongs to whoever hears it.
        let prints = format!("{big} for i in 0..200 {{ print(s + i); }} 1");
        assert_eq!(bounded("memory_mib = 50", &prints).unwrap(), "1");
    }

    /// Memory is looked at between two steps. One step copies what it is given, and makes little more
    /// than that: a name may be a megabyte, and as a text each of its bytes takes five.
    #[test]
    fn no_step_goes_far_past_the_memory() {
        let big = r#"let s = "x"; s.pad(1000000, "\x01"); let m = #{}; for i in 0..50 { m[s + i] = []; }"#;
        let mut far = Vec::new();
        for what in [
            "m.len()",
            "m == m",
            "m + \"\"",
            "m.to_string()",
            "m.to_debug()",
            "print(m)",
            "debug(m)",
            "`${m}`",
            "\"\" + m",
            "[m].to_string()",
            "m.to_json()",
            "#{ a: [m] }.to_json()",
            "log(m)",
            "operate(\"scan\", m)",
            "invoke(\"echo\", [m])",
            "throw m",
            "m",
            "m.keys()",
            "m.f(m, m, m, m, m, m, m, m)",
        ] {
            let script = format!("{big} {what}");
            let run = |_: &Room| memory::tests::most(|| bounded("memory_mib = 300", &script));
            let (said, most) = with_room(100_000, run).unwrap();
            // The others would answer more than a value may hold.
            let right = said.is_ok() == ["m.len()", "m == m"].contains(&what);
            let near = most < 400 << 20;
            far.extend((!right || !near).then_some((what, most >> 20, right)));
        }
        assert!(far.is_empty(), "MiB at most: {far:#?}");
    }

    /// Rhai cut a megabyte into letters and then counted them: eighty times the text, whatever the bound.
    #[test]
    fn a_text_is_cut_within_the_memory() {
        let text = r#"let s = "x"; s.pad(1000000, "y ");"#;
        for cut in [
            r#"s.split("")"#,
            r#"s.split("", 900000)"#,
            r#"s.split(' ')"#,
            r#"s.split(' ', 900000)"#,
            "s.split()",
            r#"s.split_rev("")"#,
            "s.to_chars()",
        ] {
            let script = format!("{text} try {{ {cut}.len() }} catch {{ 0 }}");
            let run = |_: &Room| memory::tests::most(|| bounded("memory_mib = 10", &script));
            let (said, most) = with_room(100_000, run).unwrap();
            assert!(most < 30 << 20, "{cut}: {} MiB, {said:?}", most >> 20);
        }
    }

    /// What a script tells belongs to whoever hears it, and is not counted when that one lets it go.
    #[test]
    fn a_script_may_tell_much_in_all() {
        let big = r#"let s = "x"; s.pad(100000, "x");"#;
        for tells in [
            "log(s)",
            "print(s)",
            "invoke(\"echo\", [s])",
            "sh(`true ${s}`)",
            "try { operate(\"lint\", #{ script: s }) } catch {}",
        ] {
            let mut cfg = with_shell();
            cfg.script = toml::from_str("memory_mib = 5").unwrap();
            let script = format!("{big} for i in 0..100 {{ {tells}; }} 1");
            let said = run_script(&cfg, echo_registry(), audit(), &script, "test");
            assert_eq!(said.unwrap().result, "1", "{tells}");
        }
    }

    /// A function that holds a value may hold such a function, and that one another: a chain without
    /// end, or a ring that nobody ever gives back. No script keeps one.
    #[test]
    fn no_function_that_holds_a_value_is_kept() {
        for (script, wanted) in [
            (
                "let f = || 0; loop { let g = f; f = || g; }",
                "a function that takes `g` from around it",
            ),
            (
                "let n = 1; let f = |x| x + n; f.call(2)",
                "is written where it is asked",
            ),
            ("let n = 1; [|x| x + n]", "is written where it is asked"),
            ("let n = 1; #{ f: || n }", "is written where it is asked"),
            (
                "let n = 1; let a = []; a.push(|| n);",
                "is written where it is asked",
            ),
            (
                "let n = 1; [].reduce(|s| s, || n)",
                "is written where it is asked",
            ),
            (
                "fn f() { let n = 1; || n } f()",
                "is written where it is asked",
            ),
            (
                "let n = 1; [1].map(|x| { let f = || n; f })",
                "is written where it is asked",
            ),
            (
                "let n = 1; let m = #{ map: |g| [g] }; m.map(|| n)",
                "`g` is a function that holds values",
            ),
            (
                "let n = 1; let m = #{ map: |g| [1].map(|x| g) }; m.map(|| n)",
                "`g` is a function",
            ),
            (
                "fn map(a, g) { [g] } let n = 1; map([], || n)",
                "`g` is a function that holds values",
            ),
            ("let f = |x| x; f.curry(1)", "`curry` is refused"),
            ("let f = |x| x; curry(f, 1)", "`curry` is refused"),
            (
                "let a = []; a = [1, loop { break || a; }];",
                "a function that takes `a` from around it",
            ),
            (
                "let a = 0; for i in 0..1000000 { let g = a; a = [loop { break || g; }]; } a",
                "a function that takes `g` from around it",
            ),
            (
                "let f = |x| x; call(Fn(\"curry\"), f, 1)",
                "`Fn` is refused",
            ),
            // One of Rhai's own functions would put it into the map.
            (
                r#"let m = #{ zip: Fn("set") }; m.zip("k", |x| m); 1"#,
                "`Fn` is refused",
            ),
            (r#"`${Fn("set")}`"#, "`Fn` is refused"),
            (r#""set".Fn()"#, "`Fn` is refused"),
            (
                r#"fn set(a) { a } let m = #{ zip: set }; m.zip("k", |x| m); 1"#,
                "`set` is no variable",
            ),
            ("fn push(a) { a } [1].map(push)", "`push` is no variable"),
            (
                r#"[["set"]].map("Fn")"#,
                "a function is given itself and not its name",
            ),
            (
                r#"[#{}].reduce("set", 1)"#,
                "a function is given itself and not its name",
            ),
            (
                "fn each(l, f) { for x in l { f.call(x) } } let n = 1; each([1, 2], |x| x + n)",
                "or given to a function of the script",
            ),
        ] {
            let why = bounded("", script).unwrap_err();
            assert!(why.contains(wanted), "{script}: {why}");
        }
        for (script, wanted) in [
            ("let n = 1; [1, 2].map(|x| x + n)", "[2, 3]"),
            ("let n = 1; map([1, 2], |x| x + n)", "[2, 3]"),
            ("let n = 0; [1, 2].for_each(|| n += this); n", "3"),
            ("let n = 1; [3, 1].filter(|x| [x].some(|y| y > n))", "[3]"),
            ("let n = 1; [1, 2].reduce(|s, x| s + x * n, 0)", "3"),
            ("let n = 1; [1, 2].zip([3, 4], |x, y| x * y + n)", "[4, 9]"),
            (
                "let a = [1]; [1, 2].for_each(|| a.push(a)); a",
                "[1, [1], [1, [1]]]",
            ),
            ("let f = |x| x + 1; [f.call(1), [1].map(f)]", "[2, [2]]"),
            ("let f = |x, n| x + n; let n = 1; f.call(2, n)", "3"),
            ("let a = 5 | 2; a == 7 || false", "true"),
            ("let n = 1; loop { break [1].map(|x| x + n); }", "[2]"),
            ("fn double(x) { x * 2 } [1, 2].map(double)", "[2, 4]"),
            (
                "fn each(l, f, n) { l.map(|x| x + n) } each([1, 2], (), 1)",
                "[2, 3]",
            ),
            (
                "fn each(l, f, n) { let s = 0; for x in l { s += f.call(x, n) } s } each([1, 2], |x, n| x + n, 1)",
                "5",
            ),
        ] {
            assert_eq!(bounded("", script).unwrap(), wanted, "{script}");
        }
    }

    /// Should a script get hold of a function that holds a value all the same, no function writes it, takes
    /// it out or measures it as if it were small.
    #[test]
    fn a_function_that_holds_a_value_goes_nowhere() {
        fn chain(deep: i64) -> FnPtr {
            (0..deep).fold(FnPtr::new("f").unwrap(), |held, _| {
                let mut next = FnPtr::new("f").unwrap();
                next.add_curry(vec![rhai::Dynamic::from(held)].into());
                next
            })
        }
        inside(|room| {
            let end = End::new(ScriptLimits::default().of_a_run(), Arc::default(), room);
            let mut engine = engine(&end, |_| ());
            engine.register_fn("held", chain);
            engine.register_fn("goes", |ctx: Context, value: rhai::Dynamic| {
                leaves(ctx.engine(), &value)
            });
            for script in [
                "goes(held(9))",
                "goes([held(9)])",
                "#{ a: [held(9)] }.to_json()",
                "[held(9)].to_string()",
                "#{ a: held(9) }.to_debug()",
                "`${[held(9)]}`",
                "print([held(9)])",
                "[1].map(|x| held(9))",
                "let a = []; a.pad(3, held(9))",
            ] {
                end.begin();
                let read = compile(&engine, &end, script).unwrap();
                let said = engine.eval_ast::<rhai::Dynamic>(&read);
                let said = said.and_then(|_| end.whole());
                assert!(said.is_err(), "{script}");
            }
            // One that holds nothing goes.
            end.begin();
            for script in ["goes([held(0)])", "[held(0)].to_string()", "debug(held(0))"] {
                assert!(engine.run(script).is_ok(), "{script}");
            }
        });
    }

    /// Rhai still has an old kind of some functions that takes the name of another. A name may be one of
    /// Rhai's own, so weapon has its own in place of each.
    #[test]
    fn no_function_takes_the_name_of_another() {
        let kind =
            |f: rhai::FuncInfo| Some((f.metadata.name.to_string(), f.metadata.param_types.clone()));
        let (pointer, name) = (TypeId::of::<FnPtr>(), TypeId::of::<ImmutableString>());
        let all = Engine::new().collect_fn_metadata(None, kind, true);
        let ours = |room: &Room| {
            let end = End::new(ScriptLimits::default().of_a_run(), Arc::default(), room);
            engine(&end, |_| ()).collect_fn_metadata(None, kind, false)
        };
        let ours = with_room(100_000, ours).unwrap();
        let mut old = BTreeMap::new();
        for (called, mut types) in all.clone() {
            if types.first() == Some(&TypeId::of::<Array>()) && types.contains(&pointer) {
                for one in types.iter_mut().filter(|one| **one == pointer) {
                    *one = name;
                }
                let one = (called.clone(), types);
                if all.contains(&one) {
                    assert!(ours.contains(&one), "{called}");
                    *old.entry(called).or_insert(0) += 1;
                }
            }
        }
        assert_eq!(old.values().sum::<usize>(), 14, "{old:?}");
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
        for (script, wanted) in [
            (deep, "more than 16 deep"),
            (wide, "4 variables (script.variables)"),
            (list, "1000 bytes of text (script.text_bytes)"),
            (many, "at most 32 arguments"),
            (text, "at most 32 arguments"),
        ] {
            let why = bounded(small, &script).unwrap_err();
            assert!(why.contains(wanted), "{script}: {why}");
        }
    }

    /// Too deep a script is refused by the parser. A deeper stack would end the program itself. The
    /// thread that asks has less than any server gives, so a script cannot be on it.
    #[test]
    fn the_deepest_script_fits_its_stack() {
        let small = std::thread::Builder::new().stack_size(256 << 10);
        small.spawn(deepest_scripts).unwrap().join().unwrap();
    }

    /// A machine without room for the stack is an answer, and a fault of weapon is not hidden.
    #[test]
    fn a_thread_that_is_refused_or_panics_is_told() {
        let why = with_room(1 << 47, |_| ()).unwrap_err();
        assert!(why.starts_with("no stack for values of"), "{why}");
        let broken = std::thread::spawn(|| with_room(1, |_| panic!("a fault of weapon")));
        let why = broken.join().unwrap_err();
        assert_eq!(why.downcast_ref(), Some(&"a fault of weapon"));
    }

    fn deepest_scripts() {
        for (open, close) in [
            ("(", ")"),
            ("[", "]"),
            ("{", "}"),
            ("#{a:", "}"),
            ("if true {", "}"),
            ("if ", "{ true }"),
            ("switch 1 { _ => ", "}"),
            ("try { ", "} catch {}"),
            ("[1].map(|x| { ", " })"),
            ("`${", "}`"),
            ("- ", ""),
        ] {
            // With so few entries the stack has hardly any room beside what each script gets.
            let few: ScriptLimits = toml::from_str("items = 100").unwrap();
            let look = |script: &str| check(&few, script, Arc::default());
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
            assert!(bounded("items = 100", &script).is_err(), "{open}");
        }
        // No bound holds how deep one text is read inside another, so none is read.
        for script in [
            r#"let s = "eval(s)"; eval(s)"#,
            r#"{ if true { eval("{ eval(`1`) }") } }"#,
            r#"`${eval("1")}`"#,
            r#"let f = |s| eval(s); f.call("1")"#,
        ] {
            let why = bounded("items = 100", script).unwrap_err();
            assert!(why.contains("'eval'"), "{script}: {why}");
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
        for place in [folder.display().to_string(), inside, relative] {
            let import = format!("import \"{place}/other\" as o; o::told()");
            let text = format!("`${{{import}}}`");
            for script in [import, text] {
                let end = run_script(&cfg, echo_registry(), audit(), &script, "test");
                let told = end.map_or_else(|e| e.to_string(), |s| s.result);
                let refused = told.contains("a script runs no other file");
                assert!(refused, "{script}: {told}");
            }
        }
        std::fs::remove_dir_all(folder).unwrap();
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
