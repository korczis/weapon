//! Scanners in a line: what one finds, the next one looks at, while the first still runs.
//!
//! A flow stands behind the interface of a scanner, [`crate::server`], so whatever weapon can do with
//! a scanner it can do with a flow. It has no right of its own. A person starts it for some targets,
//! ports, a rate and a time, and every job in it is a scan like any other: the engagement is read
//! anew, a permit is spent, and [`Hub::scan`] starts it. A finding opens nothing. It picks a host
//! among those that were asked for, see [`crate::steps`].
//!
//! What a flow did is in the events of its job, where `scan` is the job of a step. A batch is written
//! before it is started, and its end once that is known. So a flow that was killed, or that lost sight
//! of a scanner, has told which jobs may go on, and the next flow is refused until they are over.
//!
//! One thread runs the steps. Another only watches for a reason to stop and tells every open job, so
//! that a scanner that does not answer holds up neither the stop nor the other scanners.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Ipv4Addr;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{json, Value};
use weapon_core::audit::{After, Audit, Ending, Start};
use weapon_core::config::{JobEvents, JobRecords, RemoteMcp, ScanTools, Step};
use weapon_core::engagement::{Action, Engagement, Looks, Planned, PlannedStep};
use weapon_core::remote::{Caller, Hub};
use weapon_core::transport::LOCAL;
use weapon_core::{findings, jobs, Config, Ipv4Range};

use crate::front::Sink;
use crate::keep::{hold, Go};
use crate::line;
use crate::server::{fingerprint, hash, jobs as store, Keeping};
use crate::steps::{allowed, lent, share, slice, Ahead, Line};
use crate::store::{Job, Request, State, Store};
use crate::turn::{touch, Turn};

/// The most hosts of one job, until somebody measures a better number.
const MOST_HOSTS: u64 = 256;
/// How long after its time a flow is asked for again, in seconds.
const DAY: i64 = 24 * 60 * 60;
/// A year in seconds. An engagement can allow any time, and a clock cannot.
const YEAR: u64 = 366 * 24 * 60 * 60;
/// How long the scanners may hold back the news of a round.
const WAIT: u64 = 1_000;
/// The pause of a round without news, for a scanner that answers at once.
const PAUSE: Duration = Duration::from_millis(200);
/// How long a scanner may fail to tell of a job, and when one that was told to stop is told again.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long after the time of a flow its jobs may take to end.
const GRACE: u64 = 30;
/// How often a job is looked for whose start got no answer: its scanner may still be at it.
const LOOKS: usize = 3;
/// How often the guard of a flow asks again.
const AGAIN: Duration = Duration::from_secs(5);
/// What the guard of a flow says when it is ready, and what it hears when all is over.
const READY: &str = "ready";
const OVER: &str = "over";
/// The pages of records that are read in one round.
const PAGES: usize = 20;

/// Why an idle step is given no host that waits.
const TOO_SHORT: &str = "the time that is left is too short for one more host";

/// What the plan of a flow says beside its numbers.
const ALONE: &str = "a job of a step gets at least its `share` and at most its `rate`, what no other step needs when it starts; the jobs that run at the same time never get more than the rate of the flow together; a scan that is started beside this flow is not counted in its rate";

/// What each step is asked, before a host is found: the ports it looks at, and the whole rate, which is
/// the most that it may get.
fn asks(steps: &[Step], action: &Action) -> Vec<Action> {
    let one = |step: &Step| Action {
        ports: step.ports.clone().unwrap_or_else(|| action.ports.clone()),
        ..action.clone()
    };
    steps.iter().map(one).collect()
}

/// Ask every scanner what it would do with all of the targets, and judge the answers. Nothing is
/// started.
pub(crate) fn plan(
    cfg: &Config,
    audit: &Audit,
    caller: &str,
    name: &str,
    steps: &[Step],
    action: &Action,
) -> Result<Value, String> {
    let mut hub = Hub::new(cfg, audit.clone(), caller);
    let engagement = Engagement::load(&cfg.engagement)?;
    let (mut ranges, mut ports, mut told) = (Vec::new(), Vec::new(), Vec::new());
    let share = share(action.rate, steps.len())?;
    for (n, (step, action)) in steps.iter().zip(asks(steps, action)).enumerate() {
        let scanner = &step.scanner;
        let (scan, list) = cfg.job_list(scanner)?;
        if list.label.is_empty() || scan.arguments.label.is_empty() {
            return Err(format!(
                "{scanner} shows no labels, so a job of it could be lost"
            ));
        }
        cfg.job_records(scanner)?;
        // A flow starts nothing that it could not stop.
        cfg.may_change(scanner, &scan.start)?;
        cfg.may_change(scanner, &scan.cancel)?;
        let permit = engagement.permit(action.clone(), Utc::now())?;
        let (one, seconds) = (permit.ports_of_a_host(), action.seconds);
        // With its share, since nobody knows yet whether it gets more.
        if n > 0 && share.saturating_mul(seconds) < one {
            return Err(format!(
                "the step {scanner} could not look at one host: {one} ports, a rate of {share} and {seconds} s; give it fewer `ports`, or the flow more time"
            ));
        }
        let plan = hub.takes_label(scanner);
        let plan = plan.and_then(|()| hub.plan(scanner, &permit));
        let plan = plan.map_err(|why| format!("the step {scanner}: {why}"))?;
        if ranges.is_empty() {
            ranges = plan.ranges;
        }
        if !ports.contains(&action.ports) {
            ports.push(action.ports.clone());
        }
        told.push(PlannedStep {
            scanner: scanner.clone(),
            ports: action.ports,
            rate: action.rate as f64,
            share: Some(share as f64),
        });
    }
    // A step may look at no more than the flow was asked for.
    let whole = Planned {
        ranges: ranges.clone(),
        ports: ports.join(","),
        rate: action.rate as f64,
        transmits: true,
        fingerprint: String::new(),
        steps: vec![],
    };
    engagement
        .permit(action.clone(), Utc::now())?
        .covers(&whole)?;
    Ok(json!({
        "ranges": ranges,
        "ports": ports.join(","),
        "rate": action.rate,
        "seconds": action.seconds,
        "transmits": true,
        "steps": told,
        "note": ALONE,
        "fingerprint": hash(&json!([name, action, told])),
        "refusal": null,
    }))
}

/// The other process of a flow, its guard. It hears the id of the job, says that it is ready, and hears
/// of every job that is started. When the process that keeps the flow is killed, or leaves a job behind,
/// the guard ends what is open, for as long as a job of the flow could run.
pub fn guard(
    cfg: &Config,
    keeping: &Keeping,
    from: impl Read,
    mut to: impl Write,
) -> Result<(), String> {
    let mut lines = BufReader::new(from).lines().map_while(Result::ok);
    let flow = store(cfg).job(&lines.next().unwrap_or_default())?;
    let request = flow.request()?;
    let limit = limit(&request);
    let rest = (limit + PATIENCE - Utc::now()).num_seconds();
    let until = Until::after(rest.try_into().unwrap_or_default());
    let ready = writeln!(to, "{READY}").and_then(|()| to.flush());
    because("the flow is gone", ready)?;
    // Kept here: somebody could remove the folder of the job.
    let mut open = Begun::default();
    for line in lines {
        if line == OVER {
            return Ok(());
        }
        open.hear(&serde_json::from_str(&line).unwrap_or_default());
    }
    let (audit, caller) = (Audit::new(&cfg.audit_log), &*keeping.caller);
    audit.record_and_go("flow.left", caller, json!({ "job": flow.id }));
    let open: Vec<_> = open.0.into_values().collect();
    let ended = loop {
        let ended = end_all(cfg, &audit, caller, &open, limit);
        // A keeper that is alive writes its end first.
        let over = ended.is_ok() && flow.state() != Ok(State::Running);
        if over || until.left(0) == 0 {
            break ended;
        }
        thread::sleep(AGAIN);
    };
    let mine = ended.is_err() || flow.settle();
    let mut end = flow
        .end()
        .ok()
        .flatten()
        .unwrap_or_else(|| failed("the process that kept it was killed".into()));
    end["left"] = if ended.is_ok() { 0 } else { open.len() }.into();
    if mine {
        let how = Ending::told(&end).job(&flow.id);
        audit.ended(After::Flow, caller, &request.log, how);
    }
    flow.finish(&end)
}

