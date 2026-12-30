//! A client for federated MCP servers over HTTP.
//!
//! Each neighbour stays its own process with its own licence, scope and policy;
//! weapon only calls the tools it publishes. What a tool does is its [`Effect`], read
//! from the contract its server publishes, never from its name. A tool that reads runs;
//! one that changes the server runs when the operator lists it in `allow`; one that may
//! reach the network runs only through [`Hub::scan`].

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::audit::Audit;
use crate::capability::Danger;
use crate::config::{Config, JobList, RemoteMcp, ScanAnswer, ScanTools};
use crate::engagement::{Permit, Planned};
use crate::library::hash;

const PROTOCOL_VERSION: &str = "2025-06-18";
/// The longest reply that is read, so a server cannot exhaust memory.
const MAX_REPLY: u64 = 16 * 1024 * 1024;
/// The most pages of a tool list that are read, so a repeated cursor ends.
const MAX_PAGES: usize = 50;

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

/// A tool a remote server publishes.
#[derive(Debug, Clone, Serialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub danger: Danger,
    pub effect: Effect,
    /// Whether weapon's configuration lets it run on the ordinary path.
    pub permitted: bool,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// Whoever can answer a tool call: the real servers, or a stand-in in a test.
pub trait Caller {
    /// The tool's danger, or why it may not be called.
    fn check(&mut self, remote: &str, tool: &str) -> Result<Danger, String>;
    /// Call the tool. Implementations must refuse what [`Caller::check`] refuses.
    fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String>;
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

/// Whether the ordinary path may call a tool of this effect.
fn runs(effect: Effect, allowed: bool) -> bool {
    effect == Effect::Read || effect == Effect::Change && allowed
}

/// What the server says the tool does. An absent `openWorldHint` means true in the MCP
/// specification, so a tool that says nothing counts as one that emits. The operator's
/// word fills that silence, and otherwise only raises the effect.
fn effect_of(tool: &Value, operator: Option<Effect>) -> Effect {
    let hint = |name: &str| tool["annotations"][name].as_bool();
    let said = match (hint("readOnlyHint"), hint("openWorldHint")) {
        (Some(true), _) => Some(Effect::Read),
        (_, Some(false)) => Some(Effect::Change),
        (None, None) => None,
        _ => Some(Effect::Emit),
    };
    said.max(operator).unwrap_or(Effect::Emit)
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
    agent: ureq::Agent,
    token: Option<String>,
    session: Option<String>,
    version: String,
    next_id: u64,
    tools: BTreeMap<String, Tool>,
    contract: String,
    /// Set when the server could not be reached or refused the connection's session.
    lost: bool,
}

impl Remote {
    fn connect(cfg: &RemoteMcp) -> Result<Self, String> {
        if !cfg.url.starts_with("http://") {
            return Err(format!(
                "{}: only http:// endpoints are supported",
                cfg.name
            ));
        }
        let token = if cfg.token_env.is_empty() {
            None
        } else {
            let missing = |_| format!("{}: {} is not set", cfg.name, cfg.token_env);
            Some(std::env::var(&cfg.token_env).map_err(missing)?)
        };
        let mut remote = Self {
            cfg: cfg.clone(),
            // A redirect would carry the token to another host.
            agent: ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(Duration::from_secs(cfg.timeout_seconds))
                .build(),
            token,
            session: None,
            version: PROTOCOL_VERSION.into(),
            next_id: 0,
            tools: BTreeMap::new(),
            contract: String::new(),
            lost: false,
        };
        remote.handshake()?;
        remote.load_tools()?;
        Ok(remote)
    }

    /// Refuses a server whose tools are not those the configuration names.
    fn pinned(&self) -> Result<(), String> {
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
        if let Some(version) = hello["protocolVersion"].as_str() {
            self.version = version.into();
        }
        self.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(())
    }

