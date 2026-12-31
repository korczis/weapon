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

use rhai::{Array, Dynamic, Engine, EvalAltResult, FnPtr, Map, AST};
use serde::Serialize;
use serde_json::{json, Value};

use crate::audit::Audit;
use crate::capability::Danger;
use crate::config::ScriptLimits;
use crate::guard::{Guard, Verdict};
use crate::remote::{Caller, Effect};
use crate::rhai_engine::{self, none, Bounds, End, Said};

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

impl Reactor {
    /// Compile a script and let it register its handlers. Load it and use it inside
    /// [`on_its_stack`](rhai_engine::on_its_stack), because its functions nest as deep as any script's.
    pub fn load(
        script: &str,
        caller: Rc<RefCell<dyn Caller>>,
        limits: Limits,
        live: bool,
        audit: Audit,
    ) -> anyhow::Result<Self> {
        let shared = Rc::new(RefCell::new(Shared {
            loading: true,
            handlers: Vec::new(),
            calls: Vec::new(),
            emitted: Vec::new(),
            said: Said::default(),
        }));
        let end = End::new(limits.script.clone(), Arc::default());
        let mut engine = rhai_engine::engine(&end, {
            let state = shared.clone();
            move |text| state.borrow_mut().said.print(text, MOST_PRINTED)
        });
        engine.disable_symbol("eval");
        register_on(&mut engine, &shared, &limits);
        register_emit(&mut engine, &shared, &limits);
        register_call(&mut engine, &shared, &limits, caller, live);
        let log = audit.clone();
        engine.register_fn("log", move |message: &str| {
            log.record("reaction.log", "reactor", json!({ "message": message }));
        });
        let read = rhai_engine::compile(&engine, &end, script);
        let ast = read.map_err(|e| anyhow::anyhow!("{}", e.message))?;
        let loaded = engine.run_ast(&ast).map_err(|e| end.fault(&e));
        loaded.map_err(|e| anyhow::anyhow!("{}", e.message))?;
        anyhow::ensure!(
            !shared.borrow().handlers.is_empty(),
            "the script registers no handler"
        );
        shared.borrow_mut().loading = false;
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
            let handler = &mut shared.handlers[index];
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
        let argument = rhai::serde::to_dynamic(event).unwrap_or_default();
        self.end.begin();
        let outcome = run.call::<Dynamic>(&self.engine, &self.ast, (argument,));
        firing.error = outcome.err().map(|e| self.end.fault(&e).message);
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
        Some(firing)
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

fn register_emit(engine: &mut Engine, shared: &Rc<RefCell<Shared>>, limits: &Limits) {
    let (state, most) = (shared.clone(), limits.calls);
    engine.register_fn("emit", move |kind: &str, data: Dynamic| -> Fallible<()> {
        let mut state = state.borrow_mut();
        if state.loading || state.emitted.len() >= most {
            return Err("`emit` works in a handler, a bounded number of times".into());
        }
        state
            .emitted
            .push((kind.into(), rhai::serde::from_dynamic(&data)?));
        Ok(())
    });
}

fn register_call(
    engine: &mut Engine,
    shared: &Rc<RefCell<Shared>>,
    limits: &Limits,
    caller: Rc<RefCell<dyn Caller>>,
    live: bool,
) {
    let (state, most) = (shared.clone(), limits.calls);
    let call = move |remote: &str, tool: &str, args: Map| -> Fallible<Dynamic> {
        if state.borrow().loading || state.borrow().calls.len() >= most {
            return Err("`tool` works in a handler, a bounded number of times".into());
        }
        let args: Value = rhai::serde::from_dynamic(&args.into())?;
        let known = caller.borrow_mut().check(remote, tool)?;
        // What a scan finds would leave this machine without anybody having looked at it.
        if known.0 == Effect::Emit {
            return Err(format!(
                "`{tool}` tells a third party what is asked; a handler does not call it"
            )
            .into());
        }
        let reads = known == (Effect::Read, Danger::Low);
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
            return rhai::serde::to_dynamic(json!({ "planned": true }));
        }
        let answer = caller
            .borrow_mut()
            .call(&record.remote, &record.tool, &record.args)?;
        if !reads {
            if let Some(call) = state.borrow_mut().calls.last_mut() {
                call.answer = Some(answer.clone());
            }
        }
        rhai::serde::to_dynamic(answer)
    };
    engine.register_fn("tool", call);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[derive(Default)]
    struct Fake(Vec<String>);

    impl Caller for Fake {
        fn check(&mut self, _: &str, tool: &str) -> Result<(Effect, Danger), String> {
            match tool {
                "plan" | "masscan_scan_plan" => Ok((Effect::Read, Danger::Low)),
                "scan" => Ok((Effect::Change, Danger::Medium)),
                "register" => Ok((Effect::Emit, Danger::Low)),
                other => Err(format!("no `{other}`")),
            }
        }
        fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
            self.0.push(format!("{remote}/{tool} {args}"));
            Ok(json!({ "probes": 2, "admitted": true }))
        }
    }