/// Start the guard, and wait until it is ready.
fn guarded(mut guard: Command, id: &str) -> io::Result<(Child, ChildStdin)> {
    // A signal for this process and its group is none for the other.
    guard.process_group(0).stdin(Stdio::piped());
    let mut guard = guard.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let pipes = guard.stdin.take().zip(guard.stdout.take());
    let (mut to, from) = pipes.ok_or(io::ErrorKind::BrokenPipe)?;
    writeln!(to, "{id}")?;
    let mut said = BufReader::new(from).lines().map_while(Result::ok);
    let ready = said.any(|word| word == READY);
    ready
        .then_some((guard, to))
        .ok_or(io::ErrorKind::BrokenPipe.into())
}

/// When a job of a flow is over at the latest, by the clock of the machine.
fn limit(request: &Request) -> DateTime<Utc> {
    let seconds = request.plan["seconds"].as_u64().unwrap_or(YEAR);
    request.created + seconds_of(seconds.saturating_add(GRACE))
}

fn seconds_of(seconds: u64) -> TimeDelta {
    TimeDelta::seconds(seconds.min(YEAR) as i64)
}

/// Make the job of a flow and run it to its end, in the process that was started for it. It believes
/// nothing of what the one that asked had judged, and begins when that one gives its `word`. `other` starts
/// [`guard`].
pub fn keep(
    cfg: &Config,
    audit: &Audit,
    (other, word): (Command, Go),
    keeping: &Keeping,
    name: &str,
    action: Value,
) -> Result<(), String> {
    let caller = &*keeping.caller;
    let asked = json!({ "flow": name, "action": action });
    let refuse = |why: String| audit.refuse("flow", caller, asked.clone(), why);
    let store = store(cfg);
    let judged = || {
        if keeping.config != fingerprint(cfg) {
            return Err("the job was asked for with another configuration".into());
        }
        let action = serde_json::from_value(action.clone());
        let action: Action = because("the scan that was asked for", action)?;
        let entry = cfg.federation.iter().find(|r| r.name == name);
        let entry = entry.filter(|r| !r.steps.is_empty());
        let steps = &entry.ok_or_else(|| format!("`{name}` is no flow"))?.steps;
        cfg.may_change(name, &cfg.job_list(name)?.0.start)?;
        let plan = plan(cfg, audit, caller, name, steps, &action)?;
        let turn = Turn::flow(&cfg.engagement)?;
        left_open(cfg, audit, caller, &store, &turn)?;
        word.given()?;
        Ok((action, steps, plan, turn))
    };
    let (action, steps, plan, turn) = judged().map_err(refuse)?;
    let written = audit.begin(Start::Flow, caller, asked.clone());
    let begun = because("the audit log", written).map_err(refuse)?;
    let request = Request {
        created: Utc::now(),
        caller: caller.into(),
        asked: asked.clone(),
        engagement: std::fs::canonicalize(&cfg.engagement).ok(),
        label: keeping.label.clone(),
        plan,
        log: begun.line().clone(),
    };
    let mut begun = Some(begun);
    let ended = &mut begun;
    let held = hold(&store, &request, |mut sink, job| {
        // Another configuration with this engagement has to find it too.
        let note = json!({ "jobs": store.place(), "id": job.id }).to_string();
        let noted = because("the flow could not be noted", turn.note(&note));
        let pipe = noted.and_then(|()| {
            let pipe = guarded(other, &job.id);
            because("nobody would end its jobs if it is killed", pipe)
        });
        let run = |(guard, mut pipe): (Child, ChildStdin)| {
            let guard = Mutex::new(guard);
            let stop = || {
                touch(&turn.files);
                if job.asked_to_stop() {
                    return Some("stopped, as it was asked to".into());
                }
                let gone = !matches!(held(&guard).try_wait(), Ok(None));
                gone.then(|| "nobody would end its jobs if it is killed: its guard is gone".into())
            };
            let mut tell = |event: &Value| {
                let text = line(&event.to_string());
                if Begun::HEARS.iter().any(|name| event["event"] == *name) {
                    // One that is gone is noticed by the question above.
                    let _ = pipe.write_all(text.as_bytes());
                }
                sink.event(text.as_bytes())
            };
            let end = run(cfg, audit, caller, steps, &action, &stop, &mut tell);
            // Without the word the guard goes on with what is left.
            if end["left"] == 0 {
                let _ = writeln!(pipe, "{OVER}");
            }
            end
        };
        let end = pipe.map_or_else(failed, run);
        if let Some(begun) = ended.take() {
            begun.end(Ending::told(&end).job(&job.id));
        }
        end
    });
    // Without a job it did not run.
    if let Some(begun) = begun {
        begun.end(Ending::failed("no job was made"));
    }
    held
}

/// What went wrong, with what it means here.
fn because<T, E: std::fmt::Display>(what: &str, told: Result<T, E>) -> Result<T, String> {
    told.map_err(|e| format!("{what}: {e}"))
}

fn failed(why: String) -> Value {
    json!({ "event": "failed", "why": why, "left": 0, "unanswered": null })
}

/// A job that a flow began and whose end it does not tell.
struct Left {
    /// Its scanner: the name for people, and the hash of its address. The name may be another's by now.
    scanner: String,
    server: String,
    key: String,
    /// Its name, if the flow heard it.
    scan: Option<Value>,
}

/// The jobs that a flow began and whose end it does not tell, by their keys.
#[derive(Default)]
struct Begun(BTreeMap<String, Left>);

impl Begun {
    /// The events that say something of a job.
    const HEARS: [&str; 3] = ["batch", "began", "ended"];

    fn hear(&mut self, event: &Value) {
        let text = |name: &str| event[name].as_str().unwrap_or_default().to_string();
        let key = text("key");
        match event["event"].as_str() {
            Some("batch") => {
                let left = Left {
                    scanner: text("scanner"),
                    server: text("server"),
                    key: key.clone(),
                    scan: None,
                };
                self.0.insert(key, left);
            }
            Some("began") => {
                let job = self.0.get_mut(&key);
                job.into_iter()
                    .for_each(|job| job.scan = Some(event["scan"].clone()));
            }
            Some("ended") => drop(self.0.remove(&key)),
            _ => {}
        }
    }
}

fn unfinished(flow: &Job) -> Result<Vec<Left>, String> {
    let (mut begun, mut cursor) = (Begun::default(), 0);
    loop {
        let page = flow.page(cursor, usize::MAX)?;
        page.events.iter().for_each(|event| begun.hear(event));
        if page.cursor == cursor {
            return Ok(begun.0.into_values().collect());
        }
        cursor = page.cursor;
    }
}

fn server(entry: &RemoteMcp) -> String {
    hash(&json!(entry.url))
}

