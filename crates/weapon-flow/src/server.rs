//! A program of the arsenal behind the interface of a federated scanner.
//!
//! [`Server`] answers `initialize`, `tools/list` and `tools/call` as an MCP server does, inside this
//! process. Its tools stand in a table such as `federation/nmap.toml`, so whatever weapon can do with
//! a scanner it can do with this one, and nothing outside this file knows that it is a program of
//! this machine. The gate is asked for every plan and start, and again by the keeper and the guard.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::{TimeDelta, Utc};
use rustix::io::Errno;
use rustix::process::{test_kill_process_group, Pid};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use weapon_arsenal::{clear, Asked, Door, Limits, Mode, Plan, Tool};
use weapon_core::audit::{After, Audit, Ending};
use weapon_core::config::Step;
use weapon_core::engagement::Action;
use weapon_core::transport::Transport;
use weapon_core::Config;

use crate::store::{Job, Request, State, Store};
use crate::turn::end_left;
use crate::{ask, flow};

/// The longest that events are waited for, and that a stop waits for the end.
const LONGEST_WAIT: u64 = 10_000;
const STOPPING: Duration = Duration::from_secs(3);
const LOOK: Duration = Duration::from_millis(100);
/// The most jobs or records of one page.
const MOST: usize = 500;

/// How weapon starts itself again: the program, the arguments that name the configuration, and the
/// environment.
#[derive(Debug, Clone)]
pub struct Again {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub vars: Vec<(OsString, OsString)>,
    /// How many records a job had when they were counted, and the cursor behind the last of them. A
    /// server is made for every connection, and a job can be long.
    pub counted: Arc<Mutex<BTreeMap<String, (u64, u64)>>>,
}

/// What the keeper of a job is told besides the run itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keeping {
    pub caller: String,
    pub label: Option<String>,
    /// [`fingerprint`] of the configuration of the one that asks. The keeper reads its own.
    pub config: String,
    /// The one that asked waits for the events itself, so no job is made ([`crate::lookup`]).
    #[serde(default)]
    pub waits: bool,
    /// By which way the values of a local program came ([`crate::local`]).
    #[serde(default)]
    pub door: Door,
}

impl Again {
    /// weapon once more, for the caller that `keeping` names. What it runs is added by the one that asks.
    pub(crate) fn command(&self, keeping: &Keeping) -> Command {
        let mut command = Command::new(&self.program);
        command.env_clear().envs(self.vars.iter().cloned());
        command.args(&self.args);
        command.args(["--kept", &json!(keeping).to_string()]);
        command
    }
}

/// The hash of a configuration. Its tokens are never written, so they are not in it: others see the hash in the list of
/// processes, that of a short token could be reversed, and no run depends on one.
pub fn fingerprint(cfg: &Config) -> String {
    let mut cfg = cfg.clone();
    // One process has it as it was typed, and one that weapon starts gets the whole path.
    cfg.root = std::path::absolute(&cfg.root).unwrap_or(cfg.root);
    hash(&json!(cfg))
}

pub(crate) fn hash(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string()))
}

/// The folder of the jobs, beside the audit log and named after it: two configurations that share a
/// log share the jobs, and two logs in one folder have jobs of their own.
pub fn jobs(cfg: &Config) -> Store {
    let mut name = cfg.audit_log.file_name().unwrap_or_default().to_os_string();
    name.push(".jobs");
    Store::new(cfg.audit_log.with_file_name(name))
}

