//! What a scanner's jobs tell while they run, page by page.
//!
//! The scanner stays a separate process under its own licence and keeps judging scope and rate
//! itself. Which tool tells the events and where they stand in its answer is configuration
//! ([`JobEvents`]), so this module knows no scanner by name.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};

use crate::config::{Config, JobEvents, JobList};
use crate::reactor::{Event, Firing, Reactor};
use crate::remote::Caller;

/// Events of a job after a cursor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    pub events: Vec<Event>,
    pub cursor: u64,
    pub finished: bool,
    /// As many events as were asked for, so there may be more at once.
    #[serde(skip)]
    pub full: bool,
    /// How many of its events tell a record, and how many the scanner no longer has.
    #[serde(skip)]
    pub records: u64,
    #[serde(skip)]
    pub missed: u64,
}

/// The pause of a follow after a page that was not full: a busy job then tells more at once, and
/// a scanner that does not wait for news itself is not asked without end.
const PAUSE: Duration = Duration::from_millis(250);

/// Read one page of a job's events after `cursor`.
pub fn page(
    caller: &mut dyn Caller,
    remote: &str,
    at: &JobEvents,
    job: &str,
    cursor: u64,
) -> Result<Page, String> {
    let args = json!({ &at.job: job, &at.after: cursor, &at.limit: at.page, &at.wait: at.wait_ms });
    let answer = caller.read(remote, &at.tool, &args)?;
    let number = |place: &str| answer.pointer(place).and_then(Value::as_u64);
    let next = number(&at.cursor).ok_or_else(|| format!("{remote} answered no cursor"))?;
    // Read on without them, a scan that lost records would look like one that found less.
    let lacks = |what: &str| format!("{remote} answered no `{what}` for {job}");
    let missed = number(&at.missed).ok_or_else(|| lacks(&at.missed))?;
    let told = answer.pointer(&at.events).and_then(Value::as_array);
    let told = told.ok_or_else(|| lacks(&at.events))?;
    let finished = answer.pointer(&at.finished).and_then(Value::as_bool);
    let finished = finished.ok_or_else(|| lacks(&at.finished))?;
    if next < cursor {
        return Err(format!("{remote} moved the cursor of {job} backwards"));
    }
    if next == cursor && !told.is_empty() {
        // Read again from there, the same events would be told again.
        let why = "told events and did not move the cursor of";
        return Err(format!("{remote} {why} {job}"));
    }
    let (mut events, mut records) = (Vec::new(), 0);
    if missed > 0 {
        let data = json!({ "job": job, "count": missed });
        events.push(Event::new(remote, "missed", data));
    }
    for event in told {
        let kind = event.pointer(&at.kind).and_then(Value::as_str);
        records += u64::from(kind.is_some() && kind == at.kinds.record.as_deref());
        let mut data = event.pointer(&at.data).cloned().unwrap_or_default();
        if let Value::Object(fields) = &mut data {
            fields.insert("job".into(), job.into());
        }
        events.push(Event::new(remote, kind.unwrap_or("unknown"), data));
    }
    Ok(Page {
        events,
        cursor: next,
        finished,
        full: told.len() as u64 >= at.page,
        records,
        missed,
    })
}

/// How far a follow came, and what it heard on the way.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Heard {
    /// Everything before it was told, so whoever goes on from it hears every event once. That holds
    /// while the scanner's log keeps its numbers; [`end`] says when it did not.
    pub cursor: u64,
    /// The events that the scanner said it no longer has.
    pub missed: u64,
    /// The scanner said that the job has no more events.
    pub whole: bool,
    from: u64,
    /// The records before `from`, those the scanner no longer had among them; none where nobody counted.
    before: Option<u64>,
    records: u64,
    /// The last page was empty, so nothing shows that the log still reaches the cursor.
    silent: bool,
}

impl Heard {
    /// A reader that goes on from a cursor and does not say what it holds. Before the first event there is
    /// nothing to say.
    pub fn after(cursor: u64) -> Self {
        Self {
            cursor,
            from: cursor,
            before: (cursor == 0).then_some(0),
            ..Self::default()
        }
    }

    /// A reader that goes on from a cursor and holds so many records, as [`Heard::held`] told it. More than
    /// there are events before the cursor cannot be records.
    pub fn holding(cursor: u64, held: Option<u64>) -> Self {
        let heard = Self::after(cursor);
        let before = held.map(|n| n.min(cursor)).or(heard.before);
        Self { before, ..heard }
    }

    /// The records before the cursor, those that the scanner no longer had among them. None for a reader
    /// that came with a cursor alone, because nobody counted what it heard earlier.
    pub fn held(&self) -> Option<u64> {
        let since = self.records.saturating_add(self.missed);
        self.before.map(|before| before.saturating_add(since))
    }
}

/// Follow a job to its end.
pub fn follow(
    read: &mut dyn FnMut(u64) -> Result<Page, String>,
    each: &mut dyn FnMut(Event),
) -> Result<Heard, String> {
    let mut all = |events: Vec<Event>, _: &Heard| {
        events.into_iter().for_each(&mut *each);
        true
    };
    let mut heard = Heard::after(0);
    follow_from(&mut heard, read, &mut all)?;
    Ok(heard)
}