/// Whether a job goes on is not known.
struct Unsure {
    why: String,
    /// Whether it is told to stop by its name all the same.
    tell: bool,
}

/// Look for a job so many times: a list can lag behind a start.
fn looked(
    looks: usize,
    mut look: impl FnMut() -> Result<Vec<Value>, String>,
) -> Result<Vec<Value>, String> {
    let mut jobs = look()?;
    for _ in 1..looks {
        if jobs.is_empty() {
            thread::sleep(PAUSE * 2);
            jobs = look()?;
        }
    }
    Ok(jobs)
}

fn unsure(tell: bool) -> impl Fn(String) -> Unsure {
    move |why| Unsure { why, tell }
}

impl Left {
    /// Its scanner in the configuration. Two entries can name one server: one that may cancel is asked
    /// before one that may not, and then the one of the same name.
    fn entry<'a>(&self, cfg: &'a Config) -> Result<&'a str, String> {
        let all = cfg.federation.iter().filter(|r| server(r) == self.server);
        let all = all.filter_map(|r| Some((r, r.scan.as_ref()?)));
        let rank = |(r, scan): &(&RemoteMcp, &ScanTools)| {
            let may = cfg.may_change(&r.name, &scan.cancel).is_ok();
            (may, r.name == self.scanner)
        };
        let entry = all.max_by_key(rank).map(|(entry, _)| entry);
        let entry = entry.ok_or_else(|| {
            format!(
                "the server that was {} is not in the configuration",
                self.scanner
            )
        });
        entry.map(|entry| &*entry.name)
    }

    /// The names of the jobs with its key that are not over. The scanner is asked for its list: one
    /// that has forgotten a job does not run it. A start without an answer may still begin a job, until
    /// the time of the flow is over.
    fn open(
        &self,
        cfg: &Config,
        hub: &mut Hub,
        limit: DateTime<Utc>,
    ) -> Result<Vec<Value>, Unsure> {
        let name = self.entry(cfg).map_err(unsure(false))?;
        let (_, list) = cfg.job_list(name).map_err(unsure(false))?;
        let id = self.scan.as_ref();
        let look = || jobs::known(hub, name, list, &self.key, id);
        let looks = if id.is_some() { 1 } else { LOOKS };
        let jobs = looked(looks, look).map_err(unsure(true))?;
        let rest = (limit - Utc::now()).num_seconds();
        if jobs.is_empty() && id.is_none() && rest > 0 {
            let why = format!("a start got no answer, and its job may begin for {rest} s more");
            return Err(unsure(false)(why));
        }
        let own = |job: &Value| job.pointer(&list.label).and_then(Value::as_str) == Some(&self.key);
        if !jobs.iter().all(own) {
            // It may have been started anew and have given the name to somebody else's job.
            let why = "its list shows no label any more, so whose the job is cannot be told";
            return Err(unsure(false)(why.into()));
        }
        let runs = |job: &&Value| {
            let state = job.pointer(&list.state).and_then(Value::as_str);
            state.is_none_or(|state| list.open.iter().any(|open| open == state))
        };
        let name = |job: &Value| job.pointer(&list.id).cloned().unwrap_or_default();
        Ok(jobs.iter().filter(runs).map(name).collect())
    }

    /// Tell what is open of it to stop, also when its scanner cannot be asked for the state.
    fn stop(
        &self,
        cfg: &Config,
        audit: &Audit,
        caller: &str,
        limit: DateTime<Utc>,
    ) -> Result<bool, String> {
        let hub = &mut Hub::new(cfg, audit.clone(), caller);
        let open = self.open(cfg, hub, limit);
        let known = || self.scan.iter().cloned().collect();
        let tell = match &open {
            Ok(open) => open.clone(),
            Err(Unsure { tell, .. }) if *tell => known(),
            Err(_) => Vec::new(),
        };
        for job in tell {
            cancel(cfg, hub, self.entry(cfg)?, &job)?;
        }
        open.map(|open| !open.is_empty()).map_err(|e| e.why)
    }
}

/// What was asked of a flow and the jobs it began, unless nothing of it can run. Another start may have
/// deleted it since it was listed, and that is done only to one of which nothing runs.
fn unsettled(flow: &Job) -> Result<Option<(Request, Vec<Left>)>, String> {
    if flow.is_settled() || flow.end()?.is_some_and(|end| end["left"] == 0) {
        return Ok(None);
    }
    let read = || Ok((flow.request()?, unfinished(flow)?));
    read().map_or_else(
        |e| flow.is_there().then_some(Err(e)).transpose(),
        |read| Ok(Some(read)),
    )
}

/// Refuse a new flow while a job of an earlier one may still send: it would use a part of the rate that
/// nobody counts. A scanner that cannot be asked counts as one that sends, until the time that its
/// job was given is long over.
fn left_open(
    cfg: &Config,
    audit: &Audit,
    caller: &str,
    store: &Store,
    turn: &Turn,
) -> Result<(), String> {
    let engagement = std::fs::canonicalize(&cfg.engagement).ok();
    let mut flows = store.jobs()?;
    flows.retain(|flow| {
        let request = flow.request();
        request.is_ok_and(|r| !r.asked["flow"].is_null() && r.engagement == engagement)
    });
    for noted in turn.noted() {
        let noted: Value = serde_json::from_str(&noted).unwrap_or_default();
        let text = |name: &str| noted[name].as_str().unwrap_or_default();
        if Path::new(text("jobs")) != store.place() {
            flows.extend(Store::new(text("jobs")).job(text("id")));
        }
    }
    let mut hub = Hub::new(cfg, audit.clone(), caller);
    for flow in flows {
        let Some((request, unfinished)) = unsettled(&flow)? else {
            continue;
        };
        let limit = limit(&request);
        let rest = (limit - Utc::now()).num_seconds();
        let mut sure = true;
        let name = request.asked["flow"].as_str().unwrap_or_default();
        let id = format!("{}, whose jobs are in {}", flow.id, flow.place().display());
        let how = format!("`weapon stop {name} {}`", flow.id);
        for left in unfinished {
            let open = match left.open(cfg, &mut hub, limit) {
                // Its time is long over. It is asked for again the next time, but not for ever.
                Err(_) if rest <= 0 => {
                    sure = rest < -DAY;
                    Vec::new()
                }
                open => open.map_err(|Unsure { why, .. }| {
                    format!("whether a job of the flow {id} still runs is not known: {why}; {how} tries to end it, and in {rest} s its time is over")
                })?,
            };
            if let Some(job) = open.first() {
                let scanner = &left.scanner;
                return Err(format!(
                    "the job {job} of {scanner} still runs for the flow {id}; {how} ends it"
                ));
            }
        }
        if sure {
            flow.settle();
        }
    }
    // A program of weapon, such as nmap, may run for another configuration, whose jobs are not listed
    // here. It holds the turn of the engagement.
    let mut free = Turn::first(&cfg.engagement);
    for _ in 1..LOOKS {
        if free.is_err() {
            thread::sleep(PAUSE);
            free = Turn::first(&cfg.engagement);
        }
    }
    free.map(drop)
}

/// End what a flow left behind: whether something went on, and whether its end is the caller's to tell.
pub(crate) fn end_left(
    cfg: &Config,
    audit: &Audit,
    caller: &str,
    flow: &Job,
) -> Result<(bool, bool), String> {
    if flow.is_settled() {
        return Ok((false, false));
    }
    let some = end_all(
        cfg,
        audit,
        caller,
        &unfinished(flow)?,
        limit(&flow.request()?),
    )?;
    Ok((some, flow.settle()))
}