/// What a run will do, in the words of a scanner's plan.
pub fn planned(plan: &Plan, limits: Option<&Limits>) -> Value {
    json!({
        "ranges": plan.networks,
        "ports": limits.map(|l| &l.ports),
        "rate": limits.map(|l| l.rate),
        "seconds": limits.map(|l| l.seconds),
        "transmits": plan.mode == Mode::Active,
        "argv": plan.argv,
        "fingerprint": hash(&json!([plan.program, plan.argv, limits.map(|l| l.seconds)])),
        "refusal": null,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Scan {
    range: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    ports: String,
    rate: u64,
    deadline_seconds: u64,
    idempotency_key: Option<String>,
}

impl Scan {
    fn asked(&self, id: &str) -> Asked {
        Asked {
            tool: id.into(),
            target: self.range.join(","),
            limits: Some(Limits {
                ports: self.ports.clone(),
                rate: self.rate,
                seconds: self.deadline_seconds,
                exclude: self.exclude.clone(),
            }),
            given: None,
        }
    }

    fn action(&self) -> Action {
        Action {
            targets: self.range.clone(),
            exclude: self.exclude.clone(),
            ports: self.ports.clone(),
            rate: self.rate,
            seconds: self.deadline_seconds,
            offline: false,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    job: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    after: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Events {
    job: String,
    #[serde(default)]
    after: u64,
    limit: Option<usize>,
    #[serde(default)]
    wait_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Results {
    job: String,
    #[serde(default)]
    offset: u64,
    limit: Option<usize>,
}

/// What a tool does, for its hints.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    Read,
    Change,
    Emit,
}

/// The end of the tool's name, what it does, in words, the arguments it needs and may take, and
/// what answers.
struct Entry {
    name: &'static str,
    does: Does,
    about: &'static str,
    needs: &'static [&'static str],
    takes: &'static [&'static str],
    run: fn(&mut Server, Value) -> Result<Value, String>,
}

const SCAN: &[&str] = &["range", "ports", "rate", "deadline-seconds"];
const MAY: &[&str] = &["exclude", "idempotency-key"];

const ENTRIES: [Entry; 7] = [
    Entry {
        name: "scan_plan",
        does: Does::Read,
        about: "What a scan would do. Nothing is started",
        needs: SCAN,
        takes: MAY,
        run: |s, input| s.plan(&read(input)?),
    },
    Entry {
        name: "scan_start",
        does: Does::Emit,
        about: "Start a scan as a job. The same key gives the same job",
        needs: SCAN,
        takes: MAY,
        run: |s, input| s.start(&read(input)?),
    },
    Entry {
        name: "jobs_list",
        does: Does::Read,
        about: "The jobs, the newest first",
        needs: &[],
        takes: &["after", "limit"],
        run: |s, input| s.list(&read(input)?),
    },
    Entry {
        name: "jobs_get",
        does: Does::Read,
        about: "One job: its state, its plan and how many records it has",
        needs: &["job"],
        takes: &[],
        run: |s, input| s.told(&s.job(&read::<Named>(input)?.job)?),
    },
    Entry {
        name: "jobs_events",
        does: Does::Read,
        about: "What a job told after a cursor. The texts are untrusted",
        needs: &["job"],
        takes: &["after", "limit", "wait-ms"],
        run: |s, input| s.events(&read(input)?),
    },
    Entry {
        name: "jobs_results",
        does: Does::Read,
        about: "The open ports that a job found. The texts are untrusted",
        needs: &["job"],
        takes: &["offset", "limit"],
        run: |s, input| s.results(&read(input)?),
    },
    Entry {
        name: "jobs_cancel",
        does: Does::Change,
        about: "Ask for the end of a job and wait some seconds for it",
        needs: &["job"],
        takes: &[],
        run: |s, input| s.cancel(&read::<Named>(input)?.job),
    },
];

fn read<T: DeserializeOwned>(input: Value) -> Result<T, String> {
    serde_json::from_value(input).map_err(|e| format!("the arguments: {e}"))
}

fn schema(name: &str) -> Value {
    match name {
        "range" | "exclude" => json!({ "type": "array", "items": { "type": "string" } }),
        "rate" | "deadline-seconds" | "limit" => json!({ "type": "integer", "minimum": 1 }),
        "offset" | "wait-ms" => json!({ "type": "integer", "minimum": 0 }),
        // The cursor of events is a number, that of the list a job.
        "after" => json!({ "type": ["integer", "string"], "minimum": 0 }),
        _ => json!({ "type": "string" }),
    }
}

impl Entry {
    fn published(&self, what: &What) -> Value {
        let all = self.needs.iter().chain(self.takes);
        let properties: BTreeMap<_, _> = all.map(|name| (name, schema(name))).collect();
        json!({
            "name": format!("{}_{}", what.id(), self.name),
            "description": format!("{}: {}. {}.", what.id(), what.about(), self.about),
            "inputSchema": {
                "type": "object", "properties": properties, "required": self.needs,
                "additionalProperties": false,
            },
            "annotations": {
                "readOnlyHint": self.does == Does::Read,
                "destructiveHint": false,
                "openWorldHint": self.does == Does::Emit,
            },
        })
    }
}

/// What stands behind the interface.
#[derive(Debug)]
pub enum What {
    /// One active program of the arsenal.
    Program(&'static Tool),
    /// Scanners in a line, by the name that the configuration gives the flow.
    Flow { name: String, steps: Vec<Step> },
}

impl What {
    /// How the names of its tools begin.
    fn id(&self) -> &str {
        match self {
            Self::Program(tool) => tool.id,
            Self::Flow { .. } => "flow",
        }
    }

    fn about(&self) -> &str {
        match self {
            Self::Program(tool) => tool.about,
            Self::Flow { .. } => {
                "Scanners in a line, each looking at the hosts the one before found"
            }
        }
    }

    /// The name its jobs carry, and where.
    fn mark(&self) -> (&str, &str) {
        match self {
            Self::Program(tool) => ("tool", tool.id),
            Self::Flow { name, .. } => ("flow", name),
        }
    }

    /// What the log calls the end of its jobs.
    fn log(&self) -> After {
        match self {
            Self::Program(_) => After::Arsenal,
            Self::Flow { .. } => After::Flow,
        }
    }

    fn owns(&self, request: &Request) -> bool {
        let (place, name) = self.mark();
        request.asked[place] == name
    }
}

/// One of them as a scanner.
#[derive(Debug)]
pub struct Server {
    what: What,
    cfg: Config,
    caller: String,
    again: Again,
    /// That of the one that asks: what is told to stop there starts nothing here.
    audit: Audit,
    /// Where the next page of a job's records begins: its offset, and the cursor of its events.
    places: BTreeMap<String, (u64, u64)>,
}

impl Server {
    pub fn new(what: What, cfg: Config, caller: &str, again: Again, audit: Audit) -> Self {
        Self {
            what,
            cfg,
            caller: caller.into(),
            again,
            audit,
            places: BTreeMap::new(),
        }
    }

    /// Answer one request. Blocks as long as its tool does.
    fn answer(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "initialize" => Ok(json!({
                "protocolVersion": params["protocolVersion"],
                "capabilities": { "tools": {} },
                "serverInfo": { "name": self.what.mark().1, "version": env!("CARGO_PKG_VERSION") },
            })),
            "tools/list" => {
                let tools: Vec<_> = ENTRIES.iter().map(|e| e.published(&self.what)).collect();
                Ok(json!({ "tools": tools }))
            }
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                let known = name.strip_prefix(self.what.id());
                let known = known.and_then(|name| name.strip_prefix('_'));
                let entry = ENTRIES.iter().find(|e| Some(e.name) == known);
                let entry = entry.ok_or_else(|| format!("no tool `{name}`"))?;
                Ok(match (entry.run)(self, params["arguments"].clone()) {
                    Ok(told) => json!({ "structuredContent": told }),
                    Err(why) => {
                        json!({ "isError": true, "content": [{ "type": "text", "text": why }] })
                    }
                })
            }
            _ => Err(format!("no method `{method}`")),
        }
    }

    fn plan(&self, scan: &Scan) -> Result<Value, String> {
        let tool = match &self.what {
            What::Program(tool) => tool,
            What::Flow { name, steps } => {
                return flow::plan(
                    &self.cfg,
                    &self.audit,
                    &self.caller,
                    name,
                    steps,
                    &scan.action(),
                )
            }
        };
        let asked = scan.asked(tool.id);
        let (audit, vars) = (self.audit.clone(), self.again.vars.clone());
        let cleared = clear(&self.cfg, audit, &self.caller, &asked, Utc::now(), vars)?;
        Ok(planned(cleared.plan(), asked.limits.as_ref()))
    }

    /// What the keeper is asked for. All of it was read as what it is, so nothing is taken for an
    /// option.
    fn again(&self, scan: &Scan) -> Vec<String> {
        let tool = match &self.what {
            What::Program(tool) => tool,
            What::Flow { name, .. } => {
                let action = json!(scan.action()).to_string();
                return vec!["scan".into(), "--".into(), name.clone(), action];
            }
        };
        let asked = scan.asked(tool.id);
        let mut args = vec!["arsenal".into(), "run".into(), asked.tool, asked.target];
        args.push(format!("--ports={}", scan.ports));
        args.push(format!("--rate={}", scan.rate));
        args.push(format!("--seconds={}", scan.deadline_seconds));
        args.extend(scan.exclude.iter().map(|e| format!("--exclude={e}")));
        args
    }

    fn start(&self, scan: &Scan) -> Result<Value, String> {
        let plan = self.plan(scan)?;
        if let Some(key) = &scan.idempotency_key {
            // One that is deleted meanwhile is left out as well.
            let asked = |job: Job| job.request().ok().map(|request| (job, request));
            for (job, request) in self.jobs()?.into_iter().filter_map(asked) {
                if request.label.as_ref() == Some(key) {
                    return match request.plan == plan {
                        true => self.told(&job),
                        false => Err(format!("the job {} has this key and another plan", job.id)),
                    };
                }
            }
        }
        self.forget();
        let keeping = Keeping {
            caller: self.caller.clone(),
            label: scan.idempotency_key.clone(),
            config: fingerprint(&self.cfg),
            waits: false,
            door: Door::Hand,
        };
        let mut keeper = self.again.command(&keeping);
        keeper.args(self.again(scan));
        self.told(&self.job(&ask(keeper, &self.audit)?)?)
    }

    /// Delete the jobs that are older than the setting allows, each after a line in the log. A scan is not
    /// held up by one that cannot be deleted.
    fn forget(&self) {
        let Some(days) = self.cfg.keep_jobs_days else {
            return;
        };
        let audit = &self.audit;
        let before = Utc::now() - TimeDelta::days(days.get().into());
        let forget = |job: &Job| {
            let detail = json!({ "job": job.id, "days": days });
            let logged = audit.write("jobs.forget", &self.caller, detail);
            logged.map_err(|e| format!("the audit log: {e}"))?;
            job.forget()
        };
        // Another start may be deleting them too.
        let there = |job: &&Job| job.is_there();
        let old = jobs(&self.cfg).old(before, settled);
        let told = old.map_or_else(
            |e| vec![Err(e)],
            |old| old.iter().filter(there).map(forget).collect(),
        );
        for why in told.into_iter().filter_map(Result::err) {
            audit.record("jobs.forget", &self.caller, json!({ "why": why }));
        }
    }

    /// The jobs of this program, the newest first. One that cannot be read is left out here, and
    /// says why when it is asked for by its id.
    fn jobs(&self) -> Result<Vec<Job>, String> {
        let ours = |job: &Job| job.request().is_ok_and(|r| self.what.owns(&r));
        let jobs = jobs(&self.cfg).jobs()?;
        Ok(jobs.into_iter().filter(ours).collect())
    }

    fn job(&self, id: &str) -> Result<Job, String> {
        let job = jobs(&self.cfg).job(id)?;
        match self.what.owns(&job.request()?) {
            true => Ok(job),
            false => Err(format!("`{id}` is no job of {}", self.what.mark().1)),
        }
    }

    fn told(&self, job: &Job) -> Result<Value, String> {
        // The state first: an end that comes after it is told the next time.
        let (state, request) = (job.state()?, job.request()?);
        let end = job.end()?.unwrap_or_default();
        let found = match end["found"].as_u64() {
            Some(found) => found,
            None => self.count(job)?,
        };
        Ok(json!({
            "id": job.id,
            "state": state,
            "partial": partial(state),
            "reason": reason(state, &end),
            "stopping": state == State::Running && job.asked_to_stop(),
            "created": request.created.timestamp_micros(),
            "caller": request.caller,
            "label": request.label,
            "plan": request.plan,
            "records": found,
            "unanswered": end["unanswered"],
        }))
    }

    fn count(&self, job: &Job) -> Result<u64, String> {
        // Whoever held it left whole pairs behind. It is not held while the file is read.
        let counted = || {
            self.again
                .counted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        let known = counted().get(&job.id).copied().unwrap_or_default();
        let (_, place) = self.found(job, u64::MAX, usize::MAX, known)?;
        counted().insert(job.id.clone(), place);
        Ok(place.0)
    }

    /// The records after `offset`, at most `limit`, read from a known place on. Also gives the place
    /// where the reading ended.
    fn found(
        &self,
        job: &Job,
        offset: u64,
        limit: usize,
        (mut at, mut cursor): (u64, u64),
    ) -> Result<(Vec<Value>, (u64, u64)), String> {
        let mut records = Vec::new();
        while records.len() < limit {
            // A page has no more records than events, so none is read past the limit.
            let page = job.page(cursor, limit - records.len())?;
            for event in page.events.iter().filter(|e| e["event"] == "finding") {
                if at >= offset {
                    records.push(record(&event["finding"]));
                }
                at += 1;
            }
            if page.cursor == cursor {
                break;
            }
            cursor = page.cursor;
        }
        Ok((records, (at, cursor)))
    }

    fn list(&self, asked: &List) -> Result<Value, String> {
        let limit = asked.limit.unwrap_or(MOST).clamp(1, MOST);
        let older = |job: &Job| asked.after.as_ref().is_none_or(|after| job.id < *after);
        let all: Vec<_> = self.jobs()?.into_iter().filter(older).collect();
        let some = &all[..all.len().min(limit)];
        let next = some.last().filter(|_| all.len() > limit).map(|j| &j.id);
        // One that cannot be read, or was removed meanwhile, does not hide the others.
        let told: Vec<_> = some.iter().filter_map(|job| self.told(job).ok()).collect();
        let unreadable = some.len() - told.len();
        Ok(json!({ "jobs": told, "next": next, "unreadable": unreadable }))
    }

    fn events(&self, asked: &Events) -> Result<Value, String> {
        let job = self.job(&asked.job)?;
        // The end stands in no line, so it moves the cursor by one.
        if job.state()? != State::Running && asked.after == job.length()? + 1 {
            let (cursor, none) = (asked.after, json!([]));
            return Ok(json!({ "events": none, "cursor": cursor, "missed": 0, "finished": true }));
        }
        let until = Instant::now() + Duration::from_millis(asked.wait_ms.min(LONGEST_WAIT));
        let limit = asked.limit.unwrap_or(MOST);
        let mut page = job.page(asked.after, limit)?;
        while page.events.is_empty() && !page.finished && Instant::now() < until {
            std::thread::sleep(LOOK);
            page = job.page(asked.after, limit)?;
        }
        let mut events: Vec<_> = page.events.iter().map(event).collect();
        if page.finished {
            let (state, end) = (job.state()?, page.end.unwrap_or_default());
            events.push(json!({ "type": "state", "data": {
                "state": state, "partial": partial(state), "reason": reason(state, &end),
            }}));
        }
        // Every event stays in the file, so none is ever missed.
        // Behind the whole file: a keeper that was killed can leave a part of a line.
        let cursor = match page.finished {
            true => job.length()? + 1,
            false => page.cursor,
        };
        Ok(json!({
            "events": events, "cursor": cursor, "missed": 0, "finished": page.finished,
        }))
    }

    fn results(&mut self, asked: &Results) -> Result<Value, String> {
        let job = self.job(&asked.job)?;
        let limit = asked.limit.unwrap_or(MOST).clamp(1, MOST);
        let told = self.told(&job)?;
        let (state, total) = (&told["state"], told["records"].as_u64().unwrap_or_default());
        let known = self.places.get(&job.id).filter(|p| p.0 <= asked.offset);
        let from = known.copied().unwrap_or_default();
        let (records, place) = self.found(&job, asked.offset, limit, from)?;
        self.places.insert(job.id, place);
        let end = asked.offset + records.len() as u64;
        // More may have been found since they were counted.
        let total = if records.is_empty() {
            total
        } else {
            total.max(end)
        };
        let next = (end < total && !records.is_empty()).then_some(end);
        Ok(json!({ "records": records, "next": next, "total": total, "state": state }))
    }

    fn cancel(&self, id: &str) -> Result<Value, String> {
        let job = self.job(id)?;
        // A stop is never held up by a log that cannot be written.
        let audit = &self.audit;
        audit.record_and_go("arsenal.stop", &self.caller, json!({ "job": id }));
        job.stop()?;
        let until = Instant::now() + STOPPING;
        while job.state()? == State::Running && Instant::now() < until {
            std::thread::sleep(LOOK);
        }
        // Its keeper was killed. When its guard was killed too, nobody but this ends the program. A job
        // that failed can have left one as well, and a flow its scans.
        loop {
            let state = job.state()?;
            if matches!(state, State::Running | State::Succeeded) {
                break;
            }
            match self.end_left(&job) {
                Ok((ran, mine)) => {
                    let also = match self.what {
                        _ if ran => "",
                        What::Flow { .. } => ", and none of its scans ran",
                        What::Program(_) => ", and so was its program",
                    };
                    let end = json!({ "event": "failed",
                        "why": format!("stopped; the processes that kept it were gone{also}") });
                    // What ended before was told by whoever ended it. A flow that nobody settled is told here.
                    if mine && (ran || state == State::Lost) {
                        let mut how = Ending::told(&end).job(id);
                        if let Some(group) = group(&job) {
                            how = how.count("group", group);
                        }
                        audit.ended(self.what.log(), &self.caller, &began(&job), how);
                    }
                    if state == State::Lost {
                        job.finish(&end)?;
                    }
                    break;
                }
                // The guard may be at work on it.
                Err(why) if Instant::now() >= until => return Err(why),
                Err(_) => std::thread::sleep(LOOK),
            }
        }
        self.told(&job)
    }

    /// Whether something of the job still ran, and whether its end is for this one to tell.
    fn end_left(&self, job: &Job) -> Result<(bool, bool), String> {
        if let What::Flow { .. } = &self.what {
            return flow::end_left(&self.cfg, &self.audit, &self.caller, job);
        }
        let group = group(job);
        let lives = || group.filter(|group| lives(*group));
        if lives().is_none() && job.end()?.is_some() {
            return Ok((false, false));
        }
        let engagement = job.request()?.engagement;
        let ended = engagement.map_or(Ok(false), |file| end_left(&file, group))?;
        // Its record can be gone while it runs, and a number can belong to somebody else by now.
        match lives().filter(|_| !ended) {
            Some(group) => Err(format!(
                "the process group {group}, which the job started, is there, and nothing tells whether it is still its program; look with `ps -g {group}`, and end it with `kill -9 -{group}`"
            )),
            None => Ok((ended, ended)),
        }
    }
}

/// The first event of a job. For a program it holds its process group and its line in the audit log.
fn first(job: &Job) -> Value {
    let page = job.page(0, 1).ok();
    page.and_then(|page| page.events.into_iter().next())
        .unwrap_or_default()
}

/// Whether nothing that a job started can run any more. The next flow is refused by the folder of one
/// that left something, and a stop finds by it what to end. What cannot be told counts as running.
fn settled(job: &Job) -> bool {
    let (Ok(request), Ok(end), Ok(began)) = (job.request(), job.end(), job.page(0, 1)) else {
        return false;
    };
    if !request.asked["flow"].is_null() {
        return job.is_settled() || end.is_some_and(|end| end["left"] == 0);
    }
    let group = began.events.first().and_then(|e| e["pid"].as_i64());
    end.is_some_and(|end| match group {
        Some(group) => pid(group).is_some_and(|g| test_kill_process_group(g) == Err(Errno::SRCH)),
        // It was refused before it started, or its guard was killed before it told the number.
        None => end.get("left").is_none_or(|left| left == 0),
    })
}

/// The process group of the program of a job, as the job told it.
fn group(job: &Job) -> Option<i64> {
    first(job)["pid"].as_i64()
}

/// The line of the audit log that says that a job starts, null when the job does not know it.
fn began(job: &Job) -> Value {
    let own = job.request().map(|request| request.log);
    let own = own.unwrap_or_default();
    if own.is_null() {
        return first(job)["log"].clone();
    }
    own
}

/// Whether a process group of this user is there.
fn lives(group: i64) -> bool {
    pid(group).is_some_and(|group| test_kill_process_group(group).is_ok())
}

fn pid(group: i64) -> Option<Pid> {
    i32::try_from(group).ok().and_then(Pid::from_raw)
}

impl Transport for Server {
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.answer(method, &params)
    }
}

/// Whether records may be missing, once that is known.
fn partial(state: State) -> Option<bool> {
    (state != State::Running).then_some(state != State::Succeeded)
}

fn reason(state: State, end: &Value) -> Option<String> {
    let code = || format!("the program ended with the code {}", end["code"]);
    match state {
        State::Running | State::Succeeded => None,
        State::Lost => Some(
            "its keeper is gone and left no end; what it started may still run, and a stop ends it"
                .into(),
        ),
        _ => Some(end["why"].as_str().map_or_else(code, String::from)),
    }
}

/// An event in the words of a scanner.
fn event(told: &Value) -> Value {
    match told["event"].as_str() {
        Some("finding") => json!({ "type": "record", "data": record(&told["finding"]) }),
        Some("started") => json!({ "type": "state", "data": { "state": State::Running } }),
        Some("line") => json!({ "type": "line", "data": {
            "channel": told["channel"], "untrusted_text": told["text"],
        }}),
        Some("unanswered") => json!({ "type": "unanswered", "data": { "ports": told["ports"] } }),
        Some(name @ ("batch" | "began" | "ended" | "step")) => {
            let mut data = told.clone();
            // For the next flow only: which server it was.
            data.as_object_mut().map(|data| data.remove("server"));
            json!({ "type": name, "data": data })
        }
        _ => json!({ "type": "unknown", "data": told }),
    }
}

/// An open port, or ports that gave no answer. The title is `80/tcp http` or `1-21,23/tcp`, as
/// [`weapon_arsenal::Parser`] writes it.
/// A flow passes on what its last scanner told.
fn record(finding: &Value) -> Value {
    if finding["record"].is_object() {
        return finding["record"].clone();
    }
    let title = finding["title"].as_str().unwrap_or_default();
    let (place, service) = title.split_once(' ').unwrap_or((title, ""));
    let (port, proto) = place.split_once('/').unwrap_or_default();
    if finding["kind"] == "no-answer" {
        return json!({
            "ip": finding["target"], "port": null, "ports": port, "proto": proto,
            "status": "filtered", "service": "", "banner": "",
        });
    }
    json!({
        "ip": finding["target"], "port": port.parse::<u16>().ok(), "proto": proto,
        "status": "open", "service": service, "banner": "",
    })
}
