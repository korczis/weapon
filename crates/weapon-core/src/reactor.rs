//! Reactions: Rhai handlers that run when an event arrives.
//!
//! ```rhai
//! on("masscan.record", #{ once: ["ip", "port"], limit: 10 }, |event| {
//!     let plan = tool("masscan", "masscan_scan_plan", #{ range: [event.data.ip], ports: "443" });
//!     emit("planned", #{ ip: event.data.ip, probes: plan.probes });
//! });
//! ```
//!
//! A script registers handlers and does nothing else while it loads. A handler
//! reaches the world only through `tool`, which obeys the endpoint's `allow` list.
//! Unless the reactor is live, a call that could change something is recorded and
//! not made. There is no shell, file or network access, no `import` and no `eval`.
//! Event data comes from scanned hosts, so it is untrusted text.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use rhai::{Array, Dynamic, Engine, EvalAltResult, FnPtr, Map, NativeCallContext as Context, AST};
use serde::Serialize;
use serde_json::{json, Value};

use crate::audit::Audit;
use crate::capability::Danger;
use crate::config::ScriptLimits;
use crate::guard::{Guard, Verdict};
use crate::memory::aside;
use crate::remote::{Caller, Effect};
use crate::rhai_engine::{self, give, none, Bounds, End, Said};
use crate::rhai_room::{leaves, Room};

type Fallible<T> = Result<T, Box<EvalAltResult>>;

/// The bounds of a reactor.
#[derive(Debug, Clone)]
pub struct Limits {
    /// How many events deep an event may be caused by another.
    pub depth: u32,
    /// Firings per handler and minute, unless the handler asks for fewer.
    pub per_minute: usize,
    /// Tool calls and emitted events, each, per firing.
    pub calls: usize,
    /// Time, steps and sizes per firing. A remote call that is under way ends by its own timeout.
    pub script: Bounds,
}

impl Limits {
    pub fn of(script: &ScriptLimits) -> Self {
        Self {
            depth: 4,
            per_minute: 60,
            calls: 20,
            script: script.of_a_reaction(),
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::of(&ScriptLimits::default())
    }
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    /// `<source>.<type>`. What a handler emits is always `local.<type>`.
    pub name: String,
    pub depth: u32,
    pub data: Value,
}

impl Event {
    pub fn new(source: &str, kind: &str, data: Value) -> Self {
        Self {
            name: format!("{source}.{kind}"),
            depth: 0,
            data,
        }
    }
}

/// A tool call a handler asked for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Call {
    pub remote: String,
    pub tool: String,
    pub args: Value,
    /// False when it was only recorded, because the reactor is not live.
    pub made: bool,
    /// What a call that could change something answered. It is not part of the record.
    #[serde(skip)]
    pub answer: Option<Value>,
}

/// How many printed bytes a firing holds. It is a line of the output and of the audit log.
const MOST_PRINTED: usize = 1 << 16;

/// What one handler did with one event.
#[derive(Debug, Clone, Serialize)]
pub struct Firing {
    pub event: Event,
    pub handler: String,
    pub verdict: Verdict,
    pub calls: Vec<Call>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What the handler printed. It is a part of this line and never one of its own, because it may
    /// hold a banner, and a scanned host may put a line break into that and a firing behind it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub printed: Vec<String>,
    /// Lines printed after `printed` was full, which it leaves out.
    #[serde(skip_serializing_if = "none")]
    pub left_out: usize,
}

struct Handler {
    on: String,
    once: Vec<String>,
    run: FnPtr,
    guard: Guard,
}

/// What the script's functions share with the reactor.
struct Shared {
    loading: bool,
    handlers: Vec<Handler>,
    calls: Vec<Call>,
    emitted: Vec<(String, Value)>,
    said: Said,
}

/// Milliseconds that only go forward.
type Clock = Box<dyn Fn() -> u64>;

/// Loaded handlers, ready for events.
pub struct Reactor {
    engine: Engine,
    ast: AST,
    shared: Rc<RefCell<Shared>>,
    end: End,
    audit: Audit,
    clock: Clock,
    /// What the script printed while it was loaded, before any event.
    pub loaded: Vec<String>,
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pattern == name,
    }
}

/// The values of the `once` fields, as one key.
fn key(once: &[String], data: &Value) -> Option<String> {
    let fields: Vec<&Value> = once.iter().map(|field| &data[field.as_str()]).collect();
    (!fields.is_empty()).then(|| json!(fields).to_string())
}