/// Follow a job from where `heard` is to its end, or until `tell` takes no page any more. `tell`
/// gets the events of a page and how far the follow is behind them. Only a page that was taken counts.
pub fn follow_from(
    heard: &mut Heard,
    read: &mut dyn FnMut(u64) -> Result<Page, String>,
    tell: &mut dyn FnMut(Vec<Event>, &Heard) -> bool,
) -> Result<(), String> {
    loop {
        let page = read(heard.cursor)?;
        let next = Heard {
            cursor: page.cursor,
            missed: heard.missed + page.missed,
            records: heard.records + page.records,
            silent: page.events.is_empty(),
            whole: page.finished,
            ..*heard
        };
        if !tell(page.events, &next) {
            return Ok(());
        }
        *heard = next;
        if page.finished {
            return Ok(());
        }
        if !page.full {
            std::thread::sleep(PAUSE);
        }
    }
}

/// What a scanner says of one job, asked when a follow of it ends: a finished list of events does
/// not tell a scan that ran to its end from one that was cut short.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct End {
    pub state: String,
    pub records: Value,
    pub partial: Value,
    /// The events that the scanner said it no longer has.
    pub missed: u64,
    /// More events were lost than `missed` counts: a scanner that is started again numbers the
    /// events of a job anew. What the job found is still in its records. A follow that was ended
    /// before the job was does not judge this.
    pub lost: bool,
    /// Nothing shows a loss, and there may be one all the same: the reader came with a cursor and did not say
    /// how many records it holds, or the configuration does not name the event that tells a record.
    pub unsure: bool,
}

/// Whether the scanner's log still reaches `cursor`: it then has the event right before it.
fn reaches(
    caller: &mut dyn Caller,
    remote: &str,
    at: &JobEvents,
    job: &str,
    cursor: u64,
) -> Result<bool, String> {
    match cursor.checked_sub(1) {
        Some(before) => Ok(page(caller, remote, at, job, before)?.cursor >= cursor),
        None => Ok(true),
    }
}

pub fn end(
    caller: &mut dyn Caller,
    cfg: &Config,
    remote: &str,
    job: &str,
    heard: &Heard,
) -> Result<End, String> {
    let (_, at) = cfg.job_records(remote)?;
    let told = caller.read(remote, &at.job_tool, &json!({ &at.job: job }))?;
    let state = told.pointer(&at.state).and_then(Value::as_str);
    let state = state.ok_or_else(|| format!("{remote} does not tell the state of {job}"))?;
    let part = |place: Option<&String>| place.and_then(|p| told.pointer(p)).cloned();
    let events = cfg.job_events(remote)?;
    let records = part(Some(&at.count)).unwrap_or_default();
    // Where nobody counted them, each event before the first one heard may have told a record.
    let most = heard.from.saturating_add(heard.records + heard.missed);
    let most = heard.held().unwrap_or(most);
    let all = records.as_u64().filter(|_| events.kinds.record.is_some());
    let few = all.is_some_and(|n| most < n);
    let gone = heard.silent && !few && !reaches(caller, remote, events, job, heard.cursor)?;
    let lost = heard.whole && (few || gone);
    Ok(End {
        state: state.into(),
        records,
        partial: part(events.partial.as_ref()).unwrap_or_default(),
        missed: heard.missed,
        lost,
        unsure: heard.whole && !lost && (heard.before.is_none() || all.is_none()),
    })
}

/// The most pages of the job list that are read at one look, so a list without end ends.
const MAX_PAGES: usize = 20;
/// Looks in a row that may fail before the watch ends.
const MOST_FAILURES: u32 = 10;
/// Reads in a row that may fail before one job is left alone.
const MOST_READS: u32 = 3;
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// A job as its scanner lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listed {
    pub id: String,
    /// The scanner's own word for it, null when it says none.
    pub state: Option<String>,
    /// Whether the configuration counts that state as not over.
    pub open: bool,
}

fn listed(remote: &str, list: &JobList, job: &Value) -> Result<Listed, String> {
    let text = |place: &str| job.pointer(place)?.as_str().map(String::from);
    let id = text(&list.id).ok_or_else(|| format!("{remote} listed a job without id"))?;
    let state = text(&list.state);
    let open = state.as_ref().is_some_and(|s| list.open.contains(s));
    Ok(Listed { id, state, open })
}

/// Hand every job to `each` as the scanner told it, in its order, and say whether there are more
/// than were read. The last page that may be read only answers that.
pub fn list(
    caller: &mut dyn Caller,
    remote: &str,
    list: &JobList,
    each: &mut dyn FnMut(Listed, &Value),
) -> Result<bool, String> {
    let (mut left, mut more) = (MAX_PAGES, false);
    search(caller, remote, list, &mut |jobs| {
        left -= 1;
        more = left == 0 && !jobs.is_empty();
        for job in jobs.iter().filter(|_| left > 0) {
            each(listed(remote, list, job)?, job);
        }
        Ok(left == 0)
    })?;
    Ok(more)
}