/// End these jobs, each by a thread of its own: a scanner that does not answer does not keep the others
/// from being told.
fn end_all(
    cfg: &Config,
    audit: &Audit,
    caller: &str,
    all: &[Left],
    limit: DateTime<Utc>,
) -> Result<bool, String> {
    let round = || {
        thread::scope(|threads| {
            let tell = |left| {
                let tell = move || Left::stop(left, cfg, audit, caller, limit);
                because(
                    "no thread",
                    thread::Builder::new().spawn_scoped(threads, tell),
                )
            };
            let told: Vec<_> = all.iter().map(tell).collect();
            let told = told.into_iter();
            let told = told.map(|t| t?.join().unwrap_or(Err("its thread ended".into())));
            told.collect::<Vec<_>>()
        })
    };
    let (mut some, until) = (false, Instant::now() + PATIENCE);
    loop {
        let (mut open, mut wrong) = (false, Vec::new());
        for (left, told) in all.iter().zip(round()) {
            match told {
                Ok(runs) => open |= runs,
                Err(why) => wrong.push(format!("{}: {why}", left.scanner)),
            }
        }
        some |= open;
        if !wrong.is_empty() {
            return Err(format!(
                "not every job could be ended: {}",
                wrong.join("; ")
            ));
        }
        if !open {
            return Ok(some);
        }
        if Instant::now() >= until {
            return Err("its jobs were told to stop and still go on".into());
        }
        thread::sleep(PAUSE);
    }
}

fn cancel(cfg: &Config, hub: &mut Hub, scanner: &str, job: &Value) -> Result<(), String> {
    let (scan, _) = cfg.job_list(scanner)?;
    let args = json!({ &scan.cancel_job: job });
    hub.call(scanner, &scan.cancel, &args).map(drop)
}

/// A job that a step has under way.
struct Open {
    key: String,
    id: Value,
    /// Where its events and its records are read on.
    cursor: u64,
    offset: u64,
    hosts: usize,
    /// The addresses it was given.
    given: Vec<Ipv4Range>,
    /// Since when its scanner fails to tell of it.
    failing: Option<Instant>,
    /// Records that were told of are not read yet.
    behind: bool,
    /// What the scanner said of its end. Its records may not all be read yet.
    over: Option<jobs::End>,
    /// What its records do not say plainly, or that some are missing.
    odd: Option<String>,
}

/// One step while the flow runs.
struct Part {
    place: usize,
    action: Action,
    /// The rate of its open job, from before the start until its end was read. 0 without one.
    uses: u64,
    scanner: String,
    server: String,
    events: JobEvents,
    /// The addresses that were asked for, and those that stay out.
    scope: (Vec<Ipv4Range>, Vec<Ipv4Range>),
    /// How many ports of a host it looks at, and which.
    ports: u64,
    looks: Looks,
    /// Whether its scanner is a program of weapon, of which one runs at a time.
    program: bool,
    /// The hosts it is given. The first step has the targets instead, and what is left of them.
    line: Option<Line>,
    ahead: Ahead,
    open: Option<Open>,
    state: String,
    /// Hosts it reported as open, hosts whose job ended well, and hosts whose job did not.
    found: BTreeSet<Ipv4Addr>,
    done: usize,
    failed: usize,
    /// Ports that gave no answer. Nothing when its scanner tells of none.
    unanswered: Option<u64>,
    /// Records of what it was not asked for.
    outside: u64,
    why: Option<String>,
    /// What was told last.
    told: Value,
}

impl Part {
    /// How many addresses wait for it.
    fn waiting(&self) -> u64 {
        let hosts = self.line.as_ref().map_or(0, Line::waiting);
        self.ahead.waiting() + hosts as u64
    }

    /// The addresses of its next job.
    fn take(&mut self, most: u64) -> Vec<Ipv4Range> {
        match &mut self.line {
            Some(line) => line.next(most as usize),
            None => self.ahead.next(most),
        }
    }

    /// Its numbers, each the whole count. `stopped`: nothing more is started.
    fn count(&self, stopped: bool) -> Value {
        let waiting = self.waiting();
        json!({
            "event": "step", "place": self.place, "scanner": self.scanner,
            "scan": self.open.as_ref().map(|open| &open.id), "state": self.state,
            "found": self.found.len(), "hosts": self.line.as_ref().map(Line::known),
            "waiting": waiting, "done": self.done, "failed": self.failed,
            "not_scanned": if stopped { waiting } else { 0 }, "why": self.why,
            "unanswered": self.unanswered, "outside": self.outside,
        })
    }
}

/// An open job, for the thread that watches, and when it is to be told to stop, or told again.
struct Running {
    key: String,
    scanner: String,
    id: Value,
    due: Instant,
}

/// What the thread that runs the steps and the one that watches share.
#[derive(Default)]
struct Shared {
    /// Why nothing more is started. The first reason stays.
    why: Mutex<Option<String>>,
    open: Mutex<Vec<Running>>,
    over: AtomicBool,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn give(&self, why: String) {
        held(&self.why).get_or_insert(why);
    }

    fn why(&self) -> Option<String> {
        held(&self.why).clone()
    }

    fn due(&self, key: &str, after: Duration) {
        let mut open = held(&self.open);
        let job = open.iter_mut().filter(|job| job.key == key);
        job.for_each(|job| job.due = Instant::now() + after);
    }
}

/// Where the events of a flow go. An error means that nothing more can be written down.
pub(crate) type Tell<'a> = &'a mut dyn FnMut(&Value) -> io::Result<()>;

/// Says why the flow should stop, once it should.
type Stop<'a> = &'a (dyn Fn() -> Option<String> + Sync);

/// When the time of a flow is over, by both clocks: one of them can stand still while the machine
/// sleeps, and somebody can set the other one back.
struct Until(Instant, DateTime<Utc>);

impl Until {
    fn after(seconds: u64) -> Self {
        let clock = Instant::now() + Duration::from_secs(seconds.min(YEAR));
        Self(clock, Utc::now() + seconds_of(seconds))
    }

    /// The seconds that are left, and so many more.
    fn left(&self, more: u64) -> u64 {
        let more_time = Duration::from_secs(more);
        let one = (self.0 + more_time).saturating_duration_since(Instant::now());
        let other = (self.1 + seconds_of(more) - Utc::now()).num_seconds();
        one.as_secs().min(u64::try_from(other).unwrap_or_default())
    }
}

/// What does not change while a flow runs.
struct Asked<'a> {
    cfg: &'a Config,
    audit: &'a Audit,
    caller: &'a str,
    /// What all open jobs may have together.
    rate: u64,
    /// The hash of the engagement at the start.
    engagement: String,
    until: Until,
    stop: Stop<'a>,
    shared: Shared,
}

fn read_engagement(cfg: &Config) -> Result<String, String> {
    let text = std::fs::read_to_string(&cfg.engagement);
    let text = text.map_err(|e| format!("engagement {}: {e}", cfg.engagement.display()))?;
    Ok(hash(&json!(text)))
}