    fn load_tools(&mut self) -> Result<(), String> {
        let mut params = json!({});
        let mut all = Vec::new();
        for _ in 0..MAX_PAGES {
            let page = self.request("tools/list", params)?;
            for tool in page["tools"].as_array().into_iter().flatten() {
                let name = tool["name"].as_str().unwrap_or_default().to_string();
                let danger = danger_of(tool);
                // The operator named the tool that starts scans. What its server says of it
                // cannot open another way to it.
                let starts = self.cfg.scan.as_ref().is_some_and(|s| s.start == name);
                let operator = starts.then_some(Effect::Emit);
                let operator = operator.or(self.cfg.effects.get(&name).copied());
                let effect = effect_of(tool, operator);
                let allowed = self.cfg.allow.contains(&name);
                let entry = Tool {
                    description: tool["description"].as_str().unwrap_or_default().into(),
                    permitted: runs(effect, allowed),
                    input_schema: tool["inputSchema"].clone(),
                    danger,
                    effect,
                    name: name.clone(),
                };
                self.tools.insert(name, entry);
                all.push(ordered(tool).to_string());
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

    fn post(&mut self, body: &Value) -> Result<ureq::Response, String> {
        let mut request = self
            .agent
            .post(&self.cfg.url)
            .set("Accept", "application/json, text/event-stream")
            .set("MCP-Protocol-Version", &self.version);
        if let Some(session) = &self.session {
            request = request.set("Mcp-Session-Id", session);
        }
        if let Some(token) = &self.token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        let sent = request.send_json(body);
        self.lost = sent.is_err();
        let response = sent.map_err(|e| format!("{}: {e}", self.cfg.name))?;
        if let Some(session) = response.header("Mcp-Session-Id") {
            self.session = Some(session.into());
        }
        Ok(response)
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let response = self.post(&body)?;
        let stream = response.content_type() == "text/event-stream";
        let reply = read_reply(&mut response.into_reader(), id, stream)
            .map_err(|e| format!("{}: {method}: {e}", self.cfg.name))?;
        match reply.get("error") {
            Some(error) => Err(format!("{}: {method}: {error}", self.cfg.name)),
            None => Ok(reply["result"].clone()),
        }
    }

    fn tool(&self, tool: &str) -> Result<&Tool, String> {
        let missing = || format!("{} has no tool `{tool}`", self.cfg.name);
        self.tools.get(tool).ok_or_else(missing)
    }

    /// The danger of a tool the ordinary path may call, or why it may not.
    fn permitted(&self, tool: &str) -> Result<Danger, String> {
        match self.tool(tool)? {
            t if t.permitted => Ok(t.danger),
            t if t.effect == Effect::Emit => Err(format!(
                "`{tool}` may reach the network; it runs only through the scope-gated path, `weapon scan`"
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

    /// Send the call. Whether it may be sent was decided by the caller, in [`Hub`].
    fn send(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
        said(&self.ask(tool, args)?)
    }

    /// The server's answer as it came. An error here means that there was none.
    fn ask(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
        self.request("tools/call", json!({ "name": tool, "arguments": args }))
    }
}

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

/// The structured content of a tool result, else its text, parsed when it is JSON.
fn content(result: &Value) -> Value {
    if let Some(value) = result.get("structuredContent") {
        return value.clone();
    }
    let blocks = result["content"].as_array().into_iter().flatten();
    let text: Vec<&str> = blocks.filter_map(|b| b["text"].as_str()).collect();
    let text = text.join("\n");
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}

/// Read the reply to request `id` from a JSON body or an event stream.
fn read_reply(body: &mut dyn Read, id: u64, stream: bool) -> Result<Value, String> {
    let body = BufReader::new(body.take(MAX_REPLY));
    if !stream {
        return serde_json::from_reader(body).map_err(|e| e.to_string());
    }
    let mut data = String::new();
    for line in body.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if let Some(part) = line.strip_prefix("data:") {
            data.push_str(part.trim_start());
            data.push('\n');
        } else if line.is_empty() {
            // Progress and log messages share the stream with the reply.
            match serde_json::from_str::<Value>(&data) {
                Ok(message) if message["id"] == id => return Ok(message),
                _ => data.clear(),
            }
        }
    }
    Err("the stream ended without a reply".into())
}

/// Every configured server, connected when it is first used.
pub struct Hub {
    endpoints: Vec<RemoteMcp>,
    open: BTreeMap<String, Remote>,
    orchestrate: bool,
    audit: Audit,
    caller: String,
    /// How long to wait before a lost job is looked for again.
    pause: Duration,
}

/// How often a job is looked for whose start got no answer.
const LOOKS: usize = 3;

impl Hub {
    pub fn new(cfg: &Config, audit: Audit, caller: &str) -> Self {
        Self {
            endpoints: cfg.federation.clone(),
            open: BTreeMap::new(),
            orchestrate: cfg.modes.orchestrate,
            audit,
            caller: caller.into(),
            pause: Duration::from_secs(1),
        }
    }

    /// The connection to a server. One that failed is made anew, so that a server that was
    /// started again is asked, and its contract judged, again.
    fn remote(&mut self, name: &str) -> Result<&mut Remote, String> {
        self.open.retain(|_, remote| !remote.lost);
        if !self.open.contains_key(name) {
            let endpoint = self.endpoints.iter().find(|e| e.name == name);
            let endpoint = endpoint.ok_or_else(|| {
                let names = known(self.endpoints.iter().map(|e| &e.name));
                format!("no federated server `{name}`; {names} in `[[federation]]`")
            })?;
            let remote = Remote::connect(endpoint)?;
            self.judged(name, "", remote.pinned())?;
            self.open.insert(name.into(), remote);
        }
        Ok(self.open.get_mut(name).expect("inserted above"))
    }

    /// The tools a server publishes, with what weapon would let run.
    pub fn tools(&mut self, remote: &str) -> Result<Vec<Tool>, String> {
        Ok(self.remote(remote)?.tools.values().cloned().collect())
    }

    /// The hash of everything the server says about its tools.
    pub fn contract(&mut self, remote: &str) -> Result<String, String> {
        Ok(self.remote(remote)?.contract.clone())
    }

    /// Ask a scanner what it would do, and judge the answer. Nothing is started.
    pub fn plan(&mut self, remote: &str, permit: &Permit) -> Result<Planned, String> {
        let server = self.open_for_calls(remote)?;
        let tools = server.scanner()?;
        if server.tool(&tools.plan)?.effect != Effect::Read {
            let why = format!("`{}` does more than plan", tools.plan);
            return Err(self.refuse(remote, &tools.plan, why));
        }
        let args = server.scan_arguments(&tools, &tools.plan, permit)?;
        let detail = json!({ "remote": remote, "tool": tools.plan, "args": args });
        self.log("remote.call", detail)?;
        let answer = self.remote(remote)?.send(&tools.plan, &args)?;
        let plan = planned(&answer, &tools.answer)?;
        self.judged(remote, &tools.plan, permit.covers(&plan))?;
        match answer.pointer(&tools.answer.refusal) {
            Some(Value::Null) => Ok(plan),
            Some(Value::String(why)) => Err(format!("{remote} would refuse: {why}")),
            why => Err(format!("{remote} would refuse: {why:?}")),
        }
    }

    /// Run one permitted scan: the only path to a tool whose effect is [`Effect::Emit`]. The
    /// permit is spent. The scanner's own plan is judged before the start and again on the
    /// job it started, and a job that differs is cancelled. A start is never sent twice: when its
    /// answer is lost, the job is looked for by its label and judged the same way.
    pub fn scan(&mut self, remote: &str, permit: Permit) -> Result<Value, String> {
        let server = self.open_for_calls(remote)?;
        let tools = server.scanner()?;
        // A permit is for the targets. The operator still lists the tool.
        if !server.cfg.allow.contains(&tools.start) {
            let why = server.unlisted(&tools.start);
            return Err(self.refuse(remote, &tools.start, why));
        }
        if server.tool(&tools.cancel)?.effect == Effect::Emit {
            let why = format!("`{}` does more than cancel", tools.cancel);
            return Err(self.refuse(remote, &tools.cancel, why));
        }
        let args = server.scan_arguments(&tools, &tools.start, &permit)?;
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
        let plan = self.plan(remote, &permit)?;
        self.judged(remote, &tools.start, permit.in_time(Utc::now()))?;
        let detail = json!({
            "remote": remote, "tool": tools.start, "args": args, "plan": plan,
            "engagement": permit.reference(),
        });
        self.log("remote.emit", detail)?;
        let started = match self.remote(remote)?.ask(&tools.start, &args) {
            Ok(answer) => said(&answer)?,
            Err(why) => self.lost(remote, &tools, &args, permit.key(), &why)?,
        };
        let same = started
            .pointer(&tools.job_plan)
            .ok_or_else(|| "the job names no plan".to_string())
            .and_then(|p| planned(p, &tools.answer))
            .and_then(|p| {
                if p == plan {
                    Ok(())
                } else {
                    Err("the job is not what was planned".into())
                }
            });
        if let Err(why) = same {
            let job = started.pointer(&tools.job).cloned().unwrap_or_default();
            let ended = match job {
                Value::Null => Err("the scanner did not name it".into()),
                _ => self
                    .remote(remote)
                    .and_then(|s| s.send(&tools.cancel, &json!({ &tools.cancel_job: job }))),
            };
            let ended = ended.map_or_else(
                |e| {
                    let key = permit.key();
                    format!("it could not be cancelled and may be running, its key is {key}: {e}")
                },
                |_| "the scanner accepted its cancellation".into(),
            );
            let detail = json!({ "remote": remote, "job": job, "why": why, "end": ended });
            self.audit
                .record("remote.emit.stopped", &self.caller, detail);
            return Err(format!("{why}; {ended}"));
        }
        Ok(started)
    }

    /// The job of a start that got no answer: `why` tells what happened instead.
    fn lost(
        &mut self,
        remote: &str,
        tools: &ScanTools,
        args: &Value,
        key: &str,
        why: &str,
    ) -> Result<Value, String> {
        let list = tools.events.as_ref().and_then(|e| e.jobs.as_ref());
        let list =
            list.filter(|l| !l.label.is_empty() && args.get(&tools.arguments.label).is_some());
        let found = match list {
            Some(list) => self.look(remote, list, key),
            None => Err("the configuration does not say how a job is found by its label".into()),
        };
        let nothing = match found {
            Ok(Some(job)) => {
                let detail =
                    json!({ "remote": remote, "job": job.pointer(&tools.job), "why": why });
                self.audit.record("remote.emit.found", &self.caller, detail);
                return Ok(job);
            }
            Ok(None) => "the scanner lists no such job yet, and it may still start".into(),
            Err(e) => format!("whether it started is not known: {e}"),
        };
        Err(format!("{why}; {nothing}; its key is {key}"))
    }

    /// Look for the job with `label`, more than once: the scanner may be starting again, or it
    /// may not have come to the request yet.
    fn look(&mut self, remote: &str, list: &JobList, label: &str) -> Result<Option<Value>, String> {
        let mut found = Ok(None);
        for look in 0..LOOKS {
            if look > 0 {
                std::thread::sleep(self.pause);
            }
            found = crate::jobs::labelled(self, remote, list, label);
            if matches!(found, Ok(Some(_))) {
                break;
            }
        }
        found
    }

    /// What cannot be recorded is not sent.
    fn log(&self, action: &str, detail: Value) -> Result<(), String> {
        self.audit
            .write(action, &self.caller, detail)
            .map_err(|e| format!("nothing was sent, the audit log cannot be written: {e}"))
    }

    /// Record that a tool is not asked, and give back why.
    fn refuse(&self, remote: &str, tool: &str, why: impl Into<String>) -> String {
        let detail = json!({ "remote": remote, "tool": tool });
        self.audit.refuse("remote.call", &self.caller, detail, why)
    }

    /// A judgement as it is; one that forbids the tool is recorded.
    fn judged<T>(&self, remote: &str, tool: &str, said: Result<T, String>) -> Result<T, String> {
        said.map_err(|why| self.refuse(remote, tool, why))
    }

    fn open_for_calls(&mut self, remote: &str) -> Result<&mut Remote, String> {
        if !self.orchestrate {
            return Err(self.refuse(remote, "", "orchestrate mode is disabled"));
        }
        self.remote(remote)
    }
}

impl Caller for Hub {
    fn check(&mut self, remote: &str, tool: &str) -> Result<Danger, String> {
        let judged = self.open_for_calls(remote)?.permitted(tool);
        self.judged(remote, tool, judged)
    }

    fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
        self.check(remote, tool)?;
        let detail = json!({ "remote": remote, "tool": tool, "args": args });
        self.log("remote.call", detail)?;
        let empty = Value::Object(Map::new());
        let args = if args.is_null() { &empty } else { args };
        self.remote(remote)?.send(tool, args)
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
        ] as [(&Value, _, _); 6]
        {
            assert_eq!(effect_of(tool, operator), wanted, "{tool} {operator:?}");
        }
    }

    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Answers each request with the next canned reply and keeps what it was sent.
    pub(crate) fn server(replies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for reply in replies {
                let (mut stream, _) = listener.accept().unwrap();
                log.lock().unwrap().push(asked(&stream));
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

    #[test]
    fn replies_are_read_from_streams_and_bodies() {
        let stream = "event: message\ndata: {\"method\":\"progress\"}\n\n\
                      data: {\"id\":7,\ndata: \"result\":1}\n\n";
        assert_eq!(
            read_reply(&mut stream.as_bytes(), 7, true).unwrap()["result"],
            1
        );
        assert!(read_reply(&mut stream.as_bytes(), 8, true)
            .unwrap_err()
            .contains("without a reply"));
        assert!(read_reply(&mut &b"\xff\n"[..], 7, true).is_err());
        assert!(read_reply(&mut &b"no"[..], 7, false).is_err());
        assert_eq!(
            content(&json!({ "content": [{ "text": "{\"a\":1}" }] })),
            json!({ "a": 1 })
        );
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
            let told = why.contains(wanted) && why.contains("accepted its cancellation");
            assert!(told, "{why}");
            assert!(seen[5].contains("masscan_jobs_cancel") && seen[5].contains(r#""job":"j""#));
            assert!(audit.contains("remote.emit.stopped"));
        }
        // The server is gone when it should cancel.
        let job = json!({ "id": "j", "plan": plan("192.0.2.0/25", "other") });
        let answers = vec![told(plan("192.0.2.0/25", "f")), told(job)];
        let (out, _, _) = scan(usual(&ALL), answers, |_| ());
        assert!(out.unwrap_err().contains("could not be cancelled"));
        // A job without a name cannot be cancelled, and nothing pretends it was.
        let job = json!({ "plan": plan("192.0.2.0/25", "other") });
        let answers = vec![told(plan("192.0.2.0/25", "f")), told(job)];
        let (out, seen, _) = scan(usual(&ALL), answers, |_| ());
        let why = out.unwrap_err();
        assert!(why.contains("did not name it") && why.contains("its key is weapon-"),);
        assert_eq!(seen.len(), 5);
    }

    /// The label is made by the permit, so the canned list takes it from the start it saw.
    fn listed(
        jobs: Box<dyn Fn(&str) -> Value + Send>,
    ) -> (Result<Value, String>, Vec<String>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            let (mut label, mut looks) = (String::new(), 0);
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
                    (Some("tools/list"), _) => usual(&ALL),
                    (_, Some("masscan_scan_plan")) => told(plan("192.0.2.0/25", "f")),
                    (_, Some("masscan_scan_start")) => {
                        label = args["label"].as_str().unwrap().into();
                        continue; // The connection closes, and the answer is lost.
                    }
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
        let out = hub.scan("m", permit(false));
        let seen = seen.lock().unwrap().clone();
        (out, seen, std::fs::read_to_string(audit).unwrap())
    }

    #[test]
    fn a_job_whose_answer_was_lost_is_found_and_judged() {
        let job = |label: &str, print: &str| json!({ "id": "j", "label": label, "plan": plan("192.0.2.0/25", print) });
        let count = |seen: &[String], tool: &str| {
            seen.iter()
                .filter(|s| s.contains(&format!("\"{tool}\"")))
                .count()
        };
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
            assert_eq!(count(&seen[3..], "masscan_scan_start"), 1);
            assert_eq!(count(&seen, "masscan_jobs_list"), 1 + usize::from(later));
            assert_eq!(count(&seen, "masscan_jobs_cancel"), 0);
            assert!(audit.contains("remote.emit.found") && !audit.contains("remote.emit.stopped"));
        }
        // One that is not what was planned is cancelled, as if the answer had come.
        let (out, seen, audit) = listed(Box::new(move |label| json!([job(label, "other")])));
        let why = out.unwrap_err();
        assert!(why.contains("not what was planned") && why.contains("accepted"),);
        assert_eq!(count(&seen, "masscan_jobs_cancel"), 1);
        assert!(audit.contains("remote.emit.stopped"));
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
            let answers = vec![told(plan("192.0.2.0/25", "f"))];
            let (out, seen, _) = scan(usual(known), answers, set);
            let why = out.unwrap_err();
            assert!(why.contains("found by its label") && why.contains("its key is weapon-"),);
            assert_eq!(seen.len(), 4);
        }
    }

    #[test]
    fn a_start_the_scanner_refuses_is_not_looked_for() {
        let no = json!({ "isError": true, "content": [{ "text": "scope_denied" }] });
        let (out, seen, _) = scan(
            usual(&ALL),
            vec![told(plan("192.0.2.0/25", "f")), no],
            |_| (),
        );
        assert_eq!(out.unwrap_err(), "scope_denied");
        assert_eq!(seen.len(), 5);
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
        let why = hub.call("m", "masscan_scan_start", &json!({})).unwrap_err();
        assert!(why.contains("scope-gated path"), "{why}");
        assert_eq!(seen.lock().unwrap().len(), 3);
        let audit = std::fs::read_to_string(audit).unwrap();
        assert_eq!(audit.matches("\"refused\"").count(), 1);
    }

    #[test]
    fn a_lost_answer_is_not_sent_again_and_names_the_run() {
        let (out, seen, audit) = scan(usual(&ALL), vec![told(plan("192.0.2.0/25", "f"))], |_| ());
        assert!(out.unwrap_err().contains("its key is weapon-"));
        assert_eq!(seen.len(), 4);
        assert_eq!(audit.matches("remote.emit").count(), 1);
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
            assert_eq!(audit.lines().count(), usize::from(forbidden), "{audit}");
        }
        let deaf = |h: &mut Hub| h.audit = Audit::new("src");
        let (out, seen, _) = scan(usual(&ALL), vec![], deaf);
        assert!(out.unwrap_err().contains("nothing was sent"));
        assert_eq!(seen.len(), 3, "not even the plan was asked for");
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
