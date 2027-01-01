//! A client for federated MCP servers. How one is reached is its [`Transport`].
//!
//! Each neighbour stays its own process with its own licence, scope and policy;
//! weapon only calls the tools it publishes. What a tool does is its [`Effect`], read
//! from the contract its server publishes, never from its name. A tool that reads runs;
//! one that changes the server runs when the operator lists it in `allow`; one that may
//! reach the network runs only through [`Hub::scan`].

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::audit::{After, Audit, Begun, Ending, Start};
use crate::capability::Danger;
pub use crate::catalogue::Tool;
use crate::catalogue::{seal, short, Decision, LONGEST};
use crate::config::{Config, JobList, RemoteMcp, ScanAnswer, ScanTools};
use crate::engagement::{Permit, Planned};
use crate::library::hash;
use crate::program::Programs;
use crate::transport::{open, Locals, Transport, PROTOCOL_VERSION};

/// The most pages of a tool list that are read, so a repeated cursor ends.
const MAX_PAGES: usize = 50;

/// The most bytes of tools after which no further page of them is asked for.
const MOST_LIST: usize = 16 << 20;

/// The most characters of an error that a server tells.
const MOST_WHY: usize = 4000;

/// What a call does, from the least to the most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// It answers and changes nothing.
    Read,
    /// It changes something inside its own server.
    Change,
    /// It may act on the world outside its server, for example send packets.
    Emit,
}

/// Whoever can answer a tool call: the real servers, or a stand-in in a test.
pub trait Caller {
    /// What the tool does and its danger, or why it may not be called. Neither follows from the
    /// other: the operator raises the effect of a tool, and its danger stays the server's word.
    fn check(&mut self, remote: &str, tool: &str) -> Result<(Effect, Danger), String>;
    /// Call the tool. Implementations must refuse what [`Caller::check`] refuses.
    fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String>;
    /// Call a tool that weapon itself chose in order to read. [`Hub`] refuses one whose
    /// [`Effect`] is more than reading, also when `allow` names it.
    fn read(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
        self.call(remote, tool, args)
    }
}

/// An absent annotation means what the MCP specification says it means: the
/// tool may write, and may destroy.
fn danger_of(tool: &Value) -> Danger {
    let hint = |name: &str| tool["annotations"][name].as_bool();
    match (hint("readOnlyHint"), hint("destructiveHint")) {
        (Some(true), _) => Danger::Low,
        (_, Some(false)) => Danger::Medium,
        _ => Danger::High,
    }
}

/// Whether the ordinary path may call a tool of this effect. Modelled, with [`effect_of`], in
/// `lean/Weapon/Tools.lean`.
pub fn runs(effect: Effect, allowed: bool) -> bool {
    effect == Effect::Read || effect == Effect::Change && allowed
}

/// What the server says the tool does. One that says it reaches outside its server emits, also when
/// it says that it only reads. An absent `openWorldHint` means true in the MCP specification, so a
/// tool that says nothing counts as one that emits. The operator's word fills that silence, and
/// otherwise only raises the effect.
pub fn effect_of(tool: &Value, operator: Option<Effect>) -> Effect {
    let hint = |name: &str| tool["annotations"][name].as_bool();
    let said = match (hint("readOnlyHint"), hint("openWorldHint")) {
        (_, Some(true)) => Some(Effect::Emit),
        (Some(true), _) => Some(Effect::Read),
        (_, Some(false)) => Some(Effect::Change),
        (None, None) => None,
        (Some(false), None) => Some(Effect::Emit),
    };
    said.max(operator).unwrap_or(Effect::Emit)
}

/// Whether a tool that reaches outside its server may be asked as a lookup. The operator named it, its
/// server says that it only reads and nowhere that it destroys, and the operator calls it nothing
/// worse. Its effect stays [`Effect::Emit`]. Modelled in `lean/Weapon/Tools.lean`.
pub fn asks(tool: &Value, operator: Option<Effect>, named: bool) -> bool {
    let hint = |name: &str| tool["annotations"][name].as_bool();
    named
        && hint("readOnlyHint") == Some(true)
        && hint("destructiveHint") != Some(true)
        && operator.unwrap_or(Effect::Read) == Effect::Read
}

/// The same value with its keys in order, so that a hash of it does not depend on who wrote it.
fn ordered(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let sorted: BTreeMap<_, _> = fields.iter().map(|(k, v)| (k, ordered(v))).collect();
            json!(sorted)
        }
        Value::Array(items) => items.iter().map(ordered).collect(),
        other => other.clone(),
    }
}

/// One connected MCP server.
struct Remote {
    cfg: RemoteMcp,
    way: Box<dyn Transport>,
    tools: BTreeMap<String, Tool>,
    contract: String,
    /// What the server calls itself.
    server: Value,
    /// A name that it gave to two tools. Which of them a call would reach, only the server knows.
    twice: Option<String>,
}

impl Remote {
    fn connect(
        cfg: &RemoteMcp,
        (locals, programs, trees): (&Locals, &Programs, &[PathBuf]),
        log: (&Audit, &str),
    ) -> Result<Self, String> {
        let way = open(cfg, locals, programs, trees, log);
        let mut remote = Self {
            way: way.map_err(|e| format!("{}: {e}", cfg.name))?,
            cfg: cfg.clone(),
            tools: BTreeMap::new(),
            contract: String::new(),
            server: Value::Null,
            twice: None,
        };
        remote.handshake()?;
        remote.load_tools()?;
        Ok(remote)
    }

    /// Refuses a server whose tools are not those the configuration names.
    fn pinned(&self) -> Result<(), String> {
        if let Some(name) = &self.twice {
            return Err(format!("{} names the tool `{name}` twice", self.cfg.name));
        }
        let (named, seen) = (&self.cfg.contract, &self.contract);
        if named.is_empty() || named.eq_ignore_ascii_case(seen) {
            return Ok(());
        }
        Err(format!(
            "{}: its tools are {seen}, the configuration names another contract",
            self.cfg.name
        ))
    }

    fn handshake(&mut self) -> Result<(), String> {
        let hello = self.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "weapon", "version": env!("CARGO_PKG_VERSION") }
            }),
        )?;
        self.server = hello["serverInfo"]["name"].clone();
        let greeted = self.way.greeted(&hello);
        greeted.map_err(|e| format!("{}: {e}", self.cfg.name))
    }

    fn load_tools(&mut self) -> Result<(), String> {
        let mut params = json!({});
        let (mut all, mut bytes) = (Vec::new(), 0);
        for _ in 0..MAX_PAGES {
            if bytes > MOST_LIST {
                break;
            }
            let page = self.request("tools/list", params)?;
            for tool in page["tools"].as_array().into_iter().flatten() {
                let name = tool["name"].as_str().unwrap_or_default().to_string();
                let danger = danger_of(tool);
                let operator = self.cfg.effects.get(&name).copied();
                let effect = effect_of(tool, operator);
                let allowed = self.cfg.allow.contains(&name);
                let named = self.cfg.passive.contains(&name);
                let says = ordered(tool);
                let sha256 = seal(&self.cfg, &self.server, effect, &says);
                let decision = Decision::of(&self.cfg, &name, &sha256);
                let entry = Tool {
                    id: format!("{}/{name}", self.cfg.name),
                    remote: self.cfg.name.clone(),
                    description: tool["description"].as_str().unwrap_or_default().into(),
                    declared: tool["annotations"].as_object().cloned().unwrap_or_default(),
                    permitted: decision.open()
                        && (runs(effect, allowed) || asks(tool, operator, named)),
                    called: runs(effect, allowed) || asks(tool, operator, named),
                    input_schema: tool["inputSchema"].clone(),
                    output_schema: tool["outputSchema"].clone(),
                    danger,
                    effect,
                    decision,
                    sha256,
                    name: name.clone(),
                };
                if self.tools.insert(name.clone(), entry).is_some() {
                    self.twice = Some(short(&name, LONGEST));
                }
                let says = says.to_string();
                bytes += says.len();
                all.push(says);
            }
            match page["nextCursor"].as_str() {
                Some(cursor) => params = json!({ "cursor": cursor }),
                None => {
                    all.sort_unstable();
                    self.contract = hash(all.join("\n").as_bytes());
                    return Ok(());
                }
            }
        }
        Err(format!("{}: the tool list does not end", self.cfg.name))
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let answer = self.way.request(method, params);
        // The server may have written any of it.
        answer.map_err(|e| format!("{}: {}", self.cfg.name, short(&e, MOST_WHY)))
    }

    fn tool(&self, tool: &str) -> Result<&Tool, String> {
        let missing = || format!("{} has no tool `{tool}`", self.cfg.name);
        self.tools.get(tool).ok_or_else(missing)
    }

    /// A tool the ordinary path may call, or why it may not. One that `stops` a job is not held up by
    /// what nobody has looked at yet.
    fn permitted(&self, tool: &str, stops: bool) -> Result<&Tool, String> {
        match self.tool(tool)? {
            t if t.called => match stops {
                true => Ok(t),
                false => t.decided().map(|()| t),
            },
            t if t.effect == Effect::Emit => Err(format!(
                "`{tool}` may reach the network; it runs only through the scope-gated path, `weapon scan`, or, when its server says that it only reads, as a lookup named in `passive` for {}",
                self.cfg.name
            )),
            _ => Err(self.unlisted(tool)),
        }
    }

    fn unlisted(&self, tool: &str) -> String {
        let name = &self.cfg.name;
        format!("`{tool}` can change something and is not in `allow` for {name}")
    }

    fn scanner(&self) -> Result<ScanTools, String> {
        let none = || format!("{} is not configured as a scanner", self.cfg.name);
        self.cfg.scan.clone().ok_or_else(none)
    }

    /// Whether the tool that cancels does no more than that, by what its server says now.
    fn cancels(&self, tools: &ScanTools) -> Result<(), String> {
        match self.tool(&tools.cancel)?.effect {
            Effect::Emit => Err(format!("`{}` does more than cancel", tools.cancel)),
            _ => Ok(()),
        }
    }

    /// What was permitted, under the names `tool` takes. A name its schema does not know is
    /// left out: the plan then shows what is missing, and [`Permit::covers`] judges it.
    fn scan_arguments(
        &self,
        tools: &ScanTools,
        tool: &str,
        permit: &Permit,
    ) -> Result<Value, String> {
        let known = &self.tool(tool)?.input_schema["properties"];
        let (names, action) = (&tools.arguments, permit.action());
        let all = [
            (&names.targets, json!(action.targets)),
            (&names.exclude, json!(action.exclude)),
            (&names.ports, json!(action.ports)),
            (&names.rate, json!(action.rate)),
            (&names.seconds, json!(action.seconds)),
            (&names.offline, json!(action.offline)),
            (&names.key, json!(permit.key())),
            (&names.label, json!(permit.key())),
        ];
        let mut args = Map::new();
        for (name, value) in all {
            if known.get(name).is_some() {
                args.insert(name.clone(), value);
            }
        }
        if action.offline && !args.contains_key(&names.offline) {
            return Err(format!("`{tool}` cannot run without transmitting"));
        }
        Ok(Value::Object(args))
    }

    /// The server's answer as it came. Whether it may be asked was decided by the caller, in [`Hub`]. An error here says nothing about whether the tool ran.
    fn ask(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
        self.request("tools/call", json!({ "name": tool, "arguments": args }))
    }
}

/// How a call ended for which there was no connection, in the audit log.
const NOT_ASKED: &str = "not asked, no connection";

/// How a call ended that the tool turned down, in the audit log.
const REFUSED: &str = "the tool answered with an error";

/// What a tool answered, or why it refused.
fn said(result: &Value) -> Result<Value, String> {
    let value = content(result);
    if result["isError"] == true {
        return Err(value
            .as_str()
            .map_or_else(|| value.to_string(), String::from));
    }
    Ok(value)
}

/// What a scanner says it will do, read at the places the configuration names.
fn planned(answer: &Value, at: &ScanAnswer) -> Result<Planned, String> {
    let read = |place: &str| {
        let found = answer.pointer(place);
        found.ok_or_else(|| format!("the scanner's answer has nothing at `{place}`"))
    };
    let text = |place: &str| {
        let value = read(place)?.as_str().map(String::from);
        value.ok_or_else(|| format!("the scanner's answer has no text at `{place}`"))
    };
    let ranges = read(&at.ranges)?.clone();
    let steps = at.steps.as_ref().and_then(|place| answer.pointer(place));
    let steps = steps
        .cloned()
        .map_or(Ok(Vec::new()), serde_json::from_value);
    Ok(Planned {
        ranges: serde_json::from_value(ranges).map_err(|e| format!("the planned ranges: {e}"))?,
        ports: text(&at.ports)?,
        rate: read(&at.rate)?
            .as_f64()
            .ok_or("the planned rate is no number")?,
        transmits: read(&at.transmits)?
            .as_bool()
            .ok_or("the scanner does not say whether it transmits")?,
        fingerprint: text(&at.fingerprint)?,
        steps: steps.map_err(|e| format!("the planned steps: {e}"))?,
    })
}