impl Asked<'_> {
    fn hub(&self) -> Hub {
        Hub::new(self.cfg, self.audit.clone(), self.caller)
    }

    fn left(&self) -> u64 {
        self.until.left(0)
    }

    fn reason(&self) -> Option<String> {
        if let Some(why) = (self.stop)() {
            return Some(why);
        }
        if self.left() == 0 {
            return Some("stopped, its time is over".into());
        }
        let changed = || "the engagement was changed since the flow began".into();
        read_engagement(self.cfg).map_or_else(Some, |now| (now != self.engagement).then(changed))
    }

    /// Give the reason to stop, if there is one now.
    fn look(&self) {
        let reason = self.reason().into_iter();
        reason.for_each(|why| self.shared.give(why));
    }

    /// Look for a reason to stop until the flow is over. Once there is one, every open job is told, each
    /// by a thread of its own, and again when that failed or did not help.
    fn watch(&self) {
        thread::scope(|threads| loop {
            let over = self.shared.over.load(Ordering::SeqCst);
            if self.shared.why().is_none() && !over {
                self.look();
            }
            if self.shared.why().is_some() {
                for job in held(&self.shared.open).iter_mut() {
                    if job.due > Instant::now() {
                        continue;
                    }
                    let (key, scanner) = (job.key.clone(), job.scanner.clone());
                    let id = job.id.clone();
                    job.due = Instant::now() + PATIENCE * 8;
                    let tell = move || {
                        let told = cancel(self.cfg, &mut self.hub(), &scanner, &id);
                        self.shared.due(&key, told.map_or(PAUSE * 5, |()| PATIENCE));
                    };
                    // Without a thread it is due again when the time above is over.
                    let _ = thread::Builder::new().spawn_scoped(threads, tell);
                }
            }
            if over {
                return;
            }
            thread::sleep(PAUSE);
        });
    }
}

/// Tells the watching thread that the flow is over, however it ends.
struct Over<'a>(&'a AtomicBool);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// A flow while it runs.
struct Flow<'a> {
    asked: &'a Asked<'a>,
    hub: Hub,
    parts: Vec<Part>,
    tell: Tell<'a>,
    /// Jobs that may run and that the flow lost sight of.
    lost: Vec<Left>,
}

/// Run a flow to its end, and give that end.
pub(crate) fn run(
    cfg: &Config,
    audit: &Audit,
    caller: &str,
    steps: &[Step],
    action: &Action,
    stop: Stop,
    tell: Tell,
) -> Value {
    let asked = read_engagement(cfg).and_then(|engagement| {
        let asked = Asked {
            cfg,
            audit,
            caller,
            rate: action.rate,
            engagement,
            until: Until::after(action.seconds),
            stop,
            shared: Shared::default(),
        };
        Ok((parts(cfg, steps, action)?, asked))
    });
    let (parts, asked) = match asked {
        Ok(ready) => ready,
        Err(why) => return failed(why),
    };
    let asked = &asked;
    thread::scope(|threads| {
        let watch = thread::Builder::new().spawn_scoped(threads, || asked.watch());
        let watch = because("nothing would watch over the flow", watch);
        let run = |_| {
            let _over = Over(&asked.shared.over);
            let (hub, lost) = (asked.hub(), Vec::new());
            let mut flow = Flow {
                asked,
                hub,
                parts,
                tell,
                lost,
            };
            flow.go();
            // Once more, for those that the watching thread has no name of.
            let limit = asked.until.1 + seconds_of(GRACE);
            let ended = end_all(cfg, audit, caller, &flow.lost, limit).is_ok();
            flow.end(if ended { 0 } else { flow.lost.len() })
        };
        watch.map_or_else(failed, run)
    })
}

fn parts(cfg: &Config, steps: &[Step], action: &Action) -> Result<Vec<Part>, String> {
    let judge = Engagement::load(&cfg.engagement)?;
    share(action.rate, steps.len())?;
    let mut parts = Vec::new();
    for (n, (step, action)) in steps.iter().zip(asks(steps, action)).enumerate() {
        let permit = judge.permit(action.clone(), Utc::now())?;
        let (targets, excluded) = permit.addresses();
        let scope = (targets.to_vec(), excluded.to_vec());
        let ahead = match n {
            0 => Ahead::new(targets, excluded),
            _ => Ahead::default(),
        };
        if n == 0 && ahead.waiting() == 0 {
            return Err("every address that was asked for is excluded".into());
        }
        let entry = cfg.federation.iter().find(|r| r.name == step.scanner);
        parts.push(Part {
            place: n + 1,
            scanner: step.scanner.clone(),
            server: entry.map(server).unwrap_or_default(),
            events: cfg.job_events(&step.scanner)?.clone(),
            line: (n > 0).then(|| Line::new(scope.0.clone(), scope.1.clone())),
            ahead,
            scope,
            ports: permit.ports_of_a_host(),
            looks: permit.looks(),
            program: entry.is_some_and(|entry| entry.url.starts_with(LOCAL)),
            unanswered: (!cfg.job_records(&step.scanner)?.1.unanswered.is_empty()).then_some(0),
            outside: 0,
            open: None,
            state: "waiting".into(),
            found: BTreeSet::new(),
            done: 0,
            failed: 0,
            why: None,
            told: Value::Null,
            action,
            uses: 0,
        });
    }
    Ok(parts)
}