/// What the watch remembers of a job, for as long as the scanner lists it.
#[derive(Debug, Default)]
struct Job {
    cursor: u64,
    /// Deeper than zero when a reaction started this job.
    depth: u32,
    failures: u32,
    /// Nothing more is read of it.
    over: bool,
}

const TOO_MANY: &str = " lists too many jobs";

/// Give the list page by page to `each`, until it says that it has seen enough. A list ends only
/// where the scanner says so: taken as whole, one that was cut would hide the jobs behind it.
fn search(
    caller: &mut dyn Caller,
    remote: &str,
    list: &JobList,
    each: &mut dyn FnMut(&[Value]) -> Result<bool, String>,
) -> Result<(), String> {
    let mut args = json!({ &list.limit: list.page });
    let mut asked = Vec::new();
    for _ in 0..MAX_PAGES {
        let answer = caller.read(remote, &list.tool, &args)?;
        let jobs = answer.pointer(&list.jobs).and_then(Value::as_array);
        if each(jobs.ok_or_else(|| format!("{remote} listed no jobs"))?)? {
            return Ok(());
        }
        let next = match answer.pointer(&list.next) {
            Some(Value::Null) => return Ok(()),
            Some(Value::String(next)) => next.clone(),
            _ => return Err(format!("{remote} does not say whether it lists more jobs")),
        };
        if asked.contains(&next) {
            return Err(format!("{remote} told the same page of its jobs twice"));
        }
        args[&list.after] = next.as_str().into();
        asked.push(next);
    }
    Err(format!("{remote}{TOO_MANY}"))
}

/// The jobs whose start was given `label`: all of the first page that lists one. The newest come
/// first, so a second one stands beside it.
pub fn labelled(
    caller: &mut dyn Caller,
    remote: &str,
    list: &JobList,
    label: &str,
) -> Result<Vec<Value>, String> {
    known(caller, remote, list, label, None)
}

/// [`labelled`], and the job with this id when it shows no label. One with another label is somebody
/// else's: a scanner that was started anew can give an id again.
pub fn known(
    caller: &mut dyn Caller,
    remote: &str,
    list: &JobList,
    label: &str,
    id: Option<&Value>,
) -> Result<Vec<Value>, String> {
    let ours = |job: &&Value| match job.pointer(&list.label).and_then(Value::as_str) {
        Some(shown) => shown == label,
        None => id.is_some() && job.pointer(&list.id) == id,
    };
    let mut found = Vec::new();
    search(caller, remote, list, &mut |jobs| {
        found.extend(jobs.iter().filter(ours).cloned());
        Ok(!found.is_empty())
    })?;
    Ok(found)
}

/// What one step brought, and how long to wait before the next one.
#[derive(Debug, Default)]
pub struct Step {
    pub events: Vec<Event>,
    pub pause: Duration,
}

/// Follows every job of a scanner that is open when the watch begins or starts later. Jobs that
/// were over by then are left alone.
///
/// A step makes one look at the list or reads one page of one job, so that memory holds at most
/// a page. What is remembered of a job is forgotten when the scanner stops listing it.
#[derive(Debug)]
pub struct Watch {
    remote: String,
    at: JobEvents,
    list: JobList,
    /// Pointer to the job's id in the answer of a tool that started one.
    started: String,
    jobs: BTreeMap<String, Job>,
    /// The jobs still to be read before the next look at the list.
    round: VecDeque<String>,
    begun: bool,
    news: bool,
    failures: u32,
}

impl Watch {
    pub fn new(cfg: &Config, remote: &str) -> Result<Self, String> {
        let mut at = cfg.job_events(remote)?.clone();
        let list = at.jobs.take().ok_or_else(|| {
            format!("the configuration does not say how {remote} lists its jobs; name one with --job, or add [federation.scan.events.jobs]")
        })?;
        let started = cfg.scanner(remote).map(|s| s.job.clone());
        Ok(Self {
            remote: remote.into(),
            at,
            list,
            started: started.unwrap_or_default(),
            jobs: BTreeMap::new(),
            round: VecDeque::new(),
            begun: false,
            news: false,
            failures: 0,
        })
    }

    /// Look at the list, or read a page of the next job. An error ends the watch: the first look
    /// failed, or too many did in a row. A single job that cannot be read never ends it.
    pub fn step(&mut self, caller: &mut dyn Caller) -> Result<Step, String> {
        if let Some(id) = self.round.pop_front() {
            let events = self.read(caller, &id);
            self.news |= !events.is_empty();
            let pause = Duration::ZERO;
            return Ok(Step { events, pause });
        }
        let quiet = Duration::from_millis(self.at.wait_ms.max(1000)).min(LONGEST_PAUSE);
        let pause = match self.look(caller) {
            Ok(()) => {
                self.failures = 0;
                let news = std::mem::take(&mut self.news);
                if news && !self.round.is_empty() {
                    Duration::ZERO
                } else {
                    quiet
                }
            }
            Err(error) => {
                self.failures += 1;
                if !self.begun || self.failures >= MOST_FAILURES {
                    return Err(error);
                }
                tracing::warn!(remote = %self.remote, %error, "the jobs were not listed");
                (quiet * 2u32.pow(self.failures)).min(LONGEST_PAUSE)
            }
        };
        let events = Vec::new();
        Ok(Step { events, pause })
    }