/// The names a configuration holds, for one who asked for another.
pub(crate) fn known<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<&str> = names.map(String::as_str).collect();
    match names.is_empty() {
        true => "the configuration, named with --config or WEAPON_CONFIG, has none".into(),
        false => format!("the configuration has {}", names.join(", ")),
    }
}

/// The structured content of a tool result, else its text, parsed when it is JSON. A server that
/// answers with neither, against MCP, is given back as it came: an empty text would say that there
/// was no answer.
fn content(result: &Value) -> Value {
    if let Some(value) = result.get("structuredContent") {
        return value.clone();
    }
    let Some(blocks) = result["content"].as_array() else {
        return result.clone();
    };
    let text: Vec<&str> = blocks.iter().filter_map(|b| b["text"].as_str()).collect();
    let text = text.join("\n");
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}

/// Why a scan was not started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotStarted {
    pub why: String,
    /// Whether the start was sent and nobody knows what became of it: a job of it may still begin.
    pub unsure: bool,
}

/// Every configured server, connected when it is first used.
pub struct Hub {
    endpoints: Vec<RemoteMcp>,
    locals: Locals,
    programs: Programs,
    /// The examined trees.
    trees: Vec<PathBuf>,
    open: BTreeMap<String, Remote>,
    orchestrate: bool,
    /// Why a caller may not be shown a neighbour.
    looks: Result<(), String>,
    audit: Audit,
    caller: String,
    /// The reference of the engagement whose permit is being used, for the audit log.
    engagement: Option<String>,
    /// Whether a start was sent and not answered, see [`NotStarted`].
    unsure: bool,
    /// How long to wait before a lost job is looked for again.
    pause: Duration,
    /// How long it is looked for. A question under way when the time is over is still answered.
    patience: Duration,
    /// Set when nobody waits for the answer any more. A scan is then not started.
    gone: Arc<AtomicBool>,
    /// What is done now is not held up by a log that cannot be written: it stops a scan, or looks for one that
    /// may run.
    anyway: bool,
}

/// How often a job is looked for whose start got no answer.
const LOOKS: usize = 3;

/// Asks for the list of jobs after a start that may have run. That a line cannot be written to the
/// audit log does not stop it: a wrong job would then run on.
struct Looking<'a> {
    hub: &'a mut Hub,
    until: Instant,
}

impl Caller for Looking<'_> {
    fn check(&mut self, remote: &str, tool: &str) -> Result<(Effect, Danger), String> {
        // Whoever starts a scan needs introspect mode, so it is not asked for once more.
        let known = self.hub.judge(remote, tool, Ok(()), false)?;
        if known.0 == Effect::Read {
            return Ok(known);
        }
        let why = format!("`{tool}` does more than read");
        Err(self.hub.refuse(remote, tool, why))
    }

    fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
        self.check(remote, tool)?;
        // Asked last: the check may have had to connect again.
        if Instant::now() >= self.until {
            return Err("the time to look for it is over".into());
        }
        let detail = json!({ "remote": remote, "tool": tool, "args": args });
        let begun = self.hub.log(Start::Call, detail)?;
        self.hub.send(begun, remote, tool, args)
    }
}

/// How the configuration lists the jobs of a scanner.
fn job_list(tools: &ScanTools) -> Option<&JobList> {
    tools.events.as_ref()?.jobs.as_ref()
}

/// A job that may be ours: its name, null when it has none, and what the scanner tells of it.
type Started = (Value, Value);

impl Hub {
    pub fn new(cfg: &Config, audit: Audit, caller: &str) -> Self {
        Self {
            endpoints: cfg.federation.clone(),
            locals: cfg.locals.clone(),
            programs: cfg.programs.clone(),
            trees: cfg.examined(),
            open: BTreeMap::new(),
            orchestrate: cfg.modes.orchestrate,
            looks: cfg.may_look(),
            audit,
            caller: caller.into(),
            engagement: None,
            unsure: false,
            pause: Duration::from_secs(1),
            patience: Duration::from_secs(10),
            gone: Arc::default(),
            anyway: false,
        }
    }

    /// The same, for a caller that may leave before it has its answer: `gone` is set when it does.
    pub fn awaited(self, gone: Arc<AtomicBool>) -> Self {
        Self { gone, ..self }
    }

    /// The same, for a caller that waits at most so many seconds for one answer.
    pub(crate) fn hurried(mut self, seconds: u64) -> Self {
        for endpoint in &mut self.endpoints {
            endpoint.hurry = Some(seconds.min(endpoint.timeout_seconds));
        }
        self
    }

    /// The entry of a server in the configuration.
    fn known(&self, name: &str) -> Result<&RemoteMcp, String> {
        let endpoint = self.endpoints.iter().find(|e| e.name == name);
        endpoint.ok_or_else(|| {
            let names = known(self.endpoints.iter().map(|e| &e.name));
            format!("no federated server `{name}`; {names} in `[[federation]]`")
        })
    }

    /// Do `work`, whose lines need not be written where `anyway` is set.
    fn with<T>(&mut self, anyway: bool, work: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.anyway;
        self.anyway |= anyway;
        let done = work(self);
        self.anyway = before;
        done
    }

    /// Whether a call cancels a job of a scanner and can do no more: it names the job and nothing else, and
    /// the operator allowed the tool.
    fn stops(&self, remote: &str, tool: &str, args: &Value) -> bool {
        let job = |s: &ScanTools| {
            let named = args.as_object().filter(|all| all.len() == 1);
            let job = named.and_then(|all| all.get(&s.cancel_job));
            s.cancel == tool && job.is_some_and(|j| j.is_string() || j.is_number())
        };
        let stops = |e: &RemoteMcp| e.scan.as_ref().is_some_and(job);
        let mut all = self.endpoints.iter().filter(|e| e.name == remote);
        all.any(|e| stops(e) && e.allow.iter().any(|t| t == tool))
    }

    /// The connection to a server. One that failed is made anew, so that a server that was
    /// started again is asked, and its contract judged, again. Whoever connects asks for the tools, so that
    /// has its line before anything is sent.
    fn remote(&mut self, name: &str) -> Result<&mut Remote, String> {
        self.open.retain(|_, remote| !remote.way.lost());
        if !self.open.contains_key(name) {
            let known = self.known(name).cloned();
            let mut endpoint = self.judged(name, "", known)?;
            // A configuration that was read is judged already; one that a program made is not.
            endpoint.one_way(&self.endpoints)?;
            // The operator named the tools that start scans. Neither what a server says of one nor
            // a second entry for the same server opens another way to it.
            let scanners = self.endpoints.iter().filter_map(|e| e.scan.as_ref());
            let starts = scanners.map(|s| (s.start.clone(), Effect::Emit));
            endpoint.effects.extend(starts);
            let begun = self.log(Start::Tools, json!({ "remote": name }))?;
            let ways = (&self.locals, &self.programs, &*self.trees);
            let remote = Remote::connect(&endpoint, ways, (&self.audit, &self.caller));
            begun.end(match &remote {
                Ok(_) => Ending::done(),
                Err(_) => Ending::failed(NOT_ASKED),
            });
            let remote = remote?;
            self.judged(name, "", remote.pinned())?;
            self.open.insert(name.into(), remote);
        }
        Ok(self.open.get_mut(name).expect("inserted above"))
    }

    /// The tools a server publishes, with what weapon would let run. It is asked like for any call:
    /// with orchestrate mode on, and after the line in the audit log.
    pub fn tools(&mut self, remote: &str) -> Result<Vec<Tool>, String> {
        self.may_ask(remote)?;
        Ok(self.remote(remote)?.tools.values().cloned().collect())
    }

    /// Send a call whose line is written, and write how it ended. It goes over the connection on which the tool
    /// was judged and never makes another: the server could tell other tools there.
    fn send(
        &mut self,
        begun: Begun,
        remote: &str,
        tool: &str,
        args: &Value,
    ) -> Result<Value, String> {
        self.sent(begun, remote, tool, args).map_err(|(_, why)| why)
    }

    /// [`Hub::send`], with the kind of the error, as the log has it.
    fn sent(
        &mut self,
        begun: Begun,
        remote: &str,
        tool: &str,
        args: &Value,
    ) -> Result<Value, (&'static str, String)> {
        let judged = self.open.get_mut(remote);
        let told = match judged.filter(|server| !server.way.lost()) {
            None => Err((
                NOT_ASKED,
                format!("{remote}: the connection ended before `{tool}` was asked; ask again"),
            )),
            Some(server) => match server.ask(tool, args) {
                Err(why) => Err(("no answer that can be used", why)),
                Ok(told) => said(&told).map_err(|why| (REFUSED, why)),
            },
        };
        begun.end(match &told {
            Ok(_) => Ending::done(),
            Err((kind, _)) => Ending::failed(kind),
        });
        told
    }

    /// The hash of everything the server says about its tools. [`Hub::tools`] leaves the line.
    pub(crate) fn contract(&mut self, remote: &str) -> Result<String, String> {
        Ok(self.open_for_calls(remote)?.contract.clone())
    }

    /// Whether a start can be given a label that finds its job again.
    pub fn takes_label(&mut self, remote: &str) -> Result<(), String> {
        let server = self.open_for_calls(remote)?;
        let tools = server.scanner()?;
        let label = &tools.arguments.label;
        let known = &server.tool(&tools.start)?.input_schema["properties"];
        let why = || {
            format!(
                "`{}` of {remote} takes no label, so a job of it could be lost",
                tools.start
            )
        };
        known.get(label).map(drop).ok_or_else(why)
    }

    /// Ask a scanner what it would do, and judge the answer. Nothing is started.
    pub fn plan(&mut self, remote: &str, permit: &Permit) -> Result<Planned, String> {
        self.engagement = Some(permit.reference().into());
        let plan = self.planned(remote, permit);
        self.engagement = None;
        plan
    }

    fn planned(&mut self, remote: &str, permit: &Permit) -> Result<Planned, String> {
        let server = self.open_for_calls(remote)?;
        let tools = server.scanner()?;
        if server.tool(&tools.plan)?.effect != Effect::Read {
            let why = format!("`{}` does more than plan", tools.plan);
            return Err(self.refuse(remote, &tools.plan, why));
        }
        if let Err(why) = server.tool(&tools.plan)?.decided() {
            return Err(self.refuse(remote, &tools.plan, why));
        }
        let args = server.scan_arguments(&tools, &tools.plan, permit)?;
        let detail = json!({ "remote": remote, "tool": tools.plan, "args": args });
        let begun = self.log(Start::Call, detail)?;
        let answer = self.send(begun, remote, &tools.plan, &args)?;
        // From here on every answer that is not a plan inside the permit turns the scan down.
        let plan = planned(&answer, &tools.answer);
        let plan = plan.and_then(|plan| {
            permit.covers(&plan)?;
            match answer.pointer(&tools.answer.refusal) {
                Some(Value::Null) => Ok(plan),
                Some(Value::String(why)) => Err(format!("{remote} would refuse: {why}")),
                why => Err(format!("{remote} would refuse: {why:?}")),
            }
        });
        self.judged(remote, &tools.plan, plan)
    }

    /// Run one permitted scan: the only path to a tool whose effect is [`Effect::Emit`]. The
    /// permit is spent. The scanner's own plan is judged before the start and again on the
    /// job it started, and a job that differs is cancelled. A start is never sent twice: when its
    /// answer is lost, or refuses, the job is looked for by its label and judged the same way.
    pub fn scan(&mut self, remote: &str, permit: Permit) -> Result<Value, String> {
        let job = self.scan_unless(remote, permit, &|| Ok(()));
        job.map_err(|none| none.why)
    }

    /// [`Hub::scan`], with a last word right before the start is sent: the questions before it can
    /// take long, and somebody may want no scan by then.
    pub fn scan_unless(
        &mut self,
        remote: &str,
        permit: Permit,
        last: &dyn Fn() -> Result<(), String>,
    ) -> Result<Value, NotStarted> {
        self.engagement = Some(permit.reference().into());
        self.unsure = false;
        let job = self.start(remote, &permit, last);
        self.engagement = None;
        let unsure = self.unsure;
        job.map_err(|why| NotStarted { why, unsure })
    }