fn options(options: &Map, limits: &Limits) -> Fallible<(Vec<String>, usize)> {
    let (mut once, mut limit) = (Vec::new(), limits.per_minute);
    for (name, value) in options {
        match name.as_str() {
            "once" => {
                let fields = value
                    .clone()
                    .try_cast::<Array>()
                    .ok_or("`once` takes a list")?;
                once = fields.iter().map(|f| f.to_string()).collect();
            }
            "limit" => {
                let asked = value.as_int().map_err(|_| "`limit` takes a number")?;
                limit = usize::try_from(asked).unwrap_or(0).min(limits.per_minute);
            }
            other => return Err(format!("unknown option `{other}`").into()),
        }
    }
    Ok((once, limit))
}

/// Run the script, which registers its handlers and then rests.
fn register(engine: &Engine, ast: &AST, shared: &RefCell<Shared>, end: &End) -> Result<(), String> {
    shared.borrow_mut().loading = true;
    let loaded = engine.run_ast(ast).and_then(|()| end.whole());
    let loaded = loaded.map_err(|e| end.fault(&e).message);
    end.rest();
    let mut shared = shared.borrow_mut();
    shared.loading = false;
    loaded?;
    let some = !shared.handlers.is_empty();
    some.then_some(())
        .ok_or_else(|| "the script registers no handler".into())
}

impl Reactor {
    /// Compile a script and let it register its handlers. Its functions nest as deep as any script's, so it
    /// asks for the room.
    pub fn load(
        room: &Room,
        script: &str,
        caller: Rc<RefCell<dyn Caller>>,
        limits: Limits,
        live: bool,
        audit: Audit,
    ) -> anyhow::Result<Self> {
        let shared = Rc::new(RefCell::new(Shared {
            loading: false,
            handlers: Vec::new(),
            calls: Vec::new(),
            emitted: Vec::new(),
            said: Said::default(),
        }));
        let end = End::new(limits.script.clone(), Arc::default(), room);
        let mut engine = rhai_engine::engine(&end, {
            let state = shared.clone();
            move |text| state.borrow_mut().said.print(text, MOST_PRINTED)
        });
        register_on(&mut engine, &shared, &limits);
        register_emit(&mut engine, &shared, &limits, &end);
        register_call(&mut engine, &shared, &limits, &end, caller, live);
        let log = audit.clone();
        engine.register_fn("log", move |message: &str| {
            log.record("reaction.log", "reactor", json!({ "message": message }));
        });
        let read = rhai_engine::compile(&engine, &end, script);
        let ast = read.map_err(|e| anyhow::anyhow!("{}", e.message))?;
        register(&engine, &ast, &shared, &end).map_err(anyhow::Error::msg)?;
        let loaded = std::mem::take(&mut shared.borrow_mut().said).printed;
        let started = Instant::now();
        Ok(Self {
            engine,
            ast,
            shared,
            end,
            audit,
            clock: Box::new(move || started.elapsed().as_millis() as u64),
            loaded,
        })
    }

    /// Give an event to every handler that wants it, then the events they emit. A handler may run
    /// long, so each firing has a time of its own: `now_ms`, and what has passed since then.
    pub fn dispatch(&mut self, event: Event, now_ms: u64) -> Vec<Firing> {
        let mut queue = VecDeque::from([event]);
        let mut firings = Vec::new();
        let began = (self.clock)();
        while let Some(event) = queue.pop_front() {
            let handlers = self.shared.borrow().handlers.len();
            for index in 0..handlers {
                let now_ms = now_ms.saturating_add((self.clock)().saturating_sub(began));
                if let Some(firing) = self.fire(index, &event, now_ms, &mut queue) {
                    let what = crate::audit::After::Reaction;
                    self.audit.after(what, "reactor", json!(firing));
                    firings.push(firing);
                }
            }
        }
        firings
    }