    /// Every job of the scanner, and whether it is open.
    fn listed(&self, caller: &mut dyn Caller) -> Result<BTreeMap<String, bool>, String> {
        let (list, remote) = (&self.list, &self.remote);
        let mut all = BTreeMap::new();
        search(caller, remote, list, &mut |jobs| {
            for job in jobs {
                let job = listed(remote, list, job)?;
                all.insert(job.id, job.open);
            }
            Ok(false)
        })
        .map_err(|why| match why.strip_suffix(TOO_MANY) {
            Some(_) => format!("{why}; name one with --job"),
            None => why,
        })?;
        Ok(all)
    }

    fn look(&mut self, caller: &mut dyn Caller) -> Result<(), String> {
        let listed = self.listed(caller)?;
        self.jobs.retain(|id, job| {
            let there = listed.contains_key(id);
            if !there && !job.over {
                tracing::warn!(job = %id, "the job is gone, its last events may be missing");
            }
            there
        });
        for (id, open) in listed {
            self.jobs.entry(id).or_insert_with(|| {
                // One that came and went since the last look is read, though it is over.
                let over = !self.begun && !open;
                self.news |= !over;
                Job {
                    over,
                    ..Job::default()
                }
            });
        }
        self.begun = true;
        let open = self.jobs.iter().filter(|(_, job)| !job.over);
        self.round = open.map(|(id, _)| id.clone()).collect();
        Ok(())
    }

    fn read(&mut self, caller: &mut dyn Caller, id: &str) -> Vec<Event> {
        let job = self.jobs.entry(id.into()).or_default();
        let at = JobEvents {
            wait_ms: 0,
            ..self.at.clone()
        };
        match page(caller, &self.remote, &at, id, job.cursor) {
            Ok(page) => {
                (job.cursor, job.failures, job.over) = (page.cursor, 0, page.finished);
                let depth = job.depth;
                let deep = |event| Event { depth, ..event };
                page.events.into_iter().map(deep).collect()
            }
            Err(error) => {
                job.failures += 1;
                job.over = job.failures >= MOST_READS;
                tracing::warn!(job = %id, %error, left = job.over, "the job was not read");
                Vec::new()
            }
        }
    }

    /// Give every event of the jobs to the reactions and each firing to `tell`, until `rest`, which
    /// waits before the next step, says that it is over.
    pub fn react(
        &mut self,
        caller: &RefCell<dyn Caller>,
        reactor: &mut Reactor,
        tell: &mut dyn FnMut(Firing),
        rest: &mut dyn FnMut(Duration) -> bool,
    ) -> Result<(), String> {
        let started = Instant::now();
        loop {
            let step = self.step(&mut *caller.borrow_mut())?;
            for event in step.events {
                let firings = reactor.dispatch(event, started.elapsed().as_millis() as u64);
                self.caused(&firings);
                firings.into_iter().for_each(&mut *tell);
            }
            if !rest(step.pause) {
                return Ok(());
            }
        }
    }

