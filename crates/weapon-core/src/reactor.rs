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
use std::sync::{Arc, Mutex, PoisonError};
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
    /// Firings that one event of the scanner leads to altogether, those that are refused included. The
    /// depth bounds a chain and not a tree, and the rate refuses nothing when each firing is slow: by
    /// those two alone a handler that feeds itself ran 168,421 times for one event. So everything that
    /// one event causes is counted together, whichever handler it is and however long it takes. 500 is
    /// more than two rounds of the most events a firing may emit (1 + 20 + 400), and as much as one
    /// rehearsal tells.
    pub cascade: usize,
    /// Time, steps and sizes per firing. A remote call that is under way ends by its own timeout.
    pub script: Bounds,
}

impl Limits {
    pub fn of(script: &ScriptLimits) -> Self {
        Self {
            depth: 4,
            per_minute: 60,
            calls: 20,
            cascade: script.reaction_firings.get(),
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
    /// The fields of `once` that the event does not have. It has no key then, so it is no duplicate of
    /// another event that lacks them too, and it runs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<String>,
    /// With `too_many`: the firings that were due and were not made, this one included.
    #[serde(skip_serializing_if = "none")]
    pub dropped: usize,
    /// What the handler printed. It is a part of this line and never one of its own, because it may
    /// hold a banner, and a scanned host may put a line break into that and a firing behind it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub printed: Vec<String>,
    /// Lines printed after `printed` was full, which it leaves out.
    #[serde(skip_serializing_if = "none")]
    pub left_out: usize,
}

impl Firing {
    fn new(event: &Event, handler: String, verdict: Verdict) -> Self {
        Self {
            event: event.clone(),
            handler,
            verdict,
            calls: Vec::new(),
            error: None,
            without: Vec::new(),
            dropped: 0,
            printed: Vec::new(),
            left_out: 0,
        }
    }
}

/// What became of all events so far: how often handlers ran, and how often each rule refused. An event
/// that is refused does not come again by itself, so this says whether the firings are all there are.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Sum {
    pub run: usize,
    /// Of those that ran, the ones that ended with an error.
    pub failed: usize,
    pub too_deep: usize,
    pub duplicate: usize,
    pub rate_limited: usize,
    /// Every firing that was due when its event had led to the most it may.
    pub too_many: usize,
    /// Events that lack a field of `once`.
    pub without_a_field: usize,
    /// Keys of `once` that were forgotten because others came. One that comes again runs again.
    pub forgotten_keys: usize,
}

impl Sum {
    fn add(&mut self, firing: &Firing) {
        let (rule, by) = match firing.verdict {
            Verdict::Run => (&mut self.run, 1),
            Verdict::TooDeep => (&mut self.too_deep, 1),
            Verdict::Duplicate => (&mut self.duplicate, 1),
            Verdict::RateLimited => (&mut self.rate_limited, 1),
            Verdict::TooMany => (&mut self.too_many, firing.dropped),
        };
        *rule += by;
        self.failed += usize::from(firing.error.is_some());
        self.without_a_field += usize::from(!firing.without.is_empty());
    }
}

/// A sum that somebody else may read, such as the one who hears that the program has to end.
#[derive(Debug, Clone, Default)]
pub struct Told(Arc<Mutex<Sum>>);

impl Told {
    pub fn sum(&self) -> Sum {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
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

/// Firings that are still to be made: a handler, and the event it wants.
type Due = VecDeque<(usize, Rc<Event>)>;

/// Loaded handlers, ready for events.
pub struct Reactor {
    engine: Engine,
    ast: AST,
    shared: Rc<RefCell<Shared>>,
    end: End,
    audit: Audit,
    clock: Clock,
    most: usize,
    pub told: Told,
    /// What the script printed while it was loaded, before any event.
    pub loaded: Vec<String>,
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pattern == name,
    }
}

/// The values of the `once` fields as one key, or else the fields that the event does not have. A key
/// with a hole would be the same for every event with that hole, and a misspelt field would hide all of
/// them behind the first.
fn key(once: &[String], data: &Value) -> Result<Option<String>, Vec<String>> {
    let lacks = |field: &&String| data.get(field.as_str()).is_none();
    let without: Vec<String> = once.iter().filter(lacks).cloned().collect();
    if !without.is_empty() {
        return Err(without);
    }
    let fields: Vec<&Value> = once.iter().map(|field| &data[field.as_str()]).collect();
    Ok((!fields.is_empty()).then(|| json!(fields).to_string()))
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
            most: limits.cascade,
            told: Told::default(),
            loaded,
        })
    }

    /// Give an event to every handler that wants it, then the events they emit.
    pub fn dispatch(&mut self, event: Event, now_ms: u64) -> Vec<Firing> {
        self.cascade(event, now_ms, &mut |_| true).0
    }

    /// The same for as long as `more` says, which is asked before every firing with the number of those
    /// that were made. The second answer is whether it ended the cascade. A handler may run long, so each
    /// firing has a time of its own: `now_ms`, and what has passed since then.
    ///
    /// `cascade_bounded` in `lean/Weapon/Guard.lean`: no event leads to more firings than the bound,
    /// and `cascade_counted`: the ones that were due and not made are told, in one last line.
    pub fn cascade(
        &mut self,
        event: Event,
        now_ms: u64,
        more: &mut dyn FnMut(usize) -> bool,
    ) -> (Vec<Firing>, bool) {
        let (mut due, mut firings) = (Due::new(), Vec::new());
        self.wanted(event, &mut due);
        let began = (self.clock)();
        while let Some((index, event)) = due.pop_front() {
            if !more(firings.len()) {
                return (firings, true);
            }
            let full = firings.len() == self.most;
            let firing = if full {
                let dropped = 1 + std::mem::take(&mut due).len();
                self.full(index, &event, dropped)
            } else {
                let now_ms = now_ms.saturating_add((self.clock)().saturating_sub(began));
                self.fire(index, &event, now_ms, &mut due)
            };
            self.note(&firing);
            firings.push(firing);
        }
        (firings, false)
    }

    /// The handlers that want an event, in their order.
    fn wanted(&self, event: Event, due: &mut Due) {
        let event = Rc::new(event);
        let shared = self.shared.borrow();
        let all = shared.handlers.iter().enumerate();
        let want = all.filter(|(_, handler)| matches(&handler.on, &event.name));
        due.extend(want.map(|(index, _)| (index, event.clone())));
    }

    fn note(&self, firing: &Firing) {
        let what = crate::audit::After::Reaction;
        self.audit.after(what, "reactor", json!(firing));
        let handlers = &self.shared.borrow().handlers;
        let mut sum = self.told.0.lock().unwrap_or_else(PoisonError::into_inner);
        sum.add(firing);
        sum.forgotten_keys = handlers.iter().map(|h| h.guard.forgotten).sum();
    }

    /// The line in place of all that is still due. No guard is asked, so a key that is among them may
    /// run for a later event.
    fn full(&self, index: usize, event: &Event, dropped: usize) -> Firing {
        let on = self.shared.borrow().handlers[index].on.clone();
        Firing {
            dropped,
            ..Firing::new(event, on, Verdict::TooMany)
        }
    }

    fn fire(&self, index: usize, event: &Event, now_ms: u64, due: &mut Due) -> Firing {
        let (run, mut firing) = {
            let mut shared = self.shared.borrow_mut();
            let handler = &mut shared.handlers[index];
            let (key, without) = match key(&handler.once, &event.data) {
                Ok(key) => (key, Vec::new()),
                Err(without) => (None, without),
            };
            let verdict = handler.guard.admit(event.depth, key, now_ms);
            let firing = Firing {
                without,
                ..Firing::new(event, handler.on.clone(), verdict)
            };
            (handler.run.clone(), firing)
        };
        if firing.verdict != Verdict::Run {
            return firing;
        }
        let argument = rhai::serde::to_dynamic(event).unwrap_or_default();
        self.end.begin();
        let outcome = run.call::<Dynamic>(&self.engine, &self.ast, (argument,));
        firing.error = outcome.err().map(|e| self.end.fault(&e).message);
        let mut shared = self.shared.borrow_mut();
        firing.calls = std::mem::take(&mut shared.calls);
        let said = std::mem::take(&mut shared.said);
        (firing.printed, firing.left_out) = (said.printed, said.left_out);
        let emitted = std::mem::take(&mut shared.emitted);
        drop(shared);
        for (kind, data) in emitted {
            let depth = event.depth + 1;
            let caused = Event::new("local", &kind, data);
            self.wanted(Event { depth, ..caused }, due);
        }
        firing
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
        // What the clock says: when the event arrives, then before each firing.
        let told = RefCell::new(VecDeque::from([0, 0, 61_000, 61_000]));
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

    /// A reactor in whose clock every firing takes a second, so the rate refuses nothing.
    fn slow(script: &str, limits: Limits) -> Reactor {
        let mut reactor = load(script, false, limits).0.unwrap();
        let now = std::cell::Cell::new(0);
        reactor.clock = Box::new(move || {
            now.set(now.get() + 1000);
            now.get()
        });
        reactor
    }

    /// Two handlers, and the work of both has one bound. Without it, one event left 3907 firings.
    #[test]
    fn one_event_causes_a_bounded_number_of_firings() {
        let script = r#"
            on("*", |event| { for i in 0..5 { emit("again", i); } });
            on("masscan.*", |event| {});
        "#;
        let mut reactor = slow(script, Limits::default());
        let firings = reactor.dispatch(open(80), 0);
        assert_eq!(firings.len(), 501);
        let (last, made) = firings.split_last().unwrap();
        assert!(made.iter().all(|f| f.verdict != Verdict::TooMany));
        // Each firing of the first handler made five more due, but for those that were too deep.
        let ran = made
            .iter()
            .filter(|f| f.handler == "*" && f.verdict == Verdict::Run);
        let due = 2 + 5 * ran.count();
        assert_eq!((last.verdict, last.dropped), (Verdict::TooMany, due - 500));
        let sum = reactor.told.sum();
        assert_eq!((sum.run + sum.too_deep, sum.too_many), (500, due - 500));
        // The next event of the scanner has a bound of its own.
        assert_eq!(reactor.dispatch(open(81), 9_000_000).len(), 501);
    }

    /// At the bound exactly nothing is left, so nothing is said of it.
    #[test]
    fn a_cascade_that_fits_is_told_whole() {
        let script = r#"on("*", |event| { emit("again", ()); });"#;
        for (most, left) in [(6, None), (5, Some(Verdict::TooMany))] {
            let limits = Limits {
                cascade: most,
                ..Limits::default()
            };
            let firings = load(script, false, limits).0.unwrap().dispatch(open(1), 0);
            assert_eq!(firings.len(), 6);
            let last = firings.last().filter(|f| f.dropped > 0).map(|f| f.verdict);
            assert_eq!(last, left);
            assert_eq!(json!(firings[0]).get("dropped"), None);
        }
    }

    /// Whoever asked may have enough in the middle of a cascade.
    #[test]
    fn a_cascade_ends_when_nobody_wants_more() {
        let script = r#"on("*", |event| { emit("again", ()); });"#;
        let mut reactor = load(script, false, Limits::default()).0.unwrap();
        let (firings, ended) = reactor.cascade(open(1), 0, &mut |made| made < 2);
        assert_eq!((firings.len(), ended), (2, true));
        assert_eq!(reactor.told.sum().run, 2);
        let (firings, ended) = reactor.cascade(open(1), 0, &mut |_| true);
        assert_eq!((firings.len(), ended), (6, false));
    }

    #[test]
    fn an_event_without_a_field_is_told_and_no_duplicate() {
        let script = r#"on("masscan.record", #{ once: ["ip", "prot"], limit: 3 }, |event| {});"#;
        let mut reactor = load(script, false, Limits::default()).0.unwrap();
        for port in 1..4 {
            let told = json!(reactor.dispatch(open(port), 0)[0]);
            assert_eq!(
                (&told["verdict"], &told["without"]),
                (&json!("run"), &json!(["prot"]))
            );
        }
        // The rate holds for it all the same.
        let told = json!(reactor.dispatch(open(4), 0)[0]);
        assert_eq!(told["verdict"], "rate_limited");
        assert_eq!(told["without"], json!(["prot"]));
        // A field that is there and empty is a value like another.
        let mut whole = open(5);
        whole.data["prot"] = Value::Null;
        let verdicts = [0, 0].map(|_| json!(reactor.dispatch(whole.clone(), 600_000)[0]));
        assert_eq!(verdicts[0]["verdict"], "run");
        assert_eq!(verdicts[1]["verdict"], "duplicate");
        assert!(verdicts[0].get("without").is_none());
        assert_eq!(reactor.told.sum().without_a_field, 4);
    }

    /// The firings alone do not show how many are missing.
    #[test]
    fn the_sum_has_a_number_for_every_rule() {
        let script = r#"
            on("masscan.record", #{ once: ["ip", "port"], limit: 3 }, |event| {
                if event.data.port == 1 { throw "no"; }
                emit("deep", 1);
            });
            on("local.deep", |event| { emit("deep", 1); });
        "#;
        let limits = Limits {
            depth: 1,
            ..Limits::default()
        };
        let mut reactor = load(script, false, limits).0.unwrap();
        assert_eq!(reactor.told.sum(), Sum::default());
        for port in [1, 1, 2, 3, 4, 5] {
            reactor.dispatch(open(port), 0);
        }
        let wanted = json!({ "run": 5, "failed": 1, "too_deep": 2, "duplicate": 1, "rate_limited": 2,
            "too_many": 0, "without_a_field": 0, "forgotten_keys": 0 });
        assert_eq!(json!(reactor.told.sum()), wanted);
    }

    /// Two handlers forget for themselves, and one key too many is one that is told.
    #[test]
    fn a_forgotten_key_is_told() {
        let script = r#"
            on("a.x", #{ once: ["n"] }, |event| {});
            on("a.*", #{ once: ["n"] }, |event| {});
        "#;
        let mut reactor = load(script, false, Limits::default()).0.unwrap();
        for n in 0..10_001_u64 {
            assert_eq!(reactor.told.sum().forgotten_keys, 0);
            reactor.dispatch(Event::new("a", "x", json!({ "n": n })), n * 2000);
        }
        assert_eq!(reactor.told.sum().forgotten_keys, 2);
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