    fn fire(
        &self,
        index: usize,
        event: &Event,
        now_ms: u64,
        queue: &mut VecDeque<Event>,
    ) -> Option<Firing> {
        let (run, mut firing) = {
            let mut shared = self.shared.borrow_mut();
            let handler = shared.handlers.get_mut(index)?;
            if !matches(&handler.on, &event.name) {
                return None;
            }
            let key = key(&handler.once, &event.data);
            let firing = Firing {
                event: event.clone(),
                handler: handler.on.clone(),
                verdict: handler.guard.admit(event.depth, key, now_ms),
                calls: Vec::new(),
                error: None,
                printed: Vec::new(),
                left_out: 0,
            };
            (handler.run.clone(), firing)
        };
        if firing.verdict != Verdict::Run {
            return Some(firing);
        }
        self.end.begin();
        let argument = rhai::serde::to_dynamic(event).unwrap_or_default();
        let outcome = run.call::<Dynamic>(&self.engine, &self.ast, (argument,));
        let outcome = outcome.and_then(|_| self.end.whole());
        let fault = |e: Box<_>| aside(|| self.end.fault(&e).message);
        firing.error = outcome.err().map(fault);
        self.end.rest();
        let mut shared = self.shared.borrow_mut();
        firing.calls = std::mem::take(&mut shared.calls);
        let said = std::mem::take(&mut shared.said);
        (firing.printed, firing.left_out) = (said.printed, said.left_out);
        for (kind, data) in std::mem::take(&mut shared.emitted) {
            queue.push_back(Event {
                depth: event.depth + 1,
                ..Event::new("local", &kind, data)
            });
        }
        drop(shared);
        if self.end.filled() {
            let why = firing.error.unwrap_or_default();
            firing.error = Some(format!("{why}; {}", self.start_anew()));
        }
        Some(firing)
    }

    /// The memory is full, and what fills it may be what the handlers keep of a scanned host, so every
    /// other firing would fail as well. The handlers are registered anew and keep nothing. Their guards
    /// stay: what has fired does not fire again. Answers what became of it.
    fn start_anew(&self) -> String {
        let old = std::mem::take(&mut self.shared.borrow_mut().handlers);
        let kept = self.end.begin_anew();
        let loaded = register(&self.engine, &self.ast, &self.shared, &self.end);
        let mut shared = self.shared.borrow_mut();
        shared.said = Said::default();
        if let Err(why) = loaded {
            shared.handlers = old;
            self.end.keeps(kept);
            return format!(
                "what its handlers keep stays, because the script does not load again: {why}"
            );
        }
        if shared.handlers.len() == old.len() {
            for (new, old) in shared.handlers.iter_mut().zip(old) {
                new.guard = old.guard;
            }
        }
        "what its handlers kept is forgotten".into()
    }
}

fn register_on(engine: &mut Engine, shared: &Rc<RefCell<Shared>>, limits: &Limits) {
    let (state, bounds) = (shared.clone(), limits.clone());
    let on = move |name: &str, map: Map, run: FnPtr| -> Fallible<()> {
        if !state.borrow().loading {
            return Err("`on` belongs at the top of the script".into());
        }
        let (once, limit) = options(&map, &bounds)?;
        let guard = Guard::new(bounds.depth, limit, 60_000);
        state.borrow_mut().handlers.push(Handler {
            on: name.into(),
            once,
            run,
            guard,
        });
        Ok(())
    };
    let plain = on.clone();
    engine.register_fn("on", move |name: &str, run: FnPtr| {
        plain(name, Map::new(), run)
    });
    engine.register_fn("on", on);
}

fn register_emit(engine: &mut Engine, shared: &Rc<RefCell<Shared>>, limits: &Limits, end: &End) {
    let (end, state, most) = (end.clone(), shared.clone(), limits.calls);
    let emit = move |ctx: Context, kind: &str, data: Dynamic| -> Fallible<()> {
        end.goes_on()?;
        leaves(ctx.engine(), &data)?;
        let mut state = state.borrow_mut();
        if state.loading || state.emitted.len() >= most {
            return Err("`emit` works in a handler, a bounded number of times".into());
        }
        // The firing takes it from the script, so it is none of its memory.
        give(|| {
            let data = rhai::serde::from_dynamic(&data).map_err(|e| e.to_string())?;
            state.emitted.push((kind.into(), data));
            Ok(())
        })
    };
    engine.register_fn("emit", emit);
}