    /// Learn which jobs the reactions to an event started. Their events are one deeper than that
    /// event, so a chain of jobs ends at the depth bound. A job that is known already keeps its
    /// place: the answer of a call that cancels a job names it too.
    pub fn caused(&mut self, firings: &[Firing]) {
        for firing in firings {
            let calls = firing.calls.iter().filter(|c| c.remote == self.remote);
            let answers = calls.filter_map(|c| c.answer.as_ref());
            for id in answers.filter_map(|a| a.pointer(&self.started)?.as_str()) {
                self.jobs.entry(id.into()).or_insert_with(|| {
                    self.news = true;
                    Job {
                        depth: firing.event.depth + 1,
                        ..Job::default()
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Audit;
    use crate::capability::Danger;
    use crate::guard::Verdict;
    use crate::reactor::{Limits, Reactor};
    use crate::remote::Effect;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Pages(Vec<Value>, Vec<Value>);

    impl Caller for Pages {
        fn check(&mut self, _: &str, _: &str) -> Result<(Effect, Danger), String> {
            Ok((Effect::Read, Danger::Low))
        }
        fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
            self.check(remote, tool)?;
            self.1.push(args["after"].clone());
            Ok(self.0.remove(0))
        }
    }

    fn all(pages: Vec<Value>) -> (Result<(), String>, Vec<Event>, Vec<Value>) {
        let mut pages = Pages(pages, Vec::new());
        let mut events = Vec::new();
        let table: crate::config::ScanTools =
            toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap();
        let table = table.events.unwrap();
        let mut read = |cursor| page(&mut pages, "masscan", &table, "j1", cursor);
        let end = follow(&mut read, &mut |e| events.push(e)).map(|_| ());
        (end, events, pages.1)
    }

    #[test]
    fn follows_a_job_to_its_end() {
        let record = json!({ "ip": "192.0.2.1", "port": 80 });
        let (end, events, cursors) = all(vec![
            json!({ "cursor": 4, "missed": 2, "finished": false,
                    "events": [{ "seq": 4, "type": "record", "data": record }] }),
            json!({ "cursor": 4, "missed": 0, "finished": false, "events": [] }),
            json!({ "cursor": 5, "missed": 0, "finished": true, "events": [{ "data": null }] }),
        ]);
        assert_eq!(end, Ok(()));
        assert_eq!(cursors, [json!(0), json!(4), json!(4)]);
        let names: Vec<_> = events.iter().map(|e| &*e.name).collect();
        assert_eq!(
            names,
            ["masscan.missed", "masscan.record", "masscan.unknown"]
        );
        assert_eq!(
            events[1].data,
            json!({ "ip": "192.0.2.1", "port": 80, "job": "j1" })
        );
    }

    #[test]
    fn a_broken_cursor_is_an_error() {
        assert!(all(vec![json!({})]).0.unwrap_err().contains("no cursor"));
        let back = vec![quiet(5).unwrap(), quiet(4).unwrap()];
        assert!(all(back).0.unwrap_err().contains("backwards"));
        // The same page again and again, which would run the reactions to it without end.
        let stuck = vec![told(3, false).unwrap(), told(3, false).unwrap()];
        let (end, events, _) = all(stuck);
        assert!(end.unwrap_err().contains("did not move the cursor of j1"));
        assert_eq!(events.len(), 1);
    }

    /// A scanner that answers at once and has nothing new is not asked without end.
    #[test]
    fn an_empty_page_is_followed_by_a_pause() {
        let begun = Instant::now();
        let quiet = || quiet(0).unwrap();
        let pages = vec![quiet(), quiet(), told(1, true).unwrap()];
        assert_eq!(all(pages).0, Ok(()));
        assert!(begun.elapsed() >= Duration::from_millis(400));
    }

    /// An answer that leaves something out would look like a scan that found less.
    #[test]
    fn an_answer_that_lacks_a_part_is_an_error() {
        for part in ["missed", "events", "finished"] {
            let mut answer = quiet(1).unwrap();
            answer.as_object_mut().unwrap().remove(part);
            let why = all(vec![answer]).0.unwrap_err();
            assert!(why.contains(&format!("no `/{part}` for j1")), "{why}");
        }
    }

    /// Wherever a follow is cut, one that goes on from its cursor hears the rest and nothing twice.
    #[test]
    fn a_follow_goes_on_exactly_behind_its_cursor() {
        let mut read = |cursor: u64| {
            let events = (cursor..(cursor + 3).min(8)).map(|n| Event::new("m", "n", json!(n)));
            let events: Vec<_> = events.collect();
            let cursor = cursor + events.len() as u64;
            Ok(Page {
                events,
                cursor,
                finished: cursor == 8,
                full: true,
                records: 0,
                missed: 0,
            })
        };
        for pages in 0..4 {
            let (mut at, mut heard, mut left) = (Heard::default(), Vec::new(), pages);
            let cut = follow_from(&mut at, &mut read, &mut |events, _| {
                left -= 1;
                let taken = left >= 0;
                heard.extend(events.into_iter().filter(|_| taken));
                taken
            });
            assert_eq!((cut, at.whole), (Ok(()), pages == 3), "{pages}");
            let mut at = Heard::after(at.cursor);
            let rest = follow_from(&mut at, &mut read, &mut |events, at| {
                assert!(at.cursor <= 8);
                heard.extend(events);
                true
            });
            assert_eq!((rest, at.whole, at.cursor), (Ok(()), true, 8));
            let heard: Vec<_> = heard.iter().map(|e| e.data.as_u64().unwrap()).collect();
            let wanted: Vec<_> = (0..8).collect();
            assert_eq!(heard, wanted, "{pages}");
        }
    }

    #[test]
    fn the_end_of_a_job_is_read_from_the_job() {
        let mut cfg: Config = toml::from_str(include_str!("../../../weapon.example.toml")).unwrap();
        let job = json!({ "state": "interrupted", "records": 3, "partial": true });
        let cut = Heard::default();
        let ask =
            |cfg: &Config, answer| end(&mut Replies::new(vec![answer]), cfg, "masscan", "j", &cut);
        let told = ask(&cfg, Ok(job.clone())).unwrap();
        let mut wanted = job.clone();
        // It was let go before the job ended, so nothing is said to be lost.
        (wanted["missed"], wanted["lost"]) = (json!(0), json!(false));
        wanted["unsure"] = json!(false);
        assert_eq!(json!(told), wanted);
        let why = ask(&cfg, Ok(json!({}))).unwrap_err();
        assert!(why.contains("the state of j"), "{why}");
        assert!(ask(&cfg, Err("gone".into())).is_err());
        let scan = cfg
            .federation
            .iter_mut()
            .find_map(|r| r.scan.as_mut())
            .unwrap();
        scan.events.as_mut().unwrap().partial = None;
        assert_eq!(ask(&cfg, Ok(job.clone())).unwrap().partial, Value::Null);
        assert!(end(&mut Replies::new(vec![]), &cfg, "nobody", "j", &cut).is_err());
    }

    /// A scanner's log of one job: the kinds of its events, those it forgot, and the records that
    /// the job counts.
    struct Log(Vec<&'static str>, u64, u64);

    impl Caller for Log {
        fn check(&mut self, _: &str, _: &str) -> Result<(Effect, Danger), String> {
            Ok((Effect::Read, Danger::Low))
        }
        fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
            self.check(remote, tool)?;
            let Some(after) = args["after"].as_u64() else {
                return Ok(json!({ "state": "succeeded", "records": self.2 }));
            };
            let end = self.0.len() as u64;
            let from = after.max(self.1).min(end) as usize;
            let events: Vec<_> = self.0[from..]
                .iter()
                .map(|k| json!({ "type": k }))
                .collect();
            Ok(
                json!({ "cursor": end.max(after), "missed": self.1.saturating_sub(after),
                "finished": true, "events": events }),
            )
        }
    }

    #[test]
    fn events_that_nobody_counts_as_missing_are_told_as_lost() {
        let mut cfg: Config = toml::from_str(include_str!("../../../weapon.example.toml")).unwrap();
        let ended = |cfg: &Config, mut log: Log, (after, held)| {
            let table = cfg.job_events("masscan").unwrap().clone();
            let mut heard = Heard::holding(after, held);
            let mut read = |cursor| page(&mut log, "masscan", &table, "j", cursor);
            follow_from(&mut heard, &mut read, &mut |_, _| true).unwrap();
            let end = end(&mut log, cfg, "masscan", "j", &heard).unwrap();
            (end.missed, end.lost, end.unsure)
        };
        let all = ["state", "record", "record", "record", "state"];
        // A log as long as the one before it: three of its five events are records that nobody asks for.
        let anew = ["record", "record", "record", "state", "state"];
        for (kinds, forgotten, records, from, wanted) in [
            // Nothing is lost: from the start, from the middle, and from behind the last event.
            (&all[..], 0, 3, (0, None), (0, false, false)),
            (&all[..], 0, 3, (2, Some(1)), (0, false, false)),
            (&all[..], 0, 3, (5, Some(3)), (0, false, false)),
            (&all[..0], 0, 0, (0, None), (0, false, false)),
            // The same, heard by a reader that does not say what it holds.
            (&all[..], 0, 3, (2, None), (0, false, true)),
            // The scanner itself says what it forgot.
            (&all[..], 2, 3, (0, None), (2, false, false)),
            // Started again: fewer records than the job counts, or a log that ends too early.
            (&all[..1], 0, 30, (0, None), (0, true, false)),
            (&all[..1], 0, 30, (5, None), (0, true, false)),
            (&all[..1], 0, 3, (5, Some(3)), (0, true, false)),
            // Started again with a log that reaches the cursor: one record before it and three in the new log.
            (&anew[..], 0, 4, (5, Some(1)), (0, true, false)),
            (&anew[..], 0, 4, (5, None), (0, false, true)),
        ] {
            let log = Log(kinds.to_vec(), forgotten, records);
            assert_eq!(ended(&cfg, log, from), wanted, "{records} after {from:?}");
        }
        // Without the name of the event that tells a record, there is nothing to count.
        let scan = cfg.federation.iter_mut().find_map(|r| r.scan.as_mut());
        scan.unwrap().events.as_mut().unwrap().kinds.record = None;
        let log = Log(vec!["state"], 0, 30);
        assert_eq!(ended(&cfg, log, (0, None)), (0, false, true));
    }

    #[test]
    fn a_reader_knows_how_many_records_it_holds_or_that_nobody_counted() {
        let page = |records, missed| {
            let cursor = 9;
            let events = vec![];
            Ok(Page {
                events,
                cursor,
                finished: true,
                full: false,
                records,
                missed,
            })
        };
        let held = |mut heard: Heard| {
            follow_from(&mut heard, &mut |_| page(2, 1), &mut |_, _| true).unwrap();
            heard.held()
        };
        assert_eq!(held(Heard::holding(0, None)), Some(3));
        assert_eq!(held(Heard::holding(6, Some(4))), Some(7));
        assert_eq!(held(Heard::holding(6, None)), None);
        assert_eq!(held(Heard::holding(6, Some(40))), Some(9));
    }

    /// Answers each call with the next reply, and an error once there are none.
    struct Replies(VecDeque<Result<Value, String>>, Vec<Value>);

    impl Replies {
        fn new(replies: Vec<Result<Value, String>>) -> Self {
            Self(replies.into(), Vec::new())
        }
    }

    impl Caller for Replies {
        fn check(&mut self, _: &str, _: &str) -> Result<(Effect, Danger), String> {
            Ok((Effect::Read, Danger::Low))
        }
        fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
            self.check(remote, tool)?;
            self.1.push(args.clone());
            self.0.pop_front().unwrap_or(Err("unreachable".into()))
        }
    }

    fn watch() -> Watch {
        let cfg: Config = toml::from_str(include_str!("../../../weapon.example.toml")).unwrap();
        Watch::new(&cfg, "masscan").unwrap()
    }

    fn jobs(list: &[(&str, &str)]) -> Result<Value, String> {
        let job = |(id, state): &(&str, &str)| json!({ "id": id, "state": state });
        Ok(json!({ "jobs": list.iter().map(job).collect::<Vec<_>>(), "next": null }))
    }

    fn told(cursor: u64, finished: bool) -> Result<Value, String> {
        let events = json!([{ "type": "record", "data": { "port": 80 } }]);
        Ok(json!({ "cursor": cursor, "missed": 0, "finished": finished, "events": events }))
    }

    fn quiet(cursor: u64) -> Result<Value, String> {
        Ok(json!({ "cursor": cursor, "missed": 0, "finished": false, "events": [] }))
    }

    const WAIT: Duration = Duration::from_secs(5);

    /// The jobs whose events a step brought, and its pause.
    fn step(watch: &mut Watch, replies: &mut Replies) -> (Vec<String>, Duration) {
        let step = watch.step(replies).unwrap();
        let job = |e: &Event| e.data["job"].as_str().unwrap().to_string();
        (step.events.iter().map(job).collect(), step.pause)
    }

    #[test]
    fn a_watch_takes_open_and_new_jobs_and_leaves_old_ones() {
        let mut watch = watch();
        let mut replies = Replies::new(vec![
            jobs(&[("new", "running"), ("old", "succeeded")]),
            told(1, false),
            jobs(&[
                ("new", "running"),
                ("old", "succeeded"),
                ("quick", "failed"),
            ]),
            told(2, true),
            told(1, true),
            jobs(&[("old", "succeeded"), ("quick", "failed")]),
            jobs(&[]),
        ]);
        let none = Vec::<String>::new();
        assert_eq!(
            step(&mut watch, &mut replies),
            (none.clone(), Duration::ZERO)
        );
        assert_eq!(
            step(&mut watch, &mut replies),
            (vec!["new".into()], Duration::ZERO)
        );
        assert_eq!(
            step(&mut watch, &mut replies),
            (none.clone(), Duration::ZERO)
        );
        assert_eq!(step(&mut watch, &mut replies).0, ["new"]);
        // It came and went between two looks and is read all the same.
        assert_eq!(step(&mut watch, &mut replies).0, ["quick"]);
        // Nothing is open: the next look waits, and what is no longer listed is forgotten.
        assert_eq!(step(&mut watch, &mut replies), (none.clone(), WAIT));
        assert_eq!(watch.jobs.len(), 2);
        assert_eq!(step(&mut watch, &mut replies), (none, WAIT));
        assert!(watch.jobs.is_empty());
        assert_eq!(replies.1[3]["after"], 1);
        // One job does not hold up the others.
        assert_eq!(replies.1[3]["wait-ms"], 0);
    }

    #[test]
    fn a_job_without_news_is_asked_after_a_pause_and_may_vanish() {
        let mut watch = watch();
        let open = [("j", "queued")];
        let mut replies = Replies::new(vec![
            jobs(&open),
            quiet(0),
            jobs(&open),
            quiet(0),
            jobs(&[]),
        ]);
        let pauses: Vec<_> = (0..5).map(|_| step(&mut watch, &mut replies).1).collect();
        let now = Duration::ZERO;
        assert_eq!(pauses, [now, now, WAIT, now, WAIT]);
        assert!(watch.jobs.is_empty());
    }

    #[test]
    fn a_job_that_cannot_be_read_is_left_and_the_others_go_on() {
        let mut watch = watch();
        let open = [("bad", "running"), ("good", "running")];
        let mut replies = Vec::new();
        for n in 1..=3 {
            replies.extend([jobs(&open), Err("broken".into()), told(n, false)]);
        }
        // From here only `good` is asked. Its cursor then stands still or moves backwards: no such
        // page runs the handlers again, and in the end it is left too.
        for n in [3, 3, 1] {
            replies.extend([jobs(&open), told(n, false)]);
        }
        replies.push(jobs(&open));
        let mut replies = Replies::new(replies);
        let seen: Vec<_> = (0..16)
            .flat_map(|_| step(&mut watch, &mut replies).0)
            .collect();
        assert_eq!(seen, ["good"; 3]);
        assert!(replies.0.is_empty() && watch.round.is_empty());
        assert!(watch.jobs.values().all(|job| job.over));
    }

    #[test]
    fn an_outage_is_waited_out_and_one_without_end_ends_the_watch() {
        let mut watch = watch();
        let open = [("j", "running")];
        let mut replies = Replies::new(vec![
            jobs(&open),
            told(4, false),
            Err("restarting".into()),
            jobs(&open),
            told(5, false),
        ]);
        let pauses: Vec<_> = (0..5).map(|_| step(&mut watch, &mut replies).1).collect();
        assert_eq!(pauses[2], WAIT * 2);
        assert_eq!(replies.1[4]["after"], 4, "nothing is read twice after it");
        let pauses: Vec<_> = (1..10).map(|_| step(&mut watch, &mut replies).1).collect();
        assert_eq!(pauses[0], WAIT * 2);
        assert_eq!(pauses[8], LONGEST_PAUSE);
        assert_eq!(watch.step(&mut replies).unwrap_err(), "unreachable");
        // A wait of the configuration is bounded too.
        let mut slow = self::watch();
        slow.at.wait_ms = u64::MAX;
        let mut replies = Replies::new(vec![jobs(&[])]);
        let pauses = [0, 1].map(|_| step(&mut slow, &mut replies).1);
        assert_eq!(pauses, [LONGEST_PAUSE; 2]);
    }

    #[test]
    fn a_first_look_that_fails_ends_the_watch() {
        let page = |n: usize| Ok(json!({ "jobs": [], "next": format!("p{n}") }));
        let endless = (0..MAX_PAGES).map(page).collect();
        for (replies, wanted) in [
            (vec![Err("refused".into())], "refused"),
            (vec![Ok(json!({}))], "listed no jobs"),
            (vec![Ok(json!({ "jobs": [{}] }))], "without id"),
            (endless, "too many jobs"),
            // Read as whole, a list that was cut would hide the jobs behind it.
            (
                vec![Ok(json!({ "jobs": [] }))],
                "whether it lists more jobs",
            ),
            (
                vec![Ok(json!({ "jobs": [], "next": 7 }))],
                "whether it lists more jobs",
            ),
            (
                vec![page(1), page(2), page(1)],
                "same page of its jobs twice",
            ),
        ] {
            let why = watch().step(&mut Replies::new(replies)).unwrap_err();
            assert!(why.contains(wanted), "{why}");
        }
    }

    #[test]
    fn every_page_of_the_list_is_read() {
        let mut watch = watch();
        let first = json!({ "jobs": [{ "id": "b", "state": "failed" }], "next": "b" });
        let mut replies = Replies::new(vec![Ok(first), jobs(&[("a", "running")])]);
        step(&mut watch, &mut replies);
        assert_eq!(
            replies.1,
            [
                json!({ "limit": 500 }),
                json!({ "limit": 500, "after": "b" })
            ]
        );
        assert_eq!(watch.round, ["a"]);
    }

    #[test]
    fn a_scanner_whose_list_is_not_configured_needs_a_job() {
        let mut cfg: Config = toml::from_str(include_str!("../../../weapon.example.toml")).unwrap();
        let scan = cfg.federation.iter_mut().find_map(|r| r.scan.as_mut());
        scan.unwrap().events.as_mut().unwrap().jobs = None;
        assert!(Watch::new(&cfg, "masscan").unwrap_err().contains("--job"));
        assert!(Watch::new(&cfg, "waveglass").is_err());
    }

    /// A scanner that starts a job for each `start` and names the job in every answer.
    struct Scanner {
        jobs: Vec<String>,
        calls: usize,
    }

    impl Caller for Scanner {
        fn check(&mut self, _: &str, tool: &str) -> Result<(Effect, Danger), String> {
            assert!(["start", "cancel"].contains(&tool), "{tool} only reads");
            Ok((Effect::Change, Danger::Medium))
        }
        fn call(&mut self, _: &str, tool: &str, args: &Value) -> Result<Value, String> {
            self.calls += 1;
            match tool {
                "masscan_jobs_list" => {
                    let all: Vec<_> = self.jobs.iter().map(|id| (&**id, "running")).collect();
                    jobs(&all)
                }
                "masscan_jobs_events" => told(1, true),
                "start" => {
                    self.jobs.push(format!("j{}", self.jobs.len()));
                    Ok(json!({ "id": self.jobs.last() }))
                }
                _ => Ok(json!({ "id": args["job"] })),
            }
        }
    }

    /// Runs a script over a scanner with one job until all is quiet; its firings, and the jobs.
    fn react(script: &str, live: bool) -> (Vec<Firing>, usize) {
        let scanner = Rc::new(RefCell::new(Scanner {
            jobs: vec!["j0".into()],
            calls: 0,
        }));
        let log = std::env::temp_dir().join(format!("weapon-watch-{}", std::process::id()));
        let audit = Audit::new(log);
        let limits = Limits::default();
        let mut reactor = Reactor::load(script, scanner.clone(), limits, live, audit).unwrap();
        let (mut all, asked) = (Vec::new(), scanner.clone());
        let mut rest = |pause| {
            assert!(asked.borrow().calls < 100, "the reaction feeds itself");
            pause == Duration::ZERO
        };
        let mut tell = |firing| all.push(firing);
        let done = watch().react(&*scanner, &mut reactor, &mut tell, &mut rest);
        done.unwrap();
        let jobs = scanner.borrow().jobs.len();
        (all, jobs)
    }

    #[test]
    fn a_reaction_that_starts_jobs_ends_at_the_depth_bound() {
        let script = r#"on("masscan.record", |e| { tool("masscan", "start", #{}); });"#;
        let (firings, jobs) = react(script, true);
        let depths: Vec<_> = firings.iter().map(|f| f.event.depth).collect();
        assert_eq!(depths, [0, 1, 2, 3, 4, 5]);
        assert_eq!(firings[5].verdict, Verdict::TooDeep);
        assert_eq!(jobs, 6);
        // Without --live nothing is started.
        let (firings, jobs) = react(script, false);
        assert_eq!((firings.len(), jobs), (1, 1));
    }

    #[test]
    fn a_reaction_that_changes_a_known_job_does_not_read_it_again() {
        let script =
            r#"on("masscan.*", |e| { tool("masscan", "cancel", #{ job: e.data.job }); });"#;
        assert_eq!(react(script, true).0.len(), 1);
        // What another server started is no job of this scanner.
        let script = r#"on("masscan.*", |e| { tool("other", "cancel", #{ job: "x" }); });"#;
        assert_eq!(react(script, true).0.len(), 1);
    }
}
