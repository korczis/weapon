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

use chrono::Utc;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use weapon_arsenal::{clear, Asked, Limits, Mode, Plan, Tool};
use weapon_core::audit::Audit;
use weapon_core::transport::Transport;
use weapon_core::Config;

use crate::ask;
use crate::store::{Job, State, Store};
use crate::turn::end_left;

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
}

/// The hash of a configuration. Its tokens are left out: others see the hash in the list of
/// processes, that of a short token could be reversed, and no run depends on one.
pub fn fingerprint(cfg: &Config) -> String {
    let mut cfg = cfg.clone();
    cfg.exec_token.clear();
    cfg.local_token.clear();
    hash(&json!(cfg))
}

fn hash(value: &Value) -> String {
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
    fn published(&self, tool: &Tool) -> Value {
        let all = self.needs.iter().chain(self.takes);
        let properties: BTreeMap<_, _> = all.map(|name| (name, schema(name))).collect();
        json!({
            "name": format!("{}_{}", tool.id, self.name),
            "description": format!("{}: {}. {}.", tool.id, tool.about, self.about),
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

/// One active program of the arsenal as a scanner.
#[derive(Debug)]
pub struct Server {
    tool: &'static Tool,
    cfg: Config,
    caller: String,
    again: Again,
    /// Where the next page of a job's records begins: its offset, and the cursor of its events.
    places: BTreeMap<String, (u64, u64)>,
}

impl Server {
    pub fn new(tool: &'static Tool, cfg: Config, caller: &str, again: Again) -> Self {
        Self {
            tool,
            cfg,
            caller: caller.into(),
            again,
            places: BTreeMap::new(),
        }
    }

    /// Answer one request. Blocks as long as its tool does.
    fn answer(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "initialize" => Ok(json!({
                "protocolVersion": params["protocolVersion"],
                "capabilities": { "tools": {} },
                "serverInfo": { "name": self.tool.id, "version": env!("CARGO_PKG_VERSION") },
            })),
            "tools/list" => {
                let tools: Vec<_> = ENTRIES.iter().map(|e| e.published(self.tool)).collect();
                Ok(json!({ "tools": tools }))
            }
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                let known = name.strip_prefix(self.tool.id);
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

    fn asked(&self, scan: &Scan) -> Result<Asked, String> {
        let [target] = &scan.range[..] else {
            let (id, n) = (self.tool.id, scan.range.len());
            return Err(format!(
                "`{id}` takes one range a job, and {n} were asked for"
            ));
        };
        Ok(Asked {
            tool: self.tool.id.into(),
            target: target.clone(),
            limits: Some(Limits {
                ports: scan.ports.clone(),
                rate: scan.rate,
                seconds: scan.deadline_seconds,
                exclude: scan.exclude.clone(),
            }),
        })
    }

    fn judged(&self, asked: &Asked) -> Result<Value, String> {
        let (audit, vars) = (Audit::new(&self.cfg.audit_log), self.again.vars.clone());
        let cleared = clear(&self.cfg, audit, &self.caller, asked, Utc::now(), vars)?;
        Ok(planned(cleared.plan(), asked.limits.as_ref()))
    }

    fn plan(&self, scan: &Scan) -> Result<Value, String> {
        self.judged(&self.asked(scan)?)
    }

    fn start(&self, scan: &Scan) -> Result<Value, String> {
        let asked = self.asked(scan)?;
        let plan = self.judged(&asked)?;
        if let Some(key) = &scan.idempotency_key {
            for job in self.jobs()? {
                let request = job.request()?;
                if request.label.as_ref() == Some(key) {
                    return match request.plan == plan {
                        true => self.told(&job),
                        false => Err(format!("the job {} has this key and another plan", job.id)),
                    };
                }
            }
        }
        let keeping = Keeping {
            caller: self.caller.clone(),
            label: scan.idempotency_key.clone(),
            config: fingerprint(&self.cfg),
        };
        let mut keeper = Command::new(&self.again.program);
        keeper.env_clear().envs(self.again.vars.iter().cloned());
        keeper.args(&self.again.args);
        keeper.args(["--kept", &json!(keeping).to_string(), "arsenal", "run"]);
        // The gate has read all of these as what they are, so none is taken for an option.
        keeper.args([&asked.tool, &asked.target]);
        keeper.arg(format!("--ports={}", scan.ports));
        keeper.arg(format!("--rate={}", scan.rate));
        keeper.arg(format!("--seconds={}", scan.deadline_seconds));
        keeper.args(scan.exclude.iter().map(|e| format!("--exclude={e}")));
        self.told(&self.job(&ask(keeper)?)?)
    }

    /// The jobs of this program, the newest first. One that cannot be read is left out here, and
    /// says why when it is asked for by its id.
    fn jobs(&self) -> Result<Vec<Job>, String> {
        let ours = |job: &Job| job.request().is_ok_and(|r| r.asked["tool"] == self.tool.id);
        let jobs = jobs(&self.cfg).jobs()?;
        Ok(jobs.into_iter().filter(ours).collect())
    }

    fn job(&self, id: &str) -> Result<Job, String> {
        let job = jobs(&self.cfg).job(id)?;
        match job.request()?.asked["tool"] == self.tool.id {
            true => Ok(job),
            false => Err(format!("`{id}` is no job of {}", self.tool.id)),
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
        let audit = Audit::new(&self.cfg.audit_log);
        audit.record("arsenal.stop", &self.caller, json!({ "job": id }));
        job.stop()?;
        let until = Instant::now() + STOPPING;
        while job.state()? == State::Running && Instant::now() < until {
            std::thread::sleep(LOOK);
        }
        // Its keeper was killed. When its guard was killed too, nobody but this ends the program.
        while job.state()? == State::Lost {
            match self.end_program(&job) {
                Ok(true) => job.finish(&json!({
                    "event": "failed", "why": "stopped; the processes that kept it were gone",
                }))?,
                Ok(false) => break,
                // The guard may be at work on it.
                Err(why) if Instant::now() >= until => return Err(why),
                Err(_) => std::thread::sleep(LOOK),
            }
        }
        self.told(&job)
    }

    fn end_program(&self, job: &Job) -> Result<bool, String> {
        let began = job.page(0, 1)?.events;
        let group = began.first().and_then(|e| e["pid"].as_i64());
        match (job.request()?.engagement, group) {
            (Some(engagement), Some(group)) => end_left(&engagement, group),
            _ => Ok(false),
        }
    }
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
            "its keeper is gone and left no end; the program may still run, and a stop ends it"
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
        _ => json!({ "type": "unknown", "data": told }),
    }
}

/// An open port. Its title is `80/tcp http`, as [`weapon_arsenal::Parser`] writes it.
fn record(finding: &Value) -> Value {
    let title = finding["title"].as_str().unwrap_or_default();
    let (place, service) = title.split_once(' ').unwrap_or((title, ""));
    let (port, proto) = place.split_once('/').unwrap_or_default();
    json!({
        "ip": finding["target"], "port": port.parse::<u16>().ok(), "proto": proto,
        "status": "open", "service": service, "banner": "",
    })
}