fn register_call(
    engine: &mut Engine,
    shared: &Rc<RefCell<Shared>>,
    limits: &Limits,
    end: &End,
    caller: Rc<RefCell<dyn Caller>>,
    live: bool,
) {
    let (end, state, most) = (end.clone(), shared.clone(), limits.calls);
    let call = move |remote: &str, tool: &str, args: &Dynamic| -> Result<Value, String> {
        if state.borrow().loading || state.borrow().calls.len() >= most {
            return Err("`tool` works in a handler, a bounded number of times".into());
        }
        let args: Value = rhai::serde::from_dynamic(args).map_err(|e| e.to_string())?;
        let reads = caller.borrow_mut().check(remote, tool)? == (Effect::Read, Danger::Low);
        let made = live || reads;
        let (remote, tool) = (remote.to_string(), tool.to_string());
        let record = Call {
            remote,
            tool,
            args,
            made,
            answer: None,
        };
        state.borrow_mut().calls.push(record.clone());
        if !made {
            return Ok(json!({ "planned": true }));
        }
        let answer = caller
            .borrow_mut()
            .call(&record.remote, &record.tool, &record.args)?;
        if !reads {
            if let Some(call) = state.borrow_mut().calls.last_mut() {
                call.answer = Some(answer.clone());
            }
        }
        Ok(answer)
    };
    // The record of a call belongs to the firing. What the script gets of the answer is its own.
    let tool = move |ctx: Context, remote: &str, tool: &str, args: Map| -> Fallible<Dynamic> {
        end.goes_on()?;
        let args = args.into();
        leaves(ctx.engine(), &args)?;
        let answer = give(|| call(remote, tool, &args))?;
        let told = rhai::serde::to_dynamic(&answer);
        aside(|| drop(answer));
        told
    };
    engine.register_fn("tool", tool);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rhai_room::with_room;
    use std::time::Duration;

    #[derive(Default)]
    struct Fake(Vec<String>);

    impl Caller for Fake {
        fn check(&mut self, _: &str, tool: &str) -> Result<(Effect, Danger), String> {
            match tool {
                "plan" | "masscan_scan_plan" => Ok((Effect::Read, Danger::Low)),
                "scan" => Ok((Effect::Change, Danger::Medium)),
                other => Err(format!("no `{other}`")),
            }
        }
        fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
            self.0.push(format!("{remote}/{tool} {args}"));
            Ok(json!({ "probes": 2, "admitted": true }))
        }
    }

    fn inside(test: impl FnOnce(&Room) + Send) {
        with_room(1000, test).unwrap();
    }

    fn load(
        room: &Room,
        script: &str,
        live: bool,
        limits: Limits,
    ) -> (anyhow::Result<Reactor>, Rc<RefCell<Fake>>) {
        let fake = Rc::new(RefCell::new(Fake::default()));
        let path = std::env::temp_dir().join(format!("weapon-reactor-{}", std::process::id()));
        (
            Reactor::load(room, script, fake.clone(), limits, live, Audit::new(path)),
            fake,
        )
    }

    /// The usual bounds with another number of steps; 0 is no bound.
    fn steps(operations: u64) -> Limits {
        let mut limits = Limits::default();
        limits.script.operations = operations;
        limits
    }

    fn open(port: u16) -> Event {
        Event::new(
            "masscan",
            "record",
            json!({ "ip": "192.0.2.1", "port": port, "status": "open" }),
        )
    }

    const CHAIN: &str = r#"
        on("masscan.*", #{ once: ["ip", "port"], limit: 2 }, |event| {
            let plan = tool("m", "plan", #{ range: [event.data.ip] });
            emit("planned", #{ probes: plan.probes });
        });
        on("local.planned", |event| {
            log(`${event.data.probes} probes`);
            tool("m", "scan", #{ probes: event.data.probes });
        });
    "#;

    /// A banner holds control characters, and Rhai's own `to_json` writes them as no JSON.
    #[test]
    fn a_handler_writes_real_json() {
        inside(a_handler_writes_real_json_in);
    }

    fn a_handler_writes_real_json_in(room: &Room) {
        let script = r#"on("masscan.record", |e| tool("m", "plan", #{ text: e.data.to_json() }));"#;
        let (reactor, _) = load(room, script, false, Limits::default());
        let mut event = open(80);
        event.data["banner"] = json!("\0 \u{1b}[0m");
        let firings = reactor.unwrap().dispatch(event.clone(), 0);
        let text = firings[0].calls[0].args["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), event.data);
    }

    /// A scanned host chooses the banner. What a handler prints of it is a text in the firing.
    #[test]
    fn what_a_handler_prints_is_part_of_its_firing() {
        inside(what_a_handler_prints_is_part_of_its_firing_in);
    }

    fn what_a_handler_prints_is_part_of_its_firing_in(room: &Room) {
        let script = r#"on("*", |e| { print(e.data.banner); debug(1); });"#;
        let (reactor, _) = load(room, script, false, Limits::default());
        let mut reactor = reactor.unwrap();
        let mut event = open(80);
        event.data["banner"] = json!("x\n{\"verdict\":\"run\"}");
        let told = json!(reactor.dispatch(event.clone(), 0));
        assert_eq!(told[0]["printed"], json!([event.data["banner"], "1"]));
        assert_eq!(told.to_string().lines().count(), 1);
        // The next one starts with nothing, and a firing holds a bounded part of what is printed.
        event.data["banner"] = json!("x".repeat(40_000));
        let told = json!(reactor.dispatch(event.clone(), 0));
        assert_eq!(told[0]["printed"], json!([event.data["banner"], "1"]));
        assert!(told[0].get("left_out").is_none());
        event.data["banner"] = json!("x".repeat(70_000));
        let told = json!(reactor.dispatch(event, 0));
        assert_eq!(
            (told[0].get("printed"), &told[0]["left_out"]),
            (None, &json!(2))
        );
    }

    #[test]
    fn what_is_printed_while_loading_belongs_to_no_firing() {
        inside(what_is_printed_while_loading_belongs_to_no_firing_in);
    }

    fn what_is_printed_while_loading_belongs_to_no_firing_in(room: &Room) {
        let script = r#"print("here"); on("*", |e| {});"#;
        let mut reactor = load(room, script, false, Limits::default()).0.unwrap();
        assert_eq!(reactor.loaded, ["here"]);
        assert!(reactor.dispatch(open(80), 0)[0].printed.is_empty());
    }

    #[test]
    fn an_event_leads_to_calls_and_further_events() {
        inside(an_event_leads_to_calls_and_further_events_in);
    }

    fn an_event_leads_to_calls_and_further_events_in(room: &Room) {
        let (reactor, fake) = load(room, CHAIN, true, Limits::default());
        let firings = reactor.unwrap().dispatch(open(80), 0);
        assert_eq!(firings.len(), 2);
        assert_eq!(
            (firings[1].event.depth, &*firings[1].event.name),
            (1, "local.planned")
        );
        assert_eq!(firings[1].error, None);
        // Only the answer of a call that could change something is kept, and it is not printed.
        assert_eq!(firings[0].calls[0].answer, None);
        assert_eq!(firings[1].calls[0].answer.as_ref().unwrap()["probes"], 2);
        assert!(json!(firings[1])["calls"][0].get("answer").is_none());
        assert_eq!(
            fake.borrow().0,
            [
                r#"m/plan {"range":["192.0.2.1"]}"#,
                r#"m/scan {"probes":2}"#
            ]
        );
    }

    #[test]
    fn a_rehearsal_reads_but_changes_nothing() {
        inside(a_rehearsal_reads_but_changes_nothing_in);
    }

    fn a_rehearsal_reads_but_changes_nothing_in(room: &Room) {
        let (reactor, fake) = load(room, CHAIN, false, Limits::default());
        let firings = reactor.unwrap().dispatch(open(80), 0);
        assert!(!firings[1].calls[0].made && firings[0].calls[0].made);
        assert_eq!(fake.borrow().0.len(), 1);
    }

    #[test]
    fn the_example_runs_as_it_stands() {
        inside(the_example_runs_as_it_stands_in);
    }

    fn the_example_runs_as_it_stands_in(room: &Room) {
        let script = include_str!("../../../examples/reactions/look-closer.rhai");
        let (reactor, fake) = load(room, script, false, Limits::default());
        let firings = reactor.unwrap().dispatch(open(80), 0);
        assert_eq!(firings.len(), 2);
        assert!(firings.iter().all(|f| f.error.is_none()));
        // It asks for a plan and starts nothing. neighbours.rs runs it against the real masscan.
        let made: Vec<_> = firings.iter().flat_map(|f| &f.calls).collect();
        assert_eq!(made.len(), 1);
        assert!(made[0].made && made[0].tool == "masscan_scan_plan");
        assert_eq!(fake.borrow().0.len(), 1);
    }

    #[test]
    fn repeats_and_floods_are_stopped() {
        inside(repeats_and_floods_are_stopped_in);
    }

    fn repeats_and_floods_are_stopped_in(room: &Room) {
        let (reactor, _) = load(room, CHAIN, false, Limits::default());
        let mut reactor = reactor.unwrap();
        let mut verdict = |port, now| reactor.dispatch(open(port), now)[0].verdict;
        assert_eq!(verdict(1, 0), Verdict::Run);
        assert_eq!(verdict(1, 0), Verdict::Duplicate);
        assert_eq!(verdict(2, 0), Verdict::Run);
        assert_eq!(verdict(3, 0), Verdict::RateLimited);
        assert_eq!(verdict(3, 60_000), Verdict::Run);
    }

    /// The first handler takes 61 seconds and causes two events. They run at 61 s and not at the time
    /// of their cause, so an event at 62 s finds the minute full.
    #[test]
    fn a_firing_counts_from_when_it_runs() {
        inside(a_firing_counts_from_when_it_runs_in);
    }

    fn a_firing_counts_from_when_it_runs_in(room: &Room) {
        let script = r#"
            on("masscan.record", |event| { emit("late", 1); emit("late", 2); });
            on("local.late", #{ limit: 2 }, |event| {});
        "#;
        let (reactor, _) = load(room, script, false, Limits::default());
        let mut reactor = reactor.unwrap();
        // What the clock says: when the event arrives, then before each of the handlers.
        let told = RefCell::new(VecDeque::from([
            0, 0, 61_000, 61_000, 61_000, 61_000, 61_000,
        ]));
        reactor.clock = Box::new(move || told.borrow_mut().pop_front().unwrap_or(61_000));
        let late = |firings: Vec<Firing>| -> Vec<Verdict> {
            let late = firings.iter().filter(|f| f.handler == "local.late");
            late.map(|f| f.verdict).collect()
        };
        assert_eq!(late(reactor.dispatch(open(80), 0)), [Verdict::Run; 2]);
        assert_eq!(
            late(reactor.dispatch(open(81), 62_000)),
            [Verdict::RateLimited; 2]
        );
        assert_eq!(late(reactor.dispatch(open(82), 121_000)), [Verdict::Run; 2]);
    }

    #[test]
    fn a_loop_of_events_ends() {
        inside(a_loop_of_events_ends_in);
    }

    fn a_loop_of_events_ends_in(room: &Room) {
        let script = r#"on("*", |event| { emit("again", ()); });"#;
        let (reactor, _) = load(
            room,
            script,
            true,
            Limits {
                depth: 3,
                ..Limits::default()
            },
        );
        let firings = reactor.unwrap().dispatch(open(1), 0);
        assert_eq!(firings.len(), 5);
        assert_eq!(firings[4].verdict, Verdict::TooDeep);
    }

    #[test]
    fn a_failing_handler_is_reported_and_the_next_one_runs() {
        inside(a_failing_handler_is_reported_and_the_next_one_runs_in);
    }

    fn a_failing_handler_is_reported_and_the_next_one_runs_in(room: &Room) {
        let cases = [
            (r#"tool("m", "wipe", #{})"#, "no `wipe`"),
            (r#"for i in 0..3 { tool("m", "plan", #{}); }"#, "bounded"),
            (r#"for i in 0..3 { emit("x", i); }"#, "bounded"),
            (r#"on("x", |e| {})"#, "top of the script"),
            (r#"emit("x", |x| x)"#, "Fn"),
            (r#"tool("m", "plan", #{ a: |x| x })"#, "Fn"),
            ("loop {}", "5000 steps (script.reaction_operations)"),
            (r#"let s = "x"; loop { s += s }"#, "script.text_bytes"),
        ];
        for (body, expected) in cases {
            let script = format!(r#"on("*", |event| {{ {body}; }}); on("masscan.*", |e| {{}});"#);
            let limits = Limits {
                calls: 2,
                depth: 0,
                ..steps(5000)
            };
            let (reactor, _) = load(room, &script, true, limits);
            let firings = reactor.unwrap().dispatch(open(1), 0);
            let error = firings[0].error.clone().unwrap_or_default();
            assert!(error.contains(expected));
            assert_eq!(firings[1].error, None);
        }
    }

    #[test]
    fn a_handler_ends_at_its_deadline() {
        inside(a_handler_ends_at_its_deadline_in);
    }

    fn a_handler_ends_at_its_deadline_in(room: &Room) {
        for body in ["sleep(3)", "sleep(3.5)", "loop {}"] {
            let mut limits = steps(0);
            limits.script.time = Duration::from_millis(500);
            let script = format!(r#"on("*", |event| {{ {body}; }});"#);
            let (reactor, _) = load(room, &script, true, limits);
            let mut reactor = reactor.unwrap();
            // Each firing has the whole time.
            for port in 1..3 {
                let begun = Instant::now();
                let firings = reactor.dispatch(open(port), 0);
                let took = begun.elapsed();
                assert!((500..2500).contains(&took.as_millis()), "{body}: {took:?}");
                let error = firings[0].error.clone().unwrap_or_default();
                let named = error.contains("(script.reaction_seconds)");
                assert!(named, "{body}: {error}");
            }
        }
    }

    /// What a handler keeps from one event to the next is of a scanned host, and counts from the start.
    /// What it gives away does not. Once the memory is full the handlers begin anew, so a scanned host does
    /// not silence them for good.
    #[test]
    fn what_a_handler_keeps_is_counted_over_all_events() {
        inside(what_a_handler_keeps_is_counted_over_all_events_in);
    }

    fn what_a_handler_keeps_is_counted_over_all_events_in(room: &Room) {
        let run = |body: &str| {
            let limits: ScriptLimits = toml::from_str("memory_mib = 10").unwrap();
            let script = format!(
                r#"let seen = #{{}}; on("masscan.*", |e| {{ {body} }}); on("local.x", |e| {{}});"#
            );
            let (reactor, _) = load(room, &script, true, Limits::of(&limits));
            let mut reactor = reactor.unwrap();
            let mut event = open(80);
            let errors = (0..60).filter_map(|i: u64| {
                event.data["banner"] = json!(format!("{i}{}", "x".repeat(400_000)));
                let firings = reactor.dispatch(event.clone(), i);
                let error = firings[0].error.clone();
                // A text that is cut off reaches nobody.
                if body.starts_with("let big") {
                    assert!(error.as_ref().unwrap().contains("script.text_bytes"));
                    assert!(firings.len() == 1 && firings[0].calls.is_empty());
                }
                error.map(|why| (i, why))
            });
            errors.collect::<Vec<_>>()
        };
        let fills = |body: &str| {
            let errors = run(body);
            let at: Vec<_> = errors.iter().map(|(i, _)| *i).collect();
            assert!(at.len() == 2 && (20..30).contains(&at[0]), "{body}: {at:?}");
            for (_, why) in errors {
                assert!(why.contains("10 MiB of memory (script.memory_mib)"));
                assert!(why.ends_with("; what its handlers kept is forgotten"));
            }
        };
        fills("seen[e.data.banner] = 1;");
        for gives in [
            "e.data.banner",
            "print(e.data.banner)",
            "log(e.data.banner)",
            "emit(\"x\", e.data)",
            r#"tool("m", "scan", e.data)"#,
            r#"tool("m", "wipe", e.data)"#,
            r#"let big = #{}; for i in 0..3 { big[e.data.banner + i] = 1; } emit("x", #{ a: `${big}` })"#,
            r#"let big = #{}; for i in 0..3 { big[e.data.banner + i] = 1; } tool("m", "scan", #{ a: `${big}` })"#,
            "seen.last = e.data.banner",
            "seen.f = e; throw e",
        ] {
            let errors = run(gives);
            let full = errors
                .iter()
                .filter(|(_, e)| e.contains("MiB of memory"))
                .count();
            assert_eq!(full, 0, "{gives}");
        }
        // Neither does giving away make room for more.
        fills(
            r#"emit("x", e.data); print(e.data); tool("m", "scan", e.data); seen[e.data.banner] = 1;"#,
        );
        // Nor does an error that a call answers with.
        fills(
            r#"for i in 0..20 { try { tool("m", e.data.banner + i, #{}) } catch {} } seen[e.data.banner] = 1;"#,
        );
    }

    /// Handlers that begin anew know what has fired, as long as they are the same ones, and stay as they
    /// are when the script does not load again.
    #[test]
    fn handlers_that_begin_anew_keep_their_guards() {
        inside(handlers_that_begin_anew_keep_their_guards_in);
    }

    fn handlers_that_begin_anew_keep_their_guards_in(room: &Room) {
        let script = r#"let all = #{}; print("here");
                on("masscan.record", #{ once: ["port"] }, |e| {
                    for i in 0..40 { all[e.data.banner + e.data.port + i] = 1; }
                });"#;
        let limits: ScriptLimits = toml::from_str("memory_mib = 10").unwrap();
        let (reactor, _) = load(room, script, false, Limits::of(&limits));
        let mut reactor = reactor.unwrap();
        let fire = |reactor: &mut Reactor, port, size| {
            let mut event = open(port);
            event.data["banner"] = json!("x".repeat(size));
            reactor.dispatch(event, 0).remove(0)
        };
        let told = |firing: &Firing| firing.error.clone().unwrap_or_default();
        assert_eq!(fire(&mut reactor, 1, 10).error, None);
        let full = fire(&mut reactor, 2, 400_000);
        assert!(told(&full).ends_with("is forgotten"), "{}", told(&full));
        assert!(full.printed.is_empty());
        let next = fire(&mut reactor, 3, 10);
        assert_eq!(
            (next.verdict, next.error, next.printed.len()),
            (Verdict::Run, None, 0)
        );
        for port in [1, 2] {
            assert_eq!(fire(&mut reactor, port, 10).verdict, Verdict::Duplicate);
        }
        // It does not load again: the handler is there still, and so is what it keeps.
        let as_it_was = reactor.ast.clone();
        let throws = reactor.engine.compile("throw \"no\"").unwrap();
        reactor.ast = as_it_was.merge(&throws);
        for port in [4, 5] {
            let full = told(&fire(&mut reactor, port, 400_000));
            assert!(full.contains("does not load again") && full.contains("no"));
        }
        reactor.ast = as_it_was.clone();
        assert!(told(&fire(&mut reactor, 6, 400_000)).ends_with("is forgotten"));
        // Another number of handlers: nobody knows which one is which.
        let one_more = reactor.engine.compile("on(\"x\", |e| {});").unwrap();
        reactor.ast = as_it_was.merge(&one_more);
        assert!(told(&fire(&mut reactor, 7, 400_000)).ends_with("is forgotten"));
        assert_eq!(fire(&mut reactor, 1, 10).verdict, Verdict::Run);
    }

    /// Nothing of the round before stays, not even where it held itself.
    #[test]
    fn beginning_anew_leaves_nothing_behind() {
        inside(|room| {
            let script = r#"let all = #{};
                on("*", |e| { all.last = all; for i in 0..40 { all[e.data.banner + i] = 1; } });"#;
            let limits: ScriptLimits = toml::from_str("memory_mib = 10").unwrap();
            let (reactor, _) = load(room, script, false, Limits::of(&limits));
            let mut reactor = reactor.unwrap();
            let mut event = open(1);
            event.data["banner"] = json!("x".repeat(400_000));
            let mut held = Vec::new();
            for _ in 0..12 {
                let error = reactor.dispatch(event.clone(), 0).remove(0).error;
                assert!(error.unwrap().ends_with("is forgotten"));
                held.push(crate::memory::held());
            }
            assert!(held[11] - held[1] < 10_000, "{held:?}");
        });
    }

    #[test]
    fn a_script_only_registers_while_it_loads() {
        inside(a_script_only_registers_while_it_loads_in);
    }

    fn a_script_only_registers_while_it_loads_in(room: &Room) {
        let refused = [
            ("let x = 1;", "no handler"),
            ("on(", "expect"),
            (r#"tool("m", "plan", #{});"#, "in a handler"),
            (r#"emit("x", 1);"#, "in a handler"),
            (r#"on("x", #{ once: 1 }, |e| {});"#, "takes a list"),
            (r#"on("x", #{ limit: "many" }, |e| {});"#, "takes a number"),
            (r#"on("x", #{ often: 1 }, |e| {});"#, "unknown option"),
            (r#"eval("1");"#, "eval"),
            (r#"import "x" as y;"#, "a script runs no other file"),
        ];
        for (script, expected) in refused {
            let (reactor, _) = load(room, script, true, Limits::default());
            let error = reactor.err().expect(script).to_string();
            assert!(error.to_lowercase().contains(expected), "{script}: {error}");
        }
    }
}