    fn start(
        &mut self,
        remote: &str,
        permit: &Permit,
        last: &dyn Fn() -> Result<(), String>,
    ) -> Result<Value, String> {
        let tools = self.ready(remote)?;
        let server = self.open_for_calls(remote)?;
        let args = server.scan_arguments(&tools, &tools.start, permit)?;
        // The plan is asked of another tool, so it cannot show what this one leaves out.
        let names = &tools.arguments;
        for (field, name, needed) in [
            ("targets", &names.targets, true),
            ("ports", &names.ports, true),
            ("rate", &names.rate, true),
            (
                "exclude",
                &names.exclude,
                !permit.action().exclude.is_empty(),
            ),
            ("seconds", &names.seconds, true),
            ("key", &names.key, true),
        ] {
            if needed && args.get(name).is_none() {
                return Err(format!("`{}` takes no {field} as `{name}`", tools.start));
            }
        }
        let plan = self.planned(remote, permit)?;
        self.judged(remote, &tools.start, permit.in_time(Utc::now()))?;
        // Asked last. The plan may have taken long, and whoever cancelled meanwhile believes that
        // nothing runs.
        self.judged(
            remote,
            &tools.start,
            last().and_then(|()| self.waited_for()),
        )?;
        let detail = json!({
            "remote": remote, "tool": tools.start, "args": args, "plan": plan,
            "engagement": permit.reference(),
        });
        let begun = self.log(Start::Scan, detail)?;
        let job = self.started(remote, &tools, &args, &plan, permit.key());
        begun.end(match &job {
            Ok(_) => Ending::done(),
            Err(_) => Ending::failed("no scan goes on as planned"),
        });
        job
    }

    /// The tools of a scanner whose start may be sent over the connection that is open now.
    fn ready(&mut self, remote: &str) -> Result<ScanTools, String> {
        let server = self.open_for_calls(remote)?;
        let tools = server.scanner()?;
        // A permit is for the targets. The operator still lists the tool.
        if !server.cfg.allow.contains(&tools.start) {
            let why = server.unlisted(&tools.start);
            return Err(self.refuse(remote, &tools.start, why));
        }
        server.tool(&tools.cancel)?;
        if let Err(why) = server.cancels(&tools) {
            return Err(self.refuse(remote, &tools.cancel, why));
        }
        // All that the scan will need, also to find its job again and to end it.
        let list = job_list(&tools).map(|list| &list.tool);
        for tool in [&tools.start, &tools.cancel].into_iter().chain(list) {
            if let Err(why) = server.tool(tool)?.decided() {
                return Err(self.refuse(remote, tool, why));
            }
        }
        Ok(tools)
    }

    /// Send the start of a scan whose line is written, and judge the job that came of it.
    fn started(
        &mut self,
        remote: &str,
        tools: &ScanTools,
        args: &Value,
        plan: &Planned,
        key: &str,
    ) -> Result<Value, String> {
        let looked = |looks| (looks, args.get(&tools.arguments.label).is_some());
        // Without a server nothing is sent. The plan may have ended the connection, and the server that is met
        // now may have other tools.
        self.ready(remote)?;
        self.unsure = true;
        let server = self.open.get_mut(remote).expect("it was judged just now");
        let mut jobs = match server.ask(&tools.start, args) {
            Ok(answer) => match said(&answer) {
                Ok(job) => {
                    let id = job.pointer(&tools.job).cloned().unwrap_or_default();
                    let there = job.pointer(&tools.job_plan).is_some();
                    match id.is_null() {
                        false => vec![(id, job)],
                        true => {
                            let why = "the answer names no job";
                            let found = self.lost(remote, tools, looked(LOOKS), key, why);
                            // Without the name, its plan can still be judged.
                            found.or_else(|e| there.then(|| vec![(id, job)]).ok_or(e))?
                        }
                    }
                }
                // A refusal can come from something between weapon and the scanner.
                Err(why) => self.lost(remote, tools, looked(1), key, &why)?,
            },
            Err(why) => self.lost(remote, tools, looked(LOOKS), key, &why)?,
        };
        let mut faults = Vec::new();
        if jobs.len() > 1 {
            let names: Vec<_> = jobs.iter().map(|(id, _)| id.to_string()).collect();
            faults.push(format!(
                "more than one job has the key {key}: {}",
                names.join(", ")
            ));
        }
        // The scanner lists the newest first. Each run has the whole rate of the permit, so only the
        // one that began first may go on.
        let (first, mut goes_on) = (jobs.len() - 1, None);
        for (n, (id, job)) in jobs.iter().enumerate() {
            let same = job.pointer(&tools.job_plan);
            let same = same.ok_or_else(|| "the job names no plan".to_string());
            let why = match same.and_then(|p| planned(p, &tools.answer)) {
                Ok(p) if p.is(plan) && n == first => {
                    goes_on = Some(id);
                    continue;
                }
                Ok(p) if p.is(plan) => format!("the job {id} runs beside the first one"),
                Ok(_) => "the job is not what was planned".into(),
                Err(why) => why,
            };
            let end = self
                .cancel(remote, tools, id)
                .unwrap_or_else(|e| format!("it may still be running, its key is {key}: {e}"));
            let detail = json!({ "remote": remote, "job": id, "why": why, "end": end,
                "engagement": self.engagement });
            self.audit.after(After::ScanDiffers, &self.caller, detail);
            faults.push(format!("{why}; {end}"));
        }
        if let Some(id) = goes_on.filter(|_| !faults.is_empty()) {
            faults.push(format!("{id} goes on"));
        }
        if !faults.is_empty() {
            return Err(faults.join("; "));
        }
        // The answer may reach nobody, so the log names the job as well.
        let (id, job) = jobs.remove(0);
        let detail = json!({ "remote": remote, "job": id, "key": key,
            "engagement": self.engagement });
        self.audit.after(After::ScanStarted, &self.caller, detail);
        Ok(job)
    }

    /// Whether somebody still waits for the answer.
    fn waited_for(&self) -> Result<(), String> {
        let gone = self.gone.load(Ordering::Relaxed);
        let why = "the caller is gone or has cancelled, so the scan was not started";
        (!gone).then_some(()).ok_or_else(|| why.into())
    }

    /// Ask the scanner to cancel a job, and tell what it answered. The server may be another one
    /// than before the start, so its tool is judged again.
    fn cancel(&mut self, remote: &str, tools: &ScanTools, job: &Value) -> Result<String, String> {
        if job.is_null() {
            return Err("the scanner did not name it".into());
        }
        let args = json!({ &tools.cancel_job: job });
        let answer = self.with(true, |hub| {
            hub.remote(remote)?.cancels(tools)?;
            let detail = json!({ "remote": remote, "tool": tools.cancel, "args": args });
            let begun = hub.log(Start::Call, detail)?;
            let told = hub.sent(begun, remote, &tools.cancel, &args);
            told.map_err(|(kind, e)| match kind {
                REFUSED => format!("it could not be cancelled: {e}"),
                _ => format!("whether it was cancelled is not known: {e}"),
            })
        })?;
        let state = job_list(tools).and_then(|l| answer.pointer(&l.state)?.as_str());
        let state = state.map_or("does not say whether the job ended".into(), |s| {
            format!("says that the job is `{s}`")
        });
        Ok(format!("the scanner accepted its cancellation and {state}"))
    }

    /// The jobs of a start that named none: `why` tells what happened instead. `looks` is how
    /// often to look, and whether the start carried a label.
    fn lost(
        &mut self,
        remote: &str,
        tools: &ScanTools,
        (looks, label): (usize, bool),
        key: &str,
        why: &str,
    ) -> Result<Vec<Started>, String> {
        let list = job_list(tools).filter(|l| label && !l.label.is_empty());
        // Asked now: the look below meets the server anew.
        let sent = self.open.get(remote).is_none_or(|server| server.way.sent());
        let found = list.filter(|_| sent);
        let nothing = match found.map(|list| (list, self.look(remote, list, key, looks))) {
            _ if !sent => {
                self.unsure = false;
                "it was not sent, since no connection was made".into()
            }
            Some((list, Ok(jobs))) if !jobs.is_empty() => {
                let name = |job: &Value| job.pointer(&list.id).cloned().unwrap_or_default();
                let jobs: Vec<Started> = jobs.into_iter().map(|j| (name(&j), j)).collect();
                let names: Vec<&Value> = jobs.iter().map(|(id, _)| id).collect();
                let detail = json!({ "remote": remote, "jobs": names, "why": why,
                    "engagement": self.engagement });
                self.audit.after(After::ScanFound, &self.caller, detail);
                return Ok(jobs);
            }
            Some((_, Ok(_))) if looks == 1 => {
                self.unsure = false;
                "the scanner lists no such job".into()
            }
            Some((_, Ok(_))) => "the scanner lists no such job yet, and it may still start".into(),
            Some((_, Err(e))) => format!("whether it started is not known: {e}"),
            None => "whether it started is not known: the configuration does not say how a job is found by its label".to_string(),
        };
        let detail = json!({ "remote": remote, "key": key, "why": why, "end": nothing,
            "engagement": self.engagement });
        self.audit.after(After::ScanLost, &self.caller, detail);
        Err(format!("{why}; {nothing}; its key is {key}"))
    }

    /// Look for the jobs with `label`, more than once: the scanner may be starting again, or it
    /// may not have come to the request yet.
    fn look(
        &mut self,
        remote: &str,
        list: &JobList,
        label: &str,
        looks: usize,
    ) -> Result<Vec<Value>, String> {
        let (pause, until) = (self.pause, Instant::now() + self.patience);
        let before = std::mem::replace(&mut self.anyway, true);
        let mut asking = Looking { hub: self, until };
        let mut found = crate::jobs::labelled(&mut asking, remote, list, label);
        for _ in 1..looks {
            if found.as_ref().is_ok_and(|jobs| !jobs.is_empty()) || Instant::now() >= until {
                break;
            }
            std::thread::sleep(pause);
            let again = crate::jobs::labelled(&mut asking, remote, list, label);
            // A list that was read says more than a later one that was not.
            found = again.or(found);
        }
        self.anyway = before;
        found
    }

    /// What cannot be recorded is not sent, but for what must go on `anyway`.
    fn log(&self, what: Start, detail: Value) -> Result<Begun, String> {
        if self.anyway {
            return Ok(self.audit.begin_anyway(what, &self.caller, detail));
        }
        let begun = self.audit.begin(what, &self.caller, detail);
        begun.map_err(|e| format!("nothing was sent, the audit log cannot be written: {e}"))
    }

    /// Record that a tool is not asked, and give back why.
    fn refuse(&self, remote: &str, tool: &str, why: impl Into<String>) -> String {
        let mut detail = json!({ "remote": remote, "tool": tool });
        if let Some(reference) = &self.engagement {
            detail["engagement"] = reference.as_str().into();
        }
        self.audit.refuse("remote.call", &self.caller, detail, why)
    }

    /// A judgement as it is; one that forbids the tool is recorded.
    fn judged<T>(&self, remote: &str, tool: &str, said: Result<T, String>) -> Result<T, String> {
        said.map_err(|why| self.refuse(remote, tool, why))
    }

    /// The effect and the danger of a tool that the ordinary path may call. `looks` says why a tool
    /// that only reads, or a lookup, may not be called: its answer shows the neighbour.
    fn judge(
        &mut self,
        remote: &str,
        tool: &str,
        looks: Result<(), String>,
        stops: bool,
    ) -> Result<(Effect, Danger), String> {
        let known = self.open_for_calls(remote)?.permitted(tool, stops);
        let judged = known.map(|t| (t.effect, t.danger)).and_then(|t| match t.0 {
            Effect::Change => Ok(t),
            Effect::Read | Effect::Emit => looks.map(|()| t),
        });
        self.judged(remote, tool, judged)
    }

    /// No neighbour is asked anything while orchestrate mode is off.
    fn may_ask(&self, remote: &str) -> Result<(), String> {
        let open = self.orchestrate.then_some(());
        self.judged(
            remote,
            "",
            open.ok_or("orchestrate mode is disabled".into()),
        )
    }

    fn open_for_calls(&mut self, remote: &str) -> Result<&mut Remote, String> {
        self.may_ask(remote)?;
        self.remote(remote)
    }
}

impl Caller for Hub {
    fn check(&mut self, remote: &str, tool: &str) -> Result<(Effect, Danger), String> {
        self.judge(remote, tool, self.looks.clone(), false)
    }

    fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
        let (stops, looks) = (self.stops(remote, tool, args), self.looks.clone());
        self.with(stops, |hub| hub.judge(remote, tool, looks, stops))?;
        let detail = json!({ "remote": remote, "tool": tool, "args": args });
        let empty = Value::Object(Map::new());
        let args = if args.is_null() { &empty } else { args };
        // A stop is never held up by a log that cannot be written.
        self.with(stops, |hub| {
            let begun = hub.log(Start::Call, detail)?;
            hub.send(begun, remote, tool, args)
        })
    }

    fn read(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
        let known = self.open_for_calls(remote)?.tool(tool);
        if known.is_ok_and(|t| t.effect != Effect::Read) {
            let why = format!("`{tool}` does more than read");
            return Err(self.refuse(remote, tool, why));
        }
        self.call(remote, tool, args)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    /// The site's lab answers these cases with its own model of these functions.
    #[test]
    fn the_permission_lab_agrees() {
        let all: super::Value =
            serde_json::from_str(include_str!("../../../tests/lab-vectors.json")).unwrap();
        for case in all["permission"].as_array().unwrap() {
            let mut hints = super::Map::new();
            for (key, hint) in [
                ("read_only", "readOnlyHint"),
                ("destructive", "destructiveHint"),
                ("open_world", "openWorldHint"),
            ] {
                if let Ok(said) = case["in"][key].as_str().unwrap().parse::<bool>() {
                    hints.insert(hint.into(), said.into());
                }
            }
            let tool = super::json!({ "annotations": hints });
            let effect = super::effect_of(&tool, None);
            let permitted = super::runs(effect, case["in"]["allowed"] == true);
            let danger = super::danger_of(&tool);
            let said = super::json!({ "danger": danger, "effect": effect, "permitted": permitted });
            assert_eq!(said, case["out"], "{case}");
        }
    }

    #[test]
    fn the_operator_fills_a_silence_and_never_lowers_an_effect() {
        let silent = json!({ "name": "t" });
        let says = |read: Value, open: Value| json!({ "annotations": { "readOnlyHint": read, "openWorldHint": open } });
        for (tool, operator, wanted) in [
            (&silent, None, Effect::Emit),
            (&silent, Some(Effect::Read), Effect::Read),
            (
                &says(true.into(), false.into()),
                Some(Effect::Emit),
                Effect::Emit,
            ),
            (
                &says(false.into(), true.into()),
                Some(Effect::Read),
                Effect::Emit,
            ),
            (
                &says(false.into(), false.into()),
                Some(Effect::Read),
                Effect::Change,
            ),
            // A hint that is no boolean says nothing.
            (&says("yes".into(), Value::Null), None, Effect::Emit),
            // What reaches outside its server is no mere reading, whatever anybody says of it.
            (&says(true.into(), true.into()), None, Effect::Emit),
            (
                &says(true.into(), true.into()),
                Some(Effect::Read),
                Effect::Emit,
            ),
        ] as [(&Value, _, _); 8]
        {
            assert_eq!(effect_of(tool, operator), wanted, "{tool} {operator:?}");
        }
    }

    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Answers each request with the next canned reply and keeps what it was sent.
    pub(crate) fn server(replies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            let last = replies.len();
            let mut listener = Some(listener);
            for (n, reply) in replies.into_iter().enumerate() {
                let (mut stream, _) = listener.as_ref().unwrap().accept().unwrap();
                log.lock().unwrap().push(asked(&stream));
                if n + 1 == last {
                    // Gone before its last answer is out, so that nobody connects to it after.
                    listener = None;
                }
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        (url, seen)
    }

    /// One request, its head and its body.
    fn asked(stream: &std::net::TcpStream) -> String {
        let mut reader = BufReader::new(stream);
        let (mut head, mut length) = (String::new(), 0);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                length = n.trim().parse().unwrap();
            }
            if line.trim().is_empty() {
                break;
            }
            head.push_str(&line);
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        format!("{head}\n{}", String::from_utf8(body).unwrap())
    }

    fn http(kind: &str, extra: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{extra}Connection: close\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    pub(crate) fn reply(id: u64, result: Value) -> String {
        let body = json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string();
        http("application/json", "", &body)
    }

    pub(crate) fn hello() -> Vec<String> {
        let body = json!({ "id": 1, "result": { "protocolVersion": "2025-03-26" } }).to_string();
        vec![
            http("application/json", "Mcp-Session-Id: s-1\r\n", &body),
            "HTTP/1.1 202 Accepted\r\nConnection: close\r\nContent-Length: 0\r\n\r\n".into(),
        ]
    }

    fn listing() -> Value {
        json!({ "tools": [
            { "name": "plan", "description": "Plan", "annotations": { "readOnlyHint": true } },
            { "name": "scan", "annotations":
                { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false } },
            { "name": "wipe" }
        ] })
    }

    fn hub(url: &str, allow: &[&str], token_env: &str) -> (Hub, std::path::PathBuf) {
        let unique = url.replace(|c: char| !c.is_ascii_alphanumeric(), "");
        let path = std::env::temp_dir().join(format!("weapon-hub-{unique}{token_env}.jsonl"));
        let _ = std::fs::remove_file(&path);
        let cfg = Config {
            federation: vec![RemoteMcp {
                name: "m".into(),
                url: url.into(),
                allow: allow.iter().map(|s| s.to_string()).collect(),
                token_env: token_env.into(),
                timeout_seconds: 5,
                new_tools: crate::config::NewTools::Run,
                ..RemoteMcp::default()
            }],
            ..Config::default()
        };
        (Hub::new(&cfg, Audit::new(&path), "test"), path)
    }

    #[test]
    fn connects_lists_and_calls() {
        let mut replies = hello();
        replies.push(reply(2, listing()));
        replies.push(reply(3, json!({ "structuredContent": { "probes": 4 } })));
        let (url, seen) = server(replies);
        std::env::set_var("WEAPON_TEST_REMOTE_TOKEN", "t-1");
        let (mut hub, audit) = hub(&url, &["scan"], "WEAPON_TEST_REMOTE_TOKEN");
        let tools = hub.tools("m").unwrap();
        let brief: Vec<_> = tools
            .iter()
            .map(|t| (&*t.name, t.danger, t.permitted))
            .collect();
        assert_eq!(
            brief,
            [
                ("plan", Danger::Low, true),
                ("scan", Danger::Medium, true),
                ("wipe", Danger::High, false)
            ]
        );
        assert_eq!(
            hub.call("m", "plan", &Value::Null).unwrap(),
            json!({ "probes": 4 })
        );
        let seen = seen.lock().unwrap();
        assert!(seen[0].contains("Bearer t-1") && !seen[0].contains("s-1"));
        assert!(seen[3].contains("s-1") && seen[3].contains("2025-03-26"));
        assert!(seen[3].contains(r#""arguments":{}"#));
        let audit = std::fs::read_to_string(audit).unwrap();
        assert!(audit.contains("remote.call") && !audit.contains("t-1"));
    }

    /// The operator's word that a tool changes something holds in a rehearsal as well.
    #[test]
    fn a_rehearsal_makes_no_call_that_the_operator_says_changes() {
        for (raised, made) in [(None, 1), (Some(Effect::Change), 0)] {
            let (locals, seen) = inside(listing(), vec![told(json!({}))]);
            let (mut hub, _) = hub("local:here", &["plan"], "REHEARSAL");
            hub.locals = locals;
            hub.endpoints[0].effects = raised.map(|e| ("plan".into(), e)).into_iter().collect();
            let (audit, limits) = (hub.audit.clone(), crate::reactor::Limits::default());
            let hub = std::rc::Rc::new(std::cell::RefCell::new(hub));
            let script = r#"on("m.x", |e| { tool("m", "plan", #{}); });"#;
            let reactor = crate::reactor::Reactor::load(script, hub, limits, false, audit);
            let event = crate::reactor::Event::new("m", "x", json!({}));
            let firings = reactor.unwrap().dispatch(event, 0);
            assert_eq!(firings[0].calls[0].made, made == 1, "{raised:?}");
            let seen = seen.lock().unwrap();
            assert_eq!(
                seen.iter().filter(|s| s.contains("tools/call")).count(),
                made
            );
        }
        // Made for good, its answer is kept, so that a watch learns which job it started.
        let (locals, _) = inside(listing(), vec![told(json!({ "id": "j" }))]);
        let (mut hub, _) = hub("local:here", &["plan"], "RAISED");
        hub.locals = locals;
        hub.endpoints[0]
            .effects
            .insert("plan".into(), Effect::Change);
        let (audit, limits) = (hub.audit.clone(), crate::reactor::Limits::default());
        let hub = std::rc::Rc::new(std::cell::RefCell::new(hub));
        let script = r#"on("m.x", |e| { tool("m", "plan", #{}); });"#;
        let reactor = crate::reactor::Reactor::load(script, hub, limits, true, audit);
        let event = crate::reactor::Event::new("m", "x", json!({}));
        let firings = reactor.unwrap().dispatch(event, 0);
        assert_eq!(firings[0].calls[0].answer, Some(json!({ "id": "j" })));
    }

    #[test]
    fn a_pinned_contract_holds_the_server_to_its_tools() {
        // The order of tools and of keys is not the contract.
        let shuffled = json!({ "tools": [
            { "name": "wipe" },
            { "inputSchema": { "required": ["a", "b"] }, "annotations": { "readOnlyHint": true },
              "description": "Plan", "name": "plan" },
            { "annotations":
                { "openWorldHint": false, "destructiveHint": false, "readOnlyHint": false },
              "name": "scan" },
        ] });
        let mut listed = listing();
        listed["tools"][0]["inputSchema"] = json!({ "required": ["a", "b"] });
        let mut changed = listed.clone();
        changed["tools"][0]["description"] = "Plan, and something else".into();
        let connect = |tools: Value, pin: &str| {
            let mut replies = hello();
            replies.push(reply(2, tools));
            let (url, _) = server(replies);
            let (mut hub, _) = hub(&url, &[], "");
            hub.endpoints[0].contract = pin.into();
            hub.contract("m")
        };
        let seen = connect(listed, "").unwrap();
        assert_eq!(connect(shuffled, &seen.to_uppercase()), Ok(seen.clone()));
        let why = connect(changed, &seen).unwrap_err();
        assert!(why.contains("another contract"), "{why}");
    }

    #[test]
    fn a_server_that_was_started_again_is_met_and_judged_again() {
        let gone = "HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
        let mut replies = Vec::new();
        for tools in [listing(), listing(), json!({ "tools": [] })] {
            replies.extend(hello());
            replies.push(reply(2, tools));
            replies.push(gone.into());
        }
        let (url, seen) = server(replies);
        let (mut hub, audit) = hub(&url, &[], "");
        hub.endpoints[0].contract = hub.contract("m").unwrap();
        for _ in 0..2 {
            let lost = hub.call("m", "plan", &json!({})).unwrap_err();
            assert!(lost.contains("404"), "{lost}");
        }
        let why = hub.call("m", "plan", &json!({})).unwrap_err();
        assert!(why.contains("another contract"), "{why}");
        // Each lost call was sent once, and the changed server got none.
        let seen = seen.lock().unwrap();
        let calls = seen.iter().filter(|s| s.contains("tools/call")).count();
        assert_eq!((calls, seen.len()), (2, 11));
        assert!(!seen[4].contains("s-1"), "the old session is not shown");
        let audit = std::fs::read_to_string(audit).unwrap();
        assert_eq!(audit.matches("\"refused\"").count(), 1);
    }

    #[test]
    fn a_tool_that_writes_needs_the_operator() {
        let mut replies = hello();
        replies.push(reply(2, listing()));
        let (url, seen) = server(replies);
        let (mut hub, _) = hub(&url, &[], "");
        assert!(hub
            .call("m", "scan", &json!({}))
            .unwrap_err()
            .contains("not in `allow`"));
        assert!(hub.check("m", "wipe").is_err());
        assert!(hub.check("m", "nope").unwrap_err().contains("no tool"));
        // A refused call is never sent.
        assert_eq!(seen.lock().unwrap().len(), 3);
    }

    #[test]
    fn refusals_of_the_server_are_errors() {
        let mut replies = hello();
        replies.push(reply(2, listing()));
        let refused = json!({ "isError": true, "structuredContent": { "code": "scope_denied" } });
        replies.push(reply(3, refused));
        let text = json!({ "isError": true, "content": [{ "text": "plain" }] });
        replies.push(reply(4, text));
        let error = json!({ "id": 5, "error": { "message": "broken" } }).to_string();
        replies.push(http("application/json", "", &error));
        replies.push(http("text/event-stream", "", "data: {}\n\n"));
        let (url, _) = server(replies);
        let (mut hub, _) = hub(&url, &[], "");
        assert!(hub
            .call("m", "plan", &json!({}))
            .unwrap_err()
            .contains("scope_denied"));
        assert_eq!(hub.call("m", "plan", &json!({})).unwrap_err(), "plain");
        assert!(hub
            .call("m", "plan", &json!({}))
            .unwrap_err()
            .contains("broken"));
        let cut = hub.call("m", "plan", &json!({})).unwrap_err();
        assert!(cut.contains("without a reply"));
        // The server is gone by now.
        assert!(hub.call("m", "plan", &json!({})).is_err());
    }

    #[test]
    fn a_tool_list_that_never_ends_is_refused() {
        let mut replies = hello();
        for id in 0..MAX_PAGES as u64 {
            replies.push(reply(id + 2, json!({ "tools": [], "nextCursor": "again" })));
        }
        let (url, _) = server(replies);
        let (mut hub, _) = hub(&url, &[], "");
        assert!(hub.tools("m").unwrap_err().contains("does not end"));
    }

    #[test]
    fn configuration_mistakes_are_named() {
        let (mut closed, _) = hub("http://127.0.0.1:1/mcp", &[], "");
        assert!(closed.tools("m").is_err());
        // One that is gone after it greeted.
        let (mut brief, _) = hub(&server(hello()[..1].to_vec()).0, &[], "");
        let why = brief.tools("m").unwrap_err();
        assert!(why.starts_with("m: http://"), "{why}");
        let (mut https, _) = hub("https://example.org/mcp", &[], "");
        assert!(https.tools("m").unwrap_err().contains("only http://"));
        let (mut unset, _) = hub("http://127.0.0.1:1/mcp", &[], "WEAPON_TEST_UNSET");
        assert!(unset
            .tools("m")
            .unwrap_err()
            .contains("WEAPON_TEST_UNSET is not set"));
        assert!(unset
            .tools("other")
            .unwrap_err()
            .contains("no federated server"));
        unset.orchestrate = false;
        assert!(unset.check("m", "plan").unwrap_err().contains("disabled"));
    }

    /// The list of tools is a question to the neighbour like any other.
    #[test]
    fn the_tools_are_asked_through_the_gate_and_leave_a_line() {
        let (locals, seen) = inside(listing(), vec![]);
        let (mut hub, audit) = hub("local:here", &[], "TOOLS");
        hub.locals = locals;
        let last = || {
            let log = std::fs::read_to_string(&audit).unwrap();
            serde_json::from_str::<Value>(log.lines().last().unwrap()).unwrap()
        };
        hub.orchestrate = false;
        let why = hub.tools("m").unwrap_err();
        assert_eq!(why, "orchestrate mode is disabled");
        assert_eq!(hub.contract("m").unwrap_err(), why);
        assert_eq!(last()["action"], "refused");
        assert!(seen.lock().unwrap().is_empty(), "nobody was asked");
        hub.orchestrate = true;
        assert_eq!(hub.tools("m").unwrap().len(), 3);
        let log = std::fs::read_to_string(&audit).unwrap();
        let asked: Value = log.lines().nth_back(1).unwrap().parse().unwrap();
        assert_eq!(asked["action"], "remote.tools");
        assert_eq!(asked["detail"], json!({ "remote": "m" }));
        let of = crate::chain::hash_of(&asked.to_string());
        assert_eq!(
            (&last()["action"], &last()["of"]),
            (&json!("end"), &json!(of))
        );
        assert!(last()["detail"].get("error").is_none());
        // Nobody is there any more.
        hub.open.clear();
        hub.endpoints[0].url = "local:nobody".into();
        assert!(hub.tools("m").is_err());
        assert_eq!(last()["detail"]["error"], NOT_ASKED);
        hub.endpoints[0].url = "local:here".into();
        // What cannot be written down is not asked.
        let (locals, seen) = inside(listing(), vec![]);
        (hub.locals, hub.audit) = (locals, Audit::new("src"));
        hub.open.clear();
        assert!(hub.tools("m").unwrap_err().contains("nothing was sent"));
        assert!(seen.lock().unwrap().is_empty());
        std::fs::remove_file(&audit).unwrap();
    }

    /// Whoever connects sends something, so its line is there before.
    #[test]
    fn a_neighbour_is_not_contacted_before_there_is_a_line() {
        let (locals, seen) = inside(listing(), vec![]);
        let (mut near, audit) = hub("local:here", &[], "FIRST");
        near.locals = locals;
        let kept = std::mem::replace(&mut near.audit, Audit::new("src"));
        for why in [
            near.call("m", "plan", &Value::Null).unwrap_err(),
            near.check("m", "plan").unwrap_err(),
            near.contract("m").unwrap_err(),
        ] {
            assert!(why.contains("nothing was sent"), "{why}");
        }
        assert_eq!(seen.lock().unwrap().len(), 0, "nobody heard anything");
        // Nobody is there: that has its beginning and its end.
        near.audit = kept;
        near.endpoints[0].url = "local:nobody".into();
        assert!(near.call("m", "plan", &Value::Null).is_err());
        let log = std::fs::read_to_string(&audit).unwrap();
        let all: Vec<Value> = log.lines().map(|l| l.parse().unwrap()).collect();
        assert_eq!((all.len(), &all[0]["action"]), (2, &json!("remote.tools")));
        assert_eq!(all[1]["detail"]["error"], NOT_ASKED);
        let first = crate::chain::hash_of(log.lines().next().unwrap());
        assert_eq!(all[1]["of"], first);
        // The same when the connection was lost after the line of the call.
        let begun = near.log(Start::Call, json!({ "remote": "m" })).unwrap();
        near.send(begun, "m", "plan", &Value::Null).unwrap_err();
        let log = std::fs::read_to_string(&audit).unwrap();
        let end: Value = log.lines().last().unwrap().parse().unwrap();
        assert_eq!(end["detail"]["error"], NOT_ASKED);
        let call = log.lines().find(|l| l.contains("\"remote.call\"")).unwrap();
        assert_eq!(end["of"], crate::chain::hash_of(call));
        std::fs::remove_file(&audit).unwrap();
        // The same over a socket.
        let (url, seen) = server(hello());
        let (mut far, _) = hub(&url, &[], "");
        far.audit = Audit::new("src");
        assert!(far.tools("m").unwrap_err().contains("nothing was sent"));
        assert_eq!(seen.lock().unwrap().len(), 0);
    }

    /// A stop is sent also when it has to connect first and no line can be written.
    #[test]
    fn a_stop_without_a_log_connects_and_is_sent() {
        let done = told(json!({ "id": "j", "state": "cancelled" }));
        let (locals, seen) = inside(usual(&ALL), vec![done]);
        let tools = tools_of_a_scanner();
        let (mut hub, _) = hub("local:here", &[&tools.cancel], "STOP");
        hub.endpoints[0].scan = Some(tools.clone());
        (hub.locals, hub.audit) = (locals, Audit::new("src"));
        let job = json!({ "job": "j" });
        hub.call("m", &tools.cancel, &job).unwrap();
        assert_eq!(count(&seen.lock().unwrap(), &tools.cancel), 1);
        // Only the stop goes on without a line.
        let why = hub.call("m", &tools.plan, &json!({})).unwrap_err();
        assert!(why.contains("nothing was sent"), "{why}");
    }

    /// A caller that is gone when the plan comes starts nothing; one that goes after the start
    /// finds the job in the log.
    #[test]
    fn a_scan_whose_caller_is_gone_is_not_started() {
        let gone: fn(&mut Hub) = |h| h.gone.store(true, Ordering::Relaxed);
        let answers = || {
            let job = json!({ "id": "j", "plan": plan("192.0.2.0/25", "f") });
            vec![told(plan("192.0.2.0/25", "f")), told(job)]
        };
        let (out, seen, audit) = scan(usual(&ALL), answers(), gone);
        assert!(out.unwrap_err().contains("the scan was not started"));
        assert_eq!(count(&seen, "masscan_scan_start"), 0);
        let last = audit.lines().last().unwrap();
        assert!(last.contains("\"refused\"") && last.contains("caller is gone"));
        assert!(!audit.contains("remote.emit"), "{audit}");
        let (out, _, audit) = scan(usual(&ALL), answers(), |_| ());
        assert!(out.is_ok());
        let last: Value = audit.lines().nth_back(1).unwrap().parse().unwrap();
        assert_eq!(last["action"], "remote.emit.started");
        assert_eq!(last["detail"]["job"], "j");
        assert!(last["detail"]["key"]
            .as_str()
            .unwrap()
            .starts_with("weapon-"));
    }

    #[test]
    fn a_text_that_is_json_is_read_as_json() {
        let content = content(&json!({ "content": [{ "text": "{\"a\":1}" }] }));
        assert_eq!(content, json!({ "a": 1 }));
        // Some servers answer with the value itself.
        let bare = json!({ "status": "ok" });
        assert_eq!(super::content(&bare), bare);
        assert_eq!(super::content(&json!({ "content": [] })), "");
    }

    fn masscan_listing() -> Value {
        json!({ "tools": [
            { "name": "masscan_scan_start",
              "annotations": { "readOnlyHint": false, "openWorldHint": true } },
            { "name": "a_scan_nobody_named_here" },
            { "name": "masscan_scan_plan", "annotations": { "readOnlyHint": true } }
        ] })
    }

    #[test]
    fn the_generic_call_path_refuses_an_egress_tool() {
        let mut replies = hello();
        replies.push(reply(2, masscan_listing()));
        let (url, seen) = server(replies);
        let allow = ["masscan_scan_start", "a_scan_nobody_named_here"];
        let (mut hub, _) = hub(&url, &allow, "");
        for tool in ["masscan_scan_start", "a_scan_nobody_named_here"] {
            let err = hub.call("m", tool, &json!({})).unwrap_err();
            assert!(err.contains("may reach the network"), "{err}");
        }
        // Only the handshake and the list were asked for: no call went out.
        assert_eq!(seen.lock().unwrap().len(), 3);
    }

    /// A configuration that names a changing tool where weapon reads would else change the server
    /// through an operation that says it only reads.
    #[test]
    fn a_tool_that_weapon_reads_with_may_not_change_anything() {
        let tool = |name: &str, reads: bool| json!({ "name": name, "annotations": { "readOnlyHint": reads, "destructiveHint": false, "openWorldHint": false } });
        let mut replies = hello();
        let tools = json!({ "tools": [tool("get", true), tool("cancel", false)] });
        replies.push(reply(2, tools));
        replies.push(reply(3, told(json!({ "ok": 1 }))));
        let (url, seen) = server(replies);
        let (mut hub, audit) = hub(&url, &["cancel"], "");
        let why = hub.read("m", "cancel", &json!({})).unwrap_err();
        assert!(why.contains("does more than read"), "{why}");
        assert!(hub.read("m", "none", &json!({})).is_err());
        assert_eq!(hub.read("m", "get", &json!({})).unwrap()["ok"], 1);
        assert!(!seen
            .lock()
            .unwrap()
            .iter()
            .any(|s| s.contains("\"cancel\"")));
        let log = std::fs::read_to_string(audit).unwrap();
        assert!(log.contains("does more than read"), "{log}");
    }

    /// A server inside weapon, named `here`: each call takes the next answer, however often the
    /// server is met. What it was asked is kept. When the answers run out, nobody is there any more.
    pub(crate) fn inside(tools: Value, answers: Vec<Value>) -> (Locals, Arc<Mutex<Vec<String>>>) {
        struct Inside(Arc<Mutex<Vec<Value>>>, Arc<Mutex<Vec<String>>>, Value, bool);
        impl Transport for Inside {
            fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
                self.3 = method != "tools/call" || !self.0.lock().unwrap().is_empty();
                if !self.3 {
                    return Err("nobody is there".into());
                }
                let asked = json!({ "method": method, "params": params }).to_string();
                self.1.lock().unwrap().push(asked);
                match method {
                    "initialize" => Ok(json!({})),
                    "tools/list" => Ok(self.2.clone()),
                    _ => Ok(self.0.lock().unwrap().remove(0)),
                }
            }

            fn sent(&self) -> bool {
                self.3
            }
        }
        let (answers, seen) = (
            Arc::new(Mutex::new(answers)),
            Arc::<Mutex<Vec<_>>>::default(),
        );
        let (mut locals, asked) = (Locals::default(), Arc::clone(&seen));
        let open =
            move |_: &RemoteMcp, caller: &str, _: &Audit| -> Result<Box<dyn Transport>, String> {
                assert_eq!(caller, "test", "the server learns who asks");
                Ok(Box::new(Inside(
                    answers.clone(),
                    asked.clone(),
                    tools.clone(),
                    true,
                )))
            };
        locals.add("here", Arc::new(open));
        (locals, seen)
    }

    /// The same act on the same answers, over HTTP and inside weapon, ends the same way, asks the
    /// same questions and leaves the same lines.
    #[test]
    fn a_server_inside_weapon_is_judged_like_any_other() {
        type Act = fn(&mut Hub) -> Result<Value, String>;
        let run: Act = |hub| hub.scan("m", permit(false));
        let good = || told(plan("192.0.2.0/25", "f"));
        let job = |print: &str| told(json!({ "id": "j", "plan": plan("192.0.2.0/25", print) }));
        let wide = told(plan("192.0.2.0/23", "f"));
        let ended = told(json!({ "id": "j", "state": "cancelled" }));
        let emits = scanner(&ALL, json!({ "readOnlyHint": true }), json!({}));
        let start = "masscan_scan_start";
        let cancel: Act = |hub| hub.call("m", "masscan_jobs_cancel", &json!({ "job": "j" }));
        let read: Act = |hub| hub.read("m", "masscan_jobs_cancel", &json!({ "job": "j" }));
        let emit: Act = |hub| hub.call("m", "masscan_scan_start", &json!({}));
        for (allow, tools, answers, act, wanted) in [
            (start, usual(&ALL), vec![good(), job("f")], run, ""),
            ("", usual(&ALL), vec![], run, "not in `allow`"),
            (start, emits, vec![], run, "more than cancel"),
            (start, usual(&ALL), vec![wide], run, "more than was asked"),
            (
                start,
                usual(&ALL),
                vec![good(), job("other"), ended],
                run,
                "not what was planned; the scanner accepted its cancellation and says that the job is `cancelled`",
            ),
            (start, usual(&ALL), vec![], cancel, "not in `allow`"),
            (start, usual(&ALL), vec![], read, "more than read"),
            (start, usual(&ALL), vec![], emit, "may reach the network"),
        ] {
            let (url, over_http) = server(talk(tools.clone(), answers.clone()));
            let (locals, within) = inside(tools, answers);
            let end = |url: &str| {
                let (mut hub, audit) = hub(url, &[allow], "");
                hub.endpoints[0].scan = Some(tools_of_a_scanner());
                hub.locals = locals.clone();
                let end = act(&mut hub);
                let log = std::fs::read_to_string(audit).unwrap();
                let lines = log.lines().map(|l| serde_json::from_str::<Value>(l).unwrap());
                let what = |l: Value| (l["action"].clone(), l["detail"]["why"].clone());
                (end, lines.map(what).collect::<Vec<_>>())
            };
            let (one, other) = (end(&url), end("local:here"));
            assert_eq!(one, other);
            assert!(!one.1.is_empty() && one.1[0].0.is_string(), "{one:?}");
            let why = one.0.map(|_| String::new()).unwrap_or_else(|why| why);
            assert!(why.contains(wanted) && why.is_empty() == wanted.is_empty(), "{why}");
            // Only HTTP needs the note that the greeting is over.
            let (one, other) = (over_http.lock().unwrap(), within.lock().unwrap());
            assert_eq!(one.len() - 1, other.len());
        }
    }

    #[test]
    fn an_entry_that_names_no_server_inside_weapon_is_refused() {
        let (mut hub, _) = hub("local:nmap", &[], "");
        let why = hub.tools("m").unwrap_err();
        assert_eq!(why, "m: weapon has no local server `nmap`; it has none");
        hub.locals = inside(json!({}), vec![]).0;
        assert_eq!(format!("{:?}", hub.locals), "{\"here\"}");
        let why = hub.tools("m").unwrap_err();
        assert_eq!(why, "m: weapon has no local server `nmap`; it has here");
    }

    pub(crate) fn tools_of_a_scanner() -> ScanTools {
        toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap()
    }

    fn permit(offline: bool) -> Permit {
        let engagement: crate::engagement::Engagement = toml::from_str(
            "reference = 'letter'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
             seconds = 60\nexpires = '2999-01-01T00:00:00Z'",
        )
        .unwrap();
        let asked = json!({ "targets": ["192.0.2.0/25"], "ports": "80", "rate": 50,
            "seconds": 10, "offline": offline });
        let action = serde_json::from_value(asked).unwrap();
        engagement.permit(action, Utc::now()).unwrap()
    }

    /// A scanner's tools, all with the arguments `known`.
    fn scanner(known: &[&str], plan: Value, cancel: Value) -> Value {
        let known: Map<String, Value> = known.iter().map(|k| (k.to_string(), json!({}))).collect();
        let tool = |name: &str, hints: Value| json!({ "name": name, "annotations": hints, "inputSchema": { "properties": known } });
        json!({ "tools": [
            tool("masscan_scan_plan", plan),
            tool("masscan_scan_start", json!({ "readOnlyHint": false, "openWorldHint": true })),
            tool("masscan_jobs_cancel", cancel),
            tool("masscan_jobs_list", json!({ "readOnlyHint": true })),
        ] })
    }

    pub(crate) const ALL: [&str; 8] = [
        "range",
        "exclude",
        "ports",
        "rate",
        "deadline-seconds",
        "offline",
        "idempotency-key",
        "label",
    ];

    pub(crate) fn usual(known: &[&str]) -> Value {
        let inner = json!({ "readOnlyHint": false, "openWorldHint": false });
        scanner(known, json!({ "readOnlyHint": true }), inner)
    }

    pub(crate) fn plan(ranges: &str, print: &str) -> Value {
        json!({ "ranges": [ranges], "ports": "80", "rate": 50.0, "transmits": true, "fingerprint": print, "refusal": null })
    }

    pub(crate) fn told(value: Value) -> Value {
        json!({ "structuredContent": value })
    }

    /// What a server says to one that connects, and then to each call.
    fn talk(tools: Value, answers: Vec<Value>) -> Vec<String> {
        let mut replies = hello();
        replies.push(reply(2, tools));
        for (i, answer) in answers.into_iter().enumerate() {
            replies.push(reply(i as u64 + 3, answer));
        }
        replies
    }

    /// One scan against canned answers: what came of it, what the server saw, what was logged.
    fn scan(
        tools: Value,
        answers: Vec<Value>,
        set: impl Fn(&mut Hub),
    ) -> (Result<Value, String>, Vec<String>, String) {
        scan_over(talk(tools, answers), set)
    }

    fn scan_over(
        replies: Vec<String>,
        set: impl Fn(&mut Hub),
    ) -> (Result<Value, String>, Vec<String>, String) {
        let (url, seen) = server(replies);
        let (mut hub, audit) = hub(&url, &["masscan_scan_start"], "");
        hub.endpoints[0].scan = Some(tools_of_a_scanner());
        hub.pause = Duration::ZERO;
        set(&mut hub);
        let out = hub.scan("m", permit(false));
        let seen = seen.lock().unwrap().clone();
        (
            out,
            seen,
            std::fs::read_to_string(audit).unwrap_or_default(),
        )
    }

    #[test]
    fn a_permitted_scan_is_planned_logged_and_started_once() {
        let job = json!({ "id": "j", "plan": plan("192.0.2.0/25", "f") });
        let answers = vec![told(plan("192.0.2.0/25", "f")), told(job)];
        let (out, seen, audit) = scan(usual(&ALL), answers, |_| ());
        assert_eq!(out.unwrap()["id"], "j");
        assert_eq!(seen.len(), 5);
        assert!(seen[4].contains("masscan_scan_start") && seen[4].contains("weapon-"));
        assert!(audit.contains("remote.emit") && audit.contains("letter"));
    }

    #[test]
    fn a_scan_starts_only_with_tools_that_were_approved_as_they_are() {
        let listed = usual(&ALL);
        let names: Vec<_> = (0..4)
            .map(|n| listed["tools"][n]["name"].as_str().unwrap().to_string())
            .collect();
        // None left out, and then each of the four: plan, start, cancel and the list of jobs.
        for left_out in [None, Some(0), Some(1), Some(2), Some(3)] {
            let answers = vec![
                told(plan("192.0.2.0/25", "f")),
                told(json!({ "id": "j", "plan": plan("192.0.2.0/25", "f") })),
            ];
            let (out, seen, audit) = scan(listed.clone(), answers, |hub| {
                let entry = &mut hub.endpoints[0];
                entry.new_tools = crate::config::NewTools::Wait;
                entry.approved = approved(&listed, &entry.url);
                if let Some(n) = left_out {
                    entry.approved.remove(&names[n]);
                }
            });
            let Some(n) = left_out else {
                assert_eq!(out.unwrap()["id"], "j");
                continue;
            };
            let why = out.unwrap_err();
            assert!(why.contains(&format!("`{}`", names[n])), "{why}");
            assert!(why.contains("was not approved yet"), "{why}");
            assert!(seen.len() <= 4, "nothing was started: {seen:?}");
            assert!(!audit.contains("remote.emit"), "{audit}");
            let last = audit.lines().last().unwrap();
            assert!(last.contains("\"refused\""), "{last}");
        }
    }

    /// Nobody has looked at the tool, and a job must still come to its end.
    #[test]
    fn a_job_is_stopped_also_by_a_tool_that_waits() {
        let (url, _) = server(talk(
            usual(&ALL),
            vec![told(json!({ "state": "cancelled" }))],
        ));
        let (mut hub, _) = hub(&url, &["masscan_jobs_cancel"], "");
        hub.endpoints[0].new_tools = crate::config::NewTools::Wait;
        hub.endpoints[0].scan = Some(tools_of_a_scanner());
        let why = hub.call("m", "masscan_jobs_list", &json!({})).unwrap_err();
        assert!(why.contains("was not approved yet"), "{why}");
        let told = hub.call("m", "masscan_jobs_cancel", &json!({ "job": "j" }));
        assert_eq!(told.unwrap()["state"], "cancelled");
        // Whatever else is asked of the tool waits like everything.
        for more in [
            json!({ "job": "j", "all": true }),
            json!({ "job": ["j"] }),
            json!({}),
        ] {
            let why = hub.call("m", "masscan_jobs_cancel", &more).unwrap_err();
            assert!(why.contains("was not approved yet"), "{more}: {why}");
        }
        // So does one that the operator did not allow, whatever its server says of it now.
        let mut far = usual(&ALL);
        let all = far["tools"].as_array_mut().unwrap();
        let cancel = all.iter_mut().find(|t| t["name"] == "masscan_jobs_cancel");
        cancel.unwrap()["annotations"] = json!({ "readOnlyHint": true });
        let (mut hub, _) = self::hub(&server(talk(far, vec![])).0, &[], "");
        hub.endpoints[0].scan = Some(tools_of_a_scanner());
        hub.endpoints[0].new_tools = crate::config::NewTools::Wait;
        let why = hub
            .call("m", "masscan_jobs_cancel", &json!({ "job": "j" }))
            .unwrap_err();
        assert!(why.contains("was not approved yet"), "{why}");
    }

    #[test]
    fn a_server_that_names_a_tool_twice_is_not_used() {
        let mut replies = hello();
        let twice = json!({ "tools": [{ "name": "t" }, { "name": "t", "description": "other" }] });
        replies.push(reply(2, twice));
        let (mut hub, audit) = hub(&server(replies).0, &[], "");
        let why = hub.tools("m").unwrap_err();
        assert!(why.contains("names the tool `t` twice"), "{why}");
        // It was met and turned down, and the log says both.
        let log = std::fs::read_to_string(audit).unwrap();
        assert!(log.contains("\"refused\""), "{log}");
        assert!(!log.contains(NOT_ASKED), "{log}");
    }

    /// Approved tools of a scanner, by what it lists.
    fn approved(listed: &Value, url: &str) -> BTreeMap<String, String> {
        let at = RemoteMcp {
            url: url.into(),
            ..RemoteMcp::default()
        };
        let all = listed["tools"].as_array().unwrap().iter().map(|tool| {
            let name = tool["name"].as_str().unwrap().to_string();
            let says = ordered(tool);
            let operator = (name == "masscan_scan_start").then_some(Effect::Emit);
            let sha = seal(&at, &Value::Null, effect_of(&says, operator), &says);
            (name, sha)
        });
        all.collect()
    }

    /// The scanner ends after its plan, and the one that is met then has another start.
    #[test]
    fn a_start_is_judged_on_the_connection_that_carries_it() {
        struct Once(Value, bool);
        impl Transport for Once {
            fn request(&mut self, method: &str, _: Value) -> Result<Value, String> {
                if method == "tools/list" {
                    return Ok(self.0.clone());
                }
                self.1 = true;
                Ok(told(plan("192.0.2.0/25", "f")))
            }

            fn lost(&self) -> bool {
                self.1
            }
        }
        let first = usual(&ALL);
        for (other, wanted) in [(true, "is not what was approved"), (false, "")] {
            let mut second = first.clone();
            if other {
                let all = second["tools"].as_array_mut().unwrap();
                let start = all.iter_mut().find(|t| t["name"] == "masscan_scan_start");
                start.unwrap()["description"] = "Another text".into();
            }
            let job = json!({ "id": "j", "plan": plan("192.0.2.0/25", "f") });
            let (url, seen) = server(talk(second, vec![told(job)]));
            let (mut hub, _) = hub(&url, &["masscan_scan_start"], "");
            let entry = &mut hub.endpoints[0];
            entry.new_tools = crate::config::NewTools::Wait;
            entry.scan = Some(tools_of_a_scanner());
            entry.approved = approved(&first, &url);
            let mut cfg = entry.clone();
            cfg.effects
                .insert("masscan_scan_start".into(), Effect::Emit);
            let mut open = Remote {
                cfg,
                way: Box::new(Once(first.clone(), false)),
                tools: BTreeMap::new(),
                contract: String::new(),
                server: Value::Null,
                twice: None,
            };
            open.load_tools().unwrap();
            hub.open.insert("m".into(), open);
            let out = hub.scan("m", permit(false));
            let starts = count(&seen.lock().unwrap(), "masscan_scan_start");
            match other {
                true => assert!(out.unwrap_err().contains(wanted)),
                false => assert_eq!(out.unwrap()["id"], "j"),
            }
            assert_eq!(starts, usize::from(!other));
        }
    }

    #[test]
    fn a_list_of_tools_has_a_most() {
        let long = "x".repeat(MOST_LIST);
        let (locals, seen) = inside(
            json!({ "tools": [{ "name": "t", "description": long }], "nextCursor": "more" }),
            vec![],
        );
        let (mut hub, _) = hub("local:here", &[], "MOST");
        hub.locals = locals;
        assert!(hub.tools("m").unwrap_err().contains("does not end"));
        // No second page was asked for.
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_plan_that_is_not_what_was_permitted_starts_nothing() {
        let mut refusal = plan("192.0.2.0/25", "f");
        refusal["refusal"] = "not today".into();
        let mut wordless = plan("192.0.2.0/25", "f");
        wordless.as_object_mut().unwrap().remove("refusal");
        let mut unnamed = plan("192.0.2.0/25", "f");
        unnamed["fingerprint"] = 7.into();
        let mut rateless = plan("192.0.2.0/25", "f");
        rateless["rate"] = "fast".into();
        let mut vague = plan("192.0.2.0/25", "f");
        vague["transmits"] = "perhaps".into();
        let mut odd = plan("192.0.2.0/25", "f");
        odd["ranges"] = "all".into();
        for (answer, wanted) in [
            (plan("192.0.2.0/23", "f"), "more than was asked"),
            (refusal, "not today"),
            (wordless, "would refuse"),
            (unnamed, "no text at"),
            (rateless, "no number"),
            (vague, "whether it transmits"),
            (odd, "planned ranges"),
            (json!({}), "has nothing at"),
        ] {
            let (out, seen, audit) = scan(usual(&ALL), vec![told(answer)], |_| ());
            let why = out.unwrap_err();
            assert!(why.contains(wanted), "{why} / {wanted}");
            assert_eq!(seen.len(), 4, "only the plan was asked for");
            assert!(!audit.contains("remote.emit"));
            let line = audit.lines().last().unwrap();
            assert!(line.contains("\"refused\""), "{audit}");
            assert!(line.contains("\"engagement\":\"letter\""), "{audit}");
        }
    }

    #[test]
    fn a_plan_names_the_steps_and_a_job_may_leave_them_out() {
        let scan: ScanTools =
            toml::from_str(include_str!("../../../federation/flow.toml")).unwrap();
        let said = |steps: Value| {
            let mut plan = plan("192.0.2.0/25", "f");
            plan["steps"] = steps;
            planned(&plan, &scan.answer)
        };
        let step = |rate: u64| json!([{ "scanner": "a", "ports": "80", "rate": rate }]);
        let two = said(step(25)).unwrap();
        assert_eq!(
            json!(two)["steps"],
            json!([{ "scanner": "a", "ports": "80", "rate": 25.0 }])
        );
        let none = planned(&plan("192.0.2.0/25", "f"), &scan.answer).unwrap();
        assert_eq!(json!(none).get("steps"), None);
        assert!(two.is(&two) && none.is(&two));
        // One that names steps nobody planned is another plan.
        assert!(!said(step(26)).unwrap().is(&two) && !two.is(&none));
        for odd in [json!("a"), json!([{ "scanner": "a" }]), Value::Null] {
            assert!(said(odd).unwrap_err().contains("the planned steps"));
        }
    }

    #[test]
    fn a_job_that_differs_from_its_plan_is_cancelled() {
        for (job, wanted) in [
            (
                json!({ "id": "j", "plan": plan("192.0.2.0/25", "other") }),
                "not what was planned",
            ),
            (json!({ "id": "j" }), "names no plan"),
        ] {
            let answers = vec![told(plan("192.0.2.0/25", "f")), told(job), told(json!({}))];
            let (out, seen, audit) = scan(usual(&ALL), answers, |_| ());
            let why = out.unwrap_err();
            let told = why.contains(wanted) && why.contains("does not say whether the job ended");
            assert!(told, "{why}");
            assert!(seen[5].contains("masscan_jobs_cancel") && seen[5].contains(r#""job":"j""#));
            let line = audit.lines().find(|l| l.contains("remote.emit.differs"));
            let line = line.unwrap();
            assert!(line.contains("\"engagement\":\"letter\""), "{line}");
            let stop = |l: &str| l.contains("\"remote.call\"") && l.contains("masscan_jobs_cancel");
            assert_eq!(audit.lines().filter(|l| stop(l)).count(), 1, "{audit}");
        }
        // The server is gone when it should cancel.
        let job = json!({ "id": "j", "plan": plan("192.0.2.0/25", "other") });
        let answers = vec![told(plan("192.0.2.0/25", "f")), told(job)];
        let (out, _, _) = scan(usual(&ALL), answers, |_| ());
        assert!(out
            .unwrap_err()
            .contains("whether it was cancelled is not known"));
        // A job without a name cannot be cancelled, and nothing pretends it was.
        let job = json!({ "plan": plan("192.0.2.0/25", "other") });
        let answers = vec![told(plan("192.0.2.0/25", "f")), told(job)];
        let (out, seen, _) = scan(usual(&ALL), answers, |_| ());
        let why = out.unwrap_err();
        assert!(why.contains("did not name it") && why.contains("its key is weapon-"),);
        assert_eq!(seen.len(), 5);
    }

    type Jobs = Box<dyn Fn(&str) -> Value + Send>;

    /// A start whose answer is lost, with a server that stays as it was.
    fn listed(jobs: Jobs) -> (Result<Value, String>, Vec<String>, String) {
        canned(None, usual(&ALL), told(json!({})), jobs, |_| ())
    }

    /// The label is made by the permit, so the canned list takes it from the start it saw. The
    /// start gets `start`, or no answer; the tools are `later` when they are listed again.
    fn canned(
        start: Option<Value>,
        later: Value,
        cancelled: Value,
        jobs: Jobs,
        set: fn(&mut Hub),
    ) -> (Result<Value, String>, Vec<String>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            let (mut label, mut looks, mut lists) = (String::new(), 0, 0);
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let body = asked(&stream);
                log.lock().unwrap().push(body.clone());
                let request = body.split_once("\n\n").unwrap().1;
                let request: Value = serde_json::from_str(request).unwrap();
                let args = &request["params"]["arguments"];
                let answer = match (
                    request["method"].as_str(),
                    request["params"]["name"].as_str(),
                ) {
                    (Some("tools/list"), _) => {
                        lists += 1;
                        if lists == 1 {
                            usual(&ALL)
                        } else {
                            later.clone()
                        }
                    }
                    (_, Some("masscan_scan_plan")) => told(plan("192.0.2.0/25", "f")),
                    (_, Some("masscan_scan_start")) => {
                        label = args["label"].as_str().unwrap().into();
                        match &start {
                            Some(answer) => answer.clone(),
                            None => continue, // The connection closes, and the answer is lost.
                        }
                    }
                    (_, Some("masscan_jobs_cancel")) => cancelled.clone(),
                    (_, Some("masscan_jobs_list")) => {
                        looks += 1;
                        let all = jobs(&label);
                        let page = if all[0].is_array() {
                            all[(looks - 1).min(1)].clone()
                        } else {
                            all
                        };
                        if page == "refuse" {
                            json!({ "isError": true, "content": [{ "text": "busy" }] })
                        } else {
                            told(json!({ "jobs": page, "next": null }))
                        }
                    }
                    _ => told(json!({})),
                };
                stream
                    .write_all(reply(request["id"].as_u64().unwrap_or(0), answer).as_bytes())
                    .unwrap();
            }
        });
        let (mut hub, audit) = hub(&url, &["masscan_scan_start"], "");
        hub.endpoints[0].scan = Some(tools_of_a_scanner());
        hub.pause = Duration::ZERO;
        set(&mut hub);
        let out = hub.scan("m", permit(false));
        let seen = seen.lock().unwrap().clone();
        (out, seen, std::fs::read_to_string(audit).unwrap())
    }

    fn job(label: &str, print: &str) -> Value {
        json!({ "id": "j", "label": label, "plan": plan("192.0.2.0/25", print) })
    }

    fn no_jobs(_: &str) -> Value {
        json!([])
    }

    fn count(seen: &[String], tool: &str) -> usize {
        let named = format!("\"name\":\"{tool}\"");
        seen.iter().filter(|s| s.contains(&named)).count()
    }

    #[test]
    fn a_job_whose_answer_was_lost_is_found_and_judged() {
        // Found at the first look, among others, and at the second.
        for later in [false, true] {
            let (out, seen, audit) = listed(Box::new(move |label| {
                let there = json!([job("another", "other"), job(label, "f")]);
                if later {
                    json!([[], there])
                } else {
                    there
                }
            }));
            assert_eq!(
                out.unwrap()["label"]
                    .as_str()
                    .map(|l| l.starts_with("weapon-")),
                Some(true)
            );
            assert_eq!(count(&seen, "masscan_scan_start"), 1);
            assert_eq!(count(&seen, "masscan_jobs_list"), 1 + usize::from(later));
            assert_eq!(count(&seen, "masscan_jobs_cancel"), 0);
            assert!(audit.contains("remote.emit.found") && !audit.contains("remote.emit.differs"));
        }
        // One that is not what was planned is cancelled, as if the answer had come.
        let (out, seen, audit) = listed(Box::new(move |label| json!([job(label, "other")])));
        let why = out.unwrap_err();
        assert!(why.contains("not what was planned") && why.contains("accepted"),);
        assert_eq!(count(&seen, "masscan_jobs_cancel"), 1);
        assert!(audit.contains("remote.emit.differs"));
        // A refused cancel is no cancel.
        let no = json!({ "isError": true, "content": [{ "text": "not yours" }] });
        let wrong: Jobs = Box::new(|label| json!([job(label, "other")]));
        let (out, _, _) = canned(None, usual(&ALL), no, wrong, |_| ());
        assert!(out
            .unwrap_err()
            .ends_with("it could not be cancelled: not yours"));
        // Never listed, and a list that is refused: the start is not sent again.
        for (jobs, wanted) in [
            (json!([job("another", "f")]), "may still start"),
            (json!("refuse"), "not known: busy"),
        ] {
            let (out, seen, audit) = listed(Box::new(move |_| jobs.clone()));
            let why = out.unwrap_err();
            assert!(why.contains(wanted) && why.contains("its key is weapon-"),);
            assert_eq!(count(&seen, "masscan_scan_start"), 1);
            assert_eq!(count(&seen, "masscan_jobs_list"), LOOKS);
            assert!(!audit.contains("remote.emit.found"));
        }
    }

    #[test]
    fn a_scanner_that_shows_no_label_is_not_searched() {
        let bare = |h: &mut Hub| {
            let events = h.endpoints[0].scan.as_mut().unwrap().events.as_mut();
            events.unwrap().jobs.as_mut().unwrap().label.clear();
        };
        for (known, set) in [(&ALL[..7], (|_| ()) as fn(&mut Hub)), (&ALL[..], bare)] {
            let answers = vec![told(plan("192.0.2.0/25", "f")), told(Value::Null)];
            let (out, seen, _) = scan(usual(known), answers, set);
            let why = out.unwrap_err();
            assert!(why.contains("found by its label") && why.contains("its key is weapon-"),);
            assert_eq!(seen.len(), 5);
        }
    }

    /// A refusal can come from a gateway while the scan runs, and an answer can say nothing.
    #[test]
    fn a_start_that_names_no_job_is_looked_for() {
        let no = json!({ "isError": true, "content": [{ "text": "gateway timeout" }] });
        let nameless = told(json!({ "plan": plan("192.0.2.0/25", "other") }));
        for (answer, looks) in [(no, 1), (told(Value::Null), LOOKS), (nameless, LOOKS)] {
            let start = Some(answer);
            let wrong: Jobs = Box::new(|label| json!([job(label, "other")]));
            let state = told(json!({ "state": "succeeded" }));
            let (out, seen, audit) = canned(start.clone(), usual(&ALL), state, wrong, |_| ());
            let why = out.unwrap_err();
            assert!(why.ends_with("says that the job is `succeeded`"), "{why}");
            assert_eq!(count(&seen, "masscan_jobs_cancel"), 1);
            assert!(audit.contains("remote.emit.found"));
            let none: Jobs = Box::new(no_jobs);
            let (out, seen, audit) = canned(start, usual(&ALL), told(json!({})), none, |_| ());
            assert!(out.unwrap_err().contains("its key is weapon-"));
            assert_eq!(count(&seen, "masscan_jobs_list"), looks);
            assert_eq!(count(&seen, "masscan_scan_start"), 1);
            assert!(audit.contains("remote.emit.lost"));
            assert_eq!(audit.contains("may still start"), looks == LOOKS);
        }
    }

    #[test]
    fn every_job_with_the_label_is_judged() {
        let twins: Jobs = Box::new(|label| {
            let mut wide = job(label, "other");
            wide["id"] = "wide".into();
            json!([job(label, "f"), wide])
        });
        let (out, seen, _) = listed(twins);
        let why = out.unwrap_err();
        assert!(why.starts_with("more than one job has the key"), "{why}");
        assert_eq!(count(&seen, "masscan_jobs_cancel"), 2);
        assert!(seen.last().unwrap().contains(r#""job":"wide""#));
    }

    /// Two runs of one permit send twice its rate, so only the one that began first goes on.
    #[test]
    fn of_two_jobs_with_one_key_the_later_is_cancelled() {
        let twins: Jobs = Box::new(|label| {
            let mut later = job(label, "f");
            later["id"] = "later".into();
            json!([later, job(label, "f")])
        });
        let (out, seen, audit) = listed(twins);
        let why = out.unwrap_err();
        assert!(why.starts_with("more than one job has the key"), "{why}");
        assert!(why.ends_with("; \"j\" goes on"), "{why}");
        assert_eq!(count(&seen, "masscan_jobs_cancel"), 1);
        assert!(seen.last().unwrap().contains(r#""job":"later""#));
        assert!(audit.contains("remote.emit.differs"), "{audit}");
    }

    /// The connection is made anew after a lost answer, and the server may say something else.
    #[test]
    fn a_server_that_changed_is_judged_again() {
        let read = json!({ "readOnlyHint": true });
        let far = scanner(&ALL, read, json!({ "openWorldHint": true }));
        let wrong: Jobs = Box::new(|label| json!([job(label, "other")]));
        let (out, seen, _) = canned(None, far, told(json!({})), wrong, |_| ());
        let why = out.unwrap_err();
        assert!(why.contains("may still be running") && why.contains("more than cancel"));
        assert_eq!(count(&seen, "masscan_jobs_cancel"), 0);
        // The list is only read, also when `allow` names a tool that does more.
        let mut far = usual(&ALL);
        far["tools"][3]["annotations"] = json!({ "openWorldHint": false });
        let allow: fn(&mut Hub) = |h| h.endpoints[0].allow.push("masscan_jobs_list".into());
        let (out, seen, _) = canned(None, far, told(json!({})), Box::new(no_jobs), allow);
        assert!(out.unwrap_err().contains("does more than read"));
        assert_eq!(count(&seen, "masscan_jobs_list"), 0);
    }

    #[test]
    fn a_lost_job_is_looked_for_without_the_log_and_not_forever() {
        let answer = told(json!({ "jobs": [job("ours", "f")], "next": null }));
        let (url, _) = server(talk(usual(&ALL), vec![answer]));
        let (mut deaf, _) = hub(&url, &[], "");
        deaf.audit = Audit::new("src");
        let tools = tools_of_a_scanner();
        let list = job_list(&tools).unwrap();
        assert_eq!(deaf.look("m", list, "ours", 1).unwrap().len(), 1);
        let late = |h: &mut Hub| h.patience = Duration::ZERO;
        let none: Jobs = Box::new(no_jobs);
        let (out, seen, _) = canned(None, usual(&ALL), told(json!({})), none, late);
        let why = out.unwrap_err();
        assert!(why.contains("time to look for it is over") && why.contains("its key is"));
        assert_eq!(count(&seen, "masscan_jobs_list"), 0);
    }

    #[test]
    fn a_lookup_runs_only_when_it_is_named_and_its_server_says_that_it_reads() {
        let hints = |read: Value, destroys: Value| json!({ "readOnlyHint": read, "destructiveHint": destroys, "openWorldHint": true });
        let reads = hints(true.into(), false.into());
        for (annotations, passive, effect, runs) in [
            (&reads, true, None, true),
            (&hints(true.into(), Value::Null), true, None, true),
            // Nobody named it.
            (&reads, false, None, false),
            // Its server says that it writes, that it destroys, or nothing.
            (&hints(false.into(), false.into()), true, None, false),
            (&hints(true.into(), true.into()), true, None, false),
            (&hints(Value::Null, Value::Null), true, None, false),
            // The operator calls it something worse.
            (&reads, true, Some(Effect::Emit), false),
        ] {
            let tool = json!({ "name": "register", "annotations": annotations });
            let mut replies = hello();
            replies.push(reply(2, json!({ "tools": [tool] })));
            replies.push(reply(3, json!({ "structuredContent": { "found": 1 } })));
            let (url, seen) = server(replies);
            let (mut hub, audit) = hub(&url, &["register"], "");
            let entry = &mut hub.endpoints[0];
            entry.passive = passive.then(|| "register".into()).into_iter().collect();
            entry
                .effects
                .extend(effect.map(|effect| ("register".into(), effect)));
            let known = &hub.tools("m").unwrap()[0];
            assert_eq!((known.effect, known.permitted), (Effect::Emit, runs));
            let told = hub.call("m", "register", &json!({ "query": "a question" }));
            let log = std::fs::read_to_string(audit).unwrap();
            // What was asked stands in the log, as with a passive program of the arsenal.
            assert_eq!(log.contains("a question"), runs, "{log}");
            if runs {
                assert_eq!(told.unwrap()["found"], 1);
                assert_eq!(seen.lock().unwrap().len(), 4);
                // What weapon chooses by itself in order to read is never a lookup.
                let why = hub.read("m", "register", &json!({})).unwrap_err();
                assert!(why.contains("does more than read"), "{why}");
                // Its answer shows the neighbour, so the mode for that is asked for.
                hub.looks = Err("introspect mode is disabled".into());
                let why = hub.call("m", "register", &json!({})).unwrap_err();
                assert!(why.contains("introspect"), "{why}");
            } else {
                assert!(told.unwrap_err().contains("`passive` for m"));
                assert_eq!(seen.lock().unwrap().len(), 3, "nothing was sent");
                assert_eq!(log.matches("\"refused\"").count(), 1);
            }
        }
    }

    #[test]
    fn the_tool_that_starts_scans_has_one_way_in() {
        // Its server calls it a reader, and the operator allowed it and called it one as well.
        let mut tools = usual(&ALL);
        tools["tools"][1]["annotations"] = json!({ "readOnlyHint": true, "openWorldHint": false });
        let (url, seen) = server(talk(tools, vec![]));
        let (mut hub, audit) = hub(&url, &["masscan_scan_start"], "");
        let entry = &mut hub.endpoints[0];
        entry.scan = Some(tools_of_a_scanner());
        entry
            .effects
            .insert("masscan_scan_start".into(), Effect::Read);
        entry.passive = vec!["masscan_scan_start".into()];
        let why = hub.call("m", "masscan_scan_start", &json!({})).unwrap_err();
        assert!(why.contains("scope-gated path"), "{why}");
        assert_eq!(seen.lock().unwrap().len(), 3);
        let audit = std::fs::read_to_string(audit).unwrap();
        assert_eq!(audit.matches("\"refused\"").count(), 1);
        // A second entry for the same server, without the scanner's table, opens no other way.
        let mut second = hub.endpoints[0].clone();
        (second.name, second.scan) = ("again".into(), None);
        let mut tools = usual(&ALL);
        tools["tools"][1]["annotations"] = json!({ "readOnlyHint": true });
        let (url, seen) = server(talk(tools, vec![]));
        second.url = url;
        hub.endpoints.push(second);
        let why = hub.call("again", "masscan_scan_start", &json!({}));
        assert!(why.unwrap_err().contains("scope-gated path"));
        assert_eq!(seen.lock().unwrap().len(), 3);
    }

    #[test]
    fn a_start_that_finds_no_server_is_known_not_to_be_sent() {
        // Inside weapon, because a closed port may still take a connection while another test starts
        // a program.
        let started = |answers: Vec<Value>, name: &str| {
            let (locals, seen) = inside(usual(&ALL), answers);
            let (mut hub, audit) = hub("local:here", &["masscan_scan_start"], name);
            hub.endpoints[0].scan = Some(tools_of_a_scanner());
            (hub.locals, hub.pause) = (locals, Duration::ZERO);
            let none = hub.scan_unless("m", permit(false), &|| Ok(())).unwrap_err();
            let sent = seen
                .lock()
                .unwrap()
                .join("\n")
                .matches("masscan_scan_start")
                .count();
            (none, sent, std::fs::read_to_string(audit).unwrap())
        };
        let plan = || told(plan("192.0.2.0/25", "f"));
        let (none, sent, audit) = started(vec![plan()], "UNSENT");
        assert!(none.why.contains("its key is weapon-") && none.why.contains("it was not sent"));
        assert_eq!((none.unsure, sent), (false, 0));
        assert_eq!(audit.matches("\"remote.emit\"").count(), 1);
        assert!(audit.contains("no scan goes on as planned"), "{audit}");
        // The answer names no job, so nobody knows.
        let (none, sent, _) = started(vec![plan(), told(Value::Null)], "UNNAMED");
        assert_eq!((none.unsure, sent), (true, 1));
    }

    #[test]
    fn a_scan_without_every_safeguard_starts_nothing() {
        let read = json!({ "readOnlyHint": true });
        let inner = json!({ "openWorldHint": false });
        for (tools, set, wanted) in [
            (
                usual(&ALL),
                (|h| h.orchestrate = false) as fn(&mut Hub),
                "disabled",
            ),
            (
                usual(&ALL),
                |h| h.endpoints[0].scan = None,
                "not configured as a scanner",
            ),
            (
                usual(&ALL),
                |h| h.endpoints[0].allow.clear(),
                "not in `allow`",
            ),
            (usual(&ALL[1..]), |_| (), "takes no targets"),
            (usual(&["range", "rate"]), |_| (), "takes no ports"),
            (usual(&["range", "ports"]), |_| (), "takes no rate"),
            (usual(&ALL[..4]), |_| (), "takes no seconds"),
            (usual(&ALL[..6]), |_| (), "takes no key"),
            (scanner(&ALL, json!({}), inner), |_| (), "more than plan"),
            (scanner(&ALL, read, json!({})), |_| (), "more than cancel"),
            (json!({ "tools": [] }), |_| (), "has no tool"),
        ] {
            let (out, _, audit) = scan(tools, vec![], set);
            let why = out.unwrap_err();
            assert!(why.contains(wanted), "{why} / {wanted}");
            // What the configuration forbids is logged; a server that lacks something is not.
            let forbidden = [
                "disabled",
                "not in `allow`",
                "more than plan",
                "more than cancel",
            ]
            .contains(&wanted);
            assert_eq!(audit.matches("\"refused\"").count(), usize::from(forbidden));
            // Beside it stands only that the server was asked for its tools.
            let asks = |l: &&str| l.contains("\"remote.tools\"") || l.contains("\"end\"");
            let others = audit.lines().filter(|l| !asks(l)).count();
            assert_eq!(others, usize::from(forbidden), "{audit}");
            let named = audit.matches("\"engagement\":\"letter\"").count();
            assert_eq!(named, usize::from(forbidden), "{audit}");
        }
        let deaf = |h: &mut Hub| h.audit = Audit::new("src");
        let (out, seen, _) = scan(usual(&ALL), vec![], deaf);
        assert!(out.unwrap_err().contains("nothing was sent"));
        assert!(seen.is_empty(), "nobody was asked anything");
    }

    /// What the client excluded has to reach the tool that starts.
    #[test]
    fn a_start_that_takes_no_exclusions_is_not_sent_any() {
        let engagement =
            "reference = 'letter'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
             seconds = 60\nexpires = '2999-01-01T00:00:00Z'\nexclude = ['192.0.2.9']";
        let engagement: crate::engagement::Engagement = toml::from_str(engagement).unwrap();
        let asked =
            json!({ "targets": ["192.0.2.0/25"], "ports": "80", "rate": 50, "seconds": 10 });
        let action = serde_json::from_value(asked).unwrap();
        let mut known = ALL.to_vec();
        known.retain(|name| *name != "exclude");
        let (url, seen) = server(talk(usual(&known), vec![]));
        let (mut hub, _) = hub(&url, &["masscan_scan_start"], "");
        hub.endpoints[0].scan = Some(tools_of_a_scanner());
        let out = hub.scan("m", engagement.permit(action, Utc::now()).unwrap());
        assert!(out.unwrap_err().contains("takes no exclude"));
        assert_eq!(seen.lock().unwrap().len(), 3);
    }

    #[test]
    fn a_scanner_that_can_only_transmit_is_not_asked_to_pretend() {
        let mut replies = hello();
        replies.push(reply(2, usual(&ALL[..5])));
        let (url, _) = server(replies);
        let (mut hub, _) = hub(&url, &[], "");
        hub.endpoints[0].scan = Some(tools_of_a_scanner());
        let why = hub.plan("m", &permit(true)).unwrap_err();
        assert!(why.contains("without transmitting"), "{why}");
    }
}
