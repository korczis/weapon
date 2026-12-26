//! The masscan adapter: a job's events, from its server's MCP tools.
//!
//! masscan stays a separate process under its own licence (AGPL-3.0) and keeps
//! judging scope and rate itself. This module knows only the tool it reads.

use serde_json::{json, Value};

use crate::reactor::Event;
use crate::remote::Caller;

const EVENTS: &str = "masscan_jobs_events";
const PAGE: u64 = 500;
const WAIT_MS: u64 = 5_000;

/// Read one page of a job's events after `cursor`. Answers the events, the next
/// cursor and whether the job is over.
pub fn page(
    caller: &mut dyn Caller,
    remote: &str,
    job: &str,
    cursor: u64,
) -> Result<(Vec<Event>, u64, bool), String> {
    let args = json!({ "job": job, "after": cursor, "limit": PAGE, "wait-ms": WAIT_MS });
    let page = caller.call(remote, EVENTS, &args)?;
    let next = page["cursor"]
        .as_u64()
        .ok_or("masscan answered no cursor")?;
    let mut events = Vec::new();
    let missed = page["missed"].as_u64().unwrap_or(0);
    if missed > 0 {
        events.push(Event::new(
            remote,
            "missed",
            json!({ "job": job, "count": missed }),
        ));
    }
    for event in page["events"].as_array().into_iter().flatten() {
        let kind = event["type"].as_str().unwrap_or("unknown");
        let mut data = event["data"].clone();
        if let Value::Object(fields) = &mut data {
            fields.insert("job".into(), job.into());
        }
        events.push(Event::new(remote, kind, data));
    }
    Ok((events, next, page["finished"] == true))
}

/// Follow a job to its end.
pub fn follow(
    remote: &str,
    job: &str,
    mut read: impl FnMut(u64) -> Result<(Vec<Event>, u64, bool), String>,
    mut each: impl FnMut(Event),
) -> Result<(), String> {
    let mut cursor = 0;
    loop {
        let (events, next, finished) = read(cursor)?;
        if next < cursor {
            return Err(format!("{remote} moved the cursor of {job} backwards"));
        }
        cursor = next;
        events.into_iter().for_each(&mut each);
        if finished {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::Danger;

    struct Pages(Vec<Value>, Vec<Value>);

    impl Caller for Pages {
        fn check(&mut self, _: &str, _: &str) -> Result<Danger, String> {
            Ok(Danger::Low)
        }
        fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
            assert_eq!(self.check(remote, tool), Ok(Danger::Low));
            self.1.push(args["after"].clone());
            Ok(self.0.remove(0))
        }
    }

    fn all(pages: Vec<Value>) -> (Result<(), String>, Vec<Event>, Vec<Value>) {
        let mut pages = Pages(pages, Vec::new());
        let mut events = Vec::new();
        let read = |cursor| page(&mut pages, "masscan", "j1", cursor);
        let end = follow("masscan", "j1", read, |e| events.push(e));
        (end, events, pages.1)
    }

    #[test]
    fn follows_a_job_to_its_end() {
        let record = json!({ "ip": "192.0.2.1", "port": 80 });
        let (end, events, cursors) = all(vec![
            json!({ "cursor": 4, "missed": 2, "finished": false,
                    "events": [{ "seq": 4, "type": "record", "data": record }] }),
            json!({ "cursor": 4, "missed": 0, "finished": false, "events": [] }),
            json!({ "cursor": 5, "finished": true, "events": [{ "data": null }] }),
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
        let back = vec![json!({ "cursor": 5 }), json!({ "cursor": 4 })];
        assert!(all(back).0.unwrap_err().contains("backwards"));
    }
}