    fn load(
        script: &str,
        live: bool,
        limits: Limits,
    ) -> (anyhow::Result<Reactor>, Rc<RefCell<Fake>>) {
        let fake = Rc::new(RefCell::new(Fake::default()));
        let path = std::env::temp_dir().join(format!("weapon-reactor-{}", std::process::id()));
        (
            Reactor::load(script, fake.clone(), limits, live, Audit::new(path)),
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

    /// A caller may ask a lookup. A handler may not, live or not: what a scan finds would go to a third
    /// party with nobody looking.
    #[test]
    fn a_handler_never_asks_a_lookup() {
        let script = r#"on("masscan.record", |e| tool("m", "register", #{ query: e.data.ip }));"#;
        for live in [false, true] {
            let (reactor, fake) = load(script, live, Limits::default());
            let firings = reactor.unwrap().dispatch(open(80), 0);
            let told = json!(firings).to_string();
            assert!(told.contains("tells a third party"), "{told}");
            assert!(firings[0].calls.is_empty() && fake.borrow().0.is_empty());
        }
    }

    /// A banner holds control characters, and Rhai's own `to_json` writes them as no JSON.
    #[test]
    fn a_handler_writes_real_json() {
        let script = r#"on("masscan.record", |e| tool("m", "plan", #{ text: e.data.to_json() }));"#;
        let (reactor, _) = load(script, false, Limits::default());
        let mut event = open(80);
        event.data["banner"] = json!("\0 \u{1b}[0m");
        let firings = reactor.unwrap().dispatch(event.clone(), 0);
        let text = firings[0].calls[0].args["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), event.data);
    }

    /// A scanned host chooses the banner. What a handler prints of it is a text in the firing.
    #[test]
    fn what_a_handler_prints_is_part_of_its_firing() {
        let script = r#"on("*", |e| { print(e.data.banner); debug(1); });"#;
        let (reactor, _) = load(script, false, Limits::default());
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
        let script = r#"print("here"); on("*", |e| {});"#;
        let mut reactor = load(script, false, Limits::default()).0.unwrap();
        assert_eq!(reactor.loaded, ["here"]);
        assert!(reactor.dispatch(open(80), 0)[0].printed.is_empty());
    }

    #[test]
    fn an_event_leads_to_calls_and_further_events() {
        let (reactor, fake) = load(CHAIN, true, Limits::default());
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
        let (reactor, fake) = load(CHAIN, false, Limits::default());
        let firings = reactor.unwrap().dispatch(open(80), 0);
        assert!(!firings[1].calls[0].made && firings[0].calls[0].made);
        assert_eq!(fake.borrow().0.len(), 1);
    }

    #[test]
    fn the_example_runs_as_it_stands() {
        let script = include_str!("../../../examples/reactions/look-closer.rhai");
        let (reactor, fake) = load(script, false, Limits::default());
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
        let (reactor, _) = load(CHAIN, false, Limits::default());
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
        let script = r#"
            on("masscan.record", |event| { emit("late", 1); emit("late", 2); });
            on("local.late", #{ limit: 2 }, |event| {});
        "#;
        let (reactor, _) = load(script, false, Limits::default());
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
        let script = r#"on("*", |event| { emit("again", ()); });"#;
        let (reactor, _) = load(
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
        let cases = [
            (r#"tool("m", "wipe", #{})"#, "no `wipe`"),
            (r#"for i in 0..3 { tool("m", "plan", #{}); }"#, "bounded"),
            (r#"for i in 0..3 { emit("x", i); }"#, "bounded"),
            (r#"on("x", |e| {})"#, "top of the script"),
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
            let (reactor, _) = load(&script, true, limits);
            let firings = reactor.unwrap().dispatch(open(1), 0);
            let error = firings[0].error.clone().unwrap_or_default();
            assert!(error.contains(expected));
            assert_eq!(firings[1].error, None);
        }
    }

    #[test]
    fn a_handler_ends_at_its_deadline() {
        for body in ["sleep(3)", "sleep(3.5)", "loop {}"] {
            let mut limits = steps(0);
            limits.script.time = Duration::from_millis(500);
            let script = format!(r#"on("*", |event| {{ {body}; }});"#);
            let (reactor, _) = load(&script, true, limits);
            let mut reactor = reactor.unwrap();
            // Each firing has the whole time.
            for port in 1..3 {
                let begun = Instant::now();
                let firings = reactor.dispatch(open(port), 0);
                let took = begun.elapsed();
                assert!((500..2500).contains(&took.as_millis()), "{body}: {took:?}");
                let why = firings[0].error.clone().unwrap_or_default();
                let its = why.contains("(script.reaction_seconds)");
                assert!(its, "{body}: {why}");
            }
        }
    }

    #[test]
    fn a_script_only_registers_while_it_loads() {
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
            let (reactor, _) = load(script, true, Limits::default());
            let error = reactor.err().expect(script).to_string();
            assert!(error.to_lowercase().contains(expected), "{script}: {error}");
        }
    }
}