impl Flow<'_> {
    /// Write something down. What cannot be written ends the flow.
    fn say(&mut self, told: &Value) -> Result<(), String> {
        let said = because("events are missing", (self.tell)(told));
        said.inspect_err(|why| self.asked.shared.give(why.clone()))
    }

    fn go(&mut self) {
        let _ = self.say(&json!({ "event": "started" }));
        let mut waits = self.starts();
        while waits || self.parts.iter().any(|part| part.open.is_some()) {
            let mut news = false;
            for n in 0..self.parts.len() {
                news |= self.look(n);
                self.count(n);
            }
            waits = self.starts();
            if !news {
                thread::sleep(PAUSE);
            }
        }
        // What is left out is known only now.
        (0..self.parts.len()).for_each(|n| self.tell(n, true));
    }

    /// Start what can be started, a later step before an earlier one, since the hosts it looks at are
    /// what somebody waits for. True when a step waits for another run of its program.
    fn starts(&mut self) -> bool {
        let steps = 0..self.parts.len();
        let waits = steps
            .clone()
            .rev()
            .fold(false, |waits, n| self.next(n) | waits);
        steps.for_each(|n| self.count(n));
        waits
    }

    /// Tell the numbers of a step when they are new.
    fn count(&mut self, n: usize) {
        self.tell(n, self.asked.shared.why().is_some());
    }

    fn tell(&mut self, n: usize, stopped: bool) {
        let now = self.parts[n].count(stopped);
        if now != self.parts[n].told {
            self.parts[n].told = now.clone();
            let _ = self.say(&now);
        }
    }

    /// Give an idle step a part of what waits for it, and the rate that no other step needs now. A later
    /// step gets no more hosts than can end in the time that is left. True when it could take some and
    /// another run of its program is not over yet.
    fn next(&mut self, n: usize) -> bool {
        let (asked, waiting) = (self.asked, self.parts[n].waiting());
        if self.parts[n].uses > 0 || waiting == 0 {
            return false;
        }
        let all = self.parts.iter().map(|p| (p.uses, p.waiting() > 0));
        let Some(rate) = lent(asked.rate, &all.collect::<Vec<_>>()) else {
            return false;
        };
        // Between two slices nothing runs that could be stopped.
        asked.look();
        if asked.shared.why().is_some() {
            return false;
        }
        // While another step may still need the rate, no job has it for long.
        let (before, after) = self.parts.split_at(n);
        let last = after.len() == 1 && before.iter().all(|p| p.uses == 0 && p.waiting() == 0);
        let part = &mut self.parts[n];
        let mut most = match last {
            true => waiting,
            false => slice(waiting, part.ports, rate),
        };
        if part.line.is_some() {
            let in_time = rate.saturating_mul(asked.left()) / part.ports.max(1);
            most = most.min(in_time).min(MOST_HOSTS);
        }
        if most == 0 {
            // What runs may find more, and is not stopped for this.
            part.why = Some(TOO_SHORT.into());
            return false;
        }
        if part.program && Turn::first(&asked.cfg.engagement).is_err() {
            return true;
        }
        // It was too short for the rate of then.
        part.why = part.why.take().filter(|why| why != TOO_SHORT);
        part.uses = rate;
        let batch = part.take(most);
        let hosts = part.line.as_ref().map_or(0, |_| most as usize);
        self.start(n, batch, hosts);
        false
    }

    fn start(&mut self, n: usize, given: Vec<Ipv4Range>, hosts: usize) {
        if let Err(why) = self.started(n, given, hosts) {
            let part = &mut self.parts[n];
            part.failed += hosts;
            part.state = "failed".into();
            part.why = Some(why.clone());
            let why = format!("the step {} was not started: {why}", part.scanner);
            self.asked.shared.give(why);
        }
    }

    fn started(&mut self, n: usize, given: Vec<Ipv4Range>, hosts: usize) -> Result<(), String> {
        let (asked, part) = (self.asked, &self.parts[n]);
        let (place, scanner) = (part.place, part.scanner.clone());
        let server = part.server.clone();
        let action = Action {
            targets: given.iter().map(written).collect(),
            rate: part.uses,
            seconds: asked.left(),
            ..part.action.clone()
        };
        let batch = json!(action.targets);
        let permit = Engagement::load(&asked.cfg.engagement)?.permit(action, Utc::now())?;
        let key = permit.key().to_string();
        // Written before the start: a flow that is killed now has told what to look for.
        let batch = json!({ "event": "batch", "place": place, "scanner": scanner,
            "server": server, "key": key, "targets": batch });
        self.say(&batch)?;
        // Asked last of all, so also after the engagement was read: the one that was judged is the one of
        // the start.
        let last = || match asked.shared.why().or_else(|| asked.reason()) {
            Some(why) => Err(why),
            None => Ok(()),
        };
        let job = match self.hub.scan_unless(&scanner, permit, &last) {
            Ok(job) => job,
            Err(none) => {
                if none.unsure {
                    // No end is written: a job of it may still begin.
                    self.lost.push(Left {
                        scanner,
                        server,
                        key,
                        scan: None,
                    });
                } else {
                    let none = json!({ "event": "ended", "place": place, "scanner": scanner,
                        "key": key, "scan": null, "state": "failed", "why": none.why });
                    let _ = self.say(&none);
                }
                return Err(none.why);
            }
        };
        let (scan, _) = asked.cfg.job_list(&scanner)?;
        let id = job.pointer(&scan.job).cloned().unwrap_or_default();
        held(&asked.shared.open).push(Running {
            key: key.clone(),
            scanner: scanner.clone(),
            id: id.clone(),
            due: Instant::now(),
        });
        let part = &mut self.parts[n];
        part.state = "running".into();
        part.open = Some(Open {
            key: key.clone(),
            id: id.clone(),
            cursor: 0,
            offset: 0,
            hosts,
            given,
            failing: None,
            behind: false,
            over: None,
            odd: None,
        });
        // The job runs, whether or not this can be written. If not, the flow ends.
        let _ = self.say(
            &json!({ "event": "began", "place": place, "scanner": scanner,
            "key": key, "scan": id }),
        );
        // Whoever comes after this process finds the job by its label only. The watching thread ends one
        // that shows none.
        let (_, list) = asked.cfg.job_list(&scanner)?;
        let look = || jobs::labelled(&mut self.hub, &scanner, list, &key);
        if looked(LOOKS, look).is_ok_and(|jobs| jobs.is_empty()) {
            let why = format!(
                "{scanner} does not list the job {} with its label",
                name(&id)
            );
            asked.shared.give(why);
        }
        Ok(())
    }

    /// Hear what the job of a step has to tell. The events only say that it is time to look: a scanner
    /// can lose some of them, and its records are whole.
    fn look(&mut self, n: usize) -> bool {
        let busy = self.parts.iter().filter(|part| part.open.is_some()).count();
        let Some(mut open) = self.parts[n].open.take() else {
            return false;
        };
        let late = self.asked.until.left(GRACE) == 0;
        let why = match self.heard(n, &mut open, WAIT / busy as u64) {
            Ok((_, true)) => {
                self.ended(n, open);
                return true;
            }
            Ok((news, false)) if !late => {
                open.failing = None;
                self.parts[n].open = Some(open);
                return news;
            }
            Ok(_) => "it was told to stop and goes on".into(),
            Err(why) => why,
        };
        if !late && open.failing.get_or_insert_with(Instant::now).elapsed() < PATIENCE {
            self.parts[n].open = Some(open);
            return false;
        }
        if open.over.is_some() {
            open.odd = Some(why);
            self.ended(n, open);
            return true;
        }
        // No end is written, so that the next flow looks for it.
        let part = &mut self.parts[n];
        let (scanner, id) = (&part.scanner, name(&open.id));
        self.lost.push(Left {
            scanner: scanner.clone(),
            server: part.server.clone(),
            key: open.key,
            scan: Some(open.id),
        });
        let why = format!("the job {id} of {scanner} may still run: {why}");
        part.failed += open.hosts;
        part.state = "unknown".into();
        part.why = Some(why.clone());
        self.asked.shared.give(why);
        true
    }

    /// The news of a job: whether there was any, and whether it is over and all of it was read.
    fn heard(&mut self, n: usize, open: &mut Open, wait: u64) -> Result<(bool, bool), String> {
        let (cfg, id) = (self.asked.cfg, name(&open.id));
        let part = &self.parts[n];
        let scanner = part.scanner.clone();
        let mut news = false;
        if open.over.is_none() {
            let at = JobEvents {
                wait_ms: wait.min(part.events.wait_ms),
                ..part.events.clone()
            };
            let page = jobs::page(&mut self.hub, &scanner, &at, &id, open.cursor)?;
            open.cursor = page.cursor;
            news = !page.events.is_empty();
            open.behind |= news;
            if page.finished {
                // A scanner can tell the last event before it calls the job over.
                // The records are counted here, so what the events left out does not matter.
                let heard = jobs::Heard::after(open.cursor);
                let end = jobs::end(&mut self.hub, cfg, &scanner, &id, &heard)?;
                let (_, list) = cfg.job_list(&scanner)?;
                open.over = Some(end).filter(|end| !list.open.contains(&end.state));
            }
        }
        if !open.behind && open.over.is_none() {
            return Ok((false, false));
        }
        let whole = self.read(n, open, &id)?;
        open.behind = !whole;
        let Some(end) = open.over.as_ref().filter(|_| whole) else {
            return Ok((news || !whole, false));
        };
        match end.records.as_u64() {
            Some(all) if all <= open.offset => Ok((true, true)),
            _ => Err(format!("{scanner} left out records of {id}")),
        }
    }

    /// Read some records of a job from where the reading ended. True when none is left for now.
    fn read(&mut self, n: usize, open: &mut Open, id: &str) -> Result<bool, String> {
        let scanner = self.parts[n].scanner.clone();
        let (_, at) = self.asked.cfg.job_records(&scanner)?;
        for _ in 0..PAGES {
            let page = findings::page(&mut self.hub, &scanner, at, id, open.offset)?;
            let records = page["records"].as_array().cloned().unwrap_or_default();
            for record in &records {
                open.offset += 1;
                self.found(n, at, record, open)?;
            }
            if page["next"].is_null() || records.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Take one record: its host goes to the next step. The flow's records are those of the last step, and
    /// the ports without an answer of every step: without them such a port would look closed.
    fn found(
        &mut self,
        n: usize,
        at: &JobRecords,
        record: &Value,
        open: &mut Open,
    ) -> Result<(), String> {
        let status = record["status"].as_str();
        let among = |words: &[String]| words.iter().any(|word| Some(&**word) == status);
        let (is_open, is_closed) = (among(&at.open), among(&at.closed));
        let is_silent = among(&at.unanswered);
        let proto = record["proto"].as_str();
        // One that says only that a host is up names no open port.
        let is_up = proto.is_some_and(|proto| at.presence.iter().any(|p| p == proto));
        let ports = if is_up {
            Ok(Vec::new())
        } else {
            listed(record)
        };
        let (host, ports) = match self.asked_for(n, record, ports, open) {
            Ok(told) => told,
            Err(what) => {
                self.outside(n, record, &what);
                return Ok(());
            }
        };
        if !is_open && !is_closed && !is_silent {
            // A banner has none.
            let odd = |status| format!("the status `{status}` is not in the configuration");
            open.odd = open.odd.take().or(status.map(odd));
        }
        if is_silent {
            if ports.is_empty() {
                open.odd = Some("the ports without an answer cannot be read".into());
            }
            let many = ports.iter().map(|(low, high)| high - low + 1).sum();
            let known = self.parts[n].unanswered.get_or_insert(0);
            *known = known.saturating_add(many);
        }
        let is_open = is_open && !is_up;
        if is_open && (host.is_none() || ports.is_empty()) {
            open.odd = Some("a record names no IPv4 address or no port".into());
        } else if let (true, Some(host)) = (is_open, host) {
            self.parts[n].found.insert(host);
            let next = self.parts.get_mut(n + 1);
            if let Some(line) = next.and_then(|next| next.line.as_mut()) {
                line.found(host);
            }
        }
        if n + 1 < self.parts.len() && !is_silent {
            return Ok(());
        }
        let mut record = record.clone();
        // In the words of a flow, whatever the scanner calls them.
        let words = [
            (is_open, "open"),
            (is_closed, "closed"),
            (is_silent, "filtered"),
        ];
        if let Some((_, word)) = words.iter().find(|(is, _)| *is) {
            record["status"] = (*word).into();
        }
        record["banner"] = record["untrusted_text"].take();
        self.say(&json!({ "event": "finding", "finding": { "record": record } }))
    }

    /// The host and the ports of a record, or what it names that its job was not asked for. What is there
    /// and cannot be read is not what was asked for either.
    fn asked_for(
        &self,
        n: usize,
        record: &Value,
        ports: Result<Ports, String>,
        open: &Open,
    ) -> Result<(Option<Ipv4Addr>, Ports), String> {
        let part = &self.parts[n];
        let ip = Some(&record["ip"]).filter(|ip| !ip.is_null());
        let host = ip.map(|ip| ip.as_str().and_then(|ip| ip.parse::<Ipv4Addr>().ok()));
        if let Some(host) = host {
            let permitted = |host| allowed(&part.scope.0, &part.scope.1, host);
            let what = host.map_or("an address that is not IPv4".into(), |h| h.to_string());
            if !host.is_some_and(permitted) {
                let why = format!("{} told of {what}, which nobody permitted", part.scanner);
                // It may go on to send there.
                self.asked.shared.give(why);
                return Err(what);
            }
            if !host.is_some_and(|host| allowed(&open.given, &[], host)) {
                return Err(what);
            }
        }
        let ports = ports?;
        let proto = record["proto"].as_str();
        match ports
            .iter()
            .find_map(|range| part.looks.beyond(proto, *range))
        {
            Some(port) => Err(format!("the port {port}")),
            None => Ok((host.flatten(), ports)),
        }
    }

    /// A scanner told of something that it was not asked for: it may have sent there. Such a record is
    /// none of the flow's.
    fn outside(&mut self, n: usize, record: &Value, what: &str) {
        let part = &mut self.parts[n];
        part.outside += 1;
        // The first is an example, and the number stands in the events.
        if part.outside == 1 {
            part.why = Some(format!("it told of {what}, which it was not asked for"));
            let detail = json!({ "scanner": part.scanner, "ip": record["ip"], "port": record["port"],
                "ports": record["ports"], "status": record["status"] });
            let asked = self.asked;
            asked.audit.record("flow.outside", asked.caller, detail);
        }
    }

    /// A job is over and all its records are read.
    fn ended(&mut self, n: usize, open: Open) {
        let part = &mut self.parts[n];
        part.uses = 0;
        let end = open.over.unwrap_or(jobs::End {
            state: String::new(),
            records: Value::Null,
            partial: Value::Null,
            missed: 0,
            lost: false,
            unsure: false,
        });
        let done = self.asked.cfg.job_records(&part.scanner);
        let done = done.is_ok_and(|(_, at)| at.done == end.state);
        let state = format!("the job ended as {}", end.state);
        let part_missing = "the scanner says that a part is missing".to_string();
        let part_missing = (end.partial == true).then_some(part_missing);
        let why = (!done).then_some(state).or(open.odd).or(part_missing);
        part.state = end.state.clone();
        match &why {
            None => part.done += open.hosts,
            Some(why) => {
                part.failed += open.hosts;
                part.why = Some(why.clone());
            }
        }
        let (place, scanner) = (part.place, part.scanner.clone());
        if let (0, Some(why)) = (n, &why) {
            // What it did not find is not known.
            let why = format!("the step {scanner} did not end well: {why}");
            self.asked.shared.give(why);
        }
        held(&self.asked.shared.open).retain(|job| job.key != open.key);
        let told = json!({ "event": "ended", "place": place, "scanner": scanner, "key": open.key,
            "scan": open.id, "state": end.state, "why": why });
        let _ = self.say(&told);
    }

    /// The end, with what became of every host. It is a good one only when nothing was left out.
    fn end(&self, left: usize) -> Value {
        // The first step has addresses, of which nobody knows yet whether a host stands there.
        let ahead = self.parts[0].waiting();
        let waiting: u64 = self.parts[1..].iter().map(Part::waiting).sum();
        let failed: usize = self.parts.iter().map(|part| part.failed).sum();
        let steps: Vec<_> = self.parts.iter().map(|part| part.count(true)).collect();
        let why = self.asked.shared.why();
        let outside: u64 = self.parts.iter().map(|part| part.outside).sum();
        let some = match (failed, waiting) {
            _ if outside > 0 => Some("a scanner told of what it was not asked for"),
            (0, 0) => None,
            (0, _) => Some("the time was too short for every host that was found"),
            _ => Some("a job did not end well"),
        };
        let end = match why.or(some.map(String::from)) {
            None => json!({ "event": "exited", "code": 0 }),
            Some(why) => {
                // The numbers of the last `step`, in its words.
                let rest = match (failed, waiting) {
                    (0, 0) => String::new(),
                    _ => format!(
                        "; hosts in a job that did not end well: {failed}, given to no job: {waiting}"
                    ),
                };
                let range = match ahead {
                    0 => String::new(),
                    _ => format!("; addresses of the range given to no job: {ahead}"),
                };
                json!({ "event": "failed", "why": format!("{why}{rest}{range}") })
            }
        };
        let mut end = end;
        end["steps"] = steps.into();
        end["left"] = left.into();
        // One step that does not tell of them makes the sum unknown.
        let silent: Option<Vec<u64>> = self.parts.iter().map(|part| part.unanswered).collect();
        end["unanswered"] = json!(silent.map(|all| all.into_iter().fold(0, u64::saturating_add)));
        end
    }
}

/// Ranges of ports as a scanner told them, so a number can be too large for a port.
type Ports = Vec<(u64, u64)>;

/// The ports that a record names, in its list such as `1-21,23` and as its one port.
fn listed(record: &Value) -> Result<Ports, String> {
    // Rust reads `+80` as a number too.
    let number = |text: &str| text.parse::<u16>().ok().filter(|_| !text.contains('+'));
    let range = |range: &str| {
        let (low, high) = range.split_once('-').unwrap_or((range, range));
        let (low, high) = (number(low)?, number(high)?);
        (low <= high).then_some((low.into(), high.into()))
    };
    let list = match &record["ports"] {
        Value::Null => Some(Vec::new()),
        Value::String(list) => list.split(',').map(range).collect(),
        _ => None,
    };
    let port = match &record["port"] {
        Value::Null => Some(None),
        port => port.as_u64().map(|port| Some((port, port))),
    };
    let ports = list.zip(port);
    let ports = ports.map(|(list, port)| list.into_iter().chain(port).collect());
    ports.ok_or_else(|| "ports that cannot be read".into())
}

fn name(id: &Value) -> String {
    id.as_str().map_or(id.to_string(), String::from)
}

fn written(range: &Ipv4Range) -> String {
    let (first, last) = (Ipv4Addr::from(range.start), Ipv4Addr::from(range.end));
    match first == last {
        true => first.to_string(),
        false => format!("{first}-{last}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flow_that_is_deleted_meanwhile_refuses_nothing() {
        let root = std::env::temp_dir().join(format!("weapon-gone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::new(&root);
        let request = json!({ "created": Utc::now(), "caller": "test", "asked": { "flow": "x" }, "plan": null });
        let request = serde_json::from_value(request).unwrap();
        let flow = store.create(&request).unwrap().job;
        assert!(unsettled(&flow).unwrap().is_some(), "it left no end");
        let asked = root.join(&flow.id).join("asked.json");
        std::fs::remove_file(asked).unwrap();
        assert!(unsettled(&flow).is_err(), "it is there and cannot be read");
        flow.forget().unwrap();
        assert!(unsettled(&flow).unwrap().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_flow_without_an_engagement_starts_nothing() {
        let action = json!({ "targets": [], "ports": "80", "rate": 9, "seconds": 9 });
        let action = serde_json::from_value(action).unwrap();
        let mut told = Vec::new();
        let mut tell = |event: &Value| {
            told.push(event.clone());
            Ok(())
        };
        let end = run(
            &Config::default(),
            &Audit::new("/nowhere/audit"),
            "test",
            &[],
            &action,
            &|| None,
            &mut tell,
        );
        assert_eq!((&end["event"], &end["left"]), (&json!("failed"), &json!(0)));
        assert!(tell(&end).is_ok() && told.len() == 1);
    }

    #[test]
    fn a_flow_of_excluded_addresses_alone_starts_nothing() {
        let dir = std::env::temp_dir().join(format!("weapon-excluded-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let example = Path::new(root).join("weapon.example.toml");
        let mut cfg = Config::load(Some(&example)).unwrap();
        (cfg.engagement, cfg.audit_log) = (dir.join("engagement.toml"), dir.join("audit.jsonl"));
        let engagement =
            "reference = 'r'\ntargets = ['192.0.2.0/24']\nexclude = ['192.0.2.8/29']\n\
            ports = '80'\nrate = 100\nseconds = 60\nexpires = '2999-01-01T00:00:00Z'";
        std::fs::write(&cfg.engagement, engagement).unwrap();
        let step = || Step {
            scanner: "masscan".into(),
            ports: None,
        };
        let action = json!({ "targets": ["192.0.2.9"], "ports": "80", "rate": 10, "seconds": 9 });
        let action = serde_json::from_value(action).unwrap();
        let audit = Audit::new(&cfg.audit_log);
        let steps = [step(), step()];
        let mut quiet = |_: &Value| Ok(());
        let end = run(&cfg, &audit, "test", &steps, &action, &|| None, &mut quiet);
        assert_eq!(end["why"], "every address that was asked for is excluded");
        assert!(quiet(&end).is_ok() && !cfg.audit_log.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_flow_that_cannot_write_its_events_starts_nothing() {
        let dir = std::env::temp_dir().join(format!("weapon-unwritten-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let example = Path::new(root).join("weapon.example.toml");
        let mut cfg = Config::load(Some(&example)).unwrap();
        (cfg.engagement, cfg.audit_log) = (dir.join("engagement.toml"), dir.join("audit.jsonl"));
        let engagement = "reference = 'r'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 100\n\
            seconds = 60\nexpires = '2999-01-01T00:00:00Z'";
        std::fs::write(&cfg.engagement, engagement).unwrap();
        let step = || Step {
            scanner: "masscan".into(),
            ports: None,
        };
        let action =
            json!({ "targets": ["192.0.2.0/28"], "ports": "80", "rate": 10, "seconds": 9 });
        let action = serde_json::from_value(action).unwrap();
        let mut full = |_: &Value| Err(io::Error::other("the disk is full"));
        let end = run(
            &cfg,
            &Audit::new(&cfg.audit_log),
            "test",
            &[step(), step()],
            &action,
            &|| None,
            &mut full,
        );
        let why =
            "events are missing: the disk is full; addresses of the range given to no job: 16";
        assert_eq!(end["why"], why);
        // Nobody was asked for anything.
        assert!(!cfg.audit_log.exists());
        assert_eq!(end["left"], 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_ports_of_a_record_are_read_or_there_are_none() {
        for (record, ports) in [
            (json!({ "ports": "1-21,23" }), Some(vec![(1, 21), (23, 23)])),
            (json!({ "port": 80 }), Some(vec![(80, 80)])),
            (
                json!({ "port": 999, "ports": "80" }),
                Some(vec![(80, 80), (999, 999)]),
            ),
            (json!({ "port": 70000 }), Some(vec![(70000, 70000)])),
            (json!({ "port": null }), Some(vec![])),
            (json!({ "ports": "9-1" }), None),
            (json!({ "ports": "1-70000" }), None),
            (json!({ "ports": "+80" }), None),
            (json!({ "ports": "1-+5" }), None),
            (json!({ "port": 80, "ports": "" }), None),
            (json!({ "port": 80, "ports": [80] }), None),
            (json!({ "port": "80" }), None),
            (json!({ "port": -1 }), None),
        ] {
            assert_eq!(listed(&record).ok(), ports, "{record}");
        }
    }

    #[test]
    fn the_time_of_a_flow_is_over_when_either_clock_says_so() {
        let mut until = Until::after(100);
        assert!((98..=100).contains(&until.left(0)) && until.left(30) > 100);
        // The machine slept, and one clock stood still.
        until.1 = Utc::now() - seconds_of(20);
        assert_eq!(until.left(0), 0);
        assert!((8..=10).contains(&until.left(30)));
        let mut until = Until::after(u64::MAX);
        until.0 = Instant::now();
        assert_eq!(until.left(0), 0);
    }

    #[test]
    fn a_job_is_named_whatever_its_scanner_calls_it() {
        assert_eq!((&*name(&json!("a")), &*name(&json!(7))), ("a", "7"));
    }
}
